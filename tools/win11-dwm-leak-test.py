#!/usr/bin/env python3
"""DWM keeps the shared surfaces it opened (track M25, "DWM keeps the
surfaces it opened"): measured, and the WDDM driver's lifetime lines
collected and read, with no hand in the guest.

  tools/win11-dwm-leak-test.py [machine-dir]

machine-dir: an installed Windows 11 launcher machine on our adapter
(video = "d3dpt"); default the first such machine in the launcher's library
(`launcherx --library`). It runs on a copy in OUT: a qcow2 overlay of its
disk and copies of its firmware variables and TPM state, the checkout's
guest-tools disc in its drive, no network, and a FAT disk on USB (label
REPORT) that carries the guest's scripts and their report. The machine is
never written.

In the player (the machine's own: player-mitsuami's qemu-<arch> build,
D3DPT_D11_LIVE=1 so the executor logs its live resources and the orphaned
ones every 5 s):

1. logs in (W11_PASSWORD), runs setup.ps1 elevated (Win+R, Ctrl+Shift+
   Enter, UAC's Yes clicked): with INSTALL=1 (the default) the disc's
   WDDM driver (WDDMARM\\ or WDDM64\\, wddm-install.ps1), then the
   switches (HKLM\\SOFTWARE\\2ksbox D3D11Life = dwm.exe notepad.exe
   wwahost.exe msedgewebview2.exe; the kernel driver's service key TraceLife = 1), and
   restarts Windows;
2. logs in again and runs rounds.ps1 elevated: ROUNDS times Notepad opened
   and closed (WM_CLOSE), DIALOGS times the "Create a user for this PC"
   page (ms-cxh:localonly, WebView2 in wwahost.exe) opened and closed,
   D3D9ROUNDS times the disc's TESTS\\D3DGAME9.EXE windowed (the Direct3D
   9 driver; any DeallocateCb failure it logs fails the run), 30 s
   settled, then DWM restarted (taskkill), each phase a line;
3. powers the copy off (the ACPI button) and reads the player's log.

PASS when no orphan is left after the rounds (the leak is fixed). Else
the verdict says which of the track doc's cases the lifetime lines show:
DWM never destroys its opened resources; it destroys them and never closes
the kernel handle; it closes and the kernel never destroys the allocation;
the kernel destroys it and the host keeps it. Each count is printed.

Environment: W11_PASSWORD (required; empty for an account with none),
OUT=build/w11dl (short: a socket lives there), INSTALL=1 (0: the driver
installed already; the switches are still set), ROUNDS=5, DIALOGS=2, D3D9ROUNDS=3 (D3DGAME9 windowed),
PLAYER (default player-mitsuami/target/qemu-<arch>/release/player-
mitsuami[.exe]). Needs mtools (mformat, mcopy, mtype; build tools). About
10 minutes on the Air. Exit 0 pass, 1 fail, 77 skipped.
"""
import os, re, shutil, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "tools"))
import qemuhost  # noqa: E402
import qmpc  # noqa: E402

OUT = os.path.abspath(os.environ.get("OUT", os.path.join(ROOT, "build/w11dl")))
PASSWORD = os.environ.get("W11_PASSWORD")
INSTALL = os.environ.get("INSTALL", "1") != "0"
ROUNDS = int(os.environ.get("ROUNDS", "5"))
DIALOGS = int(os.environ.get("DIALOGS", "2"))
D3D9ROUNDS = int(os.environ.get("D3D9ROUNDS", "3"))
LX = qemuhost.rust_bin(ROOT, "launcherx")
QEMU_IMG = qemuhost.qemu(ROOT, "qemu-img")
UAC_YES = (538 / 1280, 546 / 800)   # UAC's Yes, as a fraction of the screen (focus starts on No)
T0 = time.time()

SAY = r"""
$r = (Get-Volume -FileSystemLabel REPORT | Select-Object -First 1).DriveLetter
function say($s) { Add-Content -Path "${r}:\dwm.log" -Value "DWM-LEAK $s" }
# a phase line, then 15 s with nothing new: the host reads the executor's next 5 s count
function phase($s) { say "phase $s"; Start-Sleep 15 }
"""

