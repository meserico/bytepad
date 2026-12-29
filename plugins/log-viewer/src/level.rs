use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Error,
    Warning,
    Info,
    Debug,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    pub range: Range<usize>,
    pub level: Option<Level>,
    pub continues: bool,
}

const HEAD: usize = 240;
const JSON_HEAD: usize = 4096;
const INITIALS: u32 = {
    let letters = b"aceflinpstvwd";
    let mut mask = 0;
    let mut index = 0;
    while index < letters.len() {
        mask |= 1 << (letters[index] - b'a');
        index += 1;
    }
    mask
};

fn named(word: &[u8]) -> Option<Level> {
    let mut buffer = [0u8; 13];
    let lower = buffer.get_mut(..word.len())?;
    lower.copy_from_slice(word);
    lower.make_ascii_lowercase();
    Some(match &*lower {
        b"error" | b"err" | b"errors" | b"fatal" | b"critical" | b"crit" | b"alert" | b"emerg" | b"emergency"
        | b"panic" | b"severe" | b"ftl" | b"exception" => Level::Error,
        b"warn" | b"warning" | b"wrn" => Level::Warning,
        b"info" | b"inf" | b"information" | b"informational" | b"notice" => Level::Info,
        b"debug" | b"dbg" | b"trace" | b"trc" | b"verbose" | b"vrb" | b"fine" | b"finer" | b"finest" => Level::Debug,
        _ => return None,
    })
}

fn is_key(word: &[u8]) -> bool {
    let keys: [&[u8]; 6] = [
        b"level",
        b"severity",
        b"lvl",
        b"loglevel",
        b"levelname",
        b"severitytext",
    ];
    keys.iter()
        .any(|key| key.len() == word.len() && word.eq_ignore_ascii_case(key))
}

fn letter(byte: u8) -> Option<Level> {
    Some(match byte {
        b'E' | b'F' | b'C' => Level::Error,
        b'W' => Level::Warning,
        b'I' | b'N' => Level::Info,
        b'D' | b'V' | b'T' => Level::Debug,
        _ => return None,
    })
}

fn numeric(text: &str) -> Option<Level> {
    Some(match text.parse::<u32>().ok()? {
        0..=3 | 50.. => Level::Error,
        4 | 40..50 => Level::Warning,
        5 | 6 | 30..40 => Level::Info,
        7 | 10..30 => Level::Debug,
        _ => return None,
    })
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.') || byte >= 0x80
}

fn keyed(line: &str, end: usize) -> Option<Level> {
    let rest = line.get(end..)?.trim_start_matches(['"', '\'', ' ']);
    let value = rest.strip_prefix([':', '='])?.trim_start_matches(['"', '\'', ' ']);
    let end = value.bytes().position(|b| !is_word(b)).unwrap_or(value.len());
    named(&value.as_bytes()[..end]).or_else(|| numeric(&value[..end]))
}

fn prefixed(line: &str) -> Option<Level> {
    let bytes = line.as_bytes();
    let second = bytes.get(1).copied().unwrap_or(0);
    if bytes.first() == Some(&b'<')
        && let Some(end) = line.bytes().take(6).position(|b| b == b'>')
        && let Ok(priority) = line[1..end].parse::<u32>()
    {
        return numeric(&(priority % 8).to_string());
    }
    if second == b'/' && bytes.get(2).is_some_and(|b| is_word(*b)) {
        return letter(bytes[0]);
    }
    if second.is_ascii_digit() && bytes.len() > 8 && bytes[1..5].iter().all(u8::is_ascii_digit) && bytes[5] == b' ' {
        return letter(bytes[0]);
    }
    None
}

fn single_letter(line: &str) -> Option<Level> {
    let bytes = line.as_bytes();
    let mut at = 0;
    for index in 0..6 {
        while matches!(bytes.get(at), Some(b' ' | b'\t' | b'[')) {
            at += 1;
        }
        let first = *bytes.get(at)?;
        let ends = matches!(bytes.get(at + 1), None | Some(b' ' | b'\t' | b']'));
        let tagged = bytes.get(at + 1) == Some(&b'/') && bytes.get(at + 2).is_some_and(|b| is_word(*b));
        if index > 0
            && (ends || tagged)
            && let Some(level) = letter(first)
        {
            return Some(level);
        }
        while bytes.get(at).is_some_and(|b| *b != b' ') {
            at += 1;
        }
    }
    None
}

#[inline(never)]
fn judge(line: &str, start: usize, end: usize, only_keys: bool) -> Option<Level> {
    let bytes = line.as_bytes();
    let word = &bytes[start..end];
    if is_key(word)
        && let Some(level) = keyed(line, end)
    {
        return Some(level);
    }
    let before = start.checked_sub(1).map(|i| bytes[i]);
    let after = bytes.get(end).copied();
    let part = |byte: Option<u8>, allowed: &[u8]| byte.is_some_and(|b| is_word(b) && !allowed.contains(&b));
    if only_keys || part(before, b".") || part(after, b".-") {
        return None;
    }
    let level = named(word)?;
    let capital = word.iter().all(u8::is_ascii_uppercase);
    let framed = matches!(
        (before, after),
        (Some(b'['), Some(b']' | b' '))
            | (Some(b':'), Some(b']'))
            | (Some(b'<'), Some(b'>'))
            | (Some(b'('), Some(b')'))
            | (Some(b'|'), Some(b'|'))
    );
    let labelled = after == Some(b':') && bytes.get(end + 1).is_none_or(|b| !is_word(*b));
    let leads = start == 0 && matches!(after, Some(b' ' | b'\t') | None) && word[0].is_ascii_uppercase();
    (capital || framed || labelled || leads).then_some(level)
}

