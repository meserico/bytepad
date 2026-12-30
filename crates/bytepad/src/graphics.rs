#[cfg(windows)]
pub fn configure(options: &mut eframe::NativeOptions) {
    use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};

    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.power_preference = wgpu::PowerPreference::LowPower;
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    setup.instance_descriptor.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    options.wgpu_options.wgpu_setup = WgpuSetup::CreateNew(setup);
}

#[cfg(not(windows))]
pub fn configure(_: &mut eframe::NativeOptions) {}

#[cfg(windows)]
pub fn report(error: &eframe::Error) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("BytePad")
        .set_description(error.to_string())
        .show();
}

#[cfg(not(windows))]
pub fn report(_: &eframe::Error) {}

#[cfg(windows)]
#[derive(Default)]
pub struct NativeWindow(isize);

#[cfg(windows)]
impl NativeWindow {
    pub fn new(creation: &eframe::CreationContext) -> Self {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::{
            Graphics::Gdi::{BLACK_BRUSH, GetStockObject, InvalidateRect},
            UI::WindowsAndMessaging::{GCLP_HBRBACKGROUND, SetClassLongPtrW},
        };

        let Ok(RawWindowHandle::Win32(handle)) = creation.window_handle().map(|h| h.as_raw()) else {
            return Self::default();
        };
        let window = handle.hwnd.get();
        // SAFETY: the handle belongs to the live window that is being created on this thread,
        // and a stock brush is never freed.
        unsafe {
            SetClassLongPtrW(window as _, GCLP_HBRBACKGROUND, GetStockObject(BLACK_BRUSH) as _);
            InvalidateRect(window as _, std::ptr::null(), 1);
        }
        Self(window)
    }

    pub fn is_minimized(&self) -> bool {
        // SAFETY: the function accepts any value and answers false for one that is not a window.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(self.0 as _) != 0 }
    }
}

#[cfg(not(windows))]
#[derive(Default)]
pub struct NativeWindow;

#[cfg(not(windows))]
impl NativeWindow {
    pub fn new(_: &eframe::CreationContext) -> Self {
        Self
    }

    pub fn is_minimized(&self) -> bool {
        false
    }
}
