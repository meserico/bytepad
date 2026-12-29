use regex_lite::Regex;

pub struct Glob {
    regex: Option<Regex>,
    ranges: Vec<(i64, i64)>,
}

impl Glob {
    pub fn new(pattern: &str) -> Self {
        let anchored = pattern.contains('/');
        let pattern = pattern.strip_prefix('/').unwrap_or(pattern);
        let chars: Vec<char> = pattern.chars().collect();
        let mut builder = Builder {
            chars: &chars,
            closing: braces(&chars),
            out: String::from(if anchored { "^" } else { "^(?:.*/)?" }),
            ranges: Vec::new(),
        };
        builder.translate(0, chars.len(), false);
        builder.out.push('$');
        Self {
            regex: Regex::new(&builder.out).ok(),
            ranges: builder.ranges,
        }
    }

    pub fn matches(&self, path: &str) -> bool {
        let Some(found) = self.regex.as_ref().and_then(|regex| regex.captures(path)) else {
            return false;
        };
        self.ranges.iter().enumerate().all(|(index, (low, high))| {
            let Some(text) = found.get(index + 1).map(|m| m.as_str()) else {
                return true;
            };
            let digits = text.trim_start_matches(['+', '-']);
            let padded = digits.len() > 1 && digits.starts_with('0');
            !padded && text.parse::<i64>().is_ok_and(|n| (*low..=*high).contains(&n))
        })
    }
}

fn braces(chars: &[char]) -> Vec<Option<usize>> {
    let mut closing = vec![None; chars.len()];
    let mut open = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            '\\' => at += 1,
            '{' => open.push(at),
            '}' => {
                if let Some(start) = open.pop() {
                    closing[start] = Some(at);
                }
            }
            _ => {}
        }
        at += 1;
    }
    closing
}

struct Builder<'a> {
    chars: &'a [char],
    closing: Vec<Option<usize>>,
    out: String,
    ranges: Vec<(i64, i64)>,
}

impl Builder<'_> {
    fn literal(&mut self, c: char) {
        self.out.push_str(&regex_lite::escape(c.encode_utf8(&mut [0; 4])));
    }

    fn translate(&mut self, mut at: usize, end: usize, choices: bool) {
        while at < end {
            let c = self.chars[at];
            at += 1;
            match c {
                '\\' if at < end => {
                    self.literal(self.chars[at]);
                    at += 1;
                }
                '*' if self.chars.get(at) == Some(&'*') && at < end => {
                    at += 1;
                    let slash = at > 2 && self.chars[at - 3] == '/' && self.chars.get(at) == Some(&'/') && at < end;
                    if slash {
                        self.out.push_str("(?:.*/)?");
                        at += 1;
                    } else {
                        self.out.push_str(".*");
                    }
                }
                '*' => self.out.push_str("[^/]*"),
                '?' => self.out.push_str("[^/]"),
                '[' => at = self.set(at, end),
                '{' => at = self.group(at, end),
                ',' if choices => self.out.push('|'),
                _ => self.literal(c),
            }
        }
    }

    fn set(&mut self, start: usize, end: usize) -> usize {
        let mut close = start + usize::from(self.chars.get(start) == Some(&'!'));
        let first = close;
        while close < end && (self.chars[close] != ']' || close == first) {
            if self.chars[close] == '/' {
                close = end;
                break;
            }
            close += if self.chars[close] == '\\' { 2 } else { 1 };
        }
        if close >= end {
            self.literal('[');
            return start;
        }
        self.out.push_str(if first > start { "[^/" } else { "[" });
        let mut at = first;
        while at < close {
            let c = self.chars[at];
            if c == '-' && at > first && at + 1 < close {
                self.out.push('-');
            } else {
                let c = if c == '\\' && at + 1 < close {
                    at += 1;
                    self.chars[at]
                } else {
                    c
                };
                if !c.is_alphanumeric() && c.is_ascii() {
                    self.out.push('\\');
                }
                self.out.push(c);
            }
            at += 1;
        }
        self.out.push(']');
        close + 1
    }

    fn group(&mut self, start: usize, end: usize) -> usize {
        let Some(close) = self.closing[start - 1].filter(|close| *close < end) else {
            self.literal('{');
            return start;
        };
        let inside: String = self.chars[start..close].iter().collect();
        let range = inside
            .split_once("..")
            .and_then(|(low, high)| Some((low.parse().ok()?, high.parse().ok()?)));
        if let Some((low, high)) = range {
            self.ranges.push((i64::min(low, high), i64::max(low, high)));
            self.out.push_str("([+-]?[0-9]+)");
            return close + 1;
        }
        if !self.has_choices(start, close) {
            self.literal('{');
            self.translate(start, close, false);
            self.literal('}');
            return close + 1;
        }
        self.out.push_str("(?:");
        self.translate(start, close, true);
        self.out.push(')');
        close + 1
    }

    fn has_choices(&self, mut at: usize, close: usize) -> bool {
        while at < close {
            match self.chars[at] {
                ',' => return true,
                '\\' => at += 1,
                '{' => at = self.closing[at].unwrap_or(at),
                _ => {}
            }
            at += 1;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(pattern: &str, yes: &[&str], no: &[&str]) {
        let glob = Glob::new(pattern);
        yes.iter()
            .for_each(|path| assert!(glob.matches(path), "{pattern} {path}"));
        no.iter()
            .for_each(|path| assert!(!glob.matches(path), "{pattern} {path}"));
    }

    #[test]
    fn stars_and_slashes() {
        check("*", &["a", "x/y.rs", ".hidden"], &[]);
        check("*.rs", &["a.rs", "x/y/b.rs"], &["a.rsx", "a_rs"]);
        check("/*.rs", &["a.rs"], &["x/a.rs"]);
        check("src/*.rs", &["src/a.rs"], &["a/src/a.rs", "src/x/a.rs"]);
        check("src/**.rs", &["src/a.rs", "src/x/a.rs"], &["a.rs"]);
        check("a/**/z", &["a/z", "a/b/z", "a/b/c/z"], &["az", "a/bz"]);
        check("**/x", &["a/x", "a/b/x"], &["a/xy"]);
        check("a?c", &["abc", "aèc"], &["ac", "a/c"]);
        check("Makefile", &["Makefile", "x/Makefile"], &["makefile"]);
    }

    #[test]
    fn sets_and_braces() {
        check("[ab-d].x", &["a.x", "c.x"], &["e.x", "-.x"]);
        check("[!ab].x", &["c.x"], &["a.x"]);
        check("[a.x", &["[a.x"], &["a.x"]);
        check("a[/]b", &["a[/]b"], &["a/b"]);
        check("*.{js,ts{,x}}", &["a.js", "a.ts", "a.tsx"], &["a.jsx"]);
        check("{package.json,.x*}", &["package.json", "d/.xrc"], &["package_json"]);
        check("{single}.x", &["{single}.x"], &["single.x"]);
        check("{a,b", &["{a,b"], &["a"]);
        check("f{1..12}", &["f1", "f12"], &["f0", "f13", "f01", "fx"]);
        check("f{-3..3}", &["f-3", "f0"], &["f-4"]);
        check(r"a\*b", &["a*b"], &["axb"]);
        check(r"{a\,b,c}", &["a,b", "c"], &["a"]);
        for odd in [
            "", "[", "]", "{", "}", "{}", "[!", "[]", "\\", "{..}", "[z-a]", "***", "{{a}", "[^\\]",
        ] {
            Glob::new(odd).matches("a");
        }
    }
}
