//! Where an *installed* player's optional companions are, and how QEMU is
//! told about them.
//!
//! Several of the things a guest can use are `dlopen`ed by QEMU itself,
//! late, by a search that starts at `build/…` in the checkout this binary
//! was built from (`d3dpt/hw/d3dpt_exec_load.c`). A package has no
//! checkout, so each of them names an environment variable as its first
//! candidate, and this module fills those in:
//!
//! * `D3DPT_EXEC_LIB`, the Direct3D executor (doc 14).
//! * `D3DPT_DXVK_LIB`, the DXVK `d3d9` the executor runs on, which it
//!   `dlopen`s in turn and which is not named like the others, and
//!   `D3DPT_DXVK_D3D11_LIB` / `D3DPT_DXVK_DXGI_LIB`, the DXVK `d3d11` and
//!   `dxgi` its Direct3D 10 / 11 side runs on (track M25).
//! * `D3DPT_EXEC_REMOTE_LIB`, the executor in another process, on Wine
//!   (ADR-018, M15): what QEMU's loader opens when DXVK finds no Vulkan
//!   device, and `D3DPT_EXEC_HOST` the Windows program that process runs
//!   (`lib/2ksbox/wine/d3dpt-exec-host.exe`, the executor's Windows
//!   build beside it). `D3DPT_WINE` is the Wine itself, which only the
//!   Flatpak's add-on ships (`lib/2ksbox/wine/bin/wine`, M15 step 7);
//!   every other package leaves it unset and the library finds one by
//!   its own rule (`PATH`, a Wine app), which the launcher's probe
//!   follows too for its verdict.
//! * `VK_DRIVER_FILES`, the Vulkan driver the executor needs. Stock macOS
//!   has no Vulkan at all, so a redistributable app carries a loader and
//!   an ICD of its own; on Linux the system's driver is the right one and
//!   nothing is set.
//! * `LIBSYNTH_SF2`, the General MIDI bank the `mpu401` device plays
//!   through (doc 20 §4). Not a `dlopen`, but the same problem. A
//!   machine says `synth=gm` and the file that answers it lives wherever
//!   this build was installed, which is not something to freeze into
//!   every machine's bundle. **Set in a checkout too**, unlike the ones
//!   above, because there QEMU has no search of its own to fall back on.
//!   A library is found beside the binary, a SoundFont is not.
//!
//! Only ever *when the caller left them unset*. A developer running the
//! packaged player with `D3DPT_EXEC_LIB=` pointing at a fresh build is
//! doing that deliberately, and an A/B that the package silently
//! overrode would be worse than useless. Anything missing is left unset,
//! and QEMU reports each absence in its own words ("d3dpt:
//! libd3dpt_exec not found … Direct3D pass-through off").
//!
//! The prefix rule is `launcher_core::paths`', deliberately duplicated
//! rather than depended on: the player links no launcher code, and the
//! rule is two `stat`s.

use std::path::{Path, PathBuf};

/// The install prefix this player is running under, or `None` in a
/// checkout. `share/2ksbox` is the marker, as it is for the launcher.
/// Inside a macOS `.app` that makes the prefix `Contents`, whose
/// `MacOS/` plays the part `bin/` plays elsewhere.
fn install_prefix() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if cfg!(windows) {
        let dir = exe.parent()?;
        return dir.join("pc-bios").is_dir().then(|| dir.to_path_buf());
    }
    let prefix = exe.parent()?.parent()?;
    prefix.join("share").join("2ksbox").is_dir().then(|| prefix.to_path_buf())
}

/// A packaged file, flat on Windows and under a Unix prefix's
/// `lib`/`share` otherwise (`launcher_core::paths::in_prefix`).
fn in_prefix(prefix: &Path, installed: &str) -> PathBuf {
    if !cfg!(windows) {
        return prefix.join(installed);
    }
    for lead in ["share/2ksbox/", "lib/2ksbox/", "libexec/2ksbox/", "bin/"] {
        if let Some(rest) = installed.strip_prefix(lead) {
            return prefix.join(rest);
        }
    }
    prefix.join(installed)
}