SETUP_PS1 = SAY + r"""
say "setup start"
if (Test-Path "${r}:\install.txt") {
  $dir = Get-Content "${r}:\install.txt"
  $inst = Get-PSDrive -PSProvider FileSystem | ForEach-Object { Join-Path $_.Root "$dir\wddm-install.ps1" } |
    Where-Object { Test-Path $_ } | Select-Object -First 1
  if (-not $inst) { say "FAIL no $dir\wddm-install.ps1 on any drive"; exit }
  try { & $inst *>&1 | ForEach-Object { say "install: $_" } } catch { say "FAIL install: $_"; exit }
}
New-Item -Force HKLM:\SOFTWARE\2ksbox | Out-Null
New-ItemProperty -Force HKLM:\SOFTWARE\2ksbox -Name D3D11Life -PropertyType MultiString `
  -Value @("dwm.exe", "notepad.exe", "wwahost.exe", "msedgewebview2.exe") | Out-Null
New-ItemProperty -Force HKLM:\SYSTEM\CurrentControlSet\Services\d3dptkmd -Name TraceLife -PropertyType DWord -Value 1 | Out-Null
say "setup done"
shutdown /r /t 5
"""

ROUNDS_PS1 = SAY + r"""
phase "start"
phase "baseline"
for ($i = 1; $i -le __ROUNDS__; $i++) {
  # explorer.exe starts it unelevated, as a click would
  Start-Process explorer.exe -ArgumentList "notepad.exe"
  Start-Sleep 8
  Get-Process notepad -ErrorAction SilentlyContinue | ForEach-Object { $_.CloseMainWindow() | Out-Null }
  Start-Sleep 4
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep 4
  phase "notepad $i"
}
for ($i = 1; $i -le __DIALOGS__; $i++) {
  Start-Process explorer.exe -ArgumentList "ms-cxh:localonly"
  Start-Sleep 30
  Get-Process wwahost -ErrorAction SilentlyContinue | ForEach-Object { $_.CloseMainWindow() | Out-Null }
  Start-Sleep 6
  Get-Process wwahost -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep 4
  phase "dialog $i"
}
# D3DGAME9 windowed (the Direct3D 9 user-mode driver; d3d9.dll opens the
# desktop's shared primary at each CreateDevice), from the disc's TESTS\
$g9 = Get-PSDrive -PSProvider FileSystem | ForEach-Object { Join-Path $_.Root "TESTS\D3DGAME9.EXE" } |
  Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $g9 -and __D3D9ROUNDS__ -gt 0) { say "no TESTS\D3DGAME9.EXE on any drive" }
for ($i = 1; $g9 -and $i -le __D3D9ROUNDS__; $i++) {
  $p = Start-Process $g9 -ArgumentList "-frames 300" -PassThru
  if (-not $p.WaitForExit(120000)) { say "d3dgame9 round $i did not end in 120 s"; $p | Stop-Process -Force }
  Start-Sleep 4
  phase "d3d9 $i"
}
Start-Sleep 30
phase "settled"
Stop-Process -Name dwm -Force
Start-Sleep 30
phase "dwm-restarted"
say "done"
"""


def log(msg):
    print("[%4.0f] %s" % (time.time() - T0, msg), flush=True)


def skip(why):
    log("win11-dwm-leak-test: " + why)
    sys.exit(77)


def pick_machine():
    if len(sys.argv) > 1:
        return os.path.abspath(sys.argv[1])
    r = subprocess.run([LX, "--library"], capture_output=True, text=True).stdout
    m = re.search(r"^dir\s+(.+)$", r, re.M)
    if not m or not os.path.isdir(m.group(1).strip()):
        return None
    lib = m.group(1).strip()
    for name in sorted(os.listdir(lib)):
        toml = os.path.join(lib, name, "machine.toml")
        if os.path.isfile(toml):
            src = open(toml).read()
            if re.search(r'^family = "win11"$', src, re.M) and re.search(r'^video = "d3dpt"$', src, re.M):
                return os.path.join(lib, name)
    return None


def newest_guest_tools():
    out = os.path.join(ROOT, "guest-tools", "out")
    isos = [os.path.join(out, f) for f in os.listdir(out) if f.startswith("guest-tools-") and f.endswith(".iso")] \
        if os.path.isdir(out) else []
    return max(isos, key=os.path.getmtime) if isos else None


