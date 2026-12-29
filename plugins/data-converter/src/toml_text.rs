use crate::{
    json::quote,
    value::{Fault, MAX_DEPTH, Problem, Value, decimal, fail, radix},
};
use toml::de::{DeTable, DeValue};

const MAX_LENGTH: usize = 900 << 10;

pub fn parse(text: &str) -> Result<Value, Problem> {
    if text.len() > MAX_LENGTH {
        return fail(0, Fault::Complex);
    }
    let table = DeTable::parse(text).map_err(|error| {
        let span = error.span().unwrap_or(0..0);
        let repeated = error.message().contains("duplicate key");
        let name = text
            .get(span.clone())
            .unwrap_or_default()
            .trim_matches(['[', ']', '"', '\'']);
        Problem {
            at: span.start.min(text.len()),
            fault: match repeated && !name.is_empty() {
                true => Fault::Repeated(name.to_owned()),
                false => Fault::Invalid,
            },
        }
    })?;
    read_table(table.get_ref(), 0)
}

fn read_table(table: &DeTable, depth: usize) -> Result<Value, Problem> {
    let mut fields = Vec::with_capacity(table.len());
    for (key, value) in table.iter() {
        if depth > MAX_DEPTH {
            return fail(key.span().start, Fault::Complex);
        }
        fields.push((key.get_ref().to_string(), read(value.get_ref(), depth)?));
    }
    Ok(Value::Table(fields))
}

fn number(text: &str) -> Value {
    let text = text.replace('_', "");
    match text.trim_start_matches(['+', '-']) {
        "inf" => Value::Special(if text.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        }),
        "nan" => Value::Special(f64::NAN),
        _ => decimal(&text).map_or(Value::Text(text), Value::Number),
    }
}

fn read(value: &DeValue, depth: usize) -> Result<Value, Problem> {
    Ok(match value {
        DeValue::String(text) => Value::Text(text.to_string()),
        DeValue::Integer(integer) => {
            let digits = integer.as_str().replace('_', "");
            let prefix = match integer.radix() {
                16 => "0x",
                8 => "0o",
                2 => "0b",
                _ => return Ok(number(&digits)),
            };
            radix(&format!("{prefix}{digits}")).map_or(Value::Text(digits), Value::Number)
        }
        DeValue::Float(float) => number(float.as_str()),
        DeValue::Boolean(value) => Value::Bool(*value),
        DeValue::Datetime(date) => Value::Date(date.to_string()),
        DeValue::Array(items) => {
            let mut list = Vec::with_capacity(items.len());
            for item in items.iter() {
                if depth > MAX_DEPTH {
                    return fail(item.span().start, Fault::Complex);
                }
                list.push(read(item.get_ref(), depth + 1)?);
            }
            Value::List(list)
        }
        DeValue::Table(table) => read_table(table, depth + 1)?,
    })
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    NoTable,
    Null(String),
}

pub fn write(value: &Value) -> Result<String, Refusal> {
    let Value::Table(fields) = value else {
        return Err(Refusal::NoTable);
    };
    let mut out = String::new();
    section(&mut out, fields, "")?;
    Ok(out)
}

fn put_key(out: &mut String, name: &str) {
    let bare = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
    if bare {
        out.push_str(name);
    } else {
        out.push_str(&quote(name));
    }
}

fn join(path: &str, name: &str) -> String {
    let mut place = path.to_owned();
    if !path.is_empty() {
        place.push('.');
    }
    put_key(&mut place, name);
    place
}

fn is_tables(value: &Value) -> bool {
    matches!(value, Value::List(items) if !items.is_empty() && items.iter().all(|i| matches!(i, Value::Table(_))))
}

fn within(path: &str) -> impl Fn(Refusal) -> Refusal {
    move |refusal| match refusal {
        Refusal::Null(inner) if inner.starts_with('[') || inner.is_empty() => Refusal::Null(format!("{path}{inner}")),
        Refusal::Null(inner) => Refusal::Null(format!("{path}.{inner}")),
        other => other,
    }
}

