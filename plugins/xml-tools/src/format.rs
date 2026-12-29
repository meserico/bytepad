use crate::scan::{Kind, Scan, Token, is_space};

const MAX_INDENT: usize = 500;

pub struct Style<'a> {
    pub unit: &'a str,
    pub newline: &'a str,
    pub base: &'a str,
}

struct Plan {
    close: Vec<usize>,
    verbatim: Vec<bool>,
}

fn is_blank(text: &str, token: &Token) -> bool {
    token.kind == Kind::Text && is_space(&text[token.range.clone()])
}

fn plan(text: &str, scan: &Scan) -> Plan {
    let mut close: Vec<usize> = vec![0; scan.tokens.len()];
    let mut verbatim = vec![false; scan.tokens.len()];
    let mut open: Vec<(usize, bool)> = Vec::with_capacity(64);
    for (index, token) in scan.tokens.iter().enumerate() {
        if token.kind == Kind::Close {
            if let Some((start, has_children)) = open.pop() {
                close[start] = index;
                verbatim[start] |= !has_children;
            }
            continue;
        }
        let Some(parent) = open.last_mut() else {
            if token.kind == Kind::Open {
                verbatim[index] = keeps_space(text, scan, token);
                open.push((index, false));
            }
            continue;
        };
        if matches!(token.kind, Kind::Text | Kind::Cdata) {
            verbatim[parent.0] |= !is_blank(text, token);
            continue;
        }
        parent.1 = true;
        if token.kind == Kind::Open {
            verbatim[index] = !token.attributes.is_empty() && keeps_space(text, scan, token);
            open.push((index, false));
        }
    }
    Plan { close, verbatim }
}

#[inline(never)]
fn keeps_space(text: &str, scan: &Scan, token: &Token) -> bool {
    let mut attributes = scan.attributes[token.attributes.clone()].iter();
    attributes
        .any(|a| a.name.len() == 9 && &text[a.name.clone()] == "xml:space" && &text[a.value.clone()] == "preserve")
}

struct Writer<'a> {
    text: &'a str,
    scan: &'a Scan,
    plan: Plan,
    style: Option<&'a Style<'a>>,
    pad: String,
    out: String,
}

impl Writer<'_> {
    fn line(&mut self, depth: usize) {
        let Some(style) = self.style else { return };
        let depth = depth.min(MAX_INDENT);
        let fixed = style.newline.len() + style.base.len();
        while self.pad.len() < fixed + depth * style.unit.len() {
            self.pad.push_str(style.unit);
        }
        self.out.push_str(&self.pad[..fixed + depth * style.unit.len()]);
    }

    fn tag(&mut self, token: &Token, depth: usize) {
        self.out.push_str(&self.text[token.range.start..token.name.end]);
        for index in token.attributes.clone() {
            let attribute = &self.scan.attributes[index];
            if attribute.breaks && self.style.is_some() {
                self.line(depth + 2);
            } else {
                self.out.push(' ');
            }
            if attribute.name.end + 2 == attribute.value.start {
                self.out.push_str(&self.text[attribute.range()]);
            } else {
                self.out.push_str(&self.text[attribute.name.clone()]);
                self.out.push('=');
                self.out
                    .push_str(&self.text[attribute.value.start - 1..attribute.value.end + 1]);
            }
        }
        self.out.push_str(if token.kind == Kind::Empty { "/>" } else { ">" });
    }

    fn end_tag(&mut self, token: &Token) {
        self.out.push_str(&self.text[token.range.start..token.name.end]);
        self.out.push('>');
    }

    fn element(&mut self, index: usize, depth: usize) -> usize {
        let token = &self.scan.tokens[index];
        self.tag(token, depth);
        if !self.plan.verbatim[index] {
            return index;
        }
        let close = self.plan.close[index];
        let end = &self.scan.tokens[close];
        self.out.push_str(&self.text[token.range.end..end.range.start]);
        self.end_tag(end);
        close
    }

    fn write(mut self) -> String {
        let mut depth = 0usize;
        let mut index = 0;
        let mut same_line = false;
        while let Some(token) = self.scan.tokens.get(index) {
            if is_blank(self.text, token) {
                same_line = !self.text[token.range.clone()].contains(['\n', '\r']);
                index += 1;
                continue;
            }
            if token.kind == Kind::Close {
                depth = depth.saturating_sub(1);
            }
            let glued = matches!(token.kind, Kind::Text | Kind::Cdata);
            if self.style.is_some() && !self.out.is_empty() && !glued {
                if same_line && token.kind == Kind::Comment {
                    self.out.push(' ');
                } else {
                    self.line(depth);
                }
            }
            same_line = false;
            if matches!(token.kind, Kind::Open | Kind::Empty) {
                let next = self.element(index, depth);
                depth += usize::from(next == index && token.kind == Kind::Open);
                index = next;
            } else if token.kind == Kind::Close {
                self.end_tag(token);
            } else {
                self.out.push_str(&self.text[token.range.clone()]);
            }
            index += 1;
        }
        self.out
    }
}

