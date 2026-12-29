use crate::random::Random;
use bytepad_plugin::Error;

const LOOKALIKES: &str = "0O1lI|5S2Z8B";
const SETS: [&str; 4] = [
    "abcdefghijklmnopqrstuvwxyz",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
    "0123456789",
    "!#$%&()*+,-./:;<=>?@[]^_{|}~",
];

type Source<'a> = Random<&'a mut dyn FnMut(usize) -> Result<Vec<u8>, Error>>;

fn grouped(bytes: &[u8]) -> String {
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

pub fn uuid4(random: &mut Source) -> Result<String, Error> {
    let mut bytes = random.bytes(16)?;
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    Ok(grouped(&bytes))
}

pub fn uuid7(random: &mut Source, milliseconds: u64, order: u16) -> Result<String, Error> {
    let mut bytes = milliseconds.to_be_bytes()[2..].to_vec();
    bytes.extend((0x7000 | order & 0x0fff).to_be_bytes());
    bytes.extend(random.bytes(8)?);
    bytes[8] = bytes[8] & 0x3f | 0x80;
    Ok(grouped(&bytes))
}

pub struct Password {
    pub length: usize,
    pub sets: [bool; 4],
    pub avoid_lookalikes: bool,
}

pub fn password(random: &mut Source, options: &Password) -> Result<String, Error> {
    let usable = |set: &str| -> Vec<char> {
        set.chars()
            .filter(|c| !options.avoid_lookalikes || !LOOKALIKES.contains(*c))
            .collect()
    };
    let chosen = SETS.iter().zip(options.sets).filter(|(_, on)| *on);
    let sets: Vec<Vec<char>> = chosen.map(|(set, _)| usable(set)).collect();
    let all: Vec<char> = sets.concat();
    if all.is_empty() {
        return Ok(String::new());
    }
    let complete =
        |text: &[char]| options.length < sets.len() || sets.iter().all(|set| text.iter().any(|c| set.contains(c)));
    let mut text: Vec<char> = Vec::new();
    for _ in 0..1000 {
        text.clear();
        for _ in 0..options.length {
            text.push(all[random.index(all.len())?]);
        }
        if complete(&text) {
            break;
        }
    }
    Ok(text.into_iter().collect())
}

pub struct Span {
    low: i128,
    count: u128,
    decimals: usize,
}

impl Span {
    pub fn new(low: &str, high: &str, decimals: usize) -> Option<Self> {
        let (low, high) = (scaled(low, decimals)?, scaled(high, decimals)?);
        let (low, high) = (low.min(high), low.max(high));
        Some(Self {
            low,
            count: high.checked_sub(low)?.unsigned_abs().checked_add(1)?,
            decimals,
        })
    }

    pub fn pick(&self, random: &mut Source) -> Result<String, Error> {
        let value = self.low + random.below(self.count)? as i128;
        if self.decimals == 0 {
            return Ok(value.to_string());
        }
        let sign = if value < 0 { "-" } else { "" };
        let digits = format!("{:0width$}", value.unsigned_abs(), width = self.decimals + 1);
        let (whole, part) = digits.split_at(digits.len() - self.decimals);
        Ok(format!("{sign}{whole}.{part}"))
    }
}

fn scaled(text: &str, decimals: usize) -> Option<i128> {
    let text = text.trim().replace(',', ".");
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let digits = whole.trim_start_matches(['-', '+']);
    let plain = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    if digits.len() + part.len() == 0 || whole.len() - digits.len() > 1 || !plain(digits) || !plain(part) {
        return None;
    }
    let part: String = part.chars().chain(std::iter::repeat('0')).take(decimals).collect();
    let value: i128 = format!("{digits}{part}")
        .parse()
        .ok()
        .filter(|value| *value < 1 << 120)?;
    Some(if whole.starts_with('-') { -value } else { value })
}

#[derive(Clone, Copy)]
pub enum Unit {
    Paragraphs,
    Sentences,
    Words,
}

pub fn placeholder(random: &mut Source, unit: Unit, count: usize) -> Result<String, Error> {
    let words: Vec<&str> = include_str!("words.txt").split_whitespace().collect();
    let mut parts = Vec::with_capacity(count);
    for _ in 0..count {
        parts.push(match unit {
            Unit::Words => words[random.index(words.len())?].to_owned(),
            Unit::Sentences => sentence(random, &words)?,
            Unit::Paragraphs => {
                let mut sentences = Vec::new();
                for _ in 0..random.between(3, 6)? {
                    sentences.push(sentence(random, &words)?);
                }
                sentences.join(" ")
            }
        });
    }
    Ok(parts.join(if matches!(unit, Unit::Paragraphs) { "\n\n" } else { " " }))
}

fn sentence(random: &mut Source, words: &[&str]) -> Result<String, Error> {
    let count = random.between(5, 14)?;
    let comma = if count > 8 { random.between(3, count - 3)? } else { 0 };
    let mut text = String::new();
    let mut previous = "";
    for index in 0..count {
        let mut word = words[random.index(words.len())?];
        while word == previous {
            word = words[random.index(words.len())?];
        }
        previous = word;
        if index == 0 {
            text.push_str(&word[..1].to_uppercase());
            text.push_str(&word[1..]);
        } else {
            text.push_str(if index == comma { ", " } else { " " });
            text.push_str(word);
        }
    }
    text.push('.');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with<T>(run: impl FnOnce(&mut Source) -> T) -> T {
        let mut inner = crate::random::tests::fake();
        let mut source = move |count| inner.bytes(count);
        run(&mut Random::new(&mut source))
    }

    #[test]
    fn identifiers() {
        with(|random| {
            let id = uuid4(random).unwrap();
            assert_eq!((id.len(), &id[14..15]), (36, "4"));
            assert!("89ab".contains(&id[19..20]));
            let first = uuid7(random, 0x0123_4567_89ab, 1).unwrap();
            let second = uuid7(random, 0x0123_4567_89ab, 2).unwrap();
            assert!(first.starts_with("01234567-89ab-7001-") && first < second);
        });
    }

    #[test]
    fn passwords() {
        with(|random| {
            for length in [0, 1, 4, 64] {
                let options = Password {
                    length,
                    sets: [true; 4],
                    avoid_lookalikes: true,
                };
                let text = password(random, &options).unwrap();
                assert_eq!(text.len(), length);
                assert!(!text.contains(|c| LOOKALIKES.contains(c)));
                let has = |set: &str| text.contains(|c| set.contains(c));
                assert!(length < 4 || SETS.iter().all(|set| has(set)), "{text}");
            }
            let none = Password {
                length: 9,
                sets: [false; 4],
                avoid_lookalikes: false,
            };
            assert_eq!(password(random, &none).unwrap(), "");
        });
    }

    #[test]
    fn numbers() {
        with(|random| {
            let span = Span::new("0.5", "-0,5", 2).unwrap();
            for _ in 0..200 {
                let value: f64 = span.pick(random).unwrap().parse().unwrap();
                assert!((-0.5..=0.5).contains(&value));
            }
            assert_eq!(Span::new("7", "7", 0).unwrap().pick(random).unwrap(), "7");
        });
        for bad in [
            "",
            "-",
            "x",
            "1.2.3",
            "--1",
            "é",
            "99999999999999999999999999999999999999999",
        ] {
            assert!(Span::new(bad, "1", 0).is_none(), "{bad}");
        }
    }

    #[test]
    fn placeholder_text() {
        with(|random| {
            assert_eq!(placeholder(random, Unit::Words, 7).unwrap().split(' ').count(), 7);
            assert_eq!(placeholder(random, Unit::Sentences, 3).unwrap().matches('.').count(), 3);
            assert_eq!(
                placeholder(random, Unit::Paragraphs, 2)
                    .unwrap()
                    .matches("\n\n")
                    .count(),
                1
            );
        });
    }
}
