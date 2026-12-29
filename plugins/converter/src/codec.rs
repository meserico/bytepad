const ENTITIES: &str = "nbsp a0 iexcl a1 cent a2 pound a3 curren a4 yen a5 brvbar a6 sect a7 uml a8 copy a9 ordf aa laquo ab not ac shy ad reg ae macr af deg b0 plusmn b1 sup2 b2 sup3 b3 acute b4 micro b5 para b6 middot b7 cedil b8 sup1 b9 ordm ba raquo bb frac14 bc frac12 bd frac34 be iquest bf Agrave c0 Aacute c1 Acirc c2 Atilde c3 Auml c4 Aring c5 AElig c6 Ccedil c7 Egrave c8 Eacute c9 Ecirc ca Euml cb Igrave cc Iacute cd Icirc ce Iuml cf ETH d0 Ntilde d1 Ograve d2 Oacute d3 Ocirc d4 Otilde d5 Ouml d6 times d7 Oslash d8 Ugrave d9 Uacute da Ucirc db Uuml dc Yacute dd THORN de szlig df agrave e0 aacute e1 acirc e2 atilde e3 auml e4 aring e5 aelig e6 ccedil e7 egrave e8 eacute e9 ecirc ea euml eb igrave ec iacute ed icirc ee iuml ef eth f0 ntilde f1 ograve f2 oacute f3 ocirc f4 otilde f5 ouml f6 divide f7 oslash f8 ugrave f9 uacute fa ucirc fb uuml fc yacute fd thorn fe yuml ff OElig 152 oelig 153 Scaron 160 scaron 161 Yuml 178 fnof 192 circ 2c6 tilde 2dc Alpha 391 Beta 392 Gamma 393 Delta 394 Epsilon 395 Zeta 396 Eta 397 Theta 398 Iota 399 Kappa 39a Lambda 39b Mu 39c Nu 39d Xi 39e Omicron 39f Pi 3a0 Rho 3a1 Sigma 3a3 Tau 3a4 Upsilon 3a5 Phi 3a6 Chi 3a7 Psi 3a8 Omega 3a9 alpha 3b1 beta 3b2 gamma 3b3 delta 3b4 epsilon 3b5 zeta 3b6 eta 3b7 theta 3b8 iota 3b9 kappa 3ba lambda 3bb mu 3bc nu 3bd xi 3be omicron 3bf pi 3c0 rho 3c1 sigmaf 3c2 sigma 3c3 tau 3c4 upsilon 3c5 phi 3c6 chi 3c7 psi 3c8 omega 3c9 ensp 2002 emsp 2003 thinsp 2009 zwnj 200c zwj 200d lrm 200e rlm 200f ndash 2013 mdash 2014 lsquo 2018 rsquo 2019 sbquo 201a ldquo 201c rdquo 201d bdquo 201e dagger 2020 Dagger 2021 bull 2022 hellip 2026 permil 2030 prime 2032 Prime 2033 lsaquo 2039 rsaquo 203a euro 20ac trade 2122 larr 2190 uarr 2191 rarr 2192 darr 2193 harr 2194 lArr 21d0 rArr 21d2 hArr 21d4 forall 2200 part 2202 exist 2203 empty 2205 nabla 2207 isin 2208 notin 2209 ni 220b prod 220f sum 2211 minus 2212 radic 221a prop 221d infin 221e ang 2220 and 2227 or 2228 cap 2229 cup 222a int 222b there4 2234 sim 223c cong 2245 asymp 2248 ne 2260 equiv 2261 le 2264 ge 2265 sub 2282 sup 2283 sube 2286 supe 2287 loz 25ca spades 2660 clubs 2663 hearts 2665 diams 2666";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Digits {
    Hexadecimal,
    Decimal,
    Octal,
    Binary,
}

pub fn encode(text: &str, digits: Digits) -> String {
    let codes: Vec<String> = (0..=u8::MAX)
        .map(|byte| match digits {
            Digits::Hexadecimal => format!("{byte:02X} "),
            Digits::Decimal => format!("{byte} "),
            Digits::Octal => format!("{byte:03o} "),
            Digits::Binary => format!("{byte:08b} "),
        })
        .collect();
    let mut result = String::with_capacity(text.len() * 9);
    for byte in text.bytes() {
        result.push_str(&codes[usize::from(byte)]);
    }
    result.pop();
    result
}

pub fn decode(text: &str, digits: Digits) -> Option<String> {
    let (radix, size, prefixes): (u32, usize, &[&str]) = match digits {
        Digits::Hexadecimal => (16, 2, &["0x", "0X", "x", "%", "$", "#"]),
        Digits::Decimal => (10, 0, &["#"]),
        Digits::Octal => (8, 3, &["0o", "0O"]),
        Digits::Binary => (2, 8, &["0b", "0B"]),
    };
    let mut bytes = Vec::with_capacity(text.len() / 3);
    let split = |c: char| c.is_whitespace() || ",;:-\\\"'{}[]&".contains(c);
    for token in text.split(split).filter(|token| !token.is_empty()) {
        let token = prefixes
            .iter()
            .find_map(|prefix| token.strip_prefix(prefix))
            .unwrap_or(token);
        if token.is_empty() || !token.chars().all(|c| c.is_digit(radix)) {
            return None;
        }
        if size == 0 || token.len() <= size {
            bytes.push(u8::from_str_radix(token, radix).ok()?);
        } else if token.len() % size == 0 {
            for at in (0..token.len()).step_by(size) {
                bytes.push(u8::from_str_radix(&token[at..at + size], radix).ok()?);
            }
        } else {
            return None;
        }
    }
    String::from_utf8(bytes).ok()
}

