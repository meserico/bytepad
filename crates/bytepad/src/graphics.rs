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