pub fn format(text: &str, scan: &Scan, style: &Style) -> String {
    let writer = Writer {
        text,
        scan,
        plan: plan(text, scan),
        style: Some(style),
        pad: format!("{}{}", style.newline, style.base),
        out: String::with_capacity(text.len() * 3 / 2),
    };
    writer.write()
}

pub fn minify(text: &str, scan: &Scan) -> String {
    let writer = Writer {
        text,
        scan,
        plan: plan(text, scan),
        style: None,
        pad: String::new(),
        out: String::with_capacity(text.len()),
    };
    writer.write()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::scan;

    fn pretty(text: &str) -> String {
        let style = Style {
            unit: "  ",
            newline: "\n",
            base: "",
        };
        let scan = scan(text, true);
        assert_eq!(scan.problem, None);
        format(text, &scan, &style)
    }

    fn small(text: &str) -> String {
        minify(text, &scan(text, true))
    }

    #[test]
    fn indents_structure_and_keeps_content() {
        let text = "<?xml version=\"1.0\"?><!DOCTYPE r><r a = '1'  b=\"2\"><x/><p>one <b>two</b>\n three</p>\
                    <!-- note --><d><![CDATA[ <x> ]]></d><e></e><s> </s><n><m>1</m></n></r>";
        let expected = "<?xml version=\"1.0\"?>\n<!DOCTYPE r>\n<r a='1' b=\"2\">\n  <x/>\n  \
                        <p>one <b>two</b>\n three</p>\n  <!-- note -->\n  <d><![CDATA[ <x> ]]></d>\n  <e></e>\n  \
                        <s> </s>\n  <n>\n    <m>1</m>\n  </n>\n</r>";
        assert_eq!(pretty(text), expected);
        assert_eq!(pretty(expected), expected);
        assert_eq!(small(expected), text.replace(" = ", "=").replace("'1'  ", "'1' "));
    }

    #[test]
    fn keeps_broken_attributes_trailing_comments_and_preserved_space() {
        let text = "<a x=\"1\"\n      y=\"2\">\n<b/> <!-- same line -->\n<c xml:space=\"preserve\"> <d/> </c></a>";
        let expected =
            "<a x=\"1\"\n    y=\"2\">\n  <b/> <!-- same line -->\n  <c xml:space=\"preserve\"> <d/> </c>\n</a>";
        assert_eq!(pretty(text), expected);
        assert_eq!(pretty(expected), expected);
    }

    #[test]
    fn formats_fragments() {
        assert_eq!(pretty("<a/><b/>"), "<a/>\n<b/>");
        assert_eq!(pretty(""), "");
        assert_eq!(pretty("text <a/> more"), "text \n<a/> more");
    }
}
