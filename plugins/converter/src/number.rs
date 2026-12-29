#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Number {
    negative: bool,
    value: u128,
}

pub fn parse(text: &str) -> Option<Number> {
    let text: String = text.trim().chars().filter(|c| !matches!(c, '_' | ' ' | '\'')).collect();
    let body = text.strip_prefix(['-', '+']).unwrap_or(&text).to_ascii_lowercase();
    let (digits, radix) = if let Some(digits) = body.strip_prefix("0x").or(body.strip_prefix('#')) {
        (digits, 16)
    } else if let Some(digits) = body.strip_prefix("0o") {
        (digits, 8)
    } else if let Some(digits) = body
        .strip_prefix("0b")
        .filter(|digits| digits.bytes().all(|b| matches!(b, b'0' | b'1')))
    {
        (digits, 2)
    } else if let Some(digits) = body.strip_suffix('h') {
        (digits, 16)
    } else if body.bytes().all(|byte| byte.is_ascii_digit()) {
        (&body[..], 10)
    } else {
        (&body[..], 16)
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    let value = u128::from_str_radix(digits, radix).ok()?;
    Some(Number {
        negative: text.starts_with('-') && value > 0,
        value,
    })
}

impl Number {
    pub fn show(self, radix: u32) -> String {
        let sign = if self.negative { "-" } else { "" };
        let value = self.value;
        match radix {
            16 => format!("{sign}0x{value:X}"),
            8 => format!("{sign}0o{value:o}"),
            2 => format!("{sign}0b{value:b}"),
            _ => format!("{sign}{value}"),
        }
    }

    pub fn complement(self) -> Option<(u32, String)> {
        let bits = [8, 16, 32, 64, 128]
            .into_iter()
            .find(|bits| self.negative && self.value <= 1 << (bits - 1))?;
        let value = self.value.wrapping_neg() & (u128::MAX >> (128 - bits));
        Some((bits, format!("0x{value:X}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bases() {
        let all = |text: &str| {
            let number = parse(text)?;
            Some([10, 16, 8, 2].map(|radix| number.show(radix)).join(" "))
        };
        assert_eq!(all("255").unwrap(), "255 0xFF 0o377 0b11111111");
        assert_eq!(all("-0xff"), all("-255"));
        assert_eq!(all("0b1111_1111"), all("ff"));
        assert_eq!(all("0FFh"), all("0o377"));
        assert_eq!(
            parse(&u128::MAX.to_string()).unwrap().show(16),
            format!("0x{:X}", u128::MAX)
        );
        assert_eq!(parse("-1").unwrap().complement(), Some((8, "0xFF".into())));
        assert_eq!(parse("-129").unwrap().complement(), Some((16, "0xFF7F".into())));
        assert_eq!(parse("5").unwrap().complement(), None);
        assert_eq!(parse(&format!("-{}", u128::MAX)).unwrap().complement(), None);
        for bad in [
            "",
            "-",
            "0x",
            "xyz",
            "é",
            "0b12g",
            "1.5",
            "999999999999999999999999999999999999999999",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