fn section(out: &mut String, fields: &[(String, Value)], path: &str) -> Result<(), Refusal> {
    let nests = |value: &Value| matches!(value, Value::Table(_)) || is_tables(value);
    for (name, value) in fields.iter().filter(|(_, value)| !nests(value)) {
        if *value == Value::Null {
            out.push_str("# ");
        }
        put_key(out, name);
        out.push_str(" = ");
        match value {
            Value::Null => out.push_str("null"),
            _ => inline(out, value, true).map_err(|refusal| within(&join(path, name))(refusal))?,
        }
        out.push('\n');
    }
    for (name, value) in fields.iter().filter(|(_, value)| nests(value)) {
        let place = join(path, name);
        match value {
            Value::Table(inner) => {
                let only_nests = !inner.is_empty() && inner.iter().all(|(_, value)| nests(value));
                if !only_nests {
                    heading(out, "[", &place, "]\n");
                }
                section(out, inner, &place)?;
            }
            Value::List(items) => {
                for item in items {
                    heading(out, "[[", &place, "]]\n");
                    if let Value::Table(inner) = item {
                        section(out, inner, &place)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn heading(out: &mut String, open: &str, place: &str, close: &str) {
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(open);
    out.push_str(place);
    out.push_str(close);
}

fn text_of(text: &str, multiline: bool) -> String {
    let plain = |c: char| c == '\n' || c == '\t' || !c.is_control();
    if multiline && text.trim_end_matches('\n').contains('\n') && text.chars().all(plain) {
        let body = text.replace('\\', "\\\\").replace("\"\"\"", "\"\"\\\"");
        let body = match body.strip_suffix('"') {
            Some(body) => format!("{body}\\\""),
            None => body,
        };
        return format!("\"\"\"\n{body}\"\"\"");
    }
    if text.contains('\\') && !text.contains('\'') && !text.contains(char::is_control) {
        return format!("'{text}'");
    }
    quote(text)
}

fn inline(out: &mut String, value: &Value, broad: bool) -> Result<(), Refusal> {
    match value {
        Value::Null => return Err(Refusal::Null(String::new())),
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Number(text) => {
            let whole = !text.contains(['.', 'e']);
            match whole && text.parse::<i64>().is_err() {
                true => out.push_str(&quote(text)),
                false => out.push_str(text),
            }
        }
        Value::Special(number) if number.is_nan() => out.push_str("nan"),
        Value::Special(number) => out.push_str(if *number > 0.0 { "inf" } else { "-inf" }),
        Value::Date(text) => out.push_str(text),
        Value::Text(text) => out.push_str(&text_of(text, broad)),
        Value::List(items) => {
            let start = out.len();
            list(out, items, "[", ", ", "]")?;
            if broad && out.len() - start > 100 {
                out.truncate(start);
                list(out, items, "[\n  ", ",\n  ", ",\n]")?;
            }
        }
        Value::Table(fields) => {
            for (index, (name, value)) in fields.iter().enumerate() {
                out.push_str(if index == 0 { "{ " } else { ", " });
                put_key(out, name);
                out.push_str(" = ");
                inline(out, value, false).map_err(|refusal| within(&join("", name))(refusal))?;
            }
            out.push_str(if fields.is_empty() { "{}" } else { " }" });
        }
    }
    Ok(())
}

fn list(out: &mut String, items: &[Value], open: &str, between: &str, close: &str) -> Result<(), Refusal> {
    out.push_str(open);
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push_str(between);
        }
        inline(out, item, false).map_err(|refusal| within(&format!("[{index}]"))(refusal))?;
    }
    out.push_str(close);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    #[test]
    fn reads_toml_in_order() {
        let text =
            "z = 0xff\na = [1_000, 1.5, inf]\nd = 2020-01-02T03:04:05Z\n[t.\"x y\"]\nb = 'c:\\d'\n[[l]]\nk = true\n";
        assert_eq!(
            json::write(&parse(text).unwrap(), "").replace('\n', ""),
            "{\"z\": 255,\"a\": [1000,1.5,\"inf\"],\"d\": \"2020-01-02T03:04:05Z\",\"t\": {\"x y\": {\"b\": \"c:\\\\d\"}},\
             \"l\": [{\"k\": true}]}"
        );
    }

    #[test]
    fn reports_problems() {
        assert_eq!(parse("a = 1\nb = \n").map_err(|p| p.fault), Err(Fault::Invalid));
        assert_eq!(parse("a = 1\na = 2\n"), fail(6, Fault::Repeated("a".into())));
        assert_eq!(write(&Value::List(Vec::new())), Err(Refusal::NoTable));
        let nulls = json::parse("{\"a\": {\"b\": [1, null]}}").unwrap();
        assert_eq!(write(&nulls), Err(Refusal::Null("a.b[1]".into())));
    }

    #[test]
    fn writes_sections() {
        let text = "{\"t\": {\"n\": {\"x\": 1}}, \"a\": 1, \"gone\": null, \"e\": {}, \"mix\": [1, {\"k\": \"v\"}], \
                    \"l\": [{\"p\": \"\\\\d\"}, {\"q\": {\"r\": 2}}], \"big\": 99999999999999999999, \"m\": \"x\\ny\\\"\"}";
        let expected = "a = 1\n# gone = null\nmix = [1, { k = \"v\" }]\nbig = \"99999999999999999999\"\n\
                        m = \"\"\"\nx\ny\\\"\"\"\"\n\n[t.n]\nx = 1\n\n[e]\n\n[[l]]\np = '\\d'\n\n[[l]]\n\n[l.q]\nr = 2\n";
        let written = write(&json::parse(text).unwrap()).unwrap();
        assert_eq!(written, expected);
        assert!(parse(&written).is_ok());
    }

    #[test]
    fn writes_what_it_can_read_again() {
        let texts = [
            "",
            "a",
            "a\nb",
            "a\nb\n",
            "\"\"\"\n\"\"\"\"",
            "\\\n\\",
            "\t",
            "\r\n",
            "'",
            "\\'",
            "\u{7f}",
            "è",
            "\u{0}",
        ];
        for text in texts {
            let value = Value::Table(vec![(text.into(), Value::Text(text.into()))]);
            let written = write(&value).unwrap();
            assert_eq!(parse(&written), Ok(value), "{written}");
        }
    }
}