fn spoken(line: &str, limit: usize, only_keys: bool) -> Option<Level> {
    let bytes = &line.as_bytes()[..line.len().min(limit)];
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let letter = (byte | 32).wrapping_sub(b'a');
        if letter >= 26 {
            at += 1;
            continue;
        }
        let start = at;
        while let Some(byte) = bytes.get(at)
            && byte.is_ascii_alphabetic()
        {
            at += 1;
        }
        let likely = INITIALS >> letter & 1 == 1 && at - start >= 3 && at - start <= 13;
        if likely && let Some(level) = judge(line, start, at, only_keys) {
            return Some(level);
        }
    }
    None
}

pub fn level_of(line: &str) -> Option<Level> {
    let start = line.bytes().position(|b| !matches!(b, b' ' | b'\t'))?;
    let line = &line[start..];
    match line.as_bytes()[0] {
        b'{' => spoken(line, JSON_HEAD, true),
        first => {
            let level = prefixed(line).or_else(|| spoken(line, HEAD, false));
            let numbered = first.is_ascii_digit() || first == b'[';
            if level.is_none() && numbered {
                single_letter(line)
            } else {
                level
            }
        }
    }
}

fn continues(line: &str) -> bool {
    match line.as_bytes().first() {
        Some(b' ' | b'\t' | b'}' | b')' | b']') => line.bytes().any(|b| !matches!(b, b' ' | b'\t')),
        Some(b'C') => line.starts_with("Caused by"),
        Some(b'T') => line.starts_with("Traceback"),
        Some(b'.') => line.starts_with("..."),
        Some(b'-') => line.starts_with("--- End of"),
        _ => false,
    }
}

pub fn read(text: &str) -> Vec<Line> {
    let bytes = text.as_bytes();
    let mut lines: Vec<Line> = Vec::with_capacity(text.len() / 64 + 8);
    let mut start = 0;
    let mut at = 0;
    loop {
        while let Some(byte) = bytes.get(at)
            && !matches!(byte, b'\n' | b'\r')
        {
            at += 1;
        }
        let last = lines.last().and_then(|line| line.level);
        lines.push(judge_line(text, start..at, last));
        if at >= bytes.len() {
            return lines;
        }
        at += if bytes[at] == b'\r' && bytes.get(at + 1) == Some(&b'\n') {
            2
        } else {
            1
        };
        start = at;
    }
}

fn judge_line(text: &str, range: Range<usize>, last: Option<Level>) -> Line {
    let line = &text[range.clone()];
    let follows = last.is_some() && continues(line);
    let traced = follows && line.trim_start().starts_with("at ");
    let own = if traced { None } else { level_of(line) };
    Line {
        range,
        level: own.or(last.filter(|_| follows)),
        continues: own.is_none() && follows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_usual_formats() {
        let error = Some(Level::Error);
        let warning = Some(Level::Warning);
        let info = Some(Level::Info);
        let debug = Some(Level::Debug);
        for (line, wanted) in [
            ("2024-01-02 03:04:05 ERROR db: gone", error),
            ("[Tue Jan 02 03:04:05 2024] [warn] slow", warning),
            ("[core:error] [pid 1] x", error),
            ("ts=1 level=error msg=\"all INFO\"", error),
            ("time=\"x\" lvl=dbg", debug),
            ("E/Activity( 12): gone", error),
            ("01-02 03:04:05.678  1234  5678 W Tag: slow", warning),
            ("I0102 15:04:05.000001 1 a.go:1] started", info),
            ("<3>kernel gone", error),
            ("<14>app started", info),
            ("Jan  2 03:04:05 host app[12]: error: it failed", error),
            ("{\"time\":1,\"level\":\"warning\",\"msg\":\"ERROR\"}", warning),
            ("{\"level\":50,\"msg\":\"x\"}", error),
            ("{\"msg\":\"level\"}", None),
            ("src/a.c:3:4: warning: unused", warning),
            ("Error something", error),
            ("DEBUG", debug),
            ("[12:00:00 INF] started", info),
            ("2 errors found, no warning here", None),
            ("the error is elsewhere", None),
            ("", None),
            ("è una riga", None),
            ("10:00 log.level=WARN x", warning),
            ("2024-01-02 a T-shirt", None),
        ] {
            assert_eq!(level_of(line), wanted, "{line}");
        }
    }

    #[test]
    fn traces_belong_to_their_line() {
        let text = "ERROR x\r\n  at a.b(ErrorHandler)\r\nCaused by: y\r\n\r\n  z\nINFO w";
        let lines = read(text);
        let shown: Vec<_> = lines.iter().map(|line| (line.level, line.continues)).collect();
        let error = Some(Level::Error);
        assert_eq!(
            shown,
            [
                (error, false),
                (error, true),
                (error, true),
                (None, false),
                (None, false),
                (Some(Level::Info), false),
            ]
        );
        assert_eq!(&text[lines[2].range.clone()], "Caused by: y");
        assert_eq!(read("").len(), 1);
    }
}
