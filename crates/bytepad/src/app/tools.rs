use md5::Digest;

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_digit(16).map(|d| d as u8))
        .collect::<Option<_>>()?;
    let (pairs, rest) = digits.as_chunks::<2>();
    (rest.is_empty() && !pairs.is_empty()).then(|| pairs.iter().map(|[a, b]| a << 4 | b).collect())
}

pub fn md5(bytes: &[u8]) -> String {
    to_hex(&md5::Md5::digest(bytes))
}

pub fn sha1(bytes: &[u8]) -> String {
    to_hex(&sha1::Sha1::digest(bytes))
}

pub fn sha256(bytes: &[u8]) -> String {
    to_hex(&sha2::Sha256::digest(bytes))
}

pub fn sha512(bytes: &[u8]) -> String {
    to_hex(&sha2::Sha512::digest(bytes))
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let value =
            chunk.iter().fold(0u32, |acc, b| acc << 8 | u32::from(*b)) << (8 * (3 - chunk.len()));
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(ALPHABET[(value >> (18 - 6 * index) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut value = 0u32;
    let mut bits = 0;
    let digits = text.bytes().filter(|b| !b.is_ascii_whitespace());
    for byte in digits.take_while(|b| *b != b'=') {
        let byte = match byte {
            b'-' => b'+',
            b'_' => b'/',
            other => other,
        };
        let digit = ALPHABET.iter().position(|a| *a == byte)? as u32;
        value = value << 6 | digit;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((value >> bits) as u8);
            value &= (1 << bits) - 1;
        }
    }
    (bits != 6).then_some(out)
}

pub fn base64_decode_text(text: &str) -> Result<String, String> {
    let invalid = || bytepad_i18n::t!("error.decode").to_owned();
    String::from_utf8(base64_decode(text).ok_or_else(invalid)?).map_err(|_| invalid())
}

pub fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn url_decode(text: &str) -> Result<String, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%')
            .then(|| bytes.get(at + 1..at + 3))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match escaped {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| bytepad_i18n::t!("error.decode").to_owned())
}

pub fn json(text: &str, pretty: bool) -> Result<String, String> {
    serde_json::from_str::<serde::de::IgnoredAny>(text).map_err(|e| e.to_string())?;
    const INDENT: &str = "    ";
    let mut out = String::with_capacity(text.len());
    let mut depth = 0;
    let mut quoted = false;
    let mut chars = text.trim().chars().peekable();
    let line = |out: &mut String, depth: usize| {
        if pretty {
            out.push('\n');
            out.push_str(&INDENT.repeat(depth));
        }
    };
    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            }
            quoted = c != '"';
            continue;
        }
        match c {
            '"' => {
                quoted = true;
                out.push(c);
            }
            '{' | '[' => {
                out.push(c);
                while chars.next_if(|n| n.is_ascii_whitespace()).is_some() {}
                if let Some(close) = chars.next_if(|n| matches!(n, '}' | ']')) {
                    out.push(close);
                } else {
                    depth += 1;
                    line(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth -= 1;
                line(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                line(&mut out, depth);
            }
            ':' => out.push_str(if pretty { ": " } else { ":" }),
            c if c.is_ascii_whitespace() => {}
            c => out.push(c),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings_round_trip() {
        for text in ["", "a", "ab", "abc", "perché 🙂"] {
            assert_eq!(
                base64_decode(&base64_encode(text.as_bytes())).unwrap(),
                text.as_bytes()
            );
            assert_eq!(url_decode(&url_encode(text)).unwrap(), text);
        }
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert!(base64_decode("a*b").is_none());
        assert_eq!(url_decode("100%").unwrap(), "100%");
        assert_eq!(from_hex("48 69").unwrap(), b"Hi");
        assert!(from_hex("4").is_none());
    }

    #[test]
    fn hashes() {
        assert_eq!(md5(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(sha1(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert!(sha256(b"abc").starts_with("ba7816bf"));
        assert!(sha512(b"abc").starts_with("ddaf35a1"));
    }

    #[test]
    fn json_keeps_order_and_precision() {
        let source = r#"{"b": 1.10, "a": [1, 2]}"#;
        assert_eq!(json(source, false).unwrap(), r#"{"b":1.10,"a":[1,2]}"#);
        let nested = r#"{"a":[],"b\"":[1]}"#;
        let expected = "{\n    \"a\": [],\n    \"b\\\"\": [\n        1\n    ]\n}";
        assert_eq!(json(nested, true).unwrap(), expected);
        assert!(json("{", true).is_err());
    }
}