def bundle(machine, disc):
    """The machine's copy in OUT: overlay, variables, TPM; the checkout's disc, no net."""
    src = open(os.path.join(machine, "machine.toml")).read()
    # a basic or a literal string (the launcher writes a Windows path as a
    # literal one); what is written back is literal, so no backslash is read
    # as an escape
    vals = {k: v for k, _, v in re.findall(r'''^(\w+) = (["'])(.*)\2$''', src, re.M)}
    for key in ("disk", "efi_vars", "tpm_state"):
        if key in vals and not os.path.isabs(vals[key]):
            vals[key] = os.path.join(machine, vals[key])
    disk = os.path.join(OUT, "disk.qcow2")
    subprocess.run([QEMU_IMG, "create", "-q", "-f", "qcow2", "-b", vals["disk"], "-F", "qcow2", disk], check=True)
    lines = []
    for line in src.splitlines():
        key = line.split(" = ")[0]
        if key in ("efi_vars", "tpm_state"):
            dst = os.path.join(OUT, os.path.basename(vals[key]))
            shutil.copy(vals[key], dst)
            line = "%s = '%s'" % (key, dst)
        elif key == "disk":
            line = "disk = '%s'" % disk
        elif key == "disc":
            line = "disc = '%s'" % disc
        elif key == "network":
            line = "network = false"
        elif key == "shared_folder":
            continue
        lines.append(line)
    path = os.path.join(OUT, "machine.toml")
    open(path, "w").write("\n".join(lines) + "\n")
    return path, vals.get("arch", "x86_64")


def report_disk(arch):
    img = os.path.join(OUT, "report.img")
    with open(img, "wb") as f:
        f.truncate(32 << 20)
    subprocess.run(["mformat", "-i", img, "-v", "REPORT", "-F", "::"], check=True)
    files = {"setup.ps1": SETUP_PS1,
             "rounds.ps1": ROUNDS_PS1.replace("__ROUNDS__", str(ROUNDS)).replace("__DIALOGS__", str(DIALOGS))
                 .replace("__D3D9ROUNDS__", str(D3D9ROUNDS))}
    if INSTALL:
        files["install.txt"] = "WDDMARM" if arch == "aarch64" else "WDDM64"
    for name, text in files.items():
        p = os.path.join(OUT, name)
        open(p, "w", newline="\r\n").write(text)
        subprocess.run(["mcopy", "-o", "-i", img, p, "::" + name], check=True)
    return img


def guest_log(img):
    r = subprocess.run(["mtype", "-i", img, "::dwm.log"], capture_output=True, text=True)
    return [l.strip() for l in r.stdout.splitlines() if l.startswith("DWM-LEAK")]


def dump(qmp):
    """the screen as (width, height, rgb bytes), or None"""
    ppm = os.path.join(OUT, "screen.ppm")
    r = qmpc.cmd(qmp, "screendump", {"filename": ppm})
    if "error" in r or not os.path.exists(ppm):
        return None
    data = open(ppm, "rb").read()
    os.unlink(ppm)
    _, dims, _, raw = data.split(b"\n", 3)
    w, h = map(int, dims.split())
    return w, h, raw


def shot(qmp, name):
    ppm = os.path.join(OUT, name + ".ppm")
    if "error" not in qmpc.cmd(qmp, "screendump", {"filename": ppm}) and os.path.exists(ppm):
        qmpc.ppm_to_png(ppm, os.path.join(OUT, name + ".png"))
        os.unlink(ppm)


def type_text(qmp, text):
    for ch in text:
        k = qmpc.KEYMAP.get(ch)
        if k is None:
            k = ("shift", ch.lower()) if ch.isupper() else ch
        qmpc.send(qmp, list(k) if isinstance(k, tuple) else [k])


def click_frac(qmp, fx, fy):
    move = [{"type": "abs", "data": {"axis": "x", "value": int(fx * 32767)}},
            {"type": "abs", "data": {"axis": "y", "value": int(fy * 32767)}}]
    qmpc.cmd(qmp, "input-send-event", {"events": move})
    time.sleep(0.2)
    for down in (True, False):
        qmpc.cmd(qmp, "input-send-event", {"events": [{"type": "btn", "data": {"down": down, "button": "left"}}]})
        time.sleep(0.1)


def logonui_starts(plog):
    """how many boots LogonUI opened our Direct3D 11 driver in: at most one
    a boot (QMP's RESET event between), since LogonUI also opens it for the
    "Restarting" screen, before the reset"""
    n, seen = 0, False
    for l in open(plog, errors="replace"):
        if "[qmp] event RESET" in l:
            seen = False
        elif not seen and "OpenAdapter" in l and "LogonUI" in l:
            n, seen = n + 1, True
    return n


