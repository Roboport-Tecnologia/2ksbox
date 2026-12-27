# QEMU patch queue

Every change 2ksbox makes to QEMU. The tree is the pinned submodule
`qemu/` at v11.1.2, plus qemu-3dfx's OpenGL device (`third_party/qemu-3dfx`)
wired in by our port of its patch (`patches/qemu-3dfx/`: qemu-3dfx stops
at 9.2), plus the patches in this directory. Every row was written on 9.2;
where 11.1 changed a patch's shape, the row says so. Each row's **Drop**
was re-checked against pristine 11.1.2 (2026-10-04, track M21): none is
met yet. Rows 11 and 24 carry 11.1 numbers; the rest, and doc 22, are
9.2's. The larger patches are designed in the numbered docs
(x87 doc 13, SSE doc 16, CD-ROM doc 17, music
doc 20, Voodoo 2 doc 21); doc 22 measures the TCG patches as a whole.
The test tools named here are in `docs/testing.md`.

## How prepare builds the tree

`scripts/prepare-qemu.sh` redoes everything on each run;
`scripts/build.sh` skips it while its inputs hash the same (`-f` forces it).

1. **Overlays.** Prepare rsyncs in qemu-3dfx's `hw/3dfx` (copied for
   `sign_commit`, never built) and `hw/mesa`;
   `embed/` → `qemu/embed/`; `d3dpt/hw/` → `hw/d3dpt/` with the protocol
   headers; `voodoo/` → `hw/voodoo/`; `libsynth/qemu/` → `hw/audio/`
   (`opl3.c`, `mpu401.c`); `libdisc/qemu/` → `block/cdimage.c` and
   `include/block/`; `gamepad/qemu/` → `hw/usb/dev-gamepad.c` and
   `hw/input/gameport.c`; `tpm/qemu/` → `backends/tpm/tpm_libtpms.c`. Our device code lives in these overlays and is
   edited in the repo; a patch only wires it into QEMU's build and machines.
2. **Restore.** Every tracked file any patch touches is checked out
   pristine, and every file a patch creates is deleted.
3. **Apply.** Our port of qemu-3dfx's patch,
   `patches/qemu-3dfx/00-qemu111x-mesa.patch`, then this queue
   in filename order with `git apply`. File names carry three digits
   (`063-…`; two until 2026-10-23, when the queue reached 100), since the
   glob sorts as text: a `100-` would apply between 10 and 11. A patch that does not apply stops
   the run and prints why. Most patches carry a paragraph of what and why
   above their first diff header, which `git apply` ignores.
4. **Blobs**, which a patch cannot carry. The legacy BIOS date in every
   `pc-bios/bios*.bin` is restored from git and stamped from SeaBIOS's
   06/23/99 to `12/31/99`: Windows 98 setup installs ACPI, and so
   enumerates the PCI bus at all, only when the date is at least its
   `ACPICheckDate` of 12/01/99 (doc 06; the `bios-date` check). Then the
   VGA BIOS built from `patches/seabios/` (VBE 4F09h),
   `firmware/vgabios-{stdvga,cirrus}.bin`, is copied over QEMU's own.
5. **Sign.** qemu-3dfx's `sign_commit` stamps its commit into `hw/3dfx`
   and `hw/mesa`. The guest wrappers must come from the same commit,
   which `guest-tools/build-wrappers.sh` ensures.

**Never `git checkout` files inside `qemu/` by hand between prepare runs**,
and never rely on "already applied" heuristics: a partial tree once
silently lost the 3dfx meson hunk (`unknown type 'glidept'`).

## Editing or adding a patch

A patch is a git-format diff that forward-applies to the tree the patches
before it produce.

1. Run `prepare-qemu.sh`, copy the files you will change (the "pre" tree),
   edit them in `qemu/`.
2. Diff with `git diff --no-prefix --no-index a b` from two copies laid
   out as `a/<path>` and `b/<path>`; a new file needs a `--- /dev/null`
   header. Put a paragraph of what and why above the first header.
3. Prove it from pristine. Run `prepare-qemu.sh` twice (both runs must
   apply everything), then build. A reverse check against an edited tree
   proves nothing.

**When a later patch touches the same files.** Editing patch N can shift
the context a later patch M needs, and `git apply` gives no partial
credit. Patches 11 and 12 share their TCG files, so every change to 11
regenerates 12. The recipe:

1. Take M out of the queue too, and save its payload (the files as M
   leaves them).
2. Regenerate N against the tree the earlier patches produce. Before
   diffing, `git -C qemu checkout --` the files only N touches (prepare
   restores only files some *present* patch lists), and make sure no file
   N creates is in the "pre" tree.
3. Put M's payload back by hand on top and diff it against the N-only tree
   to regenerate M.

The same can be done away from `qemu/` when N's edit does not disturb
M's hunks: in a scratch directory holding only the files N touches
(`git -C qemu show HEAD:<file>`), `git apply -p1 --include=<file>...`
the patches before N, copy that tree, apply N, apply your edit, diff the
two copies for the new N, then `git apply --check` each later patch on
the result. Prepare twice afterwards is still the proof.

Files from an overlay (`block/cdimage.c`, `include/block/cdimage.h`,
`include/block/libdisc.h`, `hw/3dfx`, `hw/d3dpt`, …) are edited in the
repo, never in a patch. The exception is 86Box's vendored Voodoo sources,
which stay verbatim in `voodoo/86box/`: a fix to them is a patch on the
overlay (`hw/voodoo/86box/`, patches 64, 71 and 72), applied after the
rsync.

## The switches

Every optimization has a run-time off switch, so one run diagnoses a
guest that computes a wrong answer, with no bisect. The launcher's
machine form offers fifteen as "Emulation optimizations" (doc 07; the
`optimizations` check). A machine that changed nothing emits no
property, so its command line also runs on a stock QEMU.

| Switch | Where | Patches it gates | Default |
|---|---|---|---|
| `x87-fast` | `-cpu` | 05, 06, 37, 45, 48, 49, 105 | on |
| `sse-fast` | `-cpu` | 11, 36, 39 | on |
| `simd-fast` | `-cpu` | 12 | on |
| `rep-fast` | `-cpu` | 17 | on |
| `expand-down-limits` | `-cpu` | 106 (a correctness check, not an optimization) | on |
| `x87-pc64-as-53` | `-cpu` | 47 (inexact) | **off** |
| `tb-invalidate-fast` | `-accel tcg` | 15, 35 | on |
| `tlb-floor` | `-accel tcg` | 16 | on |
| `smc-same-value` | `-accel tcg` | 18 | on |
| `tls-hot-paths` | `-accel tcg` | 19 | on |
| `inline-lookup` | `-accel tcg` | 20, 38 | on |
| `soft-imm` | `-accel tcg` | 24 | on |
| `jump-cache-keep` | `-accel tcg` | 42 | on |
| `eob-chain` | `-accel tcg` | 43 | on |
| `tlb-retire` | `-accel tcg` | 44 | on |
| `pinned-regs` | | 21, dropped in M21 | gone |

Accelerator properties are spelled `-accel tcg,<prop>=off` (not
`-machine accel=`); `QEMU_TCG_OPTS=<prop>=off` passes them to the DOS
batteries. `pinned-regs` left the launcher before patch 21 was dropped
(user decision: too unstable for too little gain), and a bundle that
still turns it on never reaches the command line. Patches 14, 41, 63 and 67 have no switch
because they change only cost, not behaviour. Device-level A/Bs:
`-global isa-pit.overdue-irq=off` (34), `-global isa-pit.reinject=off`
(65), `-device voodoo2,recompiler=off` (64), and on a Windows host
`QEMU_HIRES_WAIT=0` in the environment (102, and 103 on a Mac).

## The patches

Numbers 03, 33 (the Glide host-ops handshake, removed with the Glide
pass-through, ADR-020) and 57–59 are unused (57–59 are kept for CD-ROM
backend work, doc 17); the numbers under "Dropped in M21" below are not reused.
Two files share the number 20.

### 000-3dfx-darwin-contextalpha
qemu-3dfx's shared code uses `GL_CONTEXTALPHA`, defined only under
`CONFIG_LINUX`, which broke the Darwin build. **Drop:** upstream qemu-3dfx
fixes it.

### 004-3dfx-graceful-no-display
With no 3D provider registered, `MGLCreateContext` / `MGLMakeCurrent`
refuse the context instead of taking the VM down: the backend's half of
patch 30's contract, and what a standalone `qemu-system-i386` hits (on
macOS patch 70's backend refuses before asking). **Drop:** never.

### 005-x87-fast
x87 arithmetic on the host FPU when the guest runs at 53- or 24-bit
precision with round-to-nearest (Windows' default, Direct3D's setting).
Bit-exact against softfloat; everything else falls back. Super PI 1M
on the M1 Air 9:49 → 6:33. **Switch:** `x87-fast`. **Test:**
`tools/x87-fast-test.c` (host oracle), `tools/x87-guest-test.py`.
**Drop:** upstream grows a floatx80 hardfloat path.

### 006-x87-inline-tcg
The x87 stack kept as host doubles across instructions inside TCG at
PC=53 and PC=24 (doc 13). Eight scalar binary64 TCG opcodes (x86-64
VEX+FMA3, aarch64); conversion to x80 only at TB exits, before helpers
and on faults (unwind repair through a third `insn_start` word). Anything
unusual runs the helper out of line and exits the TB. Bit-exact except
for empty registers after a pop. DOS loop 21.6 (softfloat) / 10.6 (patch
05) / 2.9 ns per op; XP Super PI 1M on the Air 9:49 → 1:57. **Switch:**
`x87-fast`. **Test:** `tools/x87-guest-test.py`. **Drop:** upstream float
ops in TCG, or an upstream rewrite of the x87 translator. **On 11.1:** the eight ops are `TCGOutOp` descriptors (`TCGOutOpBinary`, `TCGOutOpUnary`, and `TCGOutOpTernary` for fmsub, in `tcg/tcg.c`) behind `TCG_TARGET_F64`, x86-64 gated at run time on AVX + FMA; the shadow has its own scratch temps (`x87s_t32`/`x87s_t64`, 11.0 removed `tmp2_i32`/`tmp1_i64`), the third `insn_start` word carries its state, and FXCH and `fst st(i)` mirror 11.1.2's tag-word and C1 fixes. It carries 07's and 09's hunks on the shadow.
**`fcomp m32/m64`'s slow block popped twice until 2026-10-25**: the
newer `gen_helper_fp_arith_ST0_FT0` pops inside for op 3, and the block
popped again. Any `fcomp` against memory that left the fast path (PC=24
with a value not binary64-exact, a NaN, a denormal or an empty register
at PC=64) lost a stack register; Vice City's player position became the
indefinite NaN and its sector walk ran for ever (the game "froze" on
Win98). `tools/x87-fuzz-guest-test.py` found it.

### 010-embed-api
Meson builds `shared_library('qemu-embed-<target>')` per system target
from the existing static library plus `embed/libqemu_embed.c`,
`embedaudio.c`, `embedfx.c` and `mglcntx_embed.c` (epoxy and gbm when
found), with an ld64 export list (`embed/libqemu_embed.symbols`) because
QEMU's plugin `-exported_symbols_list` hides everything else on macOS. On
Windows it also compiles `mglcntx_mingw.c`'s WGL half into the emulators
alone (patch 31). It links the target's stubs archive (`target_stubs`)
as the emulators do; without it the aarch64 library on macOS leaves
KVM's symbols undefined. The API is doc 11. **Drop:** an upstream embed API.

