use eframe::egui::{self, Color32, CornerRadius, IconData, Painter, Rect, pos2};

const TOP: [f32; 3] = [99.0, 126.0, 255.0];
const BOTTOM: [f32; 3] = [56.0, 189.0, 214.0];
const LINES: [(f32, f32, f32); 4] = [
    (0.28, 0.27, 0.60),
    (0.28, 0.42, 0.72),
    (0.28, 0.57, 0.50),
    (0.28, 0.72, 0.66),
];

fn gradient(t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (TOP[i] + (BOTTOM[i] - TOP[i]) * t) as u8)
}

pub fn paint(painter: &Painter, rect: Rect) {
    let [r, g, b] = gradient(0.35);
    let size = rect.width();
    painter.rect_filled(
        rect,
        CornerRadius::same((size * 0.24) as u8),
        Color32::from_rgb(r, g, b),
    );
    for (x0, y, x1) in LINES {
        let at = |x: f32, y: f32| pos2(rect.left() + x * size, rect.top() + y * size);
        painter.line_segment(
            [at(x0, y), at(x1, y)],
            egui::Stroke::new(size * 0.075, Color32::WHITE),
        );
    }
}

pub fn pixels(size: usize) -> Vec<u8> {
    const SAMPLES: usize = 4;
    let scale = 1.0 / (size * SAMPLES) as f32;
    let radius = 0.23f32;
    let inside = |x: f32, y: f32| {
        let corner = |v: f32| (radius - v).max(v - (1.0 - radius)).max(0.0);
        corner(x).hypot(corner(y)) <= radius
    };
    let ink = |x: f32, y: f32| {
        LINES
            .iter()
            .any(|(x0, line, x1)| (x - x.clamp(*x0, *x1)).hypot(y - line) <= 0.042)
    };
    let mut out = Vec::with_capacity(size * size * 4);
    for py in 0..size {
        for px in 0..size {
            let (mut covered, mut inked) = (0, 0);
            for sample in 0..SAMPLES * SAMPLES {
                let x = (px * SAMPLES + sample % SAMPLES) as f32 * scale + scale / 2.0;
                let y = (py * SAMPLES + sample / SAMPLES) as f32 * scale + scale / 2.0;
                covered += usize::from(inside(x, y));
                inked += usize::from(ink(x, y));
            }
            let total = (SAMPLES * SAMPLES) as f32;
            let white = inked as f32 / total;
            let base = gradient(py as f32 / size as f32);
            out.extend(base.map(|c| (f32::from(c) * (1.0 - white) + 255.0 * white) as u8));
            out.push((covered as f32 / total * 255.0) as u8);
        }
    }
    out
}

pub fn icon() -> IconData {
    const SIZE: usize = 128;
    IconData {
        rgba: pixels(SIZE),
        width: SIZE as u32,
        height: SIZE as u32,
    }
}
