use eframe::egui::{
    self, Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind,
    Ui, pos2, vec2,
};

macro_rules! icons {
    ($($name:ident $path:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Icon { $($name),* }

        impl Icon {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$name),*];

            fn path(self) -> &'static str {
                match self { $(Self::$name => $path),* }
            }
        }
    };
}

icons! {
    New "M 14 3 L 6 3 L 6 21 L 18 21 L 18 7 Z M 14 3 L 14 7 L 18 7 M 12 11 L 12 17 M 9 14 L 15 14";
    Open "M 3 19 L 3 5 L 9 5 L 11 8 L 20 8 L 20 11 M 3 19 L 6 11 L 22 11 L 19 19 Z";
    Save "M 4 4 L 16 4 L 20 8 L 20 20 L 4 20 Z M 8 4 L 8 9 L 15 9 L 15 4 M 8 20 L 8 14 L 16 14 L 16 20";
    SaveAll "M 7 3 L 17 3 L 21 7 L 21 17 L 7 17 Z M 11 3 L 11 7 L 16 7 L 16 3 M 11 17 L 11 12 L 17 12 L 17 17 M 3 7 L 3 21 L 17 21";
    Close "M 7 7 L 17 17 M 17 7 L 7 17";
    Print "M 7 8 L 7 3 L 17 3 L 17 8 M 7 17 L 4 17 L 4 8 L 20 8 L 20 17 L 17 17 M 7 14 L 17 14 L 17 21 L 7 21 Z";
    Cut "O 6 18 2.5 O 18 18 2.5 M 7.5 16 L 17 4 M 16.5 16 L 7 4";
    Copy "R 9 9 11 11 M 15 9 L 15 4 L 4 4 L 4 15 L 9 15";
    Paste "M 9 5 L 5 5 L 5 21 L 19 21 L 19 5 L 15 5 R 9 3 6 4 M 9 12 L 15 12 M 9 16 L 15 16";
    Undo "M 8 5 L 4 9 L 8 13 M 4 9 L 14 9 A 14 14 5 -90 90 M 14 19 L 9 19";
    Redo "M 16 5 L 20 9 L 16 13 M 20 9 L 10 9 A 10 14 5 270 90 M 10 19 L 15 19";
    Search "O 10.5 10.5 6 M 15 15 L 21 21";
    Replace "O 8 8 4.5 M 11.3 11.3 L 14 14 M 13 5 L 19 5 L 19 10 M 16.5 7.5 L 19 10 L 21.5 7.5 M 12 19 L 21 19";
    ZoomIn "O 10.5 10.5 6 M 15 15 L 21 21 M 10.5 8 L 10.5 13 M 8 10.5 L 13 10.5";
    ZoomOut "O 10.5 10.5 6 M 15 15 L 21 21 M 8 10.5 L 13 10.5";
    Wrap "M 4 6 L 20 6 M 4 12 L 16 12 A 16 15 3 -90 90 M 16 18 L 11 18 M 13.5 15.5 L 11 18 L 13.5 20.5 M 4 18 L 7 18";
    Symbols "M 13 4 L 13 20 M 17 4 L 17 20 M 20 4 L 10 4 M 10 4 A 10 8 4 270 90 M 10 12 L 13 12";
    Guides "M 5 4 L 5 20 M 10 6 L 20 6 M 10 12 L 20 12 M 10 18 L 16 18";
    Record "O 12 12 7 F 12 12 3.5";
    Stop "R 6 6 12 12";
    Play "M 8 5 L 19 12 L 8 19 Z";
    Map "R 4 4 16 16 M 14 4 L 14 20 M 7 8 L 11 8 M 7 12 L 10 12 M 7 16 L 11 16";
    List "M 9 6 L 20 6 M 9 12 L 20 12 M 9 18 L 20 18 F 5 6 1.2 F 5 12 1.2 F 5 18 1.2";
    Function "M 17 4 L 15 4 L 13 6 L 10 18 L 8 20 L 6 20 M 8 10 L 16 10 M 15 14 L 20 20 M 20 14 L 15 20";
    Folder "M 3 19 L 3 5 L 9 5 L 11 8 L 21 8 L 21 19 Z";
    File "M 14 3 L 6 3 L 6 21 L 18 21 L 18 7 Z M 14 3 L 14 7 L 18 7";
    Project "R 4 4 7 7 R 13 4 7 7 R 4 13 7 7 R 13 13 7 7";
    Clipboard "M 9 5 L 5 5 L 5 21 L 19 21 L 19 5 L 15 5 R 9 3 6 4";
    Character "M 5 19 L 12 5 L 19 19 M 7.5 14 L 16.5 14";
    Bookmark "M 7 4 L 17 4 L 17 20 L 12 16 L 7 20 Z";
    Settings "M 4 7 L 13 7 M 19 7 L 20 7 O 16 7 2.5 M 4 17 L 5 17 M 11 17 L 20 17 O 8 17 2.5";
    Sun "O 12 12 4 M 12 3 L 12 5 M 12 19 L 12 21 M 3 12 L 5 12 M 19 12 L 21 12 M 5.6 5.6 L 7 7 M 17 17 L 18.4 18.4 M 5.6 18.4 L 7 17 M 17 7 L 18.4 5.6";
    Moon "A 12 12 8 -60 210 A 17 8 8 189 96";
    Menu "M 4 7 L 20 7 M 4 12 L 20 12 M 4 17 L 20 17";
    More "F 6 12 1.8 F 12 12 1.8 F 18 12 1.8";
    WrapMark "M 6 6 L 6 13 L 18 13 M 14 9 L 18 13 L 14 17";
    Minimize "M 6 12 L 18 12";
    Maximize "R 6.5 6.5 11 11";
    Restore "R 5.5 8.5 10 10 M 9 8.5 L 9 5.5 L 18.5 5.5 L 18.5 15 L 15.5 15";
    Pin "M 9 4 L 15 4 L 14 10 L 17 14 L 7 14 L 10 10 Z M 12 14 L 12 20";
    Lock "R 6 11 12 9 M 8.5 11 L 8.5 8 A 12 8 3.5 180 360 M 15.5 8 L 15.5 11";
    ChevronRight "M 9 6 L 15 12 L 9 18";
    ChevronDown "M 6 9 L 12 15 L 18 9";
    ArrowUp "M 12 19 L 12 5 M 6 11 L 12 5 L 18 11";
    ArrowDown "M 12 5 L 12 19 M 6 13 L 12 19 L 18 13";
    Plus "M 12 5 L 12 19 M 5 12 L 19 12";
    Trash "M 4 7 L 20 7 M 9 7 L 9 4 L 15 4 L 15 7 M 6 7 L 7 21 L 17 21 L 18 7 M 10 11 L 10 17 M 14 11 L 14 17";
    Refresh "A 12 12 7 -50 230 M 16.5 2.5 L 16.5 6.8 L 12.2 6.8";
    Split "R 4 5 16 14 M 12 5 L 12 19";
    Eye "M 3 12 L 6.5 8 L 12 6 L 17.5 8 L 21 12 L 17.5 16 L 12 18 L 6.5 16 Z O 12 12 2.5";
}

