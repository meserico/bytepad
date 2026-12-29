use eframe::egui::{Key, KeyboardShortcut, ModifierNames, Modifiers};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Shortcut {
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = Modifiers::NONE;
        let mut parts = text.split('+').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                let key = Key::from_name(part)?;
                return Some(Self { modifiers, key });
            }
            modifiers |= match part {
                "Ctrl" => Modifiers::COMMAND,
                "Alt" => Modifiers::ALT,
                "Shift" => Modifiers::SHIFT,
                "Meta" => Modifiers::CTRL,
                _ => return None,
            };
        }
        None
    }

    pub fn from_event(modifiers: Modifiers, key: Key) -> Self {
        let mut normalized = Modifiers::NONE;
        if modifiers.command {
            normalized |= Modifiers::COMMAND;
        }
        if modifiers.ctrl && !modifiers.command {
            normalized |= Modifiers::CTRL;
        }
        normalized.alt = modifiers.alt;
        normalized.shift = modifiers.shift;
        Self {
            modifiers: normalized,
            key,
        }
    }

    pub fn label(&self) -> String {
        let names = if cfg!(target_os = "macos") {
            ModifierNames::SYMBOLS
        } else {
            ModifierNames::NAMES
        };
        KeyboardShortcut::new(self.modifiers, self.key).format(&names, cfg!(target_os = "macos"))
    }

    fn storage(&self) -> String {
        let mut out = String::new();
        for (active, name) in [
            (self.modifiers.command, "Ctrl+"),
            (self.modifiers.ctrl && !self.modifiers.command, "Meta+"),
            (self.modifiers.alt, "Alt+"),
            (self.modifiers.shift, "Shift+"),
        ] {
            if active {
                out.push_str(name);
            }
        }
        out + self.key.name()
    }
}

impl Serialize for Shortcut {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.storage())
    }
}

impl<'de> Deserialize<'de> for Shortcut {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| serde::de::Error::custom("invalid shortcut"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_form_round_trips() {
        for text in [
            "Ctrl+Alt+Shift+Enter",
            "F3",
            "Ctrl+Plus",
            "Ctrl+Comma",
            "Meta+A",
        ] {
            assert_eq!(Shortcut::parse(text).unwrap().storage(), text);
        }
        assert!(Shortcut::parse("Hyper+Q").is_none());
    }
}
