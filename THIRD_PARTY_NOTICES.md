# Third-party notices (initial inventory)

This is a focused attribution inventory, not a complete dependency or license audit. A release must retain the applicable license texts and copyright notices from the actual resolved source packages, including transitive dependencies. Cargo.lock fixes versions and checksums; it does not contain all license terms.

## GPUI / native input example

The desktop manifest uses `gpui = 0.2.2`; the native text-input / IME approach in `crates/mewzich-desktop/src/input.rs` is adapted from the official GPUI `examples/input.rs`, as its source header records. Attribution: Zed Industries and the relevant GPUI contributors. GPUI Fusion revision `343388927459765a6b91b33f4e01b792150aaf18` (`https://github.com/cradiy/gpui-fusion`) is vendored at `vendor/gpui-fusion` under its Apache-2.0 license, with upstream license notices retained. On Windows MewZich selects the fork's existing D3D11 DirectComposition renderer (via `GPUI_FORCE_DIRECTX_RENDERER`), because WGPU's HWND surface advertises opaque-only alpha, and applies DWM blur-behind, a rounded window region and resize hit-testing in the project-authored `window_chrome.rs`. The older project-authored `liquid_glass.wgsl` is no longer referenced. Local patches to the vendored `gpui_windows` D3D11 renderer (`directx_renderer.rs`, marked in comments): raw instance views are re-uploaded at offset zero because D3D11 raw views require 16-byte aligned offsets, and the main/path-sprite blend states use "over" alpha (`INV_SRC_ALPHA`) so translucent fills are not darkened on the transparent DirectComposition target.

## Icons

UI icons come from the fork's `gpui_icons` crate (MIT, cradiy), which embeds Lucide SVGs under the ISC license; see `vendor/gpui-fusion/crates/gpui_icons/assets/lucide/LICENSE`. The MewZich cat logo in `crates/mewzich-desktop/assets/` is the project's own artwork. Preserve upstream Apache-2.0 notices and license text when redistributing covered material.

## Glass-effect design reference

The optical treatment in `crates/mewzich-desktop/src/liquid_glass.wgsl` was independently implemented for GPUI, using `egui-prismglass` 0.4.1 by Kayo Santos (MIT) as a design reference for convex-bezel refraction, edge-localized colour dispersion, and opposing rim highlights. No `egui-prismglass` source code or assets are copied, and the crate is not a dependency. The reference library's license is available at `https://github.com/kayoinreality/egui-prismglass/blob/v0.4.1/LICENSE`.

## rodio

The desktop manifest pins `rodio = 0.20.1` (RustAudio project, `https://github.com/RustAudio/rodio`). The expected upstream package license expression is `MIT OR Apache-2.0`; use the license expression and texts shipped in the **actual resolved 0.20.1 package** as authority, and retain the chosen license and required notices. This maintenance pass found the local registry index but no downloaded rodio source/archive to confirm its full license metadata or texts, so that release verification remains open. No claim is made that all audio codecs or transitive dependencies share those terms.

## Architecture references and third-party decoders

`ultra-bar` and `ultra-bar-plugins` informed architectural choices only. No overall LICENSE was identified in the supplied reference context; this is not permission to copy their implementations. Resource control, packaging, and workflow glue here are independently written. Existing user changes in reference repositories are outside this maintenance scope.

No foobar implementation or binary is licensed for inclusion merely by naming an interface. Before adding any third-party decoder, review its repository/file licenses, attribution, codec patents where applicable, redistribution conditions and any separately licensed SDK. Prefer independent implementation against documented interfaces when copying is not authorized. This file is not legal clearance for an unreviewed dependency or binary.

## Windows installer

The Windows installer is built with Inno Setup 6 (Copyright (C) 1997-2026 Jordan Russell; portions Copyright (C) 2000-2026 Martijn Laan; https://jrsoftware.org/). `installer/languages/ChineseSimplified.isl` is the unmodified Simplified Chinese translation from https://github.com/jrsoftware/issrc (`Files/Languages/ChineseSimplified.isl`, git blob `30d997321197c7c96d8e111e9ddd6c0ca8da5f09`), redistributed under the Inno Setup license with its maintainer header retained. `installer/mewzich.iss` is project-authored.
