# Maintenance boundaries

- Preserve user changes. References `../ultra-bar` and `../ultra-bar-plugins` are read-only architectural references; no implementation copying without an applicable license.
- Local default: `pwsh -File ./dev.ps1` (Validate). Use `-Action CheckCore` for four std-only tests. Full Check/Test/Build/Run require explicit authorization; never silently fall back to unrestricted execution.
- Keep Windows Job Object defaults CPU20%, 2 logical processors, tree commit memory2048MiB, BelowNormal; Cargo jobs1 and incremental0. Limits may make a build fail.
- Scratch outputs belong to PI_SCRATCH_DIR or system temp, never the source tree. No full dependency compilation as a maintenance check unless explicitly requested.
- `node scripts/check.mjs` checks formatting, metadata, JS syntax, common secret patterns, external plugin JSON and four isolated modules. Do not describe it as a full Rust type check.
- Never log user keys, authorization headers, raw authenticated URLs/responses, private keys or tokens. Secret scanner diagnostics may contain filenames only.
- Plugins are independent declarative packages; no embedded plugin source in application releases, cross-repository dispatch, Pages, or extra PAT.
- Release must include adjacent mewzich and mewzich-codec-host, real workspace-aligned versions and SHA256. No placeholder mobile packages. macOS apps are unsigned/unnotarized until explicitly implemented and tested.
- Before any third-party/foobar code reuse, review licenses and SDK terms; prefer independent protocol implementations. Keep attribution in THIRD_PARTY_NOTICES.md; do not claim comprehensive audit without evidence.
- Do not commit/push or trigger CI/Release without explicit user instruction.
