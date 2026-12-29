const KEYWORDS: &[(&str, &str)] = &[
    ("df", "display: flex"),
    ("dif", "display: inline-flex"),
    ("dg", "display: grid"),
    ("dig", "display: inline-grid"),
    ("db", "display: block"),
    ("di", "display: inline"),
    ("dib", "display: inline-block"),
    ("dn", "display: none"),
    ("dc", "display: contents"),
    ("dt", "display: table"),
    ("posa", "position: absolute"),
    ("posr", "position: relative"),
    ("posf", "position: fixed"),
    ("poss", "position: sticky"),
    ("jcc", "justify-content: center"),
    ("jcs", "justify-content: flex-start"),
    ("jce", "justify-content: flex-end"),
    ("jcsb", "justify-content: space-between"),
    ("jcsa", "justify-content: space-around"),
    ("jcse", "justify-content: space-evenly"),
    ("aic", "align-items: center"),
    ("ais", "align-items: flex-start"),
    ("aie", "align-items: flex-end"),
    ("aib", "align-items: baseline"),
    ("aist", "align-items: stretch"),
    ("asc", "align-self: center"),
    ("ass", "align-self: flex-start"),
    ("ase", "align-self: flex-end"),
    ("asst", "align-self: stretch"),
    ("acc", "align-content: center"),
    ("pic", "place-items: center"),
    ("pcc", "place-content: center"),
    ("fxdc", "flex-direction: column"),
    ("fxdr", "flex-direction: row"),
    ("fxww", "flex-wrap: wrap"),
    ("fxwn", "flex-wrap: nowrap"),
    ("tac", "text-align: center"),
    ("tal", "text-align: left"),
    ("tar", "text-align: right"),
    ("taj", "text-align: justify"),
    ("tdn", "text-decoration: none"),
    ("tdu", "text-decoration: underline"),
    ("ttu", "text-transform: uppercase"),
    ("ttl", "text-transform: lowercase"),
    ("ttc", "text-transform: capitalize"),
    ("ttn", "text-transform: none"),
    ("toe", "text-overflow: ellipsis"),
    ("fwb", "font-weight: bold"),
    ("fwn", "font-weight: normal"),
    ("fsi", "font-style: italic"),
    ("fsn", "font-style: normal"),
    ("ovh", "overflow: hidden"),
    ("ova", "overflow: auto"),
    ("ovs", "overflow: scroll"),
    ("ovv", "overflow: visible"),
    ("ovxa", "overflow-x: auto"),
    ("ovya", "overflow-y: auto"),
    ("vh", "visibility: hidden"),
    ("vv", "visibility: visible"),
    ("vam", "vertical-align: middle"),
    ("vat", "vertical-align: top"),
    ("vab", "vertical-align: bottom"),
    ("wsn", "white-space: nowrap"),
    ("wsp", "white-space: pre"),
    ("wspw", "white-space: pre-wrap"),
    ("wbba", "word-break: break-all"),
    ("curp", "cursor: pointer"),
    ("curd", "cursor: default"),
    ("curm", "cursor: move"),
    ("curna", "cursor: not-allowed"),
    ("pen", "pointer-events: none"),
    ("usn", "user-select: none"),
    ("bxzbb", "box-sizing: border-box"),
    ("bdn", "border: none"),
    ("bgn", "background: none"),
    ("lisn", "list-style: none"),
    ("oln", "outline: none"),
    ("fll", "float: left"),
    ("flr", "float: right"),
    ("fln", "float: none"),
    ("cb", "clear: both"),
    ("ofc", "object-fit: cover"),
    ("ofct", "object-fit: contain"),
    ("cc", "color: currentColor"),
];

