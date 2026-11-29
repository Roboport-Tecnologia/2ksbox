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