### 011-sse-inline-tcg
SSE/SSE2 float arithmetic inline on the host FPU (doc 16) when MXCSR is
round-to-nearest, no FTZ/DAZ, all exceptions masked and PE already sticky
(TB flag bit 31). Packed ops run on the vector unit (new TCG `fadd/fsub/
fmul/fdiv/fsqrt_vec`, `fmin/fmax_vec`, `fcmp_vec`, which map straight to
`VMINPS`/`VCMPPS` on x86-64), scalar ops in general registers. NaN, inf,
overflow, underflow and divide-by-zero take the helper out of line, and
`ldmxcsr`/`fxrstor`/`xrstor` end the TB. Packed 7.5–12×, scalar 3.4–3.9×.
**Switch:** `sse-fast`. **Test:** `tools/sse-guest-test.py` (546,425
lines identical on/off). **Drop:** upstream float ops in TCG. **On 11.1:** a denormal operand sends the instruction to its slow block, since 10.1's softfloat raises DE on one (`57df511180`; the SSE battery's MXCSR caught it), checked only for registers not already known clean in the TB, and the checks use signed compares (doc 16), which keeps the SSE bench at 9.2's times; the scalar ops are `TCGOutOp` descriptors as in 06, the vector ones stay on the vector path; `float_exception_flags` is a bit-field since 11.1, read as the struct's first 16 bits.

### 012-simd-inline-tcg
MMX and SSE integer and permutation instructions inline (doc 16):
shuffles, unpacks, packs, `pmulhw`, `pmaddwd`, `pavg`, `psadbw`, shifts
by register, `pshufw`, and the MMX entry as three stores. New TCG vector
ops `tbl_vec` (byte table lookup), `mulsh/muluh_vec` and
`ssnarrow/usnarrow_vec` (x86-64 only; aarch64 keeps a SWAR fallback).
Legacy encodings only. MMX chain 4.0× on aarch64, 2.1× on x86-64.
**Switch:** `simd-fast`. **Test:** `tools/sse-guest-test.py`. **Drop:**
upstream gvec permutes and narrowing ops. Regenerate it after any change
to 11 (shared files).

### 013-perfmap-darwin
`-perfmap` and `tcg/perf.c` on every host, not Linux only (`/tmp/perf-
<pid>.map`, one line per translated guest instruction).
`tools/tcg-profile.sh` maps macOS `sample` hits through it. `-jitdump`
stays Linux-only (it needs `mmap` and `flockfile`); on Windows it says it
is unavailable. **Drop:** upstream drops the `CONFIG_LINUX` gate.

### 014-jit-wx-state
macOS flips the `MAP_JIT` buffer between writable and executable per
thread; QEMU made that call before every TB run and around every patch or
translation (12 % of Super PI's vCPU thread). A per-thread state makes
the call only on a change (Super PI 1M 1:36 → 1:25). The state starts
*unknown* on purpose: the main thread is in execute mode when
`tcg_prologue_init` asks for write, a vCPU thread is not, and a wrong
initial state faults on the prologue store and spins at 100 % with QMP
never answering. **Drop:**
upstream tracks the state.

### 015-tb-invalidate-fast
Four cuts to TB invalidation on guest writes:

- The DMA path no longer rounds the first page's range down to the page
  start, which made every XP guest, idle too, retranslate the vAPIC ROM's
  TPR stubs thousands of times a second (they sit below the state the
  APIC writes per interrupt). 11.1.2 still has it.
- A per-page code map (patch 35) lets a write that misses every TB skip
  the page collection and list walk.
- A write that cannot hit a TB shared with a neighbouring page runs under
  the page's own lock.
- No whole jump-cache flush per invalidated `CF_PCREL` TB.

**Switch:** `tb-invalidate-fast` (patch 29). **Test:**
`tools/smc-guest-test.py`. **Drop:** upstream clamps the first page's
range and keeps per-page code ranges.

### 016-tlb-floor
`CPU_TLB_DYN_MIN_BITS`/`DEFAULT_BITS` 6/8 → 12. The direct-mapped
softmmu TLB is resized at every flush from the entries used since the
last; at XP's 450 flushes a second it sat at 64–256 entries where live
pages collide (Moto Racer: 6 million victim swaps a second, slow
path 48 % of the vCPU → 1.3 %). Cost: 128 KiB per mmu index, cleared per
flush. **Switch:** `tlb-floor` (patch 29, read per resize). **Drop:**
upstream's resize policy counts conflicts, or a set-associative TLB.

### 017-rep-fast
REP MOVS / STOS as a host `memcpy`/`memmove`/`memset` per page run. With
at least 8 elements left, `helper_rep_movs_fast`/`_stos_fast` take the
run that stays inside the current source and destination pages, probe
each once without faulting (filling the TLB, marking dirty and
invalidating TBs as the stores would; MMIO, watchpoints and unmapped pages
are refused), copy, and return the count done. Anything else falls into
the per-element loop, capped at 15 iterations per entry. The helper
writes nothing to `env`, so a longjmp out of the probe restarts the
instruction cleanly. Not emitted under TF, single-step or icount.
MOVSD/STOSD 2.1 → 0.07 ns per element. **Switch:** `rep-fast`.
**Test:** `tools/rep-guest-test.py` (536 cases against a Python model).
**Drop:** upstream grows a rep fast path.

### 018-smc-same-value
A store that leaves a code page's bytes unchanged invalidates no TB. The
store slow path compares the bytes with memory before `notdirty_write`
and skips the invalidation when equal (dirty bits still set; 16-byte,
probe and atomic stores still invalidate). Exact by construction.
Era software renderers patch their span loops' immediates per span, and
94 % of Moto Racer's ~700,000 code-page stores a second rewrote the value
already there; its race went 7.3 → 21.7 fps. **Switch:**
`smc-same-value`. **Test:** `tools/smc-guest-test.py`. **Drop:** upstream
takes it (worth sending). **On 11.1:** a not-dirty store can land on an
MMIO page, whose `haddr` is no host pointer, so the comparison refuses
`TLB_MMIO` pages (a Win98 boot segfaulted in it once in three).

### 019-tls-hot-paths
Thread-local reads off the TCG hot paths, which on macOS are calls into
dyld's `_tlv_get_addr` (8.8 % of Moto Racer's vCPU → 2.5 %).
`notdirty_write` uses `_rcu_locked` dirty-bitmap helpers instead of five
nested RCU lock pairs per store to a code page (`cpu_exec` already holds
the read section; `cpu_exec_step_atomic` now takes one too), and the
`tcg.c` allocators read `tcg_ctx` once and pass it down. The remaining
2.5 % is left on purpose: the `tcgv_*_arg` read in each `tcg_gen_op*`
wrapper (removing it needs a context-taking twin of every `tcg_gen_opN`),
`cpu_tb_exec`'s per-thread JIT state (a per-CPU one is wrong under
round-robin with several vCPUs), and `tcg-op-ldst.c`. **Switch:**
`tls-hot-paths` (patch 29), the RCU half only; the `tcg_ctx` half has no
reachable behaviour. **Drop:** the RCU part is worth sending upstream;
the `tcg_ctx` part matters only where TLS is a call. **On 11.1:** the dirty-bitmap API is out of line in `system/physmem.c`, where the `_rcu_locked` twins now live (`include/system/physmem.h`).

### 020-embed-audio
Registers the player's `embed` audiodev: the QAPI enum/union entry,
`audio_template.h`'s per-direction case, and `audio/audio.c`'s
`audio_create_pdos` case (without it a NULL pdo segfaults), and since
11.1 the `audio_get_pdo_out`/`_in` cases (without them, `abort()`). The
backend itself is the QOM type `audio-embed` in `embed/embedaudio.c`,
which is how 11.1 finds `-audiodev embed`. **Drop:** with 10.