impl Icon {
    pub fn paint(self, painter: &Painter, rect: Rect, color: Color32) {
        let scale = rect.width().min(rect.height()) / 24.0;
        let origin = rect.center() - vec2(12.0, 12.0) * scale;
        let at = |x: f32, y: f32| origin + vec2(x, y) * scale;
        let stroke = Stroke::new((1.7 * scale).max(1.2), color);
        let mut points: Vec<Pos2> = Vec::new();
        let mut words = self.path().split(' ');
        let take = |words: &mut std::str::Split<'_, char>| -> f32 {
            words.next().and_then(|w| w.parse().ok()).unwrap_or(0.0)
        };
        let flush = |points: &mut Vec<Pos2>| {
            if points.len() > 1 {
                painter.add(Shape::line(std::mem::take(points), stroke));
            }
            points.clear();
        };
        while let Some(op) = words.next() {
            match op {
                "M" => {
                    flush(&mut points);
                    let (x, y) = (take(&mut words), take(&mut words));
                    points.push(at(x, y));
                }
                "L" => {
                    let (x, y) = (take(&mut words), take(&mut words));
                    points.push(at(x, y));
                }
                "Z" => {
                    painter.add(Shape::closed_line(std::mem::take(&mut points), stroke));
                }
                "O" | "F" => {
                    let (x, y, r) = (take(&mut words), take(&mut words), take(&mut words));
                    if op == "O" {
                        painter.circle_stroke(at(x, y), r * scale, stroke);
                    } else {
                        painter.circle_filled(at(x, y), r * scale, color);
                    }
                }
                "R" => {
                    let (x, y, w, h) = (
                        take(&mut words),
                        take(&mut words),
                        take(&mut words),
                        take(&mut words),
                    );
                    let shape = Rect::from_min_size(at(x, y), vec2(w, h) * scale);
                    let radius = CornerRadius::same((2.0 * scale).round() as u8);
                    painter.rect_stroke(shape, radius, stroke, StrokeKind::Middle);
                }
                "A" => {
                    let (x, y, r) = (take(&mut words), take(&mut words), take(&mut words));
                    let (from, to) = (take(&mut words), take(&mut words));
                    const STEPS: usize = 18;
                    for step in 0..=STEPS {
                        let angle = (from + (to - from) * step as f32 / STEPS as f32).to_radians();
                        points.push(at(x + r * angle.cos(), y + r * angle.sin()));
                    }
                }
                _ => {}
            }
        }
        flush(&mut points);
    }
}