/// The bank the packages ship (doc 20 §4, `soundfonts/README.md`). One
/// name in one place: the packagers stage this file and this is what
/// names it to QEMU.
pub const SOUNDFONT: &str = "TimGM6mb.sf2";

fn set_if_unset_and_present(var: &str, path: PathBuf) {
    if std::env::var_os(var).is_some() || !path.exists() {
        return;
    }
    // Through the library, not `std::env::set_var`: QEMU and the executor
    // read these with their C runtime's getenv(), which on Windows never
    // sees a variable set after the process started (doc 11, "The C
    // runtime boundary").
    // SAFETY: main() calls this before any thread exists. The event loop
    // and QEMU's own thread are both started after it returns.
    if !unsafe { qemu_embed::setenv(var, path.as_os_str()) } {
        eprintln!("[companions] could not set {var}={}", path.display());
    }
}

/// The names `--companions` prints, in the order this module sets them.
const VARS: [(&str, &str); 9] = [
    ("d3dpt-exec", "D3DPT_EXEC_LIB"),
    ("dxvk", "D3DPT_DXVK_LIB"),
    ("dxvk-d3d11", "D3DPT_DXVK_D3D11_LIB"),
    ("dxvk-dxgi", "D3DPT_DXVK_DXGI_LIB"),
    ("d3dpt-remote", "D3DPT_EXEC_REMOTE_LIB"),
    ("wine-host", "D3DPT_EXEC_HOST"),
    ("wine", "D3DPT_WINE"),
    ("vulkan-icd", "VK_DRIVER_FILES"),
    ("soundfont", "LIBSYNTH_SF2"),
];

#[cfg(not(target_os = "macos"))]
fn checkout_vulkan() {}

/// A checkout's Vulkan on macOS, which has none of its own: the newest
/// `~/VulkanSDK/<version>/macOS` with KosmicKrisp in it, the SDK
/// `scripts/package-macos.sh` copies into the app, and the launcher's
/// probe falls back to (`launcher_core::host_gpu::sdk_dir`, the same rule
/// duplicated as the prefix is). The executor and DXVK `dlopen` the
/// loader by its leaf name, which only a `DYLD_LIBRARY_PATH` resolved, so
/// a player started without one ran Direct3D through Wine (user: "make
/// both fall back to the SDK"). Opening the SDK's loader by its full path
/// first makes those leaf-name opens return it (dyld matches an image
/// already loaded); its driver is named as the package's is. Nothing
/// when the caller set a loader path or a driver, or a loader is found
/// already. A `#[cfg]` rather than `cfg!()`: Windows' `libc` has no
/// `dlopen`.
#[cfg(target_os = "macos")]
fn checkout_vulkan() {
    let Some(home) = std::env::var_os("HOME") else { return };
    let version = |d: &Path| -> Vec<u32> {
        let name = d.parent().and_then(Path::file_name).and_then(|n| n.to_str()).unwrap_or("");
        name.split('.').map(|p| p.parse().unwrap_or(0)).collect()
    };
    let Some(sdk) = std::fs::read_dir(Path::new(&home).join("VulkanSDK"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("macOS"))
        .filter(|d| d.join("lib/libvulkan_kosmickrisp.dylib").is_file() && d.join("lib/libvulkan.1.dylib").is_file())
        .max_by_key(|d| version(d))
    else {
        return;
    };
    let open = |path: &str| {
        let path = std::ffi::CString::new(path).expect("no NUL in a path");
        // SAFETY: a plain dlopen; the handle is kept for the process's life.
        !unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) }.is_null()
    };
    if !open("libvulkan.1.dylib") && !open(&sdk.join("lib/libvulkan.1.dylib").to_string_lossy()) {
        return;
    }
    if std::env::var_os("VK_ICD_FILENAMES").is_none() {
        // The checkout's own KosmicKrisp (scripts/build-kosmickrisp.sh, the
        // one the app carries) before the SDK's; launcher-core's
        // host_gpu::checkout_icd has the same rule
        let ours = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../build/kosmickrisp/out/share/vulkan/icd.d/kosmickrisp.json"));
        if ours.is_file() {
            set_if_unset_and_present("VK_DRIVER_FILES", ours.to_path_buf());
        } else {
            set_if_unset_and_present("VK_DRIVER_FILES", sdk.join("share/vulkan/icd.d/libkosmickrisp_icd.json"));
        }
    }
}