### 020-inline-lookup
The jump-cache probe of indirect branches (`ret`, `call *`, `jmp *`, a
jump leaving its page) as TCG ops instead of a call to
`helper_lookup_tb_ptr` (~70 host instructions, 13.9 % of 7-Zip's vCPU).
`translator_lookup_and_goto_ptr` computes pc, cs_base and flags the way
`x86_get_tb_cpu_state()` (`target/i386/tcg/tcg-cpu.c`) does and folds every mismatch (pc, cs_base,
flags, cflags, breakpoints, single-step) into one word **branch-free**,
since a `brcond` ends a TCG block and spills every temp. One `goto_ptr`
takes the TB or the epilogue, where the main loop's lookup fills the
cache. These stay on the helper: `CF_NO_GOTO_PTR`, exec/nochain logging,
`one-insn-per-tb`, 32-bit hosts, the x86-64 target. 7-Zip compress +12 %,
decompress +7 %. Any new TB flag must be built here too (patch 37).
**Switch:** `inline-lookup`. **Drop:** upstream grows a generic inline
probe with a per-target state hook. **On 11.1:** `translator.c` is built once per mode, so the probe addresses `CPUState` as `offsetof(CPUState, f) - sizeof(CPUState)` and tests `singlestep_flags & SSTEP_ENABLE`.

### 022-upstream-apic-reset-cpuid
**A Win98 guest that restarts freezes on its first frame.** Win98 turns
its local APIC off through `IA32_APIC_BASE`, which rightly clears
`CPUID.01H:EDX.APIC`. `apic_reset_common()` restores the enable bit but
not the feature bit, so the next POST finds no APIC, SeaBIOS skips
`smp_setup()` and never sets LINT0 to ExtINT, and every i8259 interrupt
is dropped at the masked LVT0: a spin at 100 % behind a blinking caret
(`info pic`: `irr` set, `isr=00`; `info lapic`: `LVT0 masked`). The fix
records the CPU model's APIC bit at realize and restores it on reset,
leaving `-cpu …,-apic` alone. Reproduces on stock QEMU 11.1.0; `apic_reset_common()` is unchanged in
11.1.2. **Test:**
`tools/win98-reboot-test.sh`. **Drop:** upstream takes it (worth sending).

### 023-upstream-dsound-option
`--disable-dsound` was a no-op: the guard (unchanged in 11.1.2) `if not
get_option('dsound').auto() or …` is true for *disabled* too, so every
Windows build compiled `dsoundaudio.c` and linked `-lole32 -ldxguid`.
Disabled now skips the block. **Test:** the
`no-optionals` check (QAPI's `AUDIODEV_DRIVER_DSOUND` absent). **Drop:**
upstream fixes the guard.

### 024-soft-immediates
A block whose own code the guest keeps patching reads those operands from
the code bytes at run time. `accel/tcg/tb-softimm.c` counts, per physical
address (hashed multiplicatively), the writes that throw a block away.
Past four, the next translation emits its immediates and displacements as
host loads of the guest's code bytes, so the guest's store *is* the
update; a write inside the byte ranges read that way invalidates
nothing. A block thrown away four times anyway goes back to constants. Covered: group-1 ALU ops, MOV, IMUL3, memory
displacements, and the imm8 count of every shift and rotate (not RCL/RCR
on 8/16-bit, not SHLD/SHRD). Jump targets, ports and SSE lane selectors
stay constants. An emitter that picks a shortcut from the immediate's
value must not take it for a field read at run time: 11.1's ADC and SBB
turn an immediate 0 into "add the carry" and drop the operand, so a block
translated while the field was 0 ignored every later patch (Moto Racer's
race drew wrong on 11.1; `soft_imm_op()` turns the shortcut off). Needs a little-endian host with unaligned loads and a
single vCPU; covers only the block's first page. Moto Racer's race
41 → 58 fps (TB invalidations 36,500/s → 1/s); Blood's corridor
9.4 → 131 fps. Each page remembers up to eight byte ranges a write was
absorbed in, emptied whenever its TB list changes, so a repeated write
skips the walk over every block on the page (with Win98's lazy FPU
switching up to three TB-flags copies of each, CR0.TS/MP): Blood spent
30-40 % of QEMU in that walk, ~118 M TB visits a second, and went 119 →
164-182 fps on 11.1 with the cache. **Switch:** `soft-imm`. **Test:** `tools/smc-guest-test.py`,
which also requires four cases' fields to have been *absorbed*: a right
answer does not prove the block survived its patches (a `pc >> 2` hash
once let two blocks two bytes apart share a counter and compute right
while never absorbing). **Drop:** upstream invalidates and retranslates;
worth proposing once a second guest confirms it.

### 025-upstream-sb16-reset-irq
QEMU's `sb16` raised IRQ 5 in three places no driver could lower it
again, and on the edge-triggered PIC a held line swallows every later
interrupt. A DSP reset during auto-init DMA pulsed it (latched unowned),
and a silence block (DSP 0x80) raised it without the status bit the
driver's read clears. A reset now also cancels a pending silence block. Symptom: Duke
Nukem 3D's SETUP played its sound test once, then "Playback failed,
possibly due to an invalid or conflicting IRQ" (doc 20 §5.2). **Test:**
the `sb16-irq` check. **Drop:** upstream fixes it.

### 026-usb-gamepad
Builds `hw/usb/dev-gamepad.c` (overlay), a USB HID gamepad with two
sticks as X/Y and Z/Rz, an 8-way hat with a null state, twelve buttons
and a six-byte report. QEMU has no gamepad or axis input event. It is its
own file because every machine already has a `usb-tablet` on
`dev-hid.c`. Built under `CONFIG_USB_HID`. The host drives
it with **absolute state**, not events (`usb_gamepad_set_state()` from the
embed shim, embed API v8 `qemu_embed_pad_state`), so the next update
corrects a dropped one; a second instance is refused. XP, 98 SE and Me use
their in-box HID stack (98 SE asks for its source files once). Doc
`docs/tracks/m13-gamepads.md`. **Test:** the `pad`, `pad-guest-xp` and
`pad-guest-98` checks, `tools/hid-descriptor-check.py`. **Drop:** never.

### 027-gameport
Builds `hw/input/gameport.c` (overlay), the analog joystick port at
0x200–0x207 QEMU never had, DOS's only way to a controller. A write arms
four RC one-shots (`t = 24.2 µs + 0.011 × R µs` over a 0–100 kΩ pot); a
read compares deadlines on `QEMU_CLOCK_VIRTUAL`, so there is no timer.
Its own `CONFIG_GAMEPORT`, a standalone ISA device independent of the
sound card. Fed from `qemu_embed_pad_state`; the d-pad drives the first
stick's axes to their ends, a DOS game's only way to read one. Win9x
games read the USB pad through DirectInput and winmm, so no one installs
"Standard Game Port".
**Test:** the `pad` and `pad-guest` checks (`tools/pad-guest-test.py`).
**Drop:** never.

### 028-upstream-vga-chain4-dirty
`vga_mem_writeb`'s chain-4 branch stores at `(addr << 2) | plane` but
marks `addr` dirty after doubleword-mode shifting. Every write marks the
first quarter of VRAM, and in mode 13h nothing below scanline 51 is
redrawn. Only the Cirrus routes chain-4 writes through this function
(`-vga std` maps a RAM alias): Duke Nukem 3D at 320×200 was wrong on
`-vga cirrus`, clean on std. **Test:**
`tools/vga-dirty-guest-test.py`. **Drop:** upstream fixes it.

### 029-optimization-switches
Gives patches 15, 16 and 19 their switches (`tb-invalidate-fast`,
`tlb-floor`, `tls-hot-paths`), so "every optimization off" really is;
without them a fault was once blamed away from these three. Under `tls-hot-paths=off` both RCU
branches must set the same dirty bits, which makes the off branch patch
19's oracle. **Test:** the `optimizations` check. **Drop:** never; it is
what makes the queue bisectable.

### 030-3dfx-ui-vtable
qemu-3dfx's eleven UI entry points (`mesa_*`, `glide_*`) dispatch through
a `QemuFxUiOps` table (`ui/fxui.c`) any frontend can register; the embed
library registers its window-less provider (`embed/embedfx.c`). With no
provider, contexts are refused and the VM keeps running. SDL's half is
gone with `--disable-sdl`. The `glide_*` entries are unreferenced, since
the qemu-3dfx port builds no `hw/3dfx`; they stay so this patch keeps
applying as one piece. **Drop:** upstream qemu-3dfx grows a provider
seam.

### 031-mesa-ctx-weak
`hw/mesa/mglcntx_linux.c`'s exports are weak, so `embed/mglcntx_embed.c`
overrides them inside libqemu-embed while `qemu-system-i386` keeps the
native backend (GLX on Linux; patch 70's refusing backend on macOS). The
embed backend is EGL surfaceless + pbuffer on Linux, a drawable-less CGL
context with an FBO on macOS. A COFF weak external is not an ELF weak
definition, so on Windows `mglcntx_mingw.c` is split instead: its WGL
backend sits behind `MESAGL_WGL_BACKEND` and patch 10 compiles it a
second time into the emulators alone. **Drop:** per-consumer backend
selection in meson.

### 032-mesa-setfunc
`MesaGLSetFunc(fenum, fn)` swaps one guest-dispatch entry; the macOS
embed backend redirects `glBindFramebuffer(…, 0)` to its stand-in FBO.
**Drop:** upstream exposes the table.

### 034-pit-overdue-irq
**A DOS game's clock ran at twice real time.** `irq_timer` raises the
IRQ 0 edge at counter 0's wrap a main-loop wakeup late, and a guest
reading the PIT in a tight loop sees the counter wrapped with the tick
not yet counted. DOS Quake's `Sys_FloatTime` counts that as a whole
period twice (`QCLOCK.COM`: every tick a 55 ms backward step, 200 %).
Every PIT port access now first delivers overdue transitions in order,
and the `IN`/`OUT` ends its TB so the interrupt is taken before the next
instruction. **Switch:** `-global isa-pit.overdue-irq=off`. **Test:** the
`pit-guest` check. **Drop:** upstream delivers the edge on access.

### 035-tb-code-map
Patch 15's per-page byte range of code becomes a 64-bit map, one bit per
64-byte chunk, set for every chunk a TB touches. A Win9x module is code
at both ends and data between, so the range made every data write walk
the page's TB list (twice, with patch 24): 57 % of QEMU in 3DMark 99,
invalidating nothing. A write to a chunk with no bit now returns first. 3DMark 99 3334 → 5894. **Switch:**
`tb-invalidate-fast`. **Test:** `tools/smc-guest-test.py`, the DOS
batteries. **Drop:** upstream keeps a per-page code map.

### 036-sse-load-vector
A 16-byte SSE memory operand was loaded and stored to `env` as two
8-byte halves, so the next vector load could not be store-forwarded and
stalled. The pair is now assembled in the vector
unit (patch 12's `SIMD_TBL_MASK64LO`) and written with one `st_vec`, with
the same access, alignment check and fault. CPU 3DMarks +16 %.
**Switch:** `sse-fast` (with `TCG_TARGET_HAS_v128`). **Test:**
`tools/sse-guest-test.py`. **Drop:** upstream assembles an i128 into a
vector.

### 037-x87-pe-sticky
A TB translated with PE already sticky (`TB_FLAG_X87_PE`, bit 2) drops the
residual computation and the `fpus` update per op. The guard re-checks
PE at run time (a chained TB is not looked up again), and `fclex`,
`fninit`, `fldenv`, `frstor` and `fnsave` leave sticky mode for the rest
of their TB. Patch 20's inline lookup must carry the bit; without it,
epilogue exits cost a quarter of the frame rate. **Switch:** `x87-fast`.
**Test:** `tools/x87-guest-test.py`. **Drop:** upstream has no x87 shadow
path.

### 038-lookup-known-flags
Patch 20's inline lookup rebuilt the x87 mode, SSE mode and x87 PE bits
from `env` on every indirect jump (~22 of ~70 host instructions). Each
can only change at an instruction that ends the TB, so the leaving TB's
own bits are a constant OR. A bit set during the TB is emitted as 0,
which picks the exact variant until the next full lookup: slower, never
wrong. hflags and eflags are still loaded. CPU 3DMarks +5 %. **Switch:**
`inline-lookup`. **Drop:** with 20.

### 039-vec-allsign
New TCG op `vec_allsign_i32` (zero iff every byte of a vector has its top
bit set): `vpmovmskb` + `xor` on x86-64, `cmlt`/`uminv`/`umov`/`eor` on
aarch64. Patch 11's per-op lane check becomes that op and a `brcond`
instead of a round trip of the mask through `env->sses_scratch`; a
backend without the op keeps the round trip. **Switch:** `sse-fast`.
**Drop:** upstream grows a vector-test op.

### 040-d3dpt-device
Adds the `hw/d3dpt` meson subdir. The overlay carries `d3dpt_vga.c`, the
`d3dpt-vga` PCI adapter of the XP and 9x display drivers (docs 15 and
19): a stdvga core, a register BAR and 128 MiB of VRAM whose top 64 MiB
is the Direct3D command window, and `d3dpt_exec_load.c`, which opens the
executor library. Until M16 step 7 (2026-09-27) the patch also put a
SysBus Direct3D device on the pc machine for the retired guest DLLs
(doc 14). **Drop:** never.

### 041-disas-context-uninit
QEMU builds with `-ftrivial-auto-var-init=zero`, and
`x86_translate_code`'s `DisasContext` is ~13.6 KB since patch 06's
slow blocks: a memset per translation (8.7 GB in one 3DMark 99
run). The patch opts out (`__attribute__((uninitialized))`); the
translator initialises what it reads and `x87s_new_slow` clears each slow
block it hands out. **Drop:** never while
06's slow blocks live in `DisasContext` (upstream's is small, so it has
no reason to mark it; 11.1's `QEMU_UNINITIALIZED` could replace the
attribute).

### 042-jump-cache-keep
A TLB flush no longer empties the jump cache. An entry carries the
cache's generation in the pc word's high half, a flush bumps the
generation, and `tb_lookup()` re-validates a stale entry against the pc's
current mapping and re-stamps it. The cache is 65,536 entries instead of
4,096. Win98's VMM writes the same CR3 2,400 times a second. The
generation bump returns early on a CPU with no jump cache, as upstream's
clear does: without TCG (qtest, KVM) `loadvm`'s `tlb_flush` still lands
there, and the i386 QEMU crashed on it (2026-10-01, the `tpm-qtest`
check on a Mac). **Switch:** `jump-cache-keep`. **Drop:** upstream keys its jump cache by
physical page. **On 11.1:** whether the cache carries a generation is a run-time `target_long_bits() <= 32` (`TARGET_LONG_BITS` is poisoned in code built once per mode): `qemu-system-i386` keeps it, `qemu-system-x86_64` the clear.

### 043-eob-chain
A block ending without a jump (`mov ds/es`, `sti`, `mov ss`, `popf`,
`iret`, `sysenter`, an x87 or MXCSR control-word change) always went back
to the main loop, five round trips per VxD call on Win98. It now chains
through the inline lookup when `cpu->interrupt_request` is zero, and a
block ending on a control-word change rebuilds the lookup's mode bits
from `env` (patch 38's constants are wrong there; MSVC's `_ftol` hit
that). Main-loop entries 12.3 M → 5.7 M per 10 s. **Switch:**
`eob-chain`. **Drop:** upstream chains these.

### 044-tlb-retire
A CR3 write no longer forgets every translation. `tlb_flush_retiring()`
moves the entries filled since the last flush into a per-mmu-index
retired table and clears only those. A miss probes the retired table and
reuses an entry when the target says it still holds
(`TCGCPUOps.tlb_retired_reusable`; on i386 CR3, mode, A20, SMM, PKRU/PKRS
and every page-table entry the walk read are unchanged). Any other flush
drops the tables, `invlpg` its page. 95 % of Win98's refills are reused;
within noise on the Ryzen, kept for hosts where a walk is not cheap. The
filled-slot list must be `uint32_t`: a `uint16_t` wrapped past 65,536
entries and killed Win98 a few seconds into `SETUP.EXE`, a different
victim each time. A flush for any other reason must drop the table's
*contents*, not only its flag: the next retiring flush set the flag back
and revived every older entry, and Windows XP's VESA mode change on the
inbox VGA driver (a VGA window topology flush, then the int10 call's own
`mov cr3`) ended black or in an empty text mode (2026-09-24;
`tools/xp-driver-test.sh <image> vesa`). `info jit` prints refills
and reuses. **Switch:** `tlb-retire`. **Drop:** upstream's TLB keeps
state across CR3 writes. **On 11.1:** the hook is in `include/accel/tcg/cpu-ops.h`, the page-walk record in `target/i386/tcg/system/excp_helper.c`, and `info jit`'s counters in `accel/tcg/tcg-stats.c`.

### 045-x87-prec24-f32
At PC=24 (Direct3D's setting, a 3D game's whole frame) the shadows are
binary32 in their own globals (`cpu_x87_ss[]`), and with PE sticky an op
is one `addss`/`mulss`/`divss`/`sqrtss` plus a range check, because
correctly rounded binary32 is the x87's PC=24 result while the exponent
fits. Overflow, underflow and the lowest binade (where binary32 rounds up
into it and the x87's wider exponent does not) take the slow path; with
PE undecided the binary64 path runs. CPU 3DMarks 16295 → 16899. The
battery sweeps every control word a second time with PE set, because
`fninit` before every case had kept the sticky variants from ever running.
**Switch:** `x87-fast`. **Test:** `tools/x87-guest-test.py`. **Drop:**
upstream has no x87 shadow path.

### 047-x87-pc64-as-53
**The one inexact switch, off by default.** Code at PC=64 has no host
type with a 64-bit mantissa and paid a softfloat helper per op.
`x87-pc64-as-53=on` makes `update_fp_status` treat PC=64 as PC=53, so
patches 05 and 06 apply. `fnstcw` still returns the guest's word; results
differ from an x87 in the mantissa's last 11 bits, and the launcher
labels it "not exact" (doc 13). 3DMark2001 SE's Lobby 35.2 → 50.3 fps.
**Switch:** `x87-pc64-as-53`. **Test:** the `optimizations` check.
**Drop:** never.

### 048-x87-pc64-inline
x87 at PC=64 inline and exact (doc 13). The fourth x87 mode keeps the
stack as the x80 values themselves (mantissas in i64 globals, sign and
exponent in i32 ones), so loads, stores, `fild` and compares are inline
and `+ − × ÷` call pure helpers (`TCG_CALL_NO_RWG_SE`) doing 128-bit
integer arithmetic rounded nearest-even, with overflow, tininess,
denormals and NaNs sent to the slow block. `fsqrt`/`frndint` are not
inlined in this mode. Lobby 35.2 → 39.7 fps. **Switch:** `x87-fast`.
**Test:** `tools/x87-guest-test.py` (PC=64 control words, exact ties).
**Drop:** upstream has no x87 shadow path.

### 049-x87-pc64-inline-mul
Patch 48's `fmul` (a `mulu2_i64` product, normalized, rounded and packed
as TCG ops) and `fst m32` inline, with no helper call. Add, subtract,
divide, `fst m64` and `fist` stay calls (an inline add would compute both
add and subtract to stay label-free). Lobby 39.7 → 44.2 fps. **Switch:**
`x87-fast`. **Test:** `tools/x87-guest-test.py`. **Drop:** upstream has
no x87 shadow path.

### 050-cdimage-block-driver
Builds the `cdimage` block driver (doc 17 §5.2): meson option
`libdisc_dir` (where `liblibdisc.a` is; `configure-qemu.sh` passes
`target/release`), the `libdisc` dependency with the staticlib's
per-platform link libraries (an `if/elif`, since meson forbids chained
ternaries), `CONFIG_CDIMAGE`, and `block/cdimage.c` (overlay). `-cdrom
x.cue`/`.ccd` probe to `cdimage`; a plain `.iso` stays on `raw`.
Snapshots and migration with a cdimage medium are unsupported. **Drop:**
never, or an upstream cdimage.

### 051-atapi-disc-model
`hw/ide/atapi.c` asks `cdimage_disc()` on every command; NULL is the
stock path byte for byte (doc 17 §5.3–5.4). With a disc model: verified
READ(10/12), READ CD / READ CD MSF over the full MMC-3 field table, TOC,
SUB-CHANNEL, DISC INFORMATION, GET CONFIGURATION, mode pages 2A and 0E,
MODE SELECT(10), and CD-DA through `-device ide-cd,audiodev=<id>` (PLAY
AUDIO, PAUSE/RESUME, STOP PLAY/SCAN and the stop half of START STOP UNIT,
which is how XP's `mcicda` stops), or a position at 75 sectors/s without
one; INQUIRY from `model=`. New IDE fields are not migrated.
`CDIMAGE_TRACE=1` logs packets, replies and sense. On 11.1 the PIO
read path reads a whole DRQ burst at once (`1e4ab5af46`); the model
fills the burst's sectors synchronously and shares the completion half
(`cd_read_sector_done`), and CD-DA opens its voice on the drive's
`AudioBackend`. **Test:**
`tools/atapi-guest-test.py`, `tools/xp-cdimage-test.sh`. **Drop:** never.

### 052-atapi-disc-shelf
A vendor ATAPI opcode (0xD0) on `ide-cd` that lists the host's disc shelf
and loads or ejects from it, so the guest's `CDSHELF` swaps discs without
the launcher (doc 07). The CD-ROM drive is the one device DOS, Win98 and
XP can all send a raw command to, so no guest driver is needed.
`shelf=<file>` is a `<label>\t<path>` line file the launcher writes; a
drive without it answers ILLEGAL REQUEST. The opcode is `CONDDATA`
because LOAD/EJECT through SPTI or ASPI leave the byte count at zero. A
disc the host cannot open is refused with 02/3A up front. The medium
change runs from a bottom half, so the tray moves after the command
returns, as on a real drive. Which entry is in the drive is read off the
medium itself on every listing (`cdimage_medium_path`, by inode), so the
bundle's boot disc and a disc the launcher inserted over QMP are marked
like one the guest loaded. Protocol `cdshelf/cdshelf_proto.h` (bump
`CDSHELF_PROTO_VERSION` on change). **Test:** `tools/atapi-guest-test.py`,
`tools/cdshelf-guest-test.sh`. **Drop:** never.

### 053-atapi-dvd-profile
A cdimage medium longer than an 80-minute CD (`CD_MAX_SECTORS`) reports
as a DVD-ROM (current profile, feature `0x001f`, mode page 2A's DVD read
bit), because past 99:59:74 an MSF has no address to give. With a CD in
the tray the bytes are unchanged. For folder discs (doc 17 §2.1).
**Test:** `BIG=1 tools/dirdisc-guest-test.sh`. **Drop:** never.

### 054-atapi-audio-seek-stop
**On Win9x a seek is the stop.** `mcicda` sends one PLAY AUDIO MSF and two
SEEKs for a whole play/pause/stop session, so a SEEK now ends playback
(data reads do not: Win98's CDFS re-reads the volume descriptors
throughout a play). Position replies no longer fall back to the last data
sector read after a stop. Symptom: on Win98 the disc played on behind a
stopped MCI (doc 17 §5.4). Only a SEEK into the audio stops it (since
2026-11-27, M5h): MCI seeks inside the tracks it plays, the CD file
system to the data sector it is about to read, and Moto Racer's race music
from a real drive stopped at every one of the game's reads. **Test:**
`tools/cdaudio-guest-test.sh`; the DOS battery's two seek cases (`atapi-guest`).
**Drop:** never.

### 055-atapi-audio-read-error
A host I/O error (`LIBDISC_EIO`) on a CD audio sector plays 2352 bytes
of silence and reads on, as a real drive does. Before, one transient
failure (an image on a network share) stopped the music with status 0x14
until the game asked for another track. A data sector in the range or a vanished medium still
stops, with a warning. **Test:** the `atapi-read-error` check
(`tools/read-error-inject.c`). **Drop:** never.

### 056-atapi-medium-type
The mode parameter header's medium type (byte 2 of every MODE SENSE
reply) says what the drive holds: 01h data, 02h audio, 03h both, from the
libdisc track list; 01h on a plain image; 70h with no medium; 71h with the
tray open. Upstream writes 70h always, which MMC-1 defines as "door
closed, no disc present". Windows and Linux never read it; OAKCDROM.SYS
and UIDE turn it into bit 11 of the MSCDEX device status, "no disc in
drive", and Mortal Kombat 3 checks that bit before it starts, so on a DOS
boot it refused the disc it had just read its directory from (2026-09-24;
the same disc passed in a Win98 DOS box, where CDFS answers). **Test:**
`tools/atapi-guest-test.py` (page 2A's byte 2 is 03h on the mixed test
disc). **Drop:** if upstream reports the medium.

### 060-opl3-mpu401-devices
Builds the music devices (doc 20 §1, §5): meson option `libsynth_dir`,
the `libsynth` dependency, `CONFIG_LIBSYNTH`, and `hw/audio/opl3.c` +
`mpu401.c` (overlay). `opl3` is a YMF262 at 0x388 and, with `sbbase=`, at
a Sound Blaster's 2x0–2x3 and 2x8/2x9, its timers on the virtual clock
(AdLib detection reads them). `mpu401` is UART mode with `synth=gm|mt32`
and **no interrupt unless `irq=` asks** (doc 20 §5.1: IRQ 2/9 is the ACPI
SCI on PIIX4, and an unacknowledgeable ACK triple-faulted Win98). Both
print a 5 s activity line; neither has vmstate. **Test:** the `libsynth`
and `music` checks. **Drop:** never, or an upstream MPU-401.

### 061-sb16-mixer-volumes
QEMU's `sb16` stored the CT1745 mixer's volumes and applied none, so
Windows' sliders did nothing and effects over CD music clipped. Master ×
voice now scales the SB16's voice (reapplied after `audio_be_open_out`), the
SB Pro registers mirror both ways, and a small registry in the audio core
(`audio_mixin_attach`/`_detach`/`_set_volume`, in `audio/audio-be.c`;
each entry keeps its voice's `AudioBackend`, which 11.1's volume call
needs) lets `opl3` and `ide-cd`'s CD audio take the FM and CD levels and output switches. Reset is 0 dB
with CD on, so a DOS game that never programs the mixer sounds as
before; a machine without an SB16 plays every input at unity. **Test:**
the `sb-mixer` check; `CDVOL=` in `tools/audio-glitch-test.py cd`.
**Drop:** an upstream sb16 mixer.

### 062-voodoo2-device
`subdir('hw/voodoo')` and nothing else. `-device voodoo2` (doc 21) is the
overlay: 86Box's Voodoo emulation verbatim (commit in `voodoo/86box/UPSTREAM`),
a shim of 86Box's platform headers, and a QEMU PCI
device. **Test:** the `voodoo-guest*` checks. **Drop:** never, or when
86Box grows a QEMU device.

### 063-jit-buffer-near-helpers
On macOS the TCG code buffer is reserved within 2 GiB of QEMU's image
when the image loads (a constructor in `tcg/region.c`, before `main()`
and guest RAM; 1 GiB, else 512 or 256 MiB), so every helper call is a
near `BL` or `ADRP` sequence. It had landed 8 GiB away in about a third
of launches, helper-heavy code running 35–45 % slower with the same
binary (doc 22 §5.0); an mmap hint at TCG init is too late. Darwin only. `QEMU_JIT_DEBUG=1` prints every try. No switch (it runs before the
command line); the A/B is a pristine build. **Drop:** upstream places the
buffer near the text.

### 064-voodoo2-dither-sub-recompilers
86Box's x86-64 and ARM64 rasterizer code generators now subtract the
dither from a blend read-back under `fbzMode` bit 19, as its interpreter
does; without it a colour blended onto itself drifted on every pass
(doc 21 §9). An overlay patch. **Switch:** `-device
voodoo2,dither-sub=off` turns it off on both paths; `recompiler=off` is
the A/B. **Test:** the `voodoo-guest` check's dither phase. **Drop:**
upstream 86Box fixes it and `scripts/sync-86box-voodoo.sh` brings it in.

### 065-pit-reinject
**A 1 kHz guest clock ran at the rate of the host's wakeups**, 6 % slow on
a Windows host's 15.6 ms timer, which played MIDI slow. Transitions that
came due while the main loop slept were raised back to back, which the
edge-triggered 8259 sees as one interrupt. Now an edge that finds IRQ 0
already requested is owed, and `pic_intack` raises one owed tick as a
fresh edge after the ISR is entered, paced to at most one per half period
(a burst on every acknowledge nests under Win98's timer handler and took
the VMM down after a long vCPU stall; a pacing timer merges with the
regular edge). The debt is capped at a quarter second of ticks, a new
count drops it, and IRQ 0 masked at the 8259 owes nothing. **Switch:**
`-global isa-pit.reinject=off`. **Test:** the `pit-guest` check's rate
phase (`tools/wait-granularity.c` rounds waits to 15.6 ms). **Drop:**
upstream reinjects coalesced PIT ticks.

### 066-passthrough-hides-cursor
While another card has the monitor (`graphic_hw_passthrough`: the Voodoo
2, the 3D frontend), the 2D adapter's hardware cursor is reported hidden.
`qemu_console_set_mouse` (9.2's `dpy_mouse_set`) publishes through `dpy_mouse_publish`, which answers
hidden in pass-through and republishes when that changes, so Windows'
arrow no longer draws over a full-screen Glide game. Trace event
`dpy_mouse_publish`. **Test:** the `voodoo-guest-d3dpt` check. **Drop:**
upstream has pass-through.

### 067-x87x-arith-call-shape
Patch 48's PC=64 helper takes four arguments (the two sign|exponent
words as one) and divides with `udiv_qrnnd` instead of `__udivti3`.
Under the Windows x64 ABI a fifth argument and 128-bit operands go
through memory, and the helper cost 10.8 % of the vCPU there against
4.6 % on Linux. **Test:** `tools/x87-guest-test.py`. **Drop:** with 48.

### 070-mesa-darwin-no-xquartz
**The macOS build needs no XQuartz.** qemu-3dfx's Mesa backend on macOS
was GLX on XQuartz, unused since SDL went.
On Darwin `hw/mesa/mglcntx_linux.c` is now a weak backend that asks the
provider hook (so the "no 3D provider" warning still appears), answers
the window-ready poll and the pixel-format queries, and refuses the
context. It has the same symbols as the GLX one (checked with `nm`) and
OpenGL.framework's `dllname`. Linux is unchanged. **Drop:** upstream
qemu-3dfx drops GLX on Darwin.

### 071-voodoo2-packet3-packed-color
A command-FIFO triangle packet's packed colour word (bit 28) is read
whenever either the RGB or the alpha parameter is named; 86Box took it
only under the RGB bit. Glide sends a vertex with iterated alpha over a
constant colour with the packed bit set and RGB clear, so that vertex
left a word unread and every later header was read mid-parameters.
Fixed in both consumers in `vid_voodoo_fifo.c` and in
`voodoo/voodoo2.c`'s packet walk, which warns once when it meets one. An
overlay patch (doc 21). **Drop:** upstream 86Box fixes it.

### 072-voodoo2-fifo-order
86Box's FIFO thread runs its memory FIFO (LFB and texture writes) and the
command ring in the order the guest wrote them. Each entry carries the
ring's write pointer at queue time (`cmdfifo_mark`) and runs once the
ring has been consumed that far, and the ring loop yields when the
memory FIFO's head is due, with no wait anywhere. Draining one and then
the other made a HUD written through the LFB flash (after the swap) or
vanish under the world geometry (before it) (doc 21 §13). An overlay
patch. **Test:** the ordering phase of
`tools/voodoo-guest-test.py` exercises it, but only a game under TCG,
where the rasterizer is behind, tells the two orders apart. **Drop:**
upstream 86Box fixes it.

### 073-vga-vram-prebacked
`vga_common_init` accepts a `vram` region its owner has already backed
and allocates one only when it has no size (a wrong size is refused).
`d3dpt-vga` backs it from the Wine executor's shared file
(`memory_region_init_ram_from_fd`) when the executor runs in another
process (ADR-018, doc 14), so the guest's VRAM and command window are the
bytes that process maps. No change for any other VGA. **Drop:** never.

### 075-tpm-libtpms
The libtpms TPM backend, `-tpmdev libtpms,id=…,state=<file>`: a TPM 2.0
inside QEMU's process for Windows 11 (track M20), where QEMU's own
`emulator` backend talks to swtpm in a second process. The backend is
ours (`tpm/qemu/tpm_libtpms.c`, overlaid); the patch adds the `libtpms`
meson feature (`--enable-libtpms`; it asks pkg-config for libcrypto by
name too, since libtpms's `.pc` names only `-ltpms` and ours is static),
`CONFIG_TPM_LIBTPMS`, the `libtpms` `TpmType` with its `state` option in
QAPI, and `info tpm`'s line for it. The TPM's permanent state is the one
file, replaced atomically; snapshots carry the permanent and volatile
state, and `loadvm` writes the snapshot's permanent state back to the
file. libtpms and libcrypto come static and hidden from
`scripts/build-deps.sh` on Linux and macOS (`QEMU_DEPS=system` leaves
the feature on auto). Everything is behind `CONFIG_TPM`, which QEMU
refuses on a Windows host (still in 11.1.2, `have_tpm`); patch 88 allows it there with this backend.
**Test:** `tools/tpm-qtest.py` (the `tpm-qtest` host check): a fresh
TPM, a restart on the same file and a savevm / loadvm round trip
through `tpm-crb`'s registers under qtest; `tools/win11-spike.py boot`
with `TPM=libtpms` for Windows 11. **Drop:** never (upstream QEMU has no
in-process TPM). **On 11.1:** the backend includes `system/` headers (11.1
renamed `sysemu/`) and its `class_init` takes `const void *`; the patch
applies with offsets. `tpm-qtest` passes on 11.1 (Linux, 2026-10-02).

### 076-hvf-arm-macos12
Arm HVF on the macOS 12 floor (track M20 step 4). QEMU's Arm
Hypervisor.framework accelerator (9.2 and 11.1.2) sizes the VM's IPA space with the VM
configuration calls macOS 13 added, unguarded, so `aarch64-softmmu` (the
Windows 11 on Arm target, built on Arm hosts) failed the floor's
`-Werror=unguarded-availability-new`. Each call now runs under
`__builtin_available(macOS 13, *)`; on 12 the VM is made with no
configuration (a 36-bit IPA space) and one that needs more is refused.
**Test:** the build on the floor; a Windows 11 on Arm boot under HVF.
The macOS 12 path is unrun (no macOS 12 host with HVF here).
**Drop:** when the floor is macOS 13 or later, or upstream guards it.
**On 11.1:** `hvf_arch_vm_create` also sets up nested virtualization and
the in-kernel GIC (both macOS 15); the configuration path moved whole into
`hvf_arm_vm_create_config` (marked macOS 13), and before 13 a VM asking
for either is refused too. Compiles at the macOS 12 floor on the Air
(2026-10-04).

### 077-arm-target-no-era-devices
The era's devices stay out of a target with no ISA bus (track M20 step
4). `aarch64-softmmu`, Windows 11 on Arm's QEMU on an Arm host, is the
first target of ours that is not a PC: OPL3 and the MPU-401 (patch 60)
now also need `CONFIG_ISA_BUS`, and libqemu-embed compiles
`embed/mglcntx_embed.c` (the `hw/mesa` backend) and `embed/embedfx.c`
(its UI provider, registered under `TARGET_I386`) only for the x86
targets, where `hw/mesa` is built. `embed/libqemu_embed.c` itself calls
the gameport only under `CONFIG_GAMEPORT`. **Test:** the Arm build links;
the x86 targets are unchanged (`scripts/test.sh host`). **Drop:** with
patches 60 and 10, or when they say the same.

### 078-wav-header-live
QEMU's `wav` audiodev stores the RIFF and data lengths after every write.
Since 11.0 every open voice holds a reference on its audio backend and
devices are not unrealized at exit, so `audio_cleanup()` never finalizes
a backend a device uses and `wav_fini_out()` never patches the header:
every capture had both lengths 0, which readers take as empty (the
`music` check read "silent", `sb-mixer` "not a WAVE file"). Stock
`adlib` shows it too. **Test:** the `music` and `sb-mixer` checks.
**Drop:** upstream finalizes audio backends at exit, or patches the
header as it goes.

### 079-guestfwd-unix
`guestfwd=tcp:<addr>:<port>-unix:<path>`: each TCP connection the guest
opens to addr:port becomes a new connection to the host's Unix socket,
through libslirp's `slirp_add_unix()` (track M23, doc 24 §2.1). It is how
the player's SMB server, libsmb, sees a Windows guest's `\\10.0.2.4\…`
as ordinary per-connection streams; a chardev target carries one
connection for the machine's life, and `cmd:` spawns a process per
connection. libslirp (4.9.8) has it on Unix only; on Windows
`patches/deps/libslirp/03-windows-unix-guestfwd` turns it on over
Winsock's `AF_UNIX` (M23 step 7, 2026-11-27).
**Test:** `tools/win11-spike.py` with `SMB=` (docs/testing.md); the
`sharing` check has our QEMU take the rule on every host.
**Drop:** upstream QEMU gains a Unix target for `guestfwd`.

### 080-win32-foreign-thread-exit
On Windows, the thread-exit notifiers of a thread QEMU did not create run
when that thread exits, not at process exit. `qemu_thread_atexit_add()`
took any such thread for the process's main thread and queued its
notifiers (defer-call's, fdmon-poll's, the log's, the coroutine pool's,
all `__thread` variables) for `atexit`. libqemu-embed runs the main loop
on a thread the player creates, which ends after `qemu_embed_destroy()`,
so at exit the list was walked through freed TLS: a segfault in
`notifier_list_notify()` from the DLL's onexit table in about one exit
in twelve, with either player toolchain (track M22, doc 11). A foreign
thread's list now runs from a fiber-local storage callback; the main
thread, noted by a constructor, keeps `atexit`. POSIX already uses a
per-thread key destructor. **Test:** the player through
`PLAYER_QMP_EXEC='{"execute":"quit"}'` exits 0 every time (72 of 72 across
the GNU and MSVC winit players and `player-mitsuami`, 2026-10-03; about
one in twelve crashed before), and `test.sh`'s `companions-env`.
**Drop:** upstream gives foreign threads a per-thread exit list on
Windows.

### 081-vga-blank-surface-size
`vga_draw_blank()` blanks `last_scr_width` x `last_scr_height` of the
console's surface and trusted an allocated one to be that size. On a
Win98 boot through the embed library it was not: gdb at the fault showed
`last_scr` 720x400 (text) over an allocated 640x400 surface, and the last
row's `memset` ran 320 bytes past it. On Windows an allocated surface is
a file mapping that ends exactly there, so it faulted in msvcrt (the
`strncpy+1108` frame) in three boots of six with the MSVC-built player
(track M22); elsewhere the write lands silently on what follows. An
allocated surface of another size is now replaced, as a shared one
always was. How `last_scr` and the surface part is not yet known.
**Test:** six boots of `base98-br` on each player, none ending early.
**Drop:** upstream checks the surface's size in `vga_draw_blank()`.

### 082-hvf-unaligned-section
HVF tried to unmap a memory section that is not page aligned, and HVF
aborts on that (track M21, step 4 on the Mac). 11.1's `hvf_set_phys_mem()`
dropped 9.2's slot list and turns such a section into `hv_vm_unmap()`,
which refuses a range it never mapped (`HV_BAD_ARGUMENT`, an abort in
`assert_hvf_ok`). `tpm-tis-device`'s `tpm-ppi` RAM region is 1 KiB,
under Apple Silicon's 16 KiB page, so Windows 11 on Arm with its TPM
could not start on the Mac at all (found by M23; `win11-spike.py`'s
`TPM_PPI=off` was the workaround). Such a section is now left alone: it
was never mapped, and its accesses trap as before. **Test:** `ARCH=aarch64 tools/win11-spike.py boot`
with the PPI on (no `TPM_PPI=off`): Windows 11 on Arm at its desktop in
36.2 s and powered off clean on the Air (2026-10-04); before, QEMU
aborted before the firmware.
**Drop:** upstream skips unaligned sections in `hvf_set_phys_mem()`.

### 083-msvc-runtime
QEMU on Windows against MSVC's runtime instead of mingw's
(`docs/build-windows.md` "QEMU under MSVC"; the only Windows build since
2026-10-11): MSYS2's clang targeting
`x86_64-pc-windows-msvc`, Visual Studio's headers, the UCRT and the static
C runtime, lld-link. Everything is inert in other builds (`host_msvc`,
`_MSC_VER`, `QEMU_ENUM_UNSIGNED` empty), except two changes that hold
for every build: four enum fields migrate through `VMSTATE_UINT32_ENUM`
(the same four bytes), and `accel_irqchip_begin_route_changes()` loses an
`inline` that left clang's MSVC mode no body to link. What it adds:
- `include/msvc/` (on the system include path for an MSVC compiler only)
  and `util/oslib-msvc.c`: the POSIX parts of mingw-w64 QEMU uses
  (`unistd.h`, `getopt_long` with glibc's argument permutation,
  `sys/time.h`, `dirent.h`, `libgen.h`, `clock_gettime`, `mkstemp`,
  `ssize_t`, `mode_t`, ...) and compiler-rt's 128-bit division
  (`__udivti3` and friends, x64 `divq` when the quotient fits).
- `setjmp` keeps mingw's `_setjmp(env, NULL)`, so a longjmp out of
  generated code never unwinds; the UCRT's `_setjmp` is called under
  another name, since MSVC's headers give it one parameter. Real
  `__try`/`__except` for mingw's `__try1`/`__except1`.
- **Enums.** MSVC's ABI makes every enum an `int`. An enum bit-field one
  bit short of its largest value reads back negative: `TCGTemp.kind:3`
  turned `TEMP_CONST` into -4 (`la_bb_end: code should not be reached`,
  `test.sh`'s `pad`), `TCGOp.opc:8` every opcode past 127, and softfloat's
  `float_status` its rounding and NaN rules; the Sound Blaster checks
  (`sb16-irq`, `sb-mixer`, `music`) and `dirdisc` failed with them. An
  enumerator past `INT_MAX` is truncated (559 of them, ~450 from
  `FIELD()`'s 64-bit masks). `QEMU_ENUM_UNSIGNED(type)` in
  `qemu/compiler.h` gives each such enum an unsigned underlying type; no
  compiler flag changes the rule (clang applies it with or without
  `-fms-compatibility`). The MSVC build makes `-Wbitfield-enum-conversion`,
  `-Wbitfield-constant-conversion` and `-Wmicrosoft-enum-value` errors, so
  a QEMU bump that adds one fails to build rather than to run; that is
  also how a rebase finds the new ones.
- meson: `host_msvc`, lld-link accepted beside ld.lld,
  `_USE_MATH_DEFINES`, `dxguid` for the D-Bus display, no `qemu-nbd`
  (POSIX threads), `libqemu-embed-*.dll` with mingw's `lib` prefix (the
  name the players import).
**Test:** `scripts/test.sh all` on Windows; on 2026-10-04 it matched the
then mingw build's run (47 passed, the same 1 failed, 28 skipped, 2026-10-04); QEMU's unit
tests 99 of 99 under MSVC. **Drop:** upstream QEMU builds for MSVC's ABI
(it supports only mingw on Windows).

### 084-whpx-i386
WHPX back in `qemu-system-i386`, the era's target on a Windows host
(track M21, step 4). 11.1 builds WHPX into `x86_64-softmmu` only, and
its WHPX emulates MMIO and string I/O with the x86 emulator it shares
with HVF and MSHV (`target/i386/emulate`), never built for i386 before.
That emulator's `x86_register` union is 64 bits and is laid over
`env->regs[]`, which on i386 are 32-bit `target_ulong`s: every `rrx`
store (a 32-bit register write, `RAX(env) = …` on an I/O write) also
wrote the next register, and a write to EDI wrote EIP, so a diskless
machine died in SeaBIOS ("WHPX: Unexpected VP exit code 4"). On i386
the union is 32 bits and `write_val_to_reg`'s 4-byte store writes one
`target_ulong`; x86_64 compiles as before. **Test:** `test.sh`'s
`whpx-i386` (SeaBIOS under WHPX to "No bootable device"); XP under WHPX at its desktop in 29 s, `TEST_ACCEL=whpx tools/xp-cdimage-test.sh` passing (2026-10-04).
**Drop:** upstream builds WHPX into `i386-softmmu` again.

### 085-tb-flush-last-tb
A use-after-free in upstream's TCG main loop. Since `ebf7a5d294` (QEMU
10.2), a vCPU in serial context empties a full code buffer *inside*
`tb_gen_code()` and goes on translating. That is every machine with one
vCPU, MTTCG included, since `CF_PARALLEL` needs `max_cpus > 1`.
`cpu_exec_loop()` then chains the block that ran before (`last_tb`),
which lived in the buffer just emptied: `tb_add_jump()` patches a jump
into whatever code lies there now and puts the stale pointer on the new
block's incoming-jump list, and the next invalidation of that block
(`tb_jmp_unlink`) follows it into host code and segfaults. The loop now
notes `tb_flush_count` around `tb_gen_code()` and drops `last_tb` when
it moved. Found on 2026-10-07: Duke Nukem 3D in a Win98 DOS box patches
its own renderer, fills the buffer, and killed the player within minutes
(the user, twice; `tools/win98-game-test.sh` with the game, 58 s and
183 s). **Test:** the same run survives 8 minutes, paused every 3 s or
not; `smc-guest`'s `tiny-buffer` run covers the in-place flush but did not
crash the unpatched build. **Drop:** upstream drops
`last_tb` after its in-place flush.

### 086-virtio-gpu-sync-ctrl
`virtio-gpu`'s `sync-ctrl` property (track M22): the control queue runs
inside the guest's notify instead of a bottom half, so each command is
done before the vCPU resumes. Windows' display-only driver (`viogpudo`,
virtio-win) sends a present as `TRANSFER_TO_HOST_2D` +
`RESOURCE_FLUSH` and returns without waiting, and DWM copies its next
frame into the same backing; from the bottom half a present waits for the
main loop, and presents can bunch up and be copied late. The notify is a
synchronous MMIO exit (`virtio-gpu-pci` has no ioeventfd). 2D device only
(realize refuses it with virgl or rutabaga); the launcher's Windows 11
board sets it. **Evidence:** the user's eye, 2026-10-08 ("it does seem to
be less choppy", an A/B through the launcher); `tools/win11-frames-test.py`
found no torn frame and the same publish rate with it on or off (0 of
38 and 0 of 36 dumps torn), so a window moving does not measure it.
**Drop:** viogpudo waits for its transfer (a fence), or upstream
processes the queue synchronously.

### 087-whpx-reset-partition
WHPX resets the partition on a machine reset (track M20 step 5). x86
WHPX wrote the reset registers and nothing else, so what the hypervisor
keeps for a guest beyond them survived the reset: the Hyper-V
enlightenments' hypercall and reference TSC pages, the SynIC and its
timers. After Windows 11 restarted itself the firmware's run died at
once ("WHPX: Unexpected VP exit code 4", an unrecoverable exception, the
vCPUs spinning), while a cold start of the same disk booted. A reset
handler registered at accel init, so before the board's CPU handlers,
calls `WHvResetPartition` on every reset after power-on, as upstream's
Arm WHPX does on its reset exit; the registers, the APIC and the TSC are
written after it as before. The `failed to get xsave state` it left
printing once per vCPU at a reset was not harmless: patch 92. **Test:** the Windows
11 test machine restarted itself twice under WHPX in one QEMU process
(2026-10-09; `D:\vms\win11-test\run-87.sh`), and `test.sh`'s
`whpx-i386` resets SeaBIOS over QMP and sees it reach the end of its
boot order again. **Drop:** upstream resets the x86 partition.

### 088-tpm-windows
TPM support on a Windows host, with patch 75's libtpms backend (track
M20 step 5). QEMU refuses `CONFIG_TPM` on Windows ("TPM emulation only
available on POSIX systems") because both of upstream's backends need
POSIX: the emulator talks to swtpm over a socket with passed descriptors,
the passthrough opens a Linux device. Ours runs the TPM in this process
and needs neither, so on Windows `have_tpm` holds when pkg-config finds
libtpms (`build-deps.sh`'s MSVC set builds it, with libcrypto; the mingw
QEMU `test.sh` runs has none, so no TPM). The emulator backend now
depends on a new `POSIX` host symbol (`Kconfig.host`, set everywhere but
Windows); the passthrough keeps its `LINUX` one. And `TPMLocality`'s
`state`, a `TPMTISState` its vmstate saves with `VMSTATE_UINT32`, is a
`uint32_t`: MSVC's ABI makes the enum an `int`, which the vmstate's type
check refuses. **Test:** `test.sh`'s
`tpm-qtest` on the MSVC QEMU on Windows; Windows 11 under WHPX sees its
TPM 2.0 (`Get-Tpm`). **Drop:** upstream allows the TPM on Windows for an
in-process backend.

### 089-whpx-unaligned-section
WHPX leaves a memory section that is not page aligned alone (track M20
step 5), as patch 82 does for HVF. Such a section cannot be mapped as
RAM, so `whpx_set_phys_mem()` turned it into `WHvUnmapGpaRange()` of a
range it never mapped, which fails, and QEMU aborted ("WHPX: failed to
unmap GPA range"). `tpm-crb`'s command buffer (RAM at `0xFED40080`) and
its 1 KiB `tpm-ppi` region are such, so a Windows 11 machine with its TPM
(patch 88) could not start under WHPX at all. Its accesses trap as MMIO,
as before. **Test:** the launcher's Windows 11 machine under WHPX with
its TPM, `Get-Tpm` in the guest. **Drop:** upstream skips unaligned
sections in `whpx_set_phys_mem()`.

### 090-virtio-gpu-host-vblank
`virtio-gpu`'s `host-vblank` property (track M24 step 4 B): the host
screen's vertical blank as the guest's. Our viogpudo times a vertical
blank of its own (`patches/viogpudo/`), and a guest timer free-runs
against the host screen, so its frames slide across the host's blank.
With the property on, the device offers feature bit 23 (ours, high in
the device's range); a guest that takes it turns the ticks on and off
with command `0x0f00` (`VIRTIO_GPU_CMD_SET_HOST_VBLANK`), and each
`qemu_host_vblank()` (a notifier list in `ui/console.c`, which the embed
library's `qemu_embed_vblank` calls from a bottom half, embed API v16)
sets bit 31 of `events_read` and raises the config interrupt. 2D device;
off by default, the launcher's Windows 11 machines set it.
**Test:** the M24 test machine, `dwm-pace.ps1` and QEMU's
`virtio_gpu_cmd_res_flush` cadence against the host's 144 Hz.
**Drop:** if upstream ever gives virtio-gpu a vertical blank event.

### 091-hvf-gic-latch-msi
Under HVF with Apple's in-kernel VGIC (the `virt` board's default) each
rising edge of an SPI also sets its `GICD_ISPENDR` bit (track M24). MSIs
go through GICv2m there, which pulses the SPI (`hv_gic_set_spi(intid,
1)`, then `0` at once), and a pulse that rises and falls before the VGIC
samples the line is lost. Windows 11 on Arm with viogpudo on patch 90's
host blank (an MSI 60 times a second) froze within minutes, three vCPUs
asleep in the VGIC's WFI for good; with the latch it runs, DWM composing
every 16.661 ms (5th to 95th percentile 16.45 to 16.93). A level device
is still asserted when the guest takes the interrupt, so latching its
edge costs nothing. (`kernel-irqchip=off`, QEMU's own GICv3 with its
ITS, did not boot Windows 11 at all.) **Test:** the M24 run on the Air
(`tracks/m24-viogpudo.md`, step 4 "On the Air"), `dwm-pace.ps1`.
**Drop:** upstream latches GICv2m's pulses under HVF, or delivers MSIs
some other way.

### 092-whpx-xsave-size
WHPX reads a vCPU's xsave state with a buffer the hypervisor sizes (track
M20). `whpx_get_xsave_state()` passed CPUID(0xD, 0).ECX bytes, the
standard area of the XCR0 components, while the hypervisor returns the
compacted (XSAVES) area, which also holds the supervisor components the
guest enabled in IA32_XSS (Windows 11 turns some on, CET), so the read
failed at every reset of a running Windows 11, once per vCPU, under a
meaningless message (`strerror(errno)`, which no Windows API sets). The
state QEMU then wrote back was stale, and a machine reset while paused
and continued ran with no firmware output again. On
`WHV_E_INSUFFICIENT_BUFFER` the read is retried at the size the
hypervisor wrote back; a failure reports the HRESULT and the sizes and
frees the buffer; the set's failure no longer calls itself a get.
**Test:** on the PC's Windows 11 test machine (2026-10-10,
`D:\vms\win11-test\reset-loop.sh`), 7 restarts by Windows itself and 8
host resets came back with no xsave line (without the patch: the four
lines at every restart), and a paused machine reset and continued boots.
**Drop:** upstream sizes the area from the hypervisor's answer.

### 093-whpx-emulate-push
PUSH in the x86 emulator WHPX runs MMIO exits through (shared with HVF
and MSHV, `target/i386/emulate/`). The decoder knew PUSH (`50+r`, `68`,
`6a`, `ff /6`) but there was no handler, so `exec_instruction()` printed
"Unimplemented handler ... for PUSH" and stepped over it: ESP never
moved and the guest's stack came out one slot short. `push [mmio]` is
what a compiler emits for a device register passed straight as an
argument; our XP display driver's gamma ramp log does it
(`DrvIcmSetDeviceGammaRamp`, `push [regs+0xa00]`), so Warcraft III,
which sets a gamma ramp as it starts, bugchecked XP under WHPX (KVM's
in-kernel emulator ran it). The handler pushes at the operand size (8
for a 32-bit operand in 64-bit mode) on a stack as wide as SS says.
**Test:** `test.sh`'s `whpx-i386` boots `tools/whpx-mmio-push.asm`,
which pushes a word and a dword from VGA text memory; Warcraft III 1.0
on the PC's XP machine. **Drop:** upstream's emulator implements PUSH.

### 094-whpx-eoi-bql
WHPX's APIC EOI exit (`WHvRunVpExitReasonX64ApicEoi`, the in-kernel
LAPIC telling the userspace IOAPIC a level-triggered vector ended) called
`ioapic_eoi_broadcast()` from the vCPU loop, which runs without the BQL,
while a device raises its line under the BQL from another vCPU
(`ioapic_set_irq()`). The EOI clears Remote IRR and then tests `irr`;
the raise sets `irr` and then tests Remote IRR. Interleaved, neither
delivers, and a level-triggered line stays high with nothing serviced:
it never changes level again, so it is lost for good. d3dpt-vga's INTx
under Windows 11 (track M25), with DWM composing at 60 frames/s and a
fence interrupt per submission, lost it within a minute of a
full-window repaint: a TDR with every fence done on the host, the last
never reported and the device's `IRQ_STATUS` pending, then a restart.
The exit now takes the BQL around the broadcast. **Test:** the PC's
Windows 11 test machine (`D:\vms\win11-test`, track M25), `LOAD\anim.ps1`
maximized at 1600x1200 on the WDDM driver from before the NOOVERWRITE
change (a submission and a fence interrupt per DWM draw): a TDR within
30-40 s in three runs of three without the patch, none in three runs of
180 s with it. Backported to main on 2026-10-17 ahead of M25.
**Drop:** upstream locks it.

### 095-file-posix-macos-compressed
On macOS, `lseek(SEEK_DATA)` answers `ENXIO` at every offset of a file
the file system keeps compressed (decmpfs: the data fork is empty), and
file-posix's `find_allocation()` read that as a trailing hole, so block
status called the whole file zeros. The App Store's installer leaves an
app's files that way, and QEMU 11's pflash loads its image with
`blk_pread_nonzeroes()`, which reads only data: the TestFlight build's
Windows 11 on Arm machine had an all-zero flash and its CPU spun at the
exception vector ("Guest has not initialized the display (yet)"). An
`ENXIO` on a file with `UF_COMPRESSED` now reports no information
(`-ENOTSUP`), which block status reads as data. **Test:**
`compressed-file` in `scripts/test.sh` (`qemu-img map` of a compressed
copy); by hand, `xp /4x 0` over QMP on a `virt` board with the installed
app's `2ksbox-aarch64-code.fd` shows `0x14000400`, not zeros (2026-10-18).
**Drop:** upstream handles compressed files in `find_allocation()`.

### 096-host-refresh-rate
(Numbered 95 on the M25 branch until main's 95 came in, 2026-10-19.)
The rate the front end gives its guests' vertical blank, beside patch
90's host blank (track M25): `qemu_host_set_refresh_mhz()`, which the
embed library's `qemu_embed_set_refresh_rate` (API v15) also calls, and
`qemu_host_refresh_mhz()`, which `d3dpt-vga` returns from its `HOST_MHZ`
register (register set v11). The WDDM driver advertises its modes at that
rate (72 Hz on a 144 Hz screen) where they all said 60 while the device's
blank followed the host's. virtio-gpu has it already, in the EDID from the
console's UI info; `d3dpt-vga` takes no UI info, because a console that
does is one whose guest follows the window's size (the player's
`display_follows_window`). **Test:** the M25 test machine
(`D:\vms\win11-test`): the driver's `refresh` log line and d3dgame11's
`-trace` intervals. **Drop:** with patch 90.

### 097-virt-small-highmem-mmio
The `virt` board's high PCIe window on a host with a small IPA (track
M25). An M1 gives an HVF guest 36 bits (64 GiB, `kern.hv.ipa_size`), and
two rules dropped the window there: the high regions never start below
256 GiB (the legacy layout), and the window is 512 GiB aligned to its
size. The 256 GiB floor now applies only where the PA space reaches it
(else the high regions follow the memory, as past 255 GiB of RAM), and
`highmem-mmio-size` may be set below its default, down to 256 MiB. A
host with 40 bits or more keeps its layout; on the Air every Arm machine
gets the high ECAM (0x1_5000_0000 with 4 GiB of RAM) where it had the
low one. Windows 11 on Arm machines ask for 16 GiB, for d3dpt-vga's
512 MiB frame buffer as a 64-bit BAR (`bar64`), which the 32-bit window
cannot hold. **Test:** `info mtree` on the Air shows `pcie-mmio-high` at
0x4_0000_0000 with `highmem-mmio-size=16G` (none without the patch), and
the user's Windows 11 on Arm machine boots on it with the BAR on the bus
(EDK2 maps AHCI; with a 32-bit 512 MiB BAR it lost it). **Drop:**
upstream places the high regions for a small IPA.