pub fn rot13(text: &str) -> String {
    let turn = |c: char, first: u8| char::from((c as u8 - first + 13) % 26 + first);
    let turned = text.chars().map(|c| match c {
        'a'..='z' => turn(c, b'a'),
        'A'..='Z' => turn(c, b'A'),
        _ => c,
    });
    turned.collect()
}

fn entities() -> impl Iterator<Item = (&'static str, char)> {
    let mut words = ENTITIES.split(' ');
    std::iter::from_fn(move || {
        let name = words.next()?;
        Some((name, char::from_u32(u32::from_str_radix(words.next()?, 16).ok()?)?))
    })
}

pub fn to_entities(text: &str) -> String {
    let names: std::collections::HashMap<char, &str> = entities().map(|(name, c)| (c, name)).collect();
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => result.push_str("&amp;"),
            '<' => result.push_str("&lt;"),
            '>' => result.push_str("&gt;"),
            '"' => result.push_str("&quot;"),
            '\'' => result.push_str("&#39;"),
            c if c.is_ascii() => result.push(c),
            c => match names.get(&c) {
                Some(name) => result.push_str(&format!("&{name};")),
                None => result.push_str(&format!("&#{};", u32::from(c))),
            },
        }
    }
    result
}

pub fn from_entities(text: &str) -> String {
    let names: std::collections::HashMap<&str, char> = entities()
        .chain([("amp", '&'), ("lt", '<'), ("gt", '>'), ("quot", '"'), ("apos", '\'')])
        .collect();
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        result.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(16).position(|byte| byte == b';');
        let found = end.and_then(|end| {
            let name = &rest[1..end];
            let c = match name.strip_prefix('#') {
                Some(number) => char::from_u32(match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.parse().ok()?,
                })?,
                None => *names.get(name)?,
            };
            Some((c, end + 1))
        });
        let (c, length) = found.unwrap_or(('&', 1));
        result.push(c);
        rest = &rest[length..];
    }
    result + rest
}

pub fn to_escapes(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            result.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                result.push_str(&format!("\\u{unit:04X}"));
            }
        }
    }
    result
}

fn escape(rest: &str) -> Option<(u32, usize)> {
    let hex = |text: Option<&str>| {
        let text = text.filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_hexdigit()))?;
        u32::from_str_radix(text, 16).ok()
    };
    if let Some(braced) = rest.strip_prefix("\\u{") {
        let end = braced.bytes().take(8).position(|byte| byte == b'}')?;
        return Some((hex(braced.get(..end))?, end + 4));
    }
    match rest.strip_prefix("\\U") {
        Some(_) => Some((hex(rest.get(2..10))?, 10)),
        None if rest.starts_with("\\u") => Some((hex(rest.get(2..6))?, 6)),
        None => None,
    }
}

pub fn from_escapes(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        result.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = escape(rest).and_then(|(value, length)| {
            if !(0xd800..0xdc00).contains(&value) {
                return Some((char::from_u32(value)?, length));
            }
            let (low, more) = escape(&rest[length..])?;
            let low = low.checked_sub(0xdc00).filter(|low| *low < 0x400)?;
            Some((char::from_u32(0x10000 + ((value - 0xd800) << 10) + low)?, length + more))
        });
        let (c, length) = found.unwrap_or(('\\', 1));
        result.push(c);
        rest = &rest[length..];
    }
    result + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes() {
        for digits in [Digits::Hexadecimal, Digits::Decimal, Digits::Octal, Digits::Binary] {
            assert_eq!(decode(&encode("Aé\n😀", digits), digits).unwrap(), "Aé\n😀");
            assert_eq!(decode("é", digits), None);
            assert_eq!(decode("", digits).unwrap(), "");
        }
        assert_eq!(encode("Aé", Digits::Hexadecimal), "41 C3 A9");
        assert_eq!(decode("0x41, 0x42\\x43 4445", Digits::Hexadecimal).unwrap(), "ABCDE");
        assert_eq!(decode("FF", Digits::Hexadecimal), None);
        assert_eq!(decode("256", Digits::Decimal), None);
    }

    #[test]
    fn text_forms() {
        assert_eq!(rot13(&rot13("Hello è")), "Hello è");
        assert_eq!(rot13("Hello"), "Uryyb");
        assert_eq!(to_entities("<è €'😀>"), "&lt;&egrave; &euro;&#39;&#128512;&gt;");
        assert_eq!(
            from_entities("&lt;&egrave;&#x20AC;&#39;&foo;&&#xD800;é&"),
            "<è€'&foo;&&#xD800;é&"
        );
        assert_eq!(to_escapes("aé😀"), "a\\u00E9\\uD83D\\uDE00");
        assert_eq!(from_escapes("a\\u00E9\\uD83D\\uDE00\\u{1F600}\\U0001F600"), "aé😀😀😀");
        assert_eq!(
            from_escapes("\\uD83D \\u12 \\u{é} \\né\\"),
            "\\uD83D \\u12 \\u{é} \\né\\"
        );
        assert_eq!(entities().count() * 2, ENTITIES.split(' ').count());
    }
}
