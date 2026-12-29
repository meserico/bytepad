use bytepad_syntax::Style as Token;
use eframe::egui::{self, Color32, CornerRadius, Margin, Shadow, Stroke, Visuals};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const RADIUS: u8 = 8;
pub const RADIUS_SMALL: u8 = 6;
pub const WINDOW_RADIUS: u8 = 12;
pub const SPACE: f32 = 8.0;
pub const ICON: f32 = 18.0;
pub const BAR_HEIGHT: f32 = 30.0;
pub const TAB_HEIGHT: f32 = 36.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StyleOverride {
    pub color: Option<[u8; 3]>,
    pub background: Option<[u8; 3]>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
}

pub type StyleOverrides = BTreeMap<String, StyleOverride>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TokenStyle {
    pub color: Color32,
    pub background: Color32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

struct Seed {
    id: &'static str,
    name: &'static str,
    dark: bool,
    editor: u32,
    surface: u32,
    raised: u32,
    border: u32,
    text: u32,
    muted: u32,
    accent: u32,
    selection: u32,
    comment: u32,
    keyword: u32,
    kind: u32,
    function: u32,
    string: u32,
    number: u32,
    operator: u32,
    special: u32,
    tag: u32,
}

static SEEDS: &[Seed] = &[
    Seed {
        id: "graphite",
        name: "Graphite",
        dark: true,
        editor: 0x17191e,
        surface: 0x1e2127,
        raised: 0x2a2e37,
        border: 0x333844,
        text: 0xdde1ea,
        muted: 0x8b93a5,
        accent: 0x5b9dff,
        selection: 0x2c4a78,
        comment: 0x6f7a8f,
        keyword: 0xc792ea,
        kind: 0x5fd1c8,
        function: 0x7fb4ff,
        string: 0xa8d989,
        number: 0xf7a56b,
        operator: 0xa9b4cc,
        special: 0xf0c674,
        tag: 0xf4788a,
    },
    Seed {
        id: "paper",
        name: "Paper",
        dark: false,
        editor: 0xfdfdfe,
        surface: 0xf3f4f7,
        raised: 0xffffff,
        border: 0xd9dde5,
        text: 0x23272f,
        muted: 0x646c7c,
        accent: 0x2467e3,
        selection: 0xc7dcff,
        comment: 0x6d7889,
        keyword: 0x8a2bbf,
        kind: 0x0b7a75,
        function: 0x1d5fc4,
        string: 0x2f7d32,
        number: 0xb4530a,
        operator: 0x4b5568,
        special: 0x94650a,
        tag: 0xbe2f4b,
    },
    Seed {
        id: "midnight",
        name: "Midnight",
        dark: true,
        editor: 0x0c1020,
        surface: 0x121830,
        raised: 0x1d2544,
        border: 0x2a3459,
        text: 0xd6defa,
        muted: 0x8590ba,
        accent: 0x8b7bff,
        selection: 0x34387c,
        comment: 0x6a76a6,
        keyword: 0xff7eb6,
        kind: 0x6fdcff,
        function: 0xa79bff,
        string: 0x8ee6b0,
        number: 0xffb86b,
        operator: 0x9fb0e6,
        special: 0xffd970,
        tag: 0xff8593,
    },
    Seed {
        id: "forest",
        name: "Forest",
        dark: true,
        editor: 0x141b18,
        surface: 0x1a2420,
        raised: 0x26332d,
        border: 0x324239,
        text: 0xdbe6dd,
        muted: 0x8ea396,
        accent: 0x5cc48d,
        selection: 0x2b5743,
        comment: 0x71877a,
        keyword: 0xe59f71,
        kind: 0x7fd0c0,
        function: 0x9fd676,
        string: 0xd6cb7c,
        number: 0xe88f8f,
        operator: 0xa9bfb0,
        special: 0xc7a4e6,
        tag: 0xef8a72,
    },
    Seed {
        id: "sand",
        name: "Sand",
        dark: false,
        editor: 0xfbf6ec,
        surface: 0xf2eadb,
        raised: 0xfffbf3,
        border: 0xdccfb8,
        text: 0x3b342a,
        muted: 0x766a58,
        accent: 0xb3541e,
        selection: 0xf1d7b2,
        comment: 0x837762,
        keyword: 0xa23b72,
        kind: 0x1f766f,
        function: 0x2b62a8,
        string: 0x5c7a16,
        number: 0xa8500f,
        operator: 0x625645,
        special: 0x8a6110,
        tag: 0xb0342f,
    },
    Seed {
        id: "contrast",
        name: "High Contrast",
        dark: true,
        editor: 0x000000,
        surface: 0x0a0a0a,
        raised: 0x1c1c1c,
        border: 0x8a8a8a,
        text: 0xffffff,
        muted: 0xcccccc,
        accent: 0x4fc3ff,
        selection: 0x005a9e,
        comment: 0x9fd39f,
        keyword: 0xff9df5,
        kind: 0x7ffff0,
        function: 0xffff8a,
        string: 0xffc08a,
        number: 0xb8ffb0,
        operator: 0xffffff,
        special: 0xffe45c,
        tag: 0xff9c9c,
    },
];

#[derive(Clone, Debug)]
pub struct Theme {
    pub dark: bool,
    pub editor: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub selection: Color32,
    pub current_line: Color32,
    pub guide: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub success: Color32,
    pub marks: [Color32; 5],
    tokens: Vec<TokenStyle>,
}

fn hex(value: u32) -> Color32 {
    let [_, r, g, b] = value.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

pub fn list() -> impl Iterator<Item = (&'static str, &'static str, bool)> {
    SEEDS.iter().map(|s| (s.id, s.name, s.dark))
}

impl Theme {
    pub fn load(id: &str, overrides: Option<&StyleOverrides>) -> Self {
        let seed = SEEDS.iter().find(|s| s.id == id).unwrap_or(&SEEDS[0]);
        let [editor, text, accent] = [seed.editor, seed.text, seed.accent].map(hex);
        let tint = |amount: f32| editor.lerp_to_gamma(text, amount);
        let mut theme = Self {
            dark: seed.dark,
            editor,
            surface: hex(seed.surface),
            raised: hex(seed.raised),
            border: hex(seed.border),
            text,
            muted: hex(seed.muted),
            accent,
            on_accent: if luminance(accent) > 0.18 {
                Color32::from_rgb(12, 16, 24)
            } else {
                Color32::WHITE
            },
            selection: hex(seed.selection),
            current_line: tint(0.05),
            guide: tint(0.14),
            danger: if seed.dark {
                hex(0xff6b74)
            } else {
                hex(0xc62838)
            },
            warning: if seed.dark {
                hex(0xf2b33d)
            } else {
                hex(0x9a6400)
            },
            success: if seed.dark {
                hex(0x57c786)
            } else {
                hex(0x1c7d46)
            },
            marks: [0x2bb7c4, 0xf08c2e, 0xd6b91f, 0x9b6bf2, 0x3fae5a]
                .map(|c| hex(c).gamma_multiply(0.38)),
            tokens: Token::ALL.iter().map(|t| seed.token(*t)).collect(),
        };
        if let Some(overrides) = overrides {
            theme.customize(overrides);
        }
        theme
    }

    fn customize(&mut self, overrides: &StyleOverrides) {
        for (style, token) in self.tokens.iter_mut().zip(Token::ALL) {
            let Some(custom) = overrides.get(token.key()) else {
                continue;
            };
            let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
            style.color = custom.color.map_or(style.color, rgb);
            style.background = custom.background.map_or(style.background, rgb);
            style.bold = custom.bold.unwrap_or(style.bold);
            style.italic = custom.italic.unwrap_or(style.italic);
            style.underline = custom.underline.unwrap_or(style.underline);
        }
    }

    pub fn token(&self, token: Token) -> TokenStyle {
        self.tokens[token as usize]
    }

    pub fn hover(&self) -> Color32 {
        self.text.gamma_multiply(0.09)
    }

    pub fn visuals(&self) -> Visuals {
        let mut v = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        let radius = CornerRadius::same(RADIUS_SMALL);
        v.override_text_color = None;
        v.panel_fill = self.surface;
        v.window_fill = self.raised;
        v.window_stroke = Stroke::new(1.0, self.border);
        v.window_corner_radius = CornerRadius::same(WINDOW_RADIUS);
        v.menu_corner_radius = CornerRadius::same(RADIUS);
        v.window_shadow = shadow(28, if self.dark { 130 } else { 50 });
        v.popup_shadow = shadow(16, if self.dark { 110 } else { 40 });
        v.extreme_bg_color = self.editor;
        v.faint_bg_color = self.hover();
        v.selection.bg_fill = self.selection;
        v.selection.stroke = Stroke::new(1.0, self.accent);
        v.hyperlink_color = self.accent;
        v.error_fg_color = self.danger;
        v.warn_fg_color = self.warning;
        v.weak_text_color = Some(self.muted);
        let fill = self.raised.lerp_to_gamma(self.text, 0.07);
        let widgets = &mut v.widgets;
        for (state, background, border, text) in [
            (
                &mut widgets.noninteractive,
                self.raised,
                self.border,
                self.text,
            ),
            (&mut widgets.inactive, fill, self.border, self.text),
            (
                &mut widgets.hovered,
                fill.lerp_to_gamma(self.text, 0.08),
                self.accent,
                self.text,
            ),
            (
                &mut widgets.active,
                fill.lerp_to_gamma(self.accent, 0.3),
                self.accent,
                self.text,
            ),
            (
                &mut widgets.open,
                fill.lerp_to_gamma(self.text, 0.06),
                self.border,
                self.text,
            ),
        ] {
            state.bg_fill = background;
            state.weak_bg_fill = background;
            state.bg_stroke = Stroke::new(1.0, border);
            state.fg_stroke = Stroke::new(1.2, text);
            state.corner_radius = radius;
            state.expansion = 0.0;
        }
        v
    }

    pub fn install(&self, ctx: &egui::Context) {
        ctx.set_theme(if self.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let visuals = self.visuals();
        ctx.all_styles_mut(|style| {
            style.visuals = visuals.clone();
            style.spacing.item_spacing = egui::vec2(SPACE, SPACE);
            style.spacing.button_padding = egui::vec2(12.0, 5.0);
            style.spacing.menu_margin = Margin::same(6);
            style.spacing.window_margin = Margin::same(18);
            style.spacing.interact_size.y = 28.0;
            style.spacing.scroll = egui::style::ScrollStyle::thin();
            style.interaction.selectable_labels = false;
        });
    }
}

fn shadow(blur: u8, alpha: u8) -> Shadow {
    Shadow {
        offset: [0, (blur / 4) as i8],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(alpha),
    }
}

pub fn luminance(color: Color32) -> f32 {
    let [r, g, b, _] = egui::Rgba::from(color).to_array();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

impl Seed {
    fn token(&self, token: Token) -> TokenStyle {
        let (color, bold, italic) = match token {
            Token::Default | Token::Variable => (self.text, false, false),
            Token::Comment => (self.comment, false, true),
            Token::DocComment => (self.comment, false, false),
            Token::Keyword => (self.keyword, false, false),
            Token::Keyword2 | Token::Preprocessor => (self.special, false, false),
            Token::Type => (self.kind, false, false),
            Token::Builtin | Token::Function => (self.function, false, false),
            Token::String | Token::Character => (self.string, false, false),
            Token::Escape | Token::Regex | Token::Entity => (self.special, false, false),
            Token::Number | Token::Constant => (self.number, false, false),
            Token::Operator => (self.operator, false, false),
            Token::Tag => (self.tag, false, false),
            Token::Attribute => (self.special, false, false),
            Token::Heading => (self.function, true, false),
            Token::Emphasis => (self.text, false, true),
            Token::Strong => (self.text, true, false),
            Token::Link => (self.accent, false, false),
            Token::Inserted => (self.string, false, false),
            Token::Deleted | Token::Error => (self.tag, false, false),
            Token::Changed => (self.number, false, false),
            Token::Label => (self.kind, false, false),
            Token::User1 => (self.keyword, false, false),
            Token::User2 => (self.kind, false, false),
            Token::User3 => (self.function, false, false),
            Token::User4 => (self.number, false, false),
        };
        TokenStyle {
            color: hex(color),
            background: Color32::TRANSPARENT,
            bold,
            italic,
            underline: token == Token::Link,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_theme_is_readable() {
        for (id, _, _) in list() {
            let theme = Theme::load(id, None);
            for token in Token::ALL {
                let ratio = contrast(theme.token(*token).color, theme.editor);
                assert!(ratio >= 3.9, "{id} {token:?} {ratio:.2}");
            }
            for background in [theme.surface, theme.raised, theme.editor] {
                assert!(contrast(theme.text, background) >= 7.0, "{id} text");
                assert!(contrast(theme.muted, background) >= 4.0, "{id} muted");
            }
            assert!(
                contrast(theme.on_accent, theme.accent) >= 4.5,
                "{id} accent"
            );
        }
    }
}