### 098-hvf-log-host-pages
HVF's dirty-log callbacks (`log_start`, `log_stop`, `log_clear`) protect
a section's range with `hv_vm_protect()`, which takes only whole host
pages, 16 KiB on Apple Silicon, and asserted on a section that started
inside one (track M25): d3dpt-vga clears the dirty bits of its scanout
window, at a 4 KiB-aligned VRAM offset (0x565000), and Windows 11 on Arm
on our WDDM driver aborted the player as DWM's first present moved the
scanout there. The range now grows to whole host pages, clamped to the
section's memory region (shrunk at the region's own unaligned edges),
so a protected page's write fault is always one the region's dirty log
takes (`hvf.c` marks it dirty and lifts the protection); an extra page
is reported dirty once. Applies after patch 82, the other `hvf-all.c`
one. **Test:** the user's Windows 11 on Arm machine on our adapter.
**Drop:** upstream aligns dirty-log ranges to the host page.

### 099-whpx-dirty-log
WHPX keeps a real dirty log (2026-10-23). Its `log_sync` marked the
whole section dirty at every call, so a display device under WHPX found
its whole scanout changed at every refresh and redrew, copied and
uploaded all of it: on the PC the d3dpt-vga desktop of Windows 11 grew
choppier with the window (the user: already at 2560x1440 on a 4K
screen; KVM and HVF, which track pages, stayed smooth). A RAM section
with a dirty log (VGA's VRAM) is now mapped with
`WHvMapGpaRangeFlagTrackDirtyPages`, `log_start` / `log_stop` map it
again with or without the flag, and `log_sync` takes the pages the guest
wrote from `WHvQueryGpaRangeDirtyBitmap` (which clears them). A
hypervisor without the call, or an unaligned section, keeps the old
whole-section answer; `WHPX_DIRTY_TRACK=0` in the environment is the
A/B. Since 2026-11-27 (track M25) a region may name one range its
accelerator leaves untracked and reports always dirty
(`MemoryRegion`'s `dirty_track_skip_offset` / `_size`, a field this
patch adds to `memory.h`): d3dpt-vga's command window, which no display
scans and into which the host appends megabytes of records a frame;
tracked, each host write there cost the hypervisor's tracking (an
append ~0.4 ms, ~0.16 ms with `WHPX_DIRTY_TRACK=0`). Applies after patch
89, the other `whpx-common.c` one. **Test:**
`dwm-pace.ps1` (`guest-tools/viogpudo/`) on x64 Windows 11 on our
adapter at 3840x2160 under WHPX: DwmFlush p95 18.3 ms and the animation's
flips at the rate 1920x1080 gives (~27/s), against p95 26 ms, a 108 ms
stall and ~17 flips/s with `WHPX_DIRTY_TRACK=0` and `full-frames=on`.
**Drop:** upstream WHPX tracks dirty pages.

