# Third-party notices (initial inventory)

This is a focused attribution inventory, not a complete dependency or license audit. A release must retain the applicable license texts and copyright notices from the actual resolved source packages, including transitive dependencies. Cargo.lock fixes versions and checksums; it does not contain all license terms.

## GPUI / native input example

The desktop manifest uses `gpui = 0.2.2`; the native text-input / IME approach in `crates/mewzich-desktop/src/input.rs` is adapted from the official GPUI `examples/input.rs`, as its source header records. Attribution: Zed Industries and the relevant GPUI contributors. The workspace patches that package to GPUI Fusion revision `343388927459765a6b91b33f4e01b792150aaf18` (`https://github.com/cradiy/gpui-fusion`). This fork retains the GPUI Apache-2.0 license and provides same-window backdrop capture/effect APIs used by the liquid-glass surface. The project's `liquid_glass.wgsl` material is newly authored and does not copy the fork's `gpui_effects` shader sources. Preserve upstream Apache-2.0 notices and license text when redistributing covered material. Local styling and application integration are maintained here.

## Glass-effect design reference

The optical treatment in `crates/mewzich-desktop/src/liquid_glass.wgsl` was independently implemented for GPUI, using `egui-prismglass` 0.4.1 by Kayo Santos (MIT) as a design reference for convex-bezel refraction, edge-localized colour dispersion, and opposing rim highlights. No `egui-prismglass` source code or assets are copied, and the crate is not a dependency. The reference library's license is available at `https://github.com/kayoinreality/egui-prismglass/blob/v0.4.1/LICENSE`.

## rodio

The desktop manifest pins `rodio = 0.20.1` (RustAudio project, `https://github.com/RustAudio/rodio`). The expected upstream package license expression is `MIT OR Apache-2.0`; use the license expression and texts shipped in the **actual resolved 0.20.1 package** as authority, and retain the chosen license and required notices. This maintenance pass found the local registry index but no downloaded rodio source/archive to confirm its full license metadata or texts, so that release verification remains open. No claim is made that all audio codecs or transitive dependencies share those terms.

## Architecture references and third-party decoders

`ultra-bar` and `ultra-bar-plugins` informed architectural choices only. No overall LICENSE was identified in the supplied reference context; this is not permission to copy their implementations. Resource control, packaging, and workflow glue here are independently written. Existing user changes in reference repositories are outside this maintenance scope.

No foobar implementation or binary is licensed for inclusion merely by naming an interface. Before adding any third-party decoder, review its repository/file licenses, attribution, codec patents where applicable, redistribution conditions and any separately licensed SDK. Prefer independent implementation against documented interfaces when copying is not authorized. This file is not legal clearance for an unreviewed dependency or binary.