def wait_screen(p, qmp, plog, starts, limit=420):
    """the lock screen: a dump with many distinct bytes (the firmware's logo
    has few), or LogonUI opening our driver once more than `starts` and 20 s
    to draw. The second is the one that works on x64 Windows (WHPX), where
    DWM's Direct3D 11 frames never reach the surface QMP's screendump reads
    (all black); the player's own shots are in OUT/shots."""
    t = time.time()
    while time.time() - t < limit:
        if p.poll() is not None:
            return False
        d = dump(qmp)
        if d and d[0] >= 800 and len(set(d[2][100::4099])) > 64:
            return True
        if logonui_starts(plog) > starts:
            time.sleep(20)
            return True
        time.sleep(5)
    return False


def login(qmp):
    time.sleep(15)
    qmpc.send(qmp, ["spc"])
    time.sleep(4)
    type_text(qmp, PASSWORD)
    qmpc.send(qmp, ["ret"])
    time.sleep(60)   # the desktop, and the work Windows does after a logon


def elevated(p, qmp, img, script, first_line):
    """script from the REPORT disk in an elevated PowerShell; True once it wrote first_line"""
    cmd = "powershell -ep bypass -c \"& ((Get-Volume -FileSystemLabel REPORT).DriveLetter+':\\%s')\"" % script
    for launch in range(3):
        qmpc.send(qmp, ["esc"])
        time.sleep(1)
        qmpc.send(qmp, ["meta_l", "r"])
        time.sleep(3)
        type_text(qmp, cmd)
        qmpc.send(qmp, ["ctrl", "shift", "ret"])
        for attempt in range(3):
            time.sleep(10)
            shot(qmp, "uac-%s-%d-%d" % (script.split(".")[0], launch, attempt))
            click_frac(qmp, *UAC_YES)
            # Yes's access key, where the click missed (UAC_YES was measured at
            # 1280x800; another resolution or scale moves the button)
            time.sleep(1)
            qmpc.send(qmp, ["alt", "y"])
            for _ in range(10):
                if p.poll() is not None:
                    return False
                if any(l.startswith("DWM-LEAK " + first_line) for l in guest_log(img)):
                    return True
                time.sleep(2)
        log("%s launch %d wrote nothing; again" % (script, launch))
    return False


def live_line(plog):
    last = None
    for l in open(plog, errors="replace"):
        if "d11: live: " in l:
            last = l
    if not last:
        return None
    m = re.search(r"live: (\d+) resources, (\d+) MiB, (\d+) contexts; orphaned \(their context gone\): (\d+), (\d+) MiB", last)
    return tuple(int(g) for g in m.groups()) if m else None


def power_off(p, qmp):
    if p.poll() is not None:
        return
    try:
        qmpc.cmd(qmp, "system_powerdown")
    except Exception:
        pass
    for _ in range(120):
        if p.poll() is not None:
            return
        time.sleep(1)
    log("the guest did not answer the power button: the player is stopped")
    p.terminate()
    p.wait()