### 100-virt-virtio-vga
The aarch64 `virt` board gets `virtio-vga` (`imply VIRTIO_VGA`, as the
PC, PPC and RISC-V boards have it; track M20, 2026-10-23): virtio-gpu
with QEMU's VGA core, whose linear frame buffer the firmware draws on
(EDK2 patch 05, QemuVideoDxe) and Windows' Basic Display inherits, while
viogpudo drives the virtio half. Windows 11 on Arm machines then have one
screen, with no ramfb beside a `virtio-gpu-pci` for the firmware and
setup. The device needs nothing x86 on the board: its VGA registers are
in its MMIO BAR. **Test:** `qemu-system-aarch64 -device help` lists `virtio-vga`; the user's Windows 11 on Arm machine on the Air (a copy) on
it alone: the firmware, Windows and viogpudo at the window's size; setup
from the Arm ISO (`win11-boot-prompt`). **Drop:** upstream's `virt`
implies `VIRTIO_VGA`.

### 101-scanout-ring
The scanout ring's registry (track M26, 2026-10-23): `qemu_scanout_ring_register()`
/ `qemu_scanout_ring()` in `ui/console.c`, ops through which a display
device whose frames are rendered on the host's GPU (d3dpt-vga's Direct3D
executor) asks the front end for images on that GPU (`alloc`) and shows
one by number (`show`), so a flip's frame never leaves the GPU; `held`
(2026-10-24, embed API v18) names the slots the front end may still be
sampling, which the device's next frame skips. The embed
library registers them (embed API v17; the handles are shared Direct3D 12
resources on Windows, `MTLHeap`s on macOS); a plain qemu-system registers
none and devices keep their surfaces. Also `qemu_console_pixels_wanted()`,
true during the device update a screendump schedules, so a device showing
a slot reads its frame back onto the surface first. Applies after patch
096, the other `ui/console.c` one. **Test:** x64 Windows 11 on our adapter
under WHPX at 3840x2160: `flips show their ring slot (zero-copy)` in the
log, every present a slot, `screendump` of `d3dpt0` current. **Drop:**
never upstream; the ops are the embed library's contract.