/// What `announce` resolved, one line each. It answers "did this
/// package ship the thing, and is the copy it found its own?". Called
/// after `announce`, so a name with a path is either the package's file or
/// the caller's own override, and a name without one is a companion this
/// build has none of. `scripts/package-linux.sh` asks the *staged* player
/// this instead of restating the layout, which is what catches a rule that
/// moved on one side only.
pub fn report() {
    match install_prefix() {
        Some(prefix) => println!("prefix         {}", prefix.display()),
        None => println!("prefix         (a checkout: QEMU's own searches find build/…)"),
    }
    for (name, var) in VARS {
        match std::env::var_os(var) {
            Some(value) => println!("{name:<14} {}", Path::new(&value).display()),
            None => println!("{name:<14} (not shipped)"),
        }
    }
}

/// Point QEMU's own `dlopen` searches at the package. In a checkout,
/// where those searches already find `build/…`, only the bank and, on
/// macOS, the Vulkan SDK (`checkout_vulkan`).
pub fn announce() {
    // The bank first, because it is the one companion that also has to
    // be found in a checkout: `soundfonts/` in the source tree, the
    // package's own copy otherwise.
    match install_prefix() {
        Some(prefix) => set_if_unset_and_present(
            "LIBSYNTH_SF2",
            in_prefix(&prefix, &format!("share/2ksbox/soundfonts/{SOUNDFONT}")),
        ),
        None => set_if_unset_and_present(
            "LIBSYNTH_SF2",
            Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../soundfonts")).join(SOUNDFONT),
        ),
    }
    let Some(prefix) = install_prefix() else {
        checkout_vulkan();
        return;
    };
    let dylib = |stem: &str| {
        let ext = if cfg!(target_os = "macos") {
            "dylib"
        } else if cfg!(windows) {
            "dll"
        } else {
            "so"
        };
        let name = if cfg!(windows) { format!("{stem}.{ext}") } else { format!("lib{stem}.{ext}") };
        in_prefix(&prefix, &format!("lib/2ksbox/{name}"))
    };
    set_if_unset_and_present("D3DPT_EXEC_LIB", dylib("d3dpt_exec"));
    // The other process's library and program (never on Windows, whose
    // fallback is its own Direct3D 9 in process).
    if !cfg!(windows) {
        set_if_unset_and_present("D3DPT_EXEC_REMOTE_LIB", dylib("d3dpt_exec_remote"));
        set_if_unset_and_present("D3DPT_EXEC_HOST", in_prefix(&prefix, "lib/2ksbox/wine/d3dpt-exec-host.exe"));
        set_if_unset_and_present("D3DPT_WINE", in_prefix(&prefix, "lib/2ksbox/wine/bin/wine"));
    }
    // DXVK's own sonames, which carry its major version rather than the
    // plain name the other three have. On Windows they are renamed in the
    // package, so that nothing can mistake them for the system's d3d9.dll,
    // d3d11.dll and dxgi.dll. d3d9 for Direct3D 8 / 9, d3d11 and dxgi for
    // Direct3D 10 / 11 (track M25).
    let dxvk = |stem: &str| {
        in_prefix(
            &prefix,
            &if cfg!(target_os = "macos") {
                format!("lib/2ksbox/libdxvk_{stem}.0.dylib")
            } else if cfg!(windows) {
                format!("bin/dxvk_{stem}.dll")
            } else {
                format!("lib/2ksbox/libdxvk_{stem}.so.0")
            },
        )
    };
    set_if_unset_and_present("D3DPT_DXVK_LIB", dxvk("d3d9"));
    set_if_unset_and_present("D3DPT_DXVK_D3D11_LIB", dxvk("d3d11"));
    set_if_unset_and_present("D3DPT_DXVK_DXGI_LIB", dxvk("dxgi"));
    if cfg!(target_os = "macos") && std::env::var_os("VK_ICD_FILENAMES").is_none() {
        set_if_unset_and_present(
            "VK_DRIVER_FILES",
            in_prefix(&prefix, "share/2ksbox/vulkan/icd.d/driver.json"),
        );
    }
}