def analyse(plog, phases):
    """the lifetime lines against the orphan counts; True on pass"""
    lines = open(plog, errors="replace").read().splitlines()
    dwm_pids = set(int(m.group(1)) for m in (re.search(r"process (\d+) dwm\.exe", l) for l in lines) if m)
    def pid_of(ctx):
        return (ctx & 0x7fffffff) >> 7 if ctx & 0x80000000 else ctx >> 8
    k_open, k_close, k_destroy = {}, {}, {}
    umd = {"create": 0, "destroy shared": 0, "dealloc failed": 0, "dwm open": 0, "dwm destroy opened": 0}
    for l in lines:
        m = re.search(r"d3dptkmd: life (open|close|destroy \(\w+ ?\w*\)) handle 0x([0-9a-f]+) w 0x([0-9a-f]+) h 0x([0-9a-f]+) ctx 0x([0-9a-f]+)", l)
        if m:
            what, h, ctx = m.group(1), int(m.group(2), 16), int(m.group(5), 16)
            if what == "open":
                k_open[h] = ctx
            elif what == "close":
                k_close.setdefault(h, []).append(ctx)
            else:
                k_destroy[h] = what
            continue
        m = re.search(r"d3dptumd: \[(\d+)\] d3d11: life (create shared|open|destroy opened|destroy shared)(.*)", l)
        if m:
            pid, what, rest = int(m.group(1)), m.group(2), m.group(3)
            # a destroy line ends with DeallocateCb's result
            m2 = re.search(r": (0x[0-9a-f]+)$", rest.rstrip())
            failed = what.startswith("destroy") and (not m2 or int(m2.group(1), 16) != 0)
            umd["dealloc failed"] += failed
            if what == "create shared":
                umd["create"] += 1
            elif what == "destroy shared":
                umd["destroy shared"] += 1
            elif what == "open" and pid in dwm_pids:
                umd["dwm open"] += 1
            elif what == "destroy opened" and pid in dwm_pids:
                umd["dwm destroy opened"] += 1
    dwm_opened = [h for h, c in k_open.items() if pid_of(c) in dwm_pids]
    dwm_closed = [h for h in dwm_opened if any(pid_of(c) in dwm_pids for c in k_close.get(h, []))]
    destroyed = [h for h in dwm_opened if h in k_destroy]
    log("lifetime lines: user-mode: %d shared created, %d destroyed (%d DeallocateCb failed); DWM opened %d, destroyed %d opened"
        % (umd["create"], umd["destroy shared"], umd["dealloc failed"], umd["dwm open"], umd["dwm destroy opened"]))
    log("lifetime lines: kernel: DWM's devices opened %d shared allocations, closed %d of them; the kernel destroyed %d of them"
        % (len(dwm_opened), len(dwm_closed), len(destroyed)))
    # the Direct3D 9 driver logs only a failed DeallocateCb (any is a fault)
    d9_failed = sum(1 for l in lines if "DestroyResource: DeallocateCb" in l)
    log("the Direct3D 9 driver: %d DeallocateCb failures logged (at most 8 a process)" % d9_failed)
    for name in ("baseline", "notepad %d" % ROUNDS, "dialog %d" % DIALOGS, "d3d9 %d" % D3D9ROUNDS, "settled", "dwm-restarted"):
        if name in phases:
            log("orphans at %-14s %s" % (name + ":", phases[name]))
    base = phases.get("baseline")
    settled = phases.get("settled")
    after = phases.get("dwm-restarted")
    if not base or not settled or not after or (D3D9ROUNDS and "d3d9 %d" % D3D9ROUNDS not in phases):
        log("FAIL: the run did not reach every phase")
        return False
    if d9_failed:
        log("FAIL: the Direct3D 9 driver's DeallocateCb failed (its 'DestroyResource:' lines)")
        return False
    if settled[3] <= base[3]:
        log("PASS: no orphan left after the rounds (%d at the baseline, %d settled)" % (base[3], settled[3]))
        return True
    log("leak: %d resources (%d MiB) orphaned by the rounds; %d left after DWM restarted (%s)"
        % (settled[3] - base[3], settled[4] - base[4], after[3],
           "DWM held them" if after[3] <= base[3] else "not DWM's alone"))
    if not dwm_opened and not umd["create"]:
        log("FAIL: no lifetime line at all: the switches were not on (the driver from this branch installed? UAC: OUT/uac-*.png)")
        return False
    if umd["dealloc failed"]:
        log("case: DeallocateCb failed for %d shared or opened resources: the kernel resource outlives "
            "their DestroyResource (to the process's end)" % umd["dealloc failed"])
    if umd["dwm destroy opened"] < umd["dwm open"] // 2:
        log("case: DWM's runtime keeps the resources it opened (few 'destroy opened'): what DWM waits for")
    elif len(dwm_closed) < len(dwm_opened) // 2:
        log("case: DWM destroys its opened resources but its device does not close the allocations: "
            "what the runtime expects of DestroyResource for an opened resource")
    elif len(destroyed) < len(dwm_closed) // 2:
        log("case: DWM closes them, the kernel does not destroy them: another reference (the creator's DeallocateCb)")
    else:
        log("case: the kernel destroys them and the host keeps them: the host's VRAM_RELEASE")
    return False