### 102-win32-hires-wait
**XP's clock ran at 69 % of real time on a Windows host under a 1 kHz
multimedia timer** (73 % under WHPX), 2026-11-29: 3DMark 2001's demo had
its music ahead of its picture, and an animation timed by `timeGetTime`
stuttered. `util/main-loop.c`'s Windows wait took whole milliseconds,
rounded up, so a timer due in 0.3 ms ran 1-2 ms late, and two PIT ticks
fell due in one wakeup, raised back to back. XP's `halaacpi` is an APIC
HAL: its local APIC (QEMU's under TCG, Hyper-V's under WHPX's kernel
irqchip) takes the two edges as one interrupt, and patch 65 recovers
ticks only at the 8259, which that HAL masks. DirectSound's play cursor
kept real time, so the sound ran ahead. Windows 98 counts its ticks at
the 8259 and was unaffected. The wait now also waits on a high-resolution
waitable timer (Windows 10 1803 and later) set to the timeout, and g_poll
waits for ever on the handles; where the timer cannot be made, the wait
is upstream's. After it, 98.9 % under TCG and 99.9 % under WHPX.
**Switch:** `QEMU_HIRES_WAIT=0` in the environment. **Test:** the
`xp-clock` check (`tools/xp-clock-test.sh`, `TESTS\DSCLOCK.EXE`).
**Drop:** when upstream's Windows main loop waits in finer units than a
millisecond. A Mac host has no `ppoll` either and rounds its waits the
same way: patch 103.