const PROPERTIES: &[(&str, &str, bool)] = &[
    ("m", "margin", true),
    ("mt", "margin-top", true),
    ("mr", "margin-right", true),
    ("mb", "margin-bottom", true),
    ("ml", "margin-left", true),
    ("mi", "margin-inline", true),
    ("mbl", "margin-block", true),
    ("p", "padding", true),
    ("pt", "padding-top", true),
    ("pr", "padding-right", true),
    ("pb", "padding-bottom", true),
    ("pl", "padding-left", true),
    ("pi", "padding-inline", true),
    ("pbl", "padding-block", true),
    ("w", "width", true),
    ("h", "height", true),
    ("miw", "min-width", true),
    ("maw", "max-width", true),
    ("mih", "min-height", true),
    ("mah", "max-height", true),
    ("t", "top", true),
    ("r", "right", true),
    ("b", "bottom", true),
    ("l", "left", true),
    ("ins", "inset", true),
    ("g", "gap", true),
    ("rg", "row-gap", true),
    ("cg", "column-gap", true),
    ("fz", "font-size", true),
    ("ff", "font-family", true),
    ("fw", "font-weight", false),
    ("lh", "line-height", false),
    ("lts", "letter-spacing", true),
    ("ti", "text-indent", true),
    ("c", "color", true),
    ("bg", "background", true),
    ("bgc", "background-color", true),
    ("bgi", "background-image", true),
    ("bgs", "background-size", true),
    ("bgp", "background-position", true),
    ("bd", "border", true),
    ("bdt", "border-top", true),
    ("bdr", "border-right", true),
    ("bdb", "border-bottom", true),
    ("bdl", "border-left", true),
    ("bdw", "border-width", true),
    ("bdc", "border-color", true),
    ("bdrs", "border-radius", true),
    ("bxsh", "box-shadow", true),
    ("tsh", "text-shadow", true),
    ("ol", "outline", true),
    ("olo", "outline-offset", true),
    ("z", "z-index", false),
    ("op", "opacity", false),
    ("ord", "order", false),
    ("fx", "flex", false),
    ("fxg", "flex-grow", false),
    ("fxs", "flex-shrink", false),
    ("fxb", "flex-basis", true),
    ("gtc", "grid-template-columns", true),
    ("gtr", "grid-template-rows", true),
    ("gc", "grid-column", false),
    ("gr", "grid-row", false),
    ("ga", "grid-area", false),
    ("ar", "aspect-ratio", false),
    ("trs", "transition", true),
    ("trf", "transform", true),
    ("anim", "animation", true),
    ("fil", "filter", true),
    ("cnt", "content", true),
    ("cur", "cursor", true),
    ("d", "display", true),
    ("pos", "position", true),
    ("ov", "overflow", true),
    ("ta", "text-align", true),
    ("td", "text-decoration", true),
    ("jc", "justify-content", true),
    ("ai", "align-items", true),
    ("as", "align-self", true),
    ("fxd", "flex-direction", true),
    ("fxw", "flex-wrap", true),
];

fn color(text: &str) -> Option<String> {
    let digits = text.strip_prefix('#')?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        1 => Some(format!("#{}", digits.repeat(3))),
        2 => Some(format!("#{}", digits.repeat(3))),
        3 | 4 | 6 | 8 => Some(text.into()),
        _ => None,
    }
}

fn value(text: &str, has_unit: bool) -> Option<String> {
    let mut values = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let negative = rest.starts_with('-');
        let body = rest.strip_prefix('-').unwrap_or(rest);
        let end = body.find('-').unwrap_or(body.len());
        let (part, after) = body.split_at(end);
        rest = after.strip_prefix('-').unwrap_or(after);
        if after == "-" {
            return None;
        }
        let digits = part.bytes().take_while(|b| b.is_ascii_digit() || *b == b'.').count();
        let (number, unit) = part.split_at(digits);
        if digits == 0 {
            let word = match unit {
                "a" | "auto" => "auto".into(),
                "i" => "inherit".into(),
                "0" => "0".into(),
                _ => color(unit)?,
            };
            if negative {
                return None;
            }
            values.push(word);
            continue;
        }
        if number.parse::<f64>().is_err() {
            return None;
        }
        let number = if number.starts_with('.') {
            format!("0{number}")
        } else {
            number.to_owned()
        };
        let zero = number.bytes().all(|b| matches!(b, b'0' | b'.'));
        let unit = match unit {
            "" if zero || !has_unit => "",
            "" if number.contains('.') => "em",
            "" => "px",
            "p" | "%" => "%",
            "e" => "em",
            "r" => "rem",
            "px" | "em" | "rem" | "vh" | "vw" | "vmin" | "vmax" | "ch" | "fr" | "ms" | "s" | "deg" | "pt" | "dvh" => {
                unit
            }
            _ => return None,
        };
        let sign = if negative { "-" } else { "" };
        values.push(format!("{sign}{number}{unit}"));
    }
    Some(values.join(" "))
}

