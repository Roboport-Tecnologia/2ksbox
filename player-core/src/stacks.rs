//! Every thread's call stack, on stderr, which is a machine's `player.log`:
//! what a QEMU that does not shut down is stuck on (`Session::join`). Only
//! for a process about to exit without cleanup: it stops threads wherever
//! they are, and on Unix takes a signal over from QEMU.
//!
//! A frame is `module+offset`, with the function's name where the host can
//! find one (on Windows from the build's PDB, elsewhere an exported name);
//! an offset is looked up in the same build's symbols. A thread in code
//! QEMU generated shows only that frame: the generated code has no unwind
//! information.

use std::time::Duration;

/// A thread that shows more than this is in a recursion.
const FRAMES: usize = 48;

/// Write them, and come back whatever happens: a thread stopped while it
/// holds a lock this needs would otherwise keep the process for ever.
pub fn log() {
    let (done, wait) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new().name("stacks".into()).spawn(move || {
        imp::log();
        let _ = done.send(());
    });
    if started.is_ok() && wait.recv_timeout(Duration::from_secs(10)).is_err() {
        eprintln!("[stacks] gave up");
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod imp {
    use super::FRAMES;
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind, SymFromAddrW, SymInitializeW, SymSetOptions,
        CONTEXT, CONTEXT_FULL_AMD64, SYMBOL_INFOW, SYMOPT_DEFERRED_LOADS, SYMOPT_UNDNAME, UNW_FLAG_NHANDLER,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
        GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetThreadDescription, OpenThread, ResumeThread,
        SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
    };

    /// The CPU stores into it with aligned moves.
    #[repr(C, align(16))]
    struct Context(CONTEXT);

    pub fn log() {
        // SAFETY: plain Win32 calls on handles opened and closed here, with
        // out-parameters of the types they ask for.
        unsafe {
            let process = GetCurrentProcess();
            SymSetOptions(SYMOPT_UNDNAME | SYMOPT_DEFERRED_LOADS);
            let symbols = SymInitializeW(process, std::ptr::null(), 1) != 0;
            for id in threads() {
                let access = THREAD_GET_CONTEXT | THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION;
                let thread = OpenThread(access, 0, id);
                if thread == 0 {
                    continue;
                }
                eprintln!("[stacks] thread {id} {}", name(thread));
                let (frames, n) = walk(thread);
                CloseHandle(thread);
                for &at in &frames[..n] {
                    eprintln!("[stacks]   {}", describe(process, symbols, at));
                }
            }
        }
    }

    /// This process's threads but this one.
    unsafe fn threads() -> Vec<u32> {
        let mut ids = Vec::new();
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if list == INVALID_HANDLE_VALUE {
            return ids;
        }
        let (process, own) = (GetCurrentProcessId(), GetCurrentThreadId());
        let mut entry: THREADENTRY32 = zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(list, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == process && entry.th32ThreadID != own {
                ids.push(entry.th32ThreadID);
            }
            more = Thread32Next(list, &mut entry) != 0;
        }
        CloseHandle(list);
        ids
    }

    unsafe fn name(thread: HANDLE) -> String {
        let mut text = std::ptr::null_mut();
        if GetThreadDescription(thread, &mut text) < 0 || text.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text as _);
        name
    }

    /// The return addresses, innermost first. Nothing here allocates while
    /// the thread is stopped: it may be the one holding the heap's lock.
    unsafe fn walk(thread: HANDLE) -> ([u64; FRAMES], usize) {
        let mut frames = [0u64; FRAMES];
        let mut n = 0;
        let mut context: Context = zeroed();
        context.0.ContextFlags = CONTEXT_FULL_AMD64;
        if SuspendThread(thread) == u32::MAX {
            return (frames, 0);
        }
        if GetThreadContext(thread, &mut context.0) != 0 {
            let c = &mut context.0;
            while n < FRAMES && c.Rip != 0 {
                frames[n] = c.Rip;
                n += 1;
                let mut base = 0;
                let function = RtlLookupFunctionEntry(c.Rip, &mut base, std::ptr::null_mut());
                if function.is_null() {
                    // A leaf function, whose return address is on top of
                    // the stack; further out it is code with no unwind
                    // information, and the walk ends.
                    if n > 1 || c.Rsp == 0 {
                        break;
                    }
                    let mut module = 0;
                    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
                    if GetModuleHandleExW(flags, c.Rip as *const u16, &mut module) == 0 {
                        break;
                    }
                    c.Rip = *(c.Rsp as *const u64);
                    c.Rsp += 8;
                    continue;
                }
                let (mut data, mut frame) = (std::ptr::null_mut(), 0);
                RtlVirtualUnwind(
                    UNW_FLAG_NHANDLER,
                    base,
                    c.Rip,
                    function,
                    c,
                    &mut data,
                    &mut frame,
                    std::ptr::null_mut(),
                );
            }
        }
        ResumeThread(thread);
        (frames, n)
    }

    unsafe fn describe(process: HANDLE, symbols: bool, at: u64) -> String {
        let mut module = 0;
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if GetModuleHandleExW(flags, at as *const u16, &mut module) == 0 {
            return format!("{at:#x} (generated code)");
        }
        let mut path = [0u16; 1024];
        let len = GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) as usize;
        let path = String::from_utf16_lossy(&path[..len]);
        let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
        let place = format!("{file}+{:#x}", at - module as u64);
        // The name goes past the structure's end, `MaxNameLen` characters.
        #[repr(C)]
        struct Named {
            info: SYMBOL_INFOW,
            rest: [u16; 256],
        }
        let mut symbol: Named = zeroed();
        symbol.info.SizeOfStruct = size_of::<SYMBOL_INFOW>() as u32;
        symbol.info.MaxNameLen = 256;
        let mut offset = 0;
        if !symbols || SymFromAddrW(process, at, &mut offset, &mut symbol.info) == 0 {
            return place;
        }
        let start = std::ptr::addr_of!(symbol.info.Name) as *const u16;
        let len = (0..256).take_while(|&i| *start.add(i) != 0).count();
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(start, len));
        format!("{place} {name}+{offset:#x}")
    }
}

