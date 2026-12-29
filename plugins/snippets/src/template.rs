use std::{collections::HashMap, iter::Peekable, ops::Range, str::CharIndices};

const VARIABLES: [&str; 10] = [
    "DATE",
    "TIME",
    "YEAR",
    "MONTH",
    "DAY",
    "FILE",
    "FILE_BASE",
    "PATH",
    "LINE",
    "SELECTION",
];
pub const HELP: &str =
    "$1  ${2:text}  ${3|one,two|}  $0  \\$\n$DATE $TIME $YEAR $MONTH $DAY\n$FILE $FILE_BASE $PATH $LINE $SELECTION";
const MAX_DEPTH: usize = 12;

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Text(String),
    Stop(u32, Option<Vec<Part>>),
    Variable(&'static str, Option<Vec<Part>>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub number: u32,
    pub range: Range<usize>,
}

#[derive(Debug, PartialEq)]
pub struct Expansion {
    pub text: String,
    pub stops: Vec<Stop>,
}

pub struct Layout<'a> {
    pub indent: &'a str,
    pub unit: &'a str,
    pub line_ending: &'a str,
}

struct Parser<'a> {
    source: &'a str,
    chars: Peekable<CharIndices<'a>>,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            chars: source.char_indices().peekable(),
        }
    }

    fn rest(&mut self) -> &'a str {
        let at = self.chars.peek().map_or(self.source.len(), |(at, _)| *at);
        &self.source[at..]
    }

    fn skip(&mut self, bytes: usize) {
        let target = self.source.len() - self.rest().len() + bytes;
        while self.chars.next_if(|(at, _)| *at < target).is_some() {}
    }

    fn parts(&mut self, nested: bool, depth: usize) -> Vec<Part> {
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut braces = 0;
        while let Some((_, c)) = self.chars.next() {
            match c {
                '\\' if self.chars.peek().is_some_and(|(_, c)| "\\$}".contains(*c)) => {
                    text.extend(self.chars.next().map(|(_, c)| c));
                }
                '}' if nested && braces == 0 => break,
                '$' if depth < MAX_DEPTH => match self.special(depth) {
                    Some(part) => {
                        if !text.is_empty() {
                            parts.push(Part::Text(std::mem::take(&mut text)));
                        }
                        parts.push(part);
                    }
                    None => text.push('$'),
                },
                _ => {
                    braces += i32::from(c == '{') - i32::from(c == '}');
                    text.push(c);
                }
            }
        }
        if !text.is_empty() {
            parts.push(Part::Text(text));
        }
        parts
    }

    fn special(&mut self, depth: usize) -> Option<Part> {
        let rest = self.rest();
        let braced = rest.starts_with('{');
        let inner = &rest[usize::from(braced)..];
        let digits = inner.bytes().take_while(u8::is_ascii_digit).count();
        let make: Box<dyn Fn(Option<Vec<Part>>) -> Part>;
        let length = if digits > 0 {
            let number = inner[..digits].parse().ok()?;
            make = Box::new(move |value| Part::Stop(number, value));
            digits
        } else {
            let length = inner
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            let name = VARIABLES.into_iter().find(|name| *name == &inner[..length])?;
            make = Box::new(move |value| Part::Variable(name, value));
            length
        };
        if !braced {
            self.skip(length);
            return Some(make(None));
        }
        let after = &inner[length..];
        if after.starts_with('}') {
            self.skip(length + 2);
            Some(make(None))
        } else if after.starts_with(':') {
            self.skip(length + 2);
            Some(make(Some(self.parts(true, depth + 1))))
        } else if after.starts_with('|')
            && let Some(end) = after.find("|}")
            && end > 0
        {
            let first = after[1..end].split(',').next().unwrap_or_default().to_owned();
            self.skip(length + 1 + end + 2);
            Some(make(Some(vec![Part::Text(first)])))
        } else {
            None
        }
    }
}

fn collect_defaults(parts: &[Part], found: &mut HashMap<u32, Vec<Part>>) {
    for part in parts {
        match part {
            Part::Stop(number, Some(value)) => {
                found.entry(*number).or_insert_with(|| value.clone());
                collect_defaults(value, found);
            }
            Part::Variable(_, Some(value)) => collect_defaults(value, found),
            _ => {}
        }
    }
}

struct Writer<'a> {
    layout: &'a Layout<'a>,
    variable: &'a dyn Fn(&str) -> String,
    defaults: HashMap<u32, Vec<Part>>,
    output: Expansion,
    line_start: bool,
}