### 103-darwin-hires-wait
**The same on a Mac host** (2026-11-29, user: 3DMark 2001's sound still
ahead of its picture on the Air after patch 102). macOS has no `ppoll`,
so `qemu_poll_ns` waits through `g_poll` in whole milliseconds, rounded
up (a timer due in 0.3 ms ran ~0.8 ms late), and XP's clock under a 1 kHz
timer ran at 75.7 % of its performance counter on the M1 Air under TCG
(63.1 % in a second run), the play cursor at real time. The POSIX
`os_host_main_loop_wait` now also waits on a kqueue, itself in the poll
set, whose one-shot `EVFILT_TIMER` is the timeout in nanoseconds with
`NOTE_CRITICAL` (no coalescing), and poll waits for ever; the timer is
deleted after every wait, fired or not. Measured alone it ends a wait
~55 µs late at any length, the millisecond poll 130-940 µs. After it,
100.0 %. Darwin only (`CONFIG_DARWIN`); Linux has `ppoll`. **Switch:**
`QEMU_HIRES_WAIT=0` in the environment. **Test:** the `xp-clock` check
(on a Mac it needs Homebrew's `mtools`, a build tool). **Drop:** when
upstream's POSIX main loop waits in finer units than a millisecond
without `ppoll`.

### 104-atapi-disc-async-read
A host drive's sectors (`hostcd:`, track M5h, doc 17 §9) are read off
the main loop. Patch 51's model reads were synchronous, and on a real
drive one waits out a seek (2.7 s when a USB drive spins up from audio to
data speed), which froze the whole machine whenever a game loaded data.
For a disc `libdisc_is_host_drive` names, READ(10) and READ CD, PIO and
DMA, read on the thread pool into the request's own buffer with its own
reference to the disc (`libdisc_ref`: the disc can be swapped meanwhile);
the completion carries on on the main loop, and a reset in between
(`atapi_disc_pending` cleared) drops it. READ(10) and PLAY AUDIO check the
first sector with `libdisc_sector_kind`, from the layout, not
`libdisc_sector_info`, which reads it. Images keep the synchronous path.
`LIBDISC_DRIVE_SYNC=1` is the A/B. **Test:** XP copying the Moto Racer CD
from the drive with QMP answered every 100 ms (the longest reply 3 ms,
against 2.0 s with `LIBDISC_DRIVE_SYNC=1`); the `hostcd` check (SeaBIOS'
probe through the async PIO path). **Drop:** never; with patch 51.

### 105-x87-slow-unwind
Patch 06's slow blocks are emitted after the TB's last `insn_start`, so a
fault inside one unwound to the TB's last instruction and the guest
resumed there, skipping every instruction between. It takes a slow
`fst`/`fist` m (an x80 that is no double, as after `fyl2x`) storing to a
page that is not present: Windows 98 maps pages on first touch, and Age
of Mythology: The Titans returned through `fstps m32; add $4,%esp; ret`
with ESP 4 short (a jump to 1001.0f, doc 13 "Slow blocks"). A block now
records its TB and its instruction's eip and `cc_op` in
`env->x87s_unwind_*` once its shadows are written back and clears them
before its exit; `x86_restore_state_to_opc()` takes the record when the
TB matches, and `x86_cpu_exec_enter` clears a stale one. SSE slow blocks
(patch 11) call no helper that raises and touch no memory, so they
record nothing. **Switch:** `x87-fast` (no slow blocks without it).
**Test:** the `x87-slow-unwind` check (`tools/x87-slow-unwind.asm`, which
fails without this patch). **Drop:** with 06.

### 106-expand-down-limits
TCG checks no segment limit, and Windows 9x protects the null page with
one: a Win32 program's DS, ES and SS are expand-down 32-bit segments
with base 0 and limit 0xffff, so offsets 0 to 0xffff fault, while page 0
stays mapped user-writable underneath (the real-mode interrupt table).
Under TCG a null access went through. SecuROM 4 starts its decryption
with `movb $0,(0)` and single-steps the loop from its access violation
handler; with no fault, Master of Olympus: Zeus waited for ever before
any window on Windows 98 (and, by the user's account, Diablo II). XP
protects the null page with paging and was never affected. A prefetch
or hint NOP (the decoder's `nop` operand: memory named, never accessed)
is never checked, as the hardware never faults one (2026-12-16). 3DMark 99's demo, at its second logo,
prefetches through a null pointer in its Pentium III code; the #GP went
to its own handler and the whole UI stopped, on Windows and Mac hosts
alike; the same fix ended the seamless mouse stopping after
`TESTS\D3DGAME8.EXE` until a guest reboot (both by the user's hand test,
2026-12-16). `cpu_x86_load_seg_cache()` keeps which of ES, SS and DS hold such a
segment in `env->seg_expdown` (refreshed at `cpu_exec` entry, for state
from a snapshot), and that is part of the TB key in `cs_base`'s upper
half (an i386 guest's CS base is 32 bits; patch 20's inline lookup ORs
it in from env). The translator checks only those segments: in
`gen_lea_v_seg_dest`, offset <= limit branches to an out-of-line slow
block that raises #GP(0) (#SS(0) for SS) through `helper_expdown_fault`,
unwound by patch 105's record; a TB with its slow blocks nearly full
checks inline. A segment load in a TB with checks ends it. Code without
expand-down segments (XP, every other guest) translates as before.
**Switch:** `expand-down-limits`. **Test:** the `expdown-limit` check
(`tools/expdown-limit.asm`; the switch off is its control);
`TESTS\NULLPAGE.EXE` on a Windows 98 guest. **Drop:** upstream checks
segment limits.

### 107-atapi-mode-select-6
MODE SELECT(6), and a 2352-byte block for READ(10)/(12). ATAPI needs
only MODE SELECT(10), and XP's ATAPI driver turns a 6-byte one into it,
but Windows 98 passes the 6-byte command to the drive unchanged, and the
drives of the time took it. SecuROM's Windows 9x probe of a second drive
sends one with a block descriptor asking for 2352-byte blocks, reads a
sector with READ(10), and sets 2048 back; refused as an invalid opcode,
it left the drive. The 6-byte command now takes the same parameter list
behind a 4-byte header (`atapi_mode6`), and a block descriptor's length
of 2048 or 2352 becomes READ(10)/(12)'s block (`atapi_block_len`): at
2352 they return whole sectors, through the disc model's READ CD 0xF8
path. A reset or a disc change sets 2048 back; other lengths are logged
and not taken. **Test:** the `atapi-guest` battery's MODE SELECT(6)
cases (the raw READ(10) compared with READ CD's). **Drop:** with 51.

### 108-file-posix-lockless-fs
A file on a filesystem that refuses byte-range locks opens unlocked
under `locking=auto` instead of failing. A Flatpak without
`--filesystem=host` reaches what the portal's file chooser handed it
through the XDG document portal's FUSE mount
(`$XDG_RUNTIME_DIR/doc/<id>/...`), which answers `F_OFD_GETLK` with EIO,
so every `-drive`, `qemu-img` and QMP medium change on such a file
failed with "Failed to get \"consistent read\" lock". `raw_open_common`
tests one lock byte when `locking=auto` and, on EIO, ENOLCK, EOPNOTSUPP
or ENOSYS, warns once and sets `use_lock` off for that file;
`raw_co_create` (`qemu-img create`) skips its locks the same way. A
filesystem that does locks is unchanged, and `locking=on` still insists.
The launcher already refuses a second start of a running machine, which
is what the lock guarded. **Test:** `qemu-img info`, `snapshot -c` and
`create` on a `flatpak document-export`ed file (EIO with `locking=on`,
a warning and success without), and a second open of a locally held
image still refused; the Flatpak's machines on portal paths
(`docs/development.md` "Flatpak"). **Drop:** when the document portal
answers lock tests.

### 109-pit-fast-irq0
**Above 3 kHz the guest gets every tick of the PIT**, and the PIT can say
when each was due. Patch 65 pays back at most one owed tick per regular
one, which halved an 8 kHz clock on a Windows host whose main loop wakes
once per several ticks: sampled sound driven by the timer interrupt ran at
half speed. At such a rate (`pit_is_fast`; Windows 9x stops at 1 kHz) each
acknowledge raises the next owed edge at once, and the debt is capped at a
twentieth of a second. `pit_irq0_due()` gives the due time of the tick
being served, for patch 110. Applies on top of 65. **Switch:** 65's
`-global isa-pit.reinject=off` turns both off. **Test:** the `midi-guest`
check's `spk3` (without it the note is lost). **Drop:** with 65.

### 110-pcspk-libsynth
**The PC speaker plays samples and the data bit, not only tones**
(doc 20 §5.4). With libsynth in the build, every write to PIT channel 2
(`pit_watch_speaker`) and to port 0x61 goes to libsynth's speaker engine
with the guest's clock; upstream's model asks once per audio callback for
a mode 3 square wave. While channel 0 runs a sample player's rate a write
is dated by its tick (patch 109). A PIT in KVM's irqchip is polled: tones
only. The voice runs from power-on. The device also resets now (a reset during a beep used to leave it
beeping). No new vmstate. Without libsynth the upstream code is compiled.
Silent unless `-machine pcspk-audiodev=<id>`. **Test:** `music` (a tone
from the monitor), `midi-guest` (`spk1`–`spk4`, SPKTEST.COM in a DOS
guest), `spk-player` and `spk-player-dos` (the same in the player),
`libsynth` (the engine alone). **Drop:** upstream models the
speaker by its edges.

### 111-atapi-swap-under-read
**A disc swapped while the guest uses the drive no longer costs it the
drive** (doc 17 §5.3). Two faults, both until a reset. A DMA read of a
libdisc medium is dropped at its next chunk when `atapi_disc_read` is
clear, as after a bus reset, and patch 51's medium change cleared it too:
the drive stayed BUSY. The change now sets `atapi_disc_gone`, and the
read ends with NOT READY, MEDIUM NOT PRESENT (by PIO too). And upstream
failed every command after a reported UNIT ATTENTION until REQUEST SENSE;
by SCSI-2 7.9 another command clears it and runs. UDVD2, FreeDOS's CD
driver, sends none, so one swap of any image lost it the drive.
**Test:** `cd-swap`, `cd-swap-dos`. **Drop:** the first half with 51; the
second when upstream clears the condition.

## Dropped in M21

Patches the move to QEMU 11.1 (track M21) retired. The files are gone;
`git log -- patches/qemu/<name>.patch` has them.

| Patch | Why it went |
|---|---|
| 01-upstream-i386-lss-tb-exit-fix | upstream since 10.1 (`0f1d6606c2`) |
| 02-3dfx-sdl-optional | folded into the qemu-3dfx port, which has no SDL2 requirement |
| 07-upstream-x87-helper-fixes | upstream since 11.0 and 11.1.1 (`cf10af6c70`, `1621cc4971`); its hunk on patch 06's inline compare moved into 06 |
| 08-upstream-i386-decoder-fixes | all seven fixes upstream by 11.1.1 |
| 09-upstream-i386-rep-string | upstream since 10.0; its `x87-shadow.c.inc` hunk moved into 06 |
| 21-pinned-regs | not ported (user decision, 2026-10-01): off and unoffered, and 10.1's TCG backend rewrite made the port a rewrite; doc 18 keeps the design |
| 46-darwin-strchrnul | upstream since 10.1 (`a5b30be534`); confirmed on the Air at the macOS 12 floor (no `HAVE_STRCHRNUL`) |
| 68-windows-clang | upstream since 10.0 (`8f5a4cfc7e` removed `gcc_struct`); confirmed by the native MSYS2 build |
| 69-mkvenv-file-uri | upstream since 11.0 (`587f4a1805`); confirmed by the native MSYS2 build |
| 74-no-glidept | folded into the qemu-3dfx port, which carries only the OpenGL half (`hw/3dfx` is overlaid for `sign_commit`, never built) |
