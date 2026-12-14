//! Safe clipboard access for a live winit window.

/// Read text from the native clipboard while the window's display remains alive.
#[expect(
    unsafe_code,
    reason = "egui-winit requires the display handle to outlive its clipboard adapter"
)]
pub fn text(window: &egui_winit::winit::window::Window) -> Option<String> {
    use egui_winit::winit::raw_window_handle::HasDisplayHandle as _;

    let display = window.display_handle().ok()?.as_raw();
    // SAFETY: `window` is borrowed for this call and the clipboard is dropped before it returns.
    unsafe { egui_winit::clipboard::Clipboard::new(Some(display)) }.get()
}
