#[cfg(target_os = "linux")]
mod wayland;

use eframe::egui::Vec2;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Appearance {
    pub size: Vec2,
    pub focused: bool,
}

trait Backend {
    fn show(&mut self, appearance: Appearance);
    fn hide(&mut self);
}

pub struct Shadow {
    backend: Box<dyn Backend>,
    shown: Option<Appearance>,
}

impl Shadow {
    pub fn new(creation: &eframe::CreationContext<'_>) -> Option<Self> {
        Some(Self {
            backend: connect(creation)?,
            shown: None,
        })
    }

    pub fn update(&mut self, wanted: Option<Appearance>) {
        if self.shown == wanted {
            return;
        }
        match wanted {
            Some(appearance) => self.backend.show(appearance),
            None => self.backend.hide(),
        }
        self.shown = wanted;
    }
}

#[cfg(target_os = "linux")]
fn connect(creation: &eframe::CreationContext<'_>) -> Option<Box<dyn Backend>> {
    wayland::Surfaces::connect(creation).map(|surfaces| Box::new(surfaces) as Box<dyn Backend>)
}

#[cfg(not(target_os = "linux"))]
fn connect(_: &eframe::CreationContext<'_>) -> Option<Box<dyn Backend>> {
    None
}
