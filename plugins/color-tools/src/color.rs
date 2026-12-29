use crate::names::NAMES;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color {
    pub rgb: [u8; 3],
    pub alpha: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Hex { capitals: bool },
    Rgb,
    Hsl,
    Hwb,
    Name,
}

fn channel(value: f64) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn short(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    let rounded = (value * scale).round() / scale;
    if rounded == 0.0 { 0.0 } else { rounded }
}

fn from_hue(hue: f64) -> [f64; 3] {
    let h = hue.rem_euclid(360.0) / 60.0;
    let wave = |shift: f64| {
        let k = (h + shift).rem_euclid(6.0);
        (2.0 - (k - 3.0).abs()).clamp(0.0, 1.0)
    };
    [wave(3.0), wave(1.0), wave(5.0)].map(|v| v.clamp(0.0, 1.0))
}

impl Color {
    pub fn from_hsl(hue: f64, saturation: f64, light: f64, alpha: f64) -> Self {
        let (s, l) = (saturation.clamp(0.0, 1.0), light.clamp(0.0, 1.0));
        let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
        Self {
            rgb: from_hue(hue).map(|v| channel(l + chroma * (v - 0.5))),
            alpha,
        }
    }

    pub fn from_hwb(hue: f64, white: f64, black: f64, alpha: f64) -> Self {
        let (w, b) = (white.clamp(0.0, 1.0), black.clamp(0.0, 1.0));
        let rgb = match w + b >= 1.0 {
            true => [channel(w / (w + b)); 3],
            false => from_hue(hue).map(|v| channel(v * (1.0 - w - b) + w)),
        };
        Self { rgb, alpha }
    }

    fn extremes(&self) -> (f64, f64, f64) {
        let [r, g, b] = self.rgb.map(|v| f64::from(v) / 255.0);
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let delta = high - low;
        let hue = if delta == 0.0 {
            0.0
        } else if high == r {
            ((g - b) / delta).rem_euclid(6.0)
        } else if high == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        (hue * 60.0, high, low)
    }

    pub fn hsl(&self) -> (f64, f64, f64) {
        let (hue, high, low) = self.extremes();
        let light = (high + low) / 2.0;
        let room = 1.0 - (2.0 * light - 1.0).abs();
        (hue, if room <= 0.0 { 0.0 } else { (high - low) / room }, light)
    }

    pub fn lightened(&self, by: f64) -> Self {
        let (h, s, l) = self.hsl();
        Self::from_hsl(h, s, l + by, self.alpha)
    }

    pub fn complement(&self) -> Self {
        let (h, s, l) = self.hsl();
        Self::from_hsl(h + 180.0, s, l, self.alpha)
    }