impl Writer<'_> {
    fn text(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\r' => {}
                '\n' => {
                    self.output.text.push_str(self.layout.line_ending);
                    self.output.text.push_str(self.layout.indent);
                    self.line_start = true;
                }
                '\t' if self.line_start => self.output.text.push_str(self.layout.unit),
                _ => {
                    self.line_start = false;
                    self.output.text.push(c);
                }
            }
        }
    }

    fn value(&mut self, value: &str) {
        let written = &self.output.text;
        let line = &written[written.rfind('\n').map_or(0, |at| at + 1)..];
        let mut lead: String = line.chars().take_while(|c| matches!(c, ' ' | '\t')).collect();
        if !written.contains('\n') {
            lead.insert_str(0, self.layout.indent);
        }
        let common = value
            .lines()
            .skip(1)
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
            .min()
            .unwrap_or(0);
        for (index, line) in value.split('\n').enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if index > 0 {
                self.output.text.push_str(self.layout.line_ending);
                let body = line.get(common..).unwrap_or_default();
                if !body.is_empty() {
                    self.output.text.push_str(&lead);
                    self.output.text.push_str(body);
                }
            } else {
                self.output.text.push_str(line);
            }
        }
        self.line_start = false;
    }

    fn parts(&mut self, parts: &[Part], record: bool, depth: usize) {
        for part in parts {
            match part {
                Part::Text(text) => self.text(text),
                Part::Variable(name, default) => {
                    let value = (self.variable)(name);
                    match default {
                        Some(default) if value.is_empty() => self.parts(default, record, depth),
                        _ => self.value(&value),
                    }
                }
                Part::Stop(number, value) => {
                    let start = self.output.text.len();
                    match value {
                        Some(value) => self.parts(value, record, depth),
                        None if depth < MAX_DEPTH => {
                            if let Some(value) = self.defaults.get(number).cloned() {
                                self.parts(&value, false, depth + 1);
                            }
                        }
                        None => {}
                    }
                    if record {
                        self.output.stops.push(Stop {
                            number: *number,
                            range: start..self.output.text.len(),
                        });
                    }
                }
            }
        }
    }
}

pub fn expand(body: &str, layout: &Layout, variable: &dyn Fn(&str) -> String) -> Expansion {
    let parts = Parser::new(body).parts(false, 0);
    let mut defaults = HashMap::new();
    collect_defaults(&parts, &mut defaults);
    let mut writer = Writer {
        layout,
        variable,
        defaults,
        output: Expansion {
            text: String::new(),
            stops: Vec::new(),
        },
        line_start: false,
    };
    writer.parts(&parts, true, 0);
    let mut output = writer.output;
    if output.stops.iter().all(|stop| stop.number != 0) {
        output.stops.push(Stop {
            number: 0,
            range: output.text.len()..output.text.len(),
        });
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(body: &str) -> Expansion {
        let layout = Layout {
            indent: "  ",
            unit: "    ",
            line_ending: "\n",
        };
        expand(body, &layout, &|name| match name {
            "SELECTION" => "a\n\tb\n\t\tc".into(),
            "FILE" => "main.rs".into(),
            _ => String::new(),
        })
    }

    #[test]
    fn stops_mirrors_and_indentation() {
        let made = run("for ${1:i} < $1 {\n\t$0\n}");
        assert_eq!(made.text, "for i < i {\n      \n  }");
        assert_eq!(made.stops.iter().map(|s| s.number).collect::<Vec<_>>(), [1, 1, 0]);
        assert_eq!(made.stops[1].range, 8..9);
        assert_eq!(made.stops[2].range, 18..18);
    }

    #[test]
    fn nested_choices_escapes_and_variables() {
        assert_eq!(run("${1:a ${2:b}} ${3|x,y|}").text, "a b x");
        assert_eq!(
            run("\\$1 $FILE $this ${HOME} ${1:{x}}").text,
            "$1 main.rs $this ${HOME} {x}"
        );
        assert_eq!(run("${DATE:none}").text, "none");
        assert_eq!(run("{\n\t$SELECTION\n}").text, "{\n      a\n      b\n      \tc\n  }");
    }

    #[test]
    fn broken_templates_do_not_fail() {
        for body in [
            "$",
            "${",
            "${1",
            "${1:",
            "${1|a",
            "${1||}",
            "\\",
            "${é}",
            "${1:$1}",
            "${1:${1:x}}",
            "$99999999999",
        ] {
            run(body);
        }
        run(&"${1:".repeat(5000));
    }
}
