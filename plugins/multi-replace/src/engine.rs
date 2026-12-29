use crate::shared::{find_start, literal_start};
use regex_lite::{Captures, Regex, RegexBuilder};
use std::{collections::HashMap, ops::Range};

pub type Pair = (String, String);

#[derive(Clone, Copy, Default)]
pub struct Options {
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub list_order: bool,
}

pub struct Match {
    pub range: Range<usize>,
    pub pair: usize,
    pub text: String,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn fold(c: char, match_case: bool) -> char {
    if match_case {
        return c;
    }
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

fn is_whole(text: &str, range: &Range<usize>) -> bool {
    let edge =
        |outside: Option<char>, inside: Option<char>| !(outside.is_some_and(is_word) && inside.is_some_and(is_word));
    let inside = &text[range.clone()];
    edge(text[..range.start].chars().next_back(), inside.chars().next())
        && edge(text[range.end..].chars().next(), inside.chars().next_back())
}

#[derive(Default)]
struct Node {
    next: HashMap<char, usize>,
    pair: Option<usize>,
}

struct Trie {
    nodes: Vec<Node>,
    ascii: [bool; 128],
}

impl Trie {
    fn new(pairs: &[Pair], match_case: bool) -> Self {
        let mut trie = Self {
            nodes: vec![Node::default()],
            ascii: [false; 128],
        };
        for (index, (find, _)) in pairs.iter().enumerate().filter(|(_, pair)| !pair.0.is_empty()) {
            let mut node = 0;
            for (depth, c) in find.chars().map(|c| fold(c, match_case)).enumerate() {
                if depth == 0 && c.is_ascii() {
                    trie.ascii[c as usize] = true;
                }
                let fresh = trie.nodes.len();
                node = *trie.nodes[node].next.entry(c).or_insert(fresh);
                if node == fresh {
                    trie.nodes.push(Node::default());
                }
            }
            trie.nodes[node].pair.get_or_insert(index);
        }
        trie
    }

    fn longest_or_first(&self, text: &str, range: Range<usize>, options: Options) -> Option<(usize, usize)> {
        let mut node = 0;
        let mut best: Option<(usize, usize)> = None;
        for (offset, c) in text[range.clone()].char_indices() {
            let c = fold(c, options.match_case);
            if offset == 0 && c.is_ascii() && !self.ascii[c as usize] {
                return None;
            }
            let Some(next) = self.nodes[node].next.get(&c) else {
                break;
            };
            node = *next;
            if let Some(pair) = self.nodes[node].pair {
                let end = range.start + offset + text[range.start + offset..].chars().next().map_or(0, char::len_utf8);
                let fits = !options.whole_word || is_whole(text, &(range.start..end));
                if fits && (!options.list_order || best.is_none_or(|(_, other)| pair < other)) {
                    best = Some((end, pair));
                }
            }
        }
        best
    }
}

fn literal(text: &str, range: Range<usize>, pairs: &[Pair], options: Options) -> Vec<Match> {
    let trie = Trie::new(pairs, options.match_case);
    let mut found = Vec::new();
    let mut at = range.start;
    let bytes = &text.as_bytes()[..range.end];
    let any = pairs.iter().any(|pair| {
        pair.0
            .chars()
            .next()
            .is_some_and(|c| !fold(c, options.match_case).is_ascii())
    });
    let foreign = any || !options.match_case;
    let starts: [bool; 256] = std::array::from_fn(|b| match b < 128 {
        true => trie.ascii[fold(b as u8 as char, options.match_case) as usize],
        false => foreign && b >= 0xc0,
    });
    loop {
        let rest = bytes.get(at..).unwrap_or_default();
        let Some(offset) = rest.iter().position(|b| starts[usize::from(*b)]) else {
            break;
        };
        at += offset;
        match trie.longest_or_first(text, at..range.end, options) {
            Some((end, pair)) => {
                found.push(Match {
                    range: at..end,
                    pair,
                    text: pairs[pair].1.clone(),
                });
                at = end;
            }
            None => at += text[at..].chars().next().map_or(1, char::len_utf8),
        }
    }
    found
}

pub fn expand(template: &str, captures: &Captures) -> String {
    let group = |name: &str| match name.parse::<usize>() {
        Ok(index) => captures.get(index),
        Err(_) => captures.name(name),
    };
    let mut out = String::new();
    let mut rest = template;
    while let Some(at) = rest.find(['\\', '$']) {
        out.push_str(&rest[..at]);
        let sign = rest.as_bytes()[at];
        let after = &rest[at + 1..];
        let digits = after.bytes().take(2).take_while(u8::is_ascii_digit).count();
        let next = after.chars().next();
        rest = after;
        if digits > 0 {
            let two = after[..digits].parse::<usize>().unwrap_or(0);
            let used = if digits == 2 && two >= captures.len() {
                1
            } else {
                digits
            };
            out.push_str(group(&after[..used]).map_or("", |m| m.as_str()));
            rest = &after[used..];
        } else if sign == b'$'
            && next == Some('{')
            && let Some(end) = after.find('}')
        {
            out.push_str(group(&after[1..end]).map_or("", |m| m.as_str()));
            rest = &after[end + 1..];
        } else if sign == b'$' && matches!(next, Some('$' | '&')) {
            out.push_str(if next == Some('$') {
                "$"
            } else {
                group("0").map_or("", |m| m.as_str())
            });
            rest = &after[1..];
        } else if sign == b'$' {
            out.push('$');
        } else {
            match next {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some(c @ ('\\' | '$')) => out.push(c),
                Some(c) => out.extend(['\\', c]),
                None => out.push('\\'),
            }
            rest = &after[next.map_or(0, char::len_utf8)..];
        }
    }
    out + rest
}

fn patterns(text: &str, range: Range<usize>, pairs: &[Pair], options: Options) -> Result<Vec<Match>, String> {
    struct Rule {
        pair: usize,
        regex: Regex,
        start: Vec<u8>,
        next: Option<Range<usize>>,
    }
    impl Rule {
        fn seek(&mut self, text: &str, from: usize) {
            let from = match self.start.is_empty() {
                true => Some(from),
                false => find_start(text, from, &self.start),
            };
            self.next = from.and_then(|from| self.regex.find_at(text, from)).map(|m| m.range());
        }
    }
    let text = &text[..range.end];
    let mut rules = Vec::new();
    for (pair, (find, _)) in pairs.iter().enumerate().filter(|(_, pair)| !pair.0.is_empty()) {
        let source = match options.whole_word {
            true => format!(r"\b(?:{find})\b"),
            false => find.clone(),
        };
        let mut builder = RegexBuilder::new(&source);
        builder
            .multi_line(true)
            .crlf(true)
            .case_insensitive(!options.match_case);
        let regex = builder.build().map_err(|_| find.clone())?;
        let mut rule = Rule {
            pair,
            regex,
            start: literal_start(find),
            next: None,
        };
        rule.seek(text, range.start);
        rules.push(rule);
    }
    let mut found: Vec<Match> = Vec::new();
    let mut at = range.start;
    let mut last_end = None;
    loop {
        for rule in &mut rules {
            if rule.next.as_ref().is_some_and(|next| next.start < at) {
                rule.seek(text, at);
            }
        }
        let rank = |rule: &&Rule| {
            let next = rule.next.clone().unwrap_or(0..0);
            let size = if options.list_order { 0 } else { usize::MAX - next.len() };
            (next.start, size, rule.pair)
        };
        let Some(rule) = rules.iter().filter(|rule| rule.next.is_some()).min_by_key(rank) else {
            break;
        };
        let range = rule.next.clone().unwrap_or(at..at);
        if !range.is_empty() || last_end != Some(range.start) {
            let captures = rule.regex.captures_at(text, range.start);
            found.push(Match {
                range: range.clone(),
                pair: rule.pair,
                text: captures.map_or_else(String::new, |c| expand(&pairs[rule.pair].1, &c)),
            });
        }
        last_end = Some(range.end);
        at = range.end;
        if range.is_empty() {
            match text[at..].chars().next() {
                Some(c) => at += c.len_utf8(),
                None => break,
            }
        }
    }
    Ok(found)
}

pub fn pattern_cost(pattern: &str) -> usize {
    if literal_start(pattern).is_empty() { 2600 } else { 800 }
}

pub fn find_all(text: &str, range: Range<usize>, pairs: &[Pair], options: Options) -> Result<Vec<Match>, String> {
    if options.regex {
        patterns(text, range, pairs, options)
    } else {
        Ok(literal(text, range, pairs, options))
    }
}

pub fn parse_pairs(text: &str) -> Vec<Pair> {
    let lines = text.split(['\n', '\r']).filter(|line| !line.is_empty());
    lines
        .map(|line| {
            let mut cells = line.split('\t');
            let mut cell = || cells.next().unwrap_or("").to_owned();
            (cell(), cell())
        })
        .filter(|pair| !pair.0.is_empty())
        .collect()
}

pub fn write_pairs(pairs: &[Pair]) -> String {
    pairs.iter().map(|(find, with)| format!("{find}\t{with}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, pairs: &[(&str, &str)], options: Options) -> String {
        let pairs: Vec<Pair> = pairs.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
        let mut out = String::new();
        let mut at = 0;
        for found in find_all(text, 0..text.len(), &pairs, options).unwrap() {
            out += &text[at..found.range.start];
            out += &found.text;
            at = found.range.end;
        }
        out + &text[at..]
    }

    const REGEX: Options = Options {
        match_case: true,
        whole_word: false,
        regex: true,
        list_order: false,
    };

    #[test]
    fn swaps_in_one_pass() {
        let options = Options::default();
        assert_eq!(
            run("cat DOG cat", &[("cat", "dog"), ("dog", "cat")], options),
            "dog cat dog"
        );
        assert_eq!(
            run("abc ab a", &[("a", "1"), ("ab", "2"), ("abc", "3")], options),
            "3 2 1"
        );
        let order = Options {
            list_order: true,
            ..options
        };
        assert_eq!(run("abc", &[("a", "1"), ("abc", "3")], order), "1bc");
        assert_eq!(run("Perché È", &[("È", "e"), ("", "x")], options), "Perché e");
    }

    #[test]
    fn whole_words_and_case() {
        let options = Options {
            whole_word: true,
            match_case: true,
            ..Options::default()
        };
        assert_eq!(
            run("cat cats Cat cat_ (cat)", &[("cat", "x")], options),
            "x cats Cat cat_ (x)"
        );
        assert_eq!(run("a+b", &[("+", "-")], options), "a-b");
        let regex = Options { regex: true, ..options };
        assert_eq!(run("cat cats", &[("cat|dog", "x")], regex), "x cats");
    }

    #[test]
    fn expressions_with_groups() {
        assert_eq!(run("a=1, b=2", &[(r"(\w)=(\d)", r"$2=\1")], REGEX), "1=a, 2=b");
        assert_eq!(run("x1", &[(r"(?P<n>\d)", r"${n}0\t$$\$")], REGEX), "x10\t$$");
        assert_eq!(run("one\r\ntwo\r\n", &[("$", ";")], REGEX), "one;\r\ntwo;\r\n;");
        assert_eq!(run("aé", &[("x*", "-")], REGEX), "-a-é-");
        assert_eq!(run("ab", &[("a", "b"), ("b", "a"), ("ab", "z")], REGEX), "z");
        assert!(find_all("a", 0..1, &[("(".into(), String::new())], REGEX).is_err());
    }

    #[test]
    fn pairs_as_text() {
        let pairs = parse_pairs("a\tb\r\nc\n\n\tno\n");
        assert_eq!(pairs, [("a".into(), "b".into()), ("c".into(), String::new())]);
        assert_eq!(parse_pairs(&write_pairs(&pairs)), pairs);
    }
}
