# Nabi View changes to egui-wgpu 0.38.1

Upstream release: https://crates.io/crates/egui-wgpu/0.38.1
Upstream source: https://github.com/emilk/egui/tree/4c9460b644b27168d16fdadf646f4390aab2250f/crates/egui-wgpu
Crate SHA-256: `e82e660b4546ed85f3130a3aed566861d59fa3b01ed2dc61c42b63224c64088e`.
Original MIT OR Apache-2.0 licenses and release metadata are retained.

On 2026-12-17 the native renderer was adapted to [wgpu 31.0.1](https://crates.io/crates/wgpu/31.0.1).
Texture binding dimensions are inferred from the texture and layer count.
The upstream clear shader and Windows DirectComposition module are embedded
in `src/renderer.rs` and `src/winit.rs` respectively.

Prefer RGBA16Float only when the surface advertises extended-linear sRGB for
that format. Set `wgpu::SurfaceColorSpace` explicitly. wgpu configures the Apple
Metal layer's EDR flag and color space. The guarded setter and nested
CALayer/CAMetalLayer regression remain to preserve the startup-crash test.

Expose `WgpuConfiguration::prefer_hdr` (default true) so hosts can opt out of
whole-window HDR composition before creating the surface. Nabi View's Android
and iOS hosts disable it: ordinary mobile UI and photos retain SDR composition,
and HDR sources use the application's existing SDR tone mapping. Desktop hosts
retain the capability-gated HDR path. This does not override system brightness.

Keep a weak native-window reference for per-window Apple EDR headroom queries,
including iOS UIWindowScene screens. Add an output-white-scale uniform, select
linear shader output for FP16 surfaces, and disable eight-bit dithering there.

The upstream shader samples ordinary textures as gamma-encoded pixels.
Add register_native_linear_texture and a texture flag so application-owned
linear FP16 HDR samples retain their transfer function. Other texture APIs keep
their upstream gamma semantics, including predictable texture filtering.
Transfer functions unpremultiply and then premultiply alpha so translucent SDR
textures, HDR pixels, and vertex fade retain correct brightness on linear output.

Support eight-byte FP16 capture rows and convert them into the existing SDR
screenshot representation, converting linear premultiplied alpha into the current
gamma-premultiplied Color32 representation. Native float pixel ownership, bounded row uploads,
display-specific tone mapping, and SDR fallback remain application code.

Validation and technical investigation records are kept in private ai records.

On macOS, defer surface reconfiguration for window-size and resize-state changes
until the next paint. AppKit can report several such events together; the paint
applies their final size and presentation mode once, avoiding redundant GPU-idle
waits. Keep transaction presentation and the extra drawable during live resize.
Other platforms retain the upstream immediate size-reconfiguration path.

Use the owning viewport's weak Window reference to check AppKit inLiveResize
before enabling the macOS resize workaround. Programmatic fullscreen resizing
does not switch the Metal drawable count or transaction presentation. Preserve
the reference on surface recovery; unsafe window handles and unavailable or
off-main-thread queries retain the caller's resize heuristic. End notifications
always clear the workaround. See Apple's [inLiveResize](https://developer.apple.com/documentation/appkit/nswindow/inliveresize)
and [presentsWithTransaction](https://developer.apple.com/documentation/quartzcore/cametallayer/presentswithtransaction).