def main():
    for t in ("mformat", "mcopy", "mtype"):
        if not shutil.which(t):
            skip("no mtools (%s)" % t)
    if PASSWORD is None:
        skip("W11_PASSWORD unset (the machine's account password; empty for none)")
    for f in (LX, QEMU_IMG):
        if not os.path.exists(f):
            skip("no " + f)
    machine = pick_machine()
    if not machine:
        skip("no Windows 11 machine on our adapter in the launcher's library (or name one)")
    disc = newest_guest_tools()
    if not disc:
        skip("no guest-tools ISO in guest-tools/out (scripts/build.sh)")
    shutil.rmtree(OUT, ignore_errors=True)
    os.makedirs(OUT)
    toml, arch = bundle(machine, disc)
    exe = ".exe" if sys.platform == "win32" else ""
    player = os.environ.get("PLAYER", os.path.join(ROOT, "player-mitsuami", "target", "qemu-" + arch, "release",
                                                     "player-mitsuami" + exe))
    if not os.path.exists(player):
        skip("no " + player)
    log("machine %s (%s), disc %s" % (machine, arch, os.path.basename(disc)))
    subprocess.run([LX, "--prepare", toml], check=True, capture_output=True)
    argv = subprocess.run([LX, "--print-args", toml], check=True, capture_output=True, text=True).stdout.split()
    img = report_disk(arch)
    addr = qemuhost.addr(OUT)
    argv += ["-drive", "if=none,id=rep,format=raw,file=" + img, "-device", "usb-storage,drive=rep,removable=on",
             "-qmp", qemuhost.qemu_opt(addr)]
    plog = os.path.join(OUT, "player.log")
    # the player's own shots of the guest's frames, every ~10 s of desktop
    # (the only pictures where QMP's screendump is black: wait_screen)
    env = dict(os.environ, D3DPT_D11_LIVE="1", PLAYER_SHOT_DIR=os.path.join(OUT, "shots"), PLAYER_SHOT_EVERY="600")
    if sys.platform == "win32":
        # the player links libqemu-embed-<target>.dll from there (scripts/win-run.sh)
        env["PATH"] = os.path.dirname(QEMU_IMG) + os.pathsep + env.get("PATH", "")
    p = subprocess.Popen([player, "--"] + argv, stdout=open(plog, "w"), stderr=subprocess.STDOUT, env=env)
    log("player %d, log %s" % (p.pid, plog))
    qmp = None
    for _ in range(60):
        if p.poll() is not None:
            break
        try:
            qmp = qmpc.connect(addr)
            qmpc.cmd(qmp, "qmp_capabilities")
            break
        except OSError:
            qmp = None
            time.sleep(1)
    if qmp is None:
        log("FAIL: no QMP%s" % ("" if p.poll() is None else " (the player exited 0x%x; %s)" % (p.returncode & 0xffffffff, plog)))
        p.terminate()
        return 1
    ok = False
    try:
        ok = run(p, qmp, img, plog)
    finally:
        shot(qmp, "last")
        power_off(p, qmp)
        qmp.close()
    log("PASS" if ok else "FAIL")
    return 0 if ok else 1


def run(p, qmp, img, plog):
    if not wait_screen(p, qmp, plog, 0):
        log("FAIL: no lock screen")
        return False
    log("lock screen")
    login(qmp)
    if not elevated(p, qmp, img, "setup.ps1", "setup start"):
        log("FAIL: setup.ps1 never started (OUT/uac-setup-*.png)")
        return False
    starts = logonui_starts(plog)
    t = time.time()
    while time.time() - t < 600 and not any(l.startswith("DWM-LEAK setup done") or "FAIL" in l for l in guest_log(img)):
        time.sleep(5)
    for l in guest_log(img):
        if "FAIL" in l or l.startswith("DWM-LEAK install"):
            log("  guest: " + l)
    if not any(l.startswith("DWM-LEAK setup done") for l in guest_log(img)):
        log("FAIL: setup did not finish")
        return False
    log("setup done; Windows restarts")
    # the restart: LogonUI opens the adapter again
    t = time.time()
    while time.time() - t < 600:
        if logonui_starts(plog) > starts:
            break
        time.sleep(5)
    if not wait_screen(p, qmp, plog, starts):
        log("FAIL: no lock screen after the restart")
        return False
    log("lock screen again")
    login(qmp)
    if not elevated(p, qmp, img, "rounds.ps1", "phase start"):
        log("FAIL: rounds.ps1 never started (OUT/uac-rounds-*.png)")
        return False
    phases, seen = {}, set()
    t = time.time()
    while time.time() - t < 900:
        lines = guest_log(img)
        for l in lines:
            m = re.match(r"DWM-LEAK phase (.+)$", l)
            if m and m.group(1) not in seen:
                seen.add(m.group(1))
                time.sleep(6)                    # the executor's next 5 s line
                phases[m.group(1)] = live_line(plog)
                log("phase %s: %s" % (m.group(1), phases[m.group(1)]))
        if "DWM-LEAK done" in lines or p.poll() is not None:
            break
        time.sleep(2)
    return analyse(plog, phases)


if __name__ == "__main__":
    sys.exit(main())
