# TrackPaint patches

Upstream: egui-winit 0.36.1, https://github.com/emilk/egui/tree/0.36.1/crates/egui-winit.

`src/lib.rs` accepts the vendored winit `WindowEvent::Tablet` variant. The shell owns
tablet capture and injects UI events only for UI-owned contacts, so egui-winit must not
also translate native tablet samples into mouse/touch events. Event debug naming includes
the variant. It likewise ignores the vendored `WindowEvent::PointerPressure` metadata (not
consumed, no repaint), which the shell applies before egui. No other upstream behavior is
changed.

`Cargo.toml` requires `accesskit_winit` 0.33.2 instead of 0.32. 0.33 has the same public API
and adds the native iOS backend (`accesskit_ios`); with 0.32 the iOS build linked AccessKit's null
adapter, so egui's tree never reached UIAccessibility (VoiceOver, XCUITest queries).

The upstream MIT and Apache-2.0 license texts are included here because the registry
archive's relative workspace license paths did not include the files themselves.
