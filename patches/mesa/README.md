# Mesa patch queue (KosmicKrisp)

KosmicKrisp, Mesa's Vulkan driver on Metal, is the Vulkan the Direct3D
executor runs DXVK on on a Mac (doc 14, ADR-019). We build it ourselves
since 2026-11-29 (user decision): `scripts/build-kosmickrisp.sh` (the
`kosmickrisp` stage of `scripts/build.sh`) fetches the pinned Mesa
release tarball (checksum in the script), applies these patches in
filename order and builds the driver into `build/kosmickrisp/out`, which
a checkout's player, launcher and `scripts/test.sh` use ahead of the
LunarG SDK's, and `scripts/package-macos.sh` puts in the app. The SDK
still supplies the Vulkan loader.

Patches are `git diff` output against Mesa's tree (`a/` `b/` prefixes,
applied with `patch -p1`). A changed set unpacks the tarball again and
rebuilds. To make one: unpack the tarball beside the build
(`build/kosmickrisp/src/mesa-<version>` is the patched tree), edit a copy,
and `git diff --no-index` the two files; check it applies to a fresh
unpack (`scripts/build-kosmickrisp.sh --clean`).

Each patch should go upstream (https://gitlab.freedesktop.org/mesa/mesa);
the column says where it stands. **Mesa's rules for that bind us**
(`docs/submittingpatches.rst`, "Expectations on contributors"): no
autonomously acting tool may submit a contribution or touch an issue or
merge request, so the user opens it, from a personal fork; the commit
message, any code comment and every GitLab comment are the submitter's
own words, never an assistant's (it may do the research, the search for
an existing report, the testing); AI involvement is disclosed with an
`Assisted-by: LLM` trailer (`Generated-by: LLM` when nearly all the code
was), never `Co-authored-by`, and no model is named. Before sending:
search issues and merge requests for the same bug, run `meson test` on
Mesa main with the change, prefix the title with the component
(`nir/lower_blend:`), keep lines under 75 characters, use `Closes:` with
an issue's full URL (not `Fixes:`, which names the commit that
introduced a bug), and tick "Allow commits from members who can merge".

