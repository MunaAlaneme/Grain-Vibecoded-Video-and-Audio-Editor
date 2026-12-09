//! Incremental GPUI frontend scaffold for Grain.
//!
//! This is a starting point for migrating the UI engine from egui to GPUI.
//! It does NOT replace the existing egui UI yet. The existing egui app remains
//! the default, working frontend while GPUI views are ported incrementally.

#[cfg(feature = "gpui-ui")]
pub fn launch_gpui_shell() {
    // Minimal GPUI shell placeholder. Real migration will move panels/views here.
    // Kept behind feature so default egui builds are unaffected.
    eprintln!("GPUI UI scaffold is enabled. Incremental migration in progress (egui remains default).");
}

#[cfg(not(feature = "gpui-ui"))]
pub fn launch_gpui_shell() {
    eprintln!("GPUI UI scaffold not enabled. Build with --features gpui-ui (experimental). Default UI is egui.");
}