    fn luminance(&self) -> f64 {
        let [r, g, b] = self.rgb.map(|v| {
            let v = f64::from(v) / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    pub fn contrast(&self, other: [u8; 3]) -> f64 {
        let other = Self { rgb: other, alpha: 1.0 };
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    pub fn write(&self, format: Format) -> Option<String> {
        let [r, g, b] = self.rgb;
        let alpha = short(self.alpha, 3);
        let solid = alpha >= 1.0;
        let percent = |v: f64| short(v * 100.0, 1);
        Some(match format {
            Format::Hex { capitals } => {
                let mut text = format!("#{r:02x}{g:02x}{b:02x}");
                if !solid {
                    text += &format!("{:02x}", channel(self.alpha));
                }
                if capitals { text.to_uppercase() } else { text }
            }
            Format::Rgb if solid => format!("rgb({r}, {g}, {b})"),
            Format::Rgb => format!("rgba({r}, {g}, {b}, {alpha})"),
            Format::Hsl => {
                let (h, s, l) = self.hsl();
                let (h, s, l) = (short(h, 1), percent(s), percent(l));
                match solid {
                    true => format!("hsl({h}, {s}%, {l}%)"),
                    false => format!("hsla({h}, {s}%, {l}%, {alpha})"),
                }
            }
            Format::Hwb => {
                let (hue, high, low) = self.extremes();
                let (h, w, b) = (short(hue, 1), percent(low), percent(1.0 - high));
                match solid {
                    true => format!("hwb({h} {w}% {b}%)"),
                    false => format!("hwb({h} {w}% {b}% / {alpha})"),
                }
            }
            Format::Name if !solid => return None,
            Format::Name => {
                let value = u32::from_be_bytes([0, r, g, b]);
                NAMES.iter().find(|(_, color)| *color == value)?.0.to_owned()
            }
        })
    }
}

pub fn parse_hex(digits: &str) -> Option<Color> {
    let long: String = match digits.len() {
        3 | 4 => digits.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => digits.to_owned(),
        _ => return None,
    };
    let value = u32::from_str_radix(&long, 16).ok()?;
    let [r, g, b, a] = if long.len() == 6 { value << 8 | 0xff } else { value }.to_be_bytes();
    Some(Color {
        rgb: [r, g, b],
        alpha: f64::from(a) / 255.0,
    })
}

pub fn parse_name(name: &str) -> Option<Color> {
    let lower = name.to_ascii_lowercase();
    let index = NAMES.binary_search_by(|(known, _)| (*known).cmp(&lower)).ok()?;
    let [_, r, g, b] = NAMES[index].1.to_be_bytes();
    Some(Color {
        rgb: [r, g, b],
        alpha: 1.0,
    })
}

fn number(text: &str) -> Option<f64> {
    let valid = text
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+' | b'e' | b'E'));
    if !valid {
        return None;
    }
    text.parse().ok().filter(|v: &f64| v.is_finite())
}

fn portion(text: &str, whole: f64) -> Option<f64> {
    match text.strip_suffix('%') {
        _ if text == "none" => Some(0.0),
        Some(percent) => number(percent).map(|v| v / 100.0),
        None => number(text).map(|v| v / whole),
    }
}

fn angle(text: &str) -> Option<f64> {
    if text == "none" {
        return Some(0.0);
    }
    for (unit, scale) in [
        ("deg", 1.0),
        ("grad", 0.9),
        ("rad", 180.0 / std::f64::consts::PI),
        ("turn", 360.0),
    ] {
        if let Some(value) = text.strip_suffix(unit) {
            return number(value).map(|v| v * scale);
        }
    }
    number(text)
}

pub fn parse_call(name: &str, arguments: &str) -> Option<Color> {
    let lower = arguments.to_ascii_lowercase();
    let spaced = lower.replace(['/', ','], " ");
    let parts: Vec<&str> = spaced.split_whitespace().collect();
    let (&[a, b, c], alpha) = parts.split_first_chunk::<3>()?;
    let alpha = match alpha {
        [] => 1.0,
        [alpha] => portion(alpha, 1.0)?.clamp(0.0, 1.0),
        _ => return None,
    };
    match name.to_ascii_lowercase().as_str() {
        "rgb" | "rgba" => Some(Color {
            rgb: [
                channel(portion(a, 255.0)?),
                channel(portion(b, 255.0)?),
                channel(portion(c, 255.0)?),
            ],
            alpha,
        }),
        "hsl" | "hsla" => Some(Color::from_hsl(
            angle(a)?,
            portion(b, 100.0)?,
            portion(c, 100.0)?,
            alpha,
        )),
        "hwb" => Some(Color::from_hwb(
            angle(a)?,
            portion(b, 100.0)?,
            portion(c, 100.0)?,
            alpha,
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color {
            rgb: [r, g, b],
            alpha: 1.0,
        }
    }

    #[test]
    fn reads_every_notation() {
        assert_eq!(parse_hex("f80"), Some(rgb(255, 136, 0)));
        assert_eq!(parse_hex("ff880000").unwrap().alpha, 0.0);
        assert_eq!(
            parse_hex("ff88"),
            Some(Color {
                alpha: 136.0 / 255.0,
                ..rgb(255, 255, 136)
            })
        );
        assert_eq!(parse_name("RebeccaPurple"), Some(rgb(0x66, 0x33, 0x99)));
        assert_eq!(parse_call("rgb", "255, 136 ,0"), Some(rgb(255, 136, 0)));
        assert_eq!(
            parse_call("rgb", "100% 0% 0% / 50%"),
            Some(Color {
                alpha: 0.5,
                ..rgb(255, 0, 0)
            })
        );
        assert_eq!(parse_call("hsl", "120deg 100% 25%"), Some(rgb(0, 128, 0)));
        assert_eq!(parse_call("hsla", "0.5turn, 100%, 50%, .3").unwrap().rgb, [0, 255, 255]);
        assert_eq!(parse_call("hwb", "0 20% 20%"), Some(rgb(204, 51, 51)));
        assert_eq!(parse_call("hwb", "0 100% 100%"), Some(rgb(128, 128, 128)));
        for bad in [
            "",
            "1, 2",
            "a, b, c",
            "1 2 3 4 5",
            "var(--x), 1, 2",
            "nan nan nan",
            "inf 1 1",
        ] {
            assert_eq!(parse_call("rgb", bad), None, "{bad}");
        }
    }

    #[test]
    fn every_name_survives_every_format() {
        for (name, value) in NAMES {
            let color = parse_name(name).unwrap();
            assert_eq!(color, parse_hex(&format!("{value:06x}")).unwrap());
            assert_eq!(parse_name(&color.write(Format::Name).unwrap()), Some(color));
            for format in [Format::Rgb, Format::Hsl, Format::Hwb] {
                let text = color.write(format).unwrap();
                let (call, rest) = text.split_once('(').unwrap();
                let back = parse_call(call, rest.trim_end_matches(')')).unwrap();
                let near = back.rgb.iter().zip(color.rgb).all(|(a, b)| a.abs_diff(b) <= 1);
                assert!(near, "{text} {back:?} {color:?}");
            }
        }
    }

    #[test]
    fn writes_transparency_and_measures_contrast() {
        let half = Color {
            alpha: 0.5,
            ..rgb(255, 0, 0)
        };
        assert_eq!(half.write(Format::Hex { capitals: true }).unwrap(), "#FF000080");
        assert_eq!(half.write(Format::Rgb).unwrap(), "rgba(255, 0, 0, 0.5)");
        assert_eq!(half.write(Format::Hsl).unwrap(), "hsla(0, 100%, 50%, 0.5)");
        assert_eq!(half.write(Format::Name), None);
        assert_eq!(rgb(1, 2, 3).write(Format::Name), None);
        assert!((rgb(0, 0, 0).contrast([255; 3]) - 21.0).abs() < 1e-9);
        assert_eq!(rgb(255, 0, 0).complement(), rgb(0, 255, 255));
        assert_eq!(rgb(255, 255, 255).lightened(0.1), rgb(255, 255, 255));
    }
}