/// Each thread writes its own, in a signal's handler: SIGFPE, one of the
/// few QEMU leaves unblocked in all of its threads (`qemu_thread_create`).
#[cfg(any(target_os = "macos", all(target_os = "linux", target_env = "gnu")))]
mod imp {
    use super::FRAMES;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    static WRITTEN: AtomicBool = AtomicBool::new(false);

    extern "C" fn write_own(_: libc::c_int) {
        let mut frames = [std::ptr::null_mut(); FRAMES];
        // SAFETY: the array is as long as it says; neither call allocates
        // once `backtrace` has run before (`log`).
        unsafe {
            let n = libc::backtrace(frames.as_mut_ptr(), FRAMES as libc::c_int);
            libc::backtrace_symbols_fd(frames.as_ptr(), n, 2);
        }
        WRITTEN.store(true, Ordering::Release);
    }

    pub fn log() {
        // SAFETY: a handler of the right type, and `backtrace` called here
        // first because its first call loads a library.
        unsafe {
            let mut frames = [std::ptr::null_mut(); 1];
            libc::backtrace(frames.as_mut_ptr(), 1);
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = write_own as extern "C" fn(libc::c_int) as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART;
            if libc::sigaction(libc::SIGFPE, &action, std::ptr::null_mut()) != 0 {
                return;
            }
        }
        for_each_thread(|title, signal| {
            eprintln!("[stacks] thread {title}");
            WRITTEN.store(false, Ordering::Release);
            if !signal() {
                return;
            }
            for _ in 0..50 {
                if WRITTEN.load(Ordering::Acquire) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            eprintln!("[stacks]   (no answer)");
        });
    }

    /// Every thread but this one: what to call it, and its signal.
    #[cfg(target_os = "linux")]
    fn for_each_thread(f: impl Fn(String, &dyn Fn() -> bool)) {
        // SAFETY: calls with no pointers.
        let (process, own) = unsafe { (libc::getpid(), libc::syscall(libc::SYS_gettid)) };
        let Ok(tasks) = std::fs::read_dir("/proc/self/task") else { return };
        for task in tasks.flatten() {
            let Some(id) = task.file_name().to_str().and_then(|s| s.parse::<libc::c_long>().ok()) else { continue };
            if id == own {
                continue;
            }
            let name = std::fs::read_to_string(task.path().join("comm")).unwrap_or_default();
            f(format!("{id} {}", name.trim_end()), &|| unsafe {
                libc::syscall(libc::SYS_tgkill, process as libc::c_long, id, libc::SIGFPE as libc::c_long) == 0
            });
        }
    }

    #[cfg(target_os = "macos")]
    #[allow(deprecated)] // libc points at the mach2 crate for these two
    fn for_each_thread(f: impl Fn(String, &dyn Fn() -> bool)) {
        // SAFETY: the list is the kernel's, `count` long; the process ends
        // soon, so it is not given back.
        unsafe {
            let (mut list, mut count) = (std::ptr::null_mut(), 0);
            if libc::task_threads(libc::mach_task_self(), &mut list, &mut count) != 0 {
                return;
            }
            for i in 0..count as usize {
                let thread = libc::pthread_from_mach_thread_np(*list.add(i));
                if thread == 0 || thread == libc::pthread_self() {
                    continue;
                }
                let mut name = [0 as libc::c_char; 64];
                libc::pthread_getname_np(thread, name.as_mut_ptr(), name.len());
                let name = std::ffi::CStr::from_ptr(name.as_ptr()).to_string_lossy().into_owned();
                f(format!("{i} {name}"), &|| libc::pthread_kill(thread, libc::SIGFPE) == 0);
            }
        }
    }
}

#[cfg(not(any(
    all(windows, target_arch = "x86_64"),
    target_os = "macos",
    all(target_os = "linux", target_env = "gnu")
)))]
mod imp {
    pub fn log() {}
}