pub struct IconButton<'a> {
    icon: Icon,
    tooltip: &'a str,
    size: f32,
    selected: bool,
    enabled: bool,
}

impl<'a> IconButton<'a> {
    pub fn new(icon: Icon, tooltip: &'a str) -> Self {
        Self {
            icon,
            tooltip,
            size: 28.0,
            selected: false,
            enabled: true,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(self.size), sense);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, self.enabled, self.tooltip)
        });
        let visuals = &ui.style().visuals;
        let text = visuals.widgets.inactive.fg_stroke.color;
        let radius = CornerRadius::same(super::theme::RADIUS_SMALL);
        let color = if !self.enabled {
            text.gamma_multiply(0.35)
        } else if self.selected {
            visuals.hyperlink_color
        } else {
            text.gamma_multiply(0.85)
        };
        if self.enabled && (response.hovered() || response.has_focus() || self.selected) {
            let strength = if response.is_pointer_button_down_on() {
                0.18
            } else {
                0.1
            };
            let base = if self.selected {
                visuals.hyperlink_color
            } else {
                text
            };
            ui.painter()
                .rect_filled(rect, radius, base.gamma_multiply(strength));
        }
        let glyph = super::theme::ICON.min(self.size - 6.0);
        self.icon.paint(
            ui.painter(),
            Rect::from_center_size(rect.center(), egui::Vec2::splat(glyph)),
            color,
        );
        if self.tooltip.is_empty() {
            response
        } else {
            response.on_hover_text(self.tooltip)
        }
    }
}

pub fn draw(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(size), Sense::hover());
    icon.paint(ui.painter(), rect, color);
    response
}

pub fn centered(rect: Rect, size: f32) -> Rect {
    Rect::from_center_size(
        pos2(rect.center().x, rect.center().y),
        egui::Vec2::splat(size),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_well_formed() {
        for icon in Icon::ALL {
            let mut expected = 0;
            for word in icon.path().split(' ') {
                match word {
                    "M" | "L" | "Z" | "O" | "F" | "R" | "A" => {
                        assert_eq!(expected, 0, "{icon:?}");
                        expected = match word {
                            "Z" => 0,
                            "O" | "F" => 3,
                            "R" => 4,
                            "A" => 5,
                            _ => 2,
                        };
                    }
                    number => {
                        number
                            .parse::<f32>()
                            .unwrap_or_else(|_| panic!("{icon:?}: {number}"));
                        expected -= 1;
                    }
                }
            }
            assert_eq!(expected, 0, "{icon:?}");
        }
    }
}