fn declaration(text: &str) -> Option<(String, bool)> {
    let (text, important) = text.strip_suffix('!').map_or((text, ""), |text| (text, " !important"));
    if let Some((_, known)) = KEYWORDS.iter().find(|(key, _)| *key == text) {
        return Some((format!("{known}{important}"), false));
    }
    let letters = text.bytes().take_while(u8::is_ascii_lowercase).count();
    let (name, given) = text.split_at(letters);
    let find = |name: &str| PROPERTIES.iter().find(|(key, ..)| *key == name);
    if let Some((_, property, has_unit)) = find(name) {
        let given = value(given.strip_prefix(':').unwrap_or(given), *has_unit)?;
        return Some((format!("{property}: {given}{important}"), given.is_empty()));
    }
    let (_, property, _) = find(name.strip_suffix('a')?).filter(|_| given.is_empty())?;
    let accepts = property.starts_with("margin")
        || matches!(
            *property,
            "width" | "height" | "top" | "right" | "bottom" | "left" | "inset"
        );
    accepts.then(|| (format!("{property}: auto{important}"), false))
}

pub fn expand(source: &str, semicolon: bool, indent: &str) -> Option<(String, Option<usize>)> {
    let mut text = String::new();
    let mut caret = None;
    for (index, part) in source.split('+').enumerate() {
        let (declaration, empty) = declaration(part)?;
        if index > 0 {
            text.push('\n');
            text.push_str(indent);
        }
        let important = declaration.len() - declaration.trim_end_matches(" !important").len();
        text.push_str(&declaration);
        if empty {
            caret.get_or_insert(text.len() - important);
        }
        if semicolon {
            text.push(';');
        }
    }
    Some((text, caret))
}

pub fn before(line: &str) -> &str {
    let part = |c: char| !(c.is_ascii_alphanumeric() || "-.#%!+:".contains(c));
    let start = line.char_indices().rev().find(|(_, c)| part(*c));
    line[start.map_or(0, |(at, c)| at + c.len_utf8())..].trim_start_matches(['+', ':', '-', '.'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations() {
        for (source, expected) in [
            ("m10", "margin: 10px;"),
            ("p10-20", "padding: 10px 20px;"),
            ("m-10--5p", "margin: -10px -5%;"),
            ("w100p", "width: 100%;"),
            ("df", "display: flex;"),
            ("fz14!", "font-size: 14px !important;"),
            ("lh1.5", "line-height: 1.5;"),
            ("fz1.5", "font-size: 1.5em;"),
            ("bgc#f", "background-color: #fff;"),
            ("c#0af", "color: #0af;"),
            ("m0-a", "margin: 0 auto;"),
            ("ma", "margin: auto;"),
            ("z-1", "z-index: -1;"),
            ("posa+t0", "position: absolute;\ntop: 0;"),
        ] {
            assert_eq!(expand(source, true, "").unwrap().0, expected, "{source}");
        }
        assert_eq!(expand("bgc", true, ""), Some(("background-color: ;".into(), Some(18))));
        assert_eq!(expand("w50", false, "").unwrap().0, "width: 50px");
        for bad in ["", "foo", "m10q", "m1.2.3", "c#é", "é", "m10-", "+", "pa"] {
            assert_eq!(expand(bad, true, ""), None, "{bad}");
        }
    }

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<&str> = KEYWORDS
            .iter()
            .map(|k| k.0)
            .chain(PROPERTIES.iter().map(|p| p.0))
            .collect();
        keys.sort();
        let count = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), count);
        assert_eq!(before("a { m10"), "m10");
        assert_eq!(before("  é"), "");
    }
}