| Patch | What / why | Upstream / drop when |
|---|---|---|
| `01-nir-lower-blend-dual-src-vec4` | `nir_lower_blend`'s `consume_dual_stores` pads the dual-source colour to a vec4 (zeros), as the first colour already is (`nir_pad_vector` in `nir_lower_blend_instr`). A Direct3D shader that writes only `.xyz` of `SV_Target1` left a vec3, and a blend factor reading its alpha made `mov %v.w` on it: invalid NIR. A debug Mesa stops at `nir_validate` (`src->swizzle[i] < num_components`, after `nir_lower_blend` in `kk_shader.c`); the release build corrupted memory and faulted in `nir_opt_dce` (`dce_cf_list`) on DXVK's CS thread, a fault retried forever, so the player spun at 100% and the guest froze. Unigine Heaven in Direct3D 11 on Windows 11 on Arm froze at its loading screen at the 99th pipeline every run (track M25, "KosmicKrisp's dual-source blend", 2026-11-29) | not reported (searched 2026-11-29: issue 15344, per-component stores, issue 16886, SSA dominance, and MR 46829, KosmicKrisp vectorizing outputs before the pass, are near but leave a vec3 dual colour as it is); Mesa main at `681b4df` still has it; the user sends it. Drop when a release we pin carries a fix |
| `02-kk-unroll-fans-on-cpu` | A direct, non-indexed triangle fan (one draw, no tessellation) is unrolled on the CPU: `kk_unroll_fan_on_cpu` in `kk_cmd_draw.c` writes its triangle list's indices into the command buffer's upload pool, in `poly_vertex_id_for_tri_class`'s order, and draws an indexed list with `vertexOffset` = `firstVertex`. Metal has no fans, and upstream unrolls every one with a compute dispatch; since `0126f4388a5` ("kk: One MTL4CommandBuffer per VkCommandBuffer", MR !43697, 2026-09-10) compute mid rendering ends the render pass and starts it again, storing and reloading the attachments. Vice City on Windows 98 (the opening cutscene, the M1 Air) ran at ~11 frames/s on 26.3.1, which 1.3.0 shipped, against 31 on the SDK's KosmicKrisp (bisected 2026-12-16 to that commit; its unrolls are mostly patch 03's, a few hundred fans a second are this one's). 1.3.1 reverted the commit and the two on it instead, which brought back a Metal command buffer per render pass, each holding its storage until the GPU finished the Vulkan one: Windows 11 on Arm's "add a user" dialog (WebView2, a render pass per small copy) grew the player past 31 GB of GPU mappings and Metal aborted (`IOGPUMetalCommandBufferStorageAllocResourceAtIndex`, 2026-12-18); the SDK's 26.3.0-devel, the same model, peaked at 18 GB. The repro (https://github.com/davidrios/kosmickrisp-fan-repro, 600 small draws a frame): fans 134.7 ms a frame on 26.3.1, 9.2 with the revert, 0.6 with this; frames read back byte-identical to the GPU unroll's. Indexed, indirect and multi-draw fans keep the GPU unroll (an indexed fan's indices may not be written yet when the command is recorded) | not reported; the user sends it (the rules above). Drop when a release we pin draws a fan without splitting the render pass |
| `03-kk-strip-restart-unreachable` | A strip of 16-bit indices with primitive restart off skips the promotion to 32-bit indices (`requires_unroll_index_promotion`, a compute dispatch that splits the render pass like patch 02's) when index 0xFFFF cannot name a vertex: the vertex shader reads the index only through its attributes (`kk_shader_info.vs.reads_vertex_id`, gathered before the VBO lowering) and 0xFFFF plus the draw's smallest `vertexOffset` is past every per-vertex attribute's clamp (`attrib_clamps`, the last in-bounds element `kk_flush_gfx_state` computed); direct draws only. Metal always restarts a strip at 0xFFFF, Vulkan without restart draws that vertex. Direct3D 9 has no primitive restart, so every indexed strip of a Direct3D 9 game on DXVK took the compute path: Vice City's opening cutscene unrolled ~3,100 draws a second, 9-20 frames/s with patch 02 alone, 29.8-29.9 (the game's cap) with this, every promotion gone (counted 2026-12-19 with a temporary counter in `kk_draw`). The one difference: under robustBufferAccess2 a strip holding an out-of-bounds 0xFFFF drew a zero vertex there and now restarts | not reported; the user sends it. Drop when a release we pin promotes without splitting the render pass |
| `04-kk-release-command-allocators` | A command buffer keeps its Metal command allocator until it is reset or freed (when Vulkan guarantees the GPU is done with it), then releases it; the next begin makes a new one. Upstream handed the allocator back to the pool at the end of recording, never reset, so every allocator kept each chunk it ever allocated and grew with every command buffer that took it: Windows 11 on Arm's "add a user" dialog took the player from ~2 GB to ~6.5 GB of GPU mappings, 70,000-80,000 regions of 64 KiB (`vmmap`; KosmicKrisp's own buffer objects and pipelines were a few hundred), and they never came back. Resetting the allocator for reuse is not safe: a Metal 4 command buffer gives the storage it took back to its allocator at its next begin, and one ended but never committed (no work) still held storage from the reset allocator, so a begin faulted in IOGPU (`returnCommandBufferStorage`) or a later encoder in AGX (`insertIndirectTGOptKernel`) within seconds of Windows 11's boot; one allocator kept per command buffer and reset in place faulted the same way and did not free the memory either. Released, the allocator lives on in the command buffers still holding storage from it. Measured 2026-12-19: the dialog (Add account, the link, five Back / link rounds, the local-user page) at 1.9 GB of GPU memory and ~1,600 regions instead of 6.4 GB and 74,000; Vice City's opening cutscene unchanged at 29.8-30 frames/s; the fan repro's begin a frame +0.3 ms. What still grows is DXVK's memory, 128 / 256 MiB chunks | not reported; the user sends it. Drop when a release we pin resets allocators safely |
