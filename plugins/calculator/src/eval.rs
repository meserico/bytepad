use crate::{
    lexer::{Token, tokens},
    number::{Fault, Number, Outcome},
};
use std::{collections::BTreeMap, ops::Range};

pub type Variables = BTreeMap<String, Number>;

const FUNCTIONS: &[&str] = &[
    "sqrt", "cbrt", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "ln", "log", "log2",
    "log10", "exp", "abs", "sign", "floor", "ceil", "round", "trunc", "min", "max", "sum", "avg", "pow", "mod", "gcd",
    "lcm", "hypot", "rad", "deg", "fact",
];
const MAX_DEPTH: usize = 150;

struct Parser<'a> {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    variables: &'a Variables,
}

fn is_word_operator(name: &str) -> bool {
    matches!(name, "mod" | "and" | "or" | "xor")
}

impl Parser<'_> {
    fn symbol(&self) -> &str {
        match self.tokens.get(self.at) {
            Some(Token::Symbol(symbol)) => symbol,
            Some(Token::Name(name)) if is_word_operator(name) => name,
            _ => "",
        }
    }

    fn starts_value(&self, at: usize) -> bool {
        match self.tokens.get(at) {
            Some(Token::Value(_) | Token::Open) => true,
            Some(Token::Name(name)) => !is_word_operator(name),
            _ => false,
        }
    }

    fn chain(
        &mut self,
        marks: &[&str],
        next: fn(&mut Self) -> Outcome,
        join: fn(&str, i128, i128) -> Option<i128>,
    ) -> Outcome {
        let mut left = next(self)?;
        while marks.contains(&self.symbol()) {
            let mark = self.symbol().to_owned();
            self.at += 1;
            let right = next(self)?;
            left = Number::Whole(join(&mark, left.whole()?, right.whole()?).ok_or(Fault::Undefined)?);
        }
        Ok(left)
    }

    fn expression(&mut self) -> Outcome {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Fault::Syntax);
        }
        let value = self.chain(&["|", "or"], Self::exclusive, |_, a, b| Some(a | b));
        self.depth -= 1;
        value
    }

    fn exclusive(&mut self) -> Outcome {
        self.chain(&["xor"], Self::both, |_, a, b| Some(a ^ b))
    }

    fn both(&mut self) -> Outcome {
        self.chain(&["&", "and"], Self::shift, |_, a, b| Some(a & b))
    }

    fn shift(&mut self) -> Outcome {
        self.chain(&["<<", ">>"], Self::sum, |mark, a, b| {
            let count = u32::try_from(b).ok().filter(|count| *count < 127)?;
            if mark == "<<" {
                a.checked_mul(1 << count)
            } else {
                Some(a >> count)
            }
        })
    }

    fn sum(&mut self) -> Outcome {
        let mut left = self.product()?.0;
        loop {
            let minus = match self.symbol() {
                "+" => false,
                "-" => true,
                _ => return Ok(left),
            };
            self.at += 1;
            let (mut right, percent) = self.product()?;
            if percent {
                right = left.multiply(right)?;
            }
            left = left.add(if minus { right.negate()? } else { right })?;
        }
    }

    fn product(&mut self) -> Result<(Number, bool), Fault> {
        let (mut left, mut percent) = self.unary()?;
        loop {
            let mark = self.symbol().to_owned();
            let implied =
                mark.is_empty() && self.starts_value(self.at) && !matches!(self.tokens[self.at], Token::Value(_));
            if !implied && !matches!(mark.as_str(), "*" | "/" | "%" | "mod") {
                return Ok((left, percent));
            }
            self.at += usize::from(!implied);
            let right = self.unary()?.0;
            percent = false;
            left = match mark.as_str() {
                "*" | "" => left.multiply(right)?,
                "/" => left.divide(right)?,
                _ => left.modulo(right)?,
            };
        }
    }

    fn unary(&mut self) -> Result<(Number, bool), Fault> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Fault::Syntax);
        }
        let mark = self.symbol().to_owned();
        let value = match mark.as_str() {
            "-" | "+" | "~" | "√" => {
                self.at += 1;
                let (value, percent) = self.unary()?;
                match mark.as_str() {
                    "-" => (value.negate()?, percent),
                    "~" => (Number::Whole(!value.whole()?), false),
                    "√" => (Number::from_real(value.real().sqrt())?, false),
                    _ => (value, percent),
                }
            }
            _ => self.power()?,
        };
        self.depth -= 1;
        Ok(value)
    }

    fn power(&mut self) -> Result<(Number, bool), Fault> {
        let mut value = self.primary()?;
        let mut percent = false;
        loop {
            match self.symbol() {
                "!" => value = value.factorial()?,
                "%" if !self.starts_value(self.at + 1) => {
                    value = value.divide(Number::Whole(100))?;
                    percent = true;
                }
                _ => break,
            }
            self.at += 1;
        }
        if self.symbol() == "^" {
            self.at += 1;
            let exponent = self.unary()?.0;
            return Ok((value.power(exponent)?, false));
        }
        Ok((value, percent))
    }

    fn close(&mut self) -> Result<(), Fault> {
        match self.tokens.get(self.at) {
            Some(Token::Close) => {
                self.at += 1;
                Ok(())
            }
            _ => Err(Fault::Syntax),
        }
    }

    fn primary(&mut self) -> Outcome {
        let token = self.tokens.get(self.at).cloned().ok_or(Fault::Syntax)?;
        self.at += 1;
        match token {
            Token::Value(value) => Ok(value),
            Token::Open => {
                let value = self.expression()?;
                self.close()?;
                Ok(value)
            }
            Token::Name(name) => {
                if let Some(value) = self.variables.get(&name) {
                    return Ok(*value);
                }
                let lower = name.to_lowercase();
                if FUNCTIONS.contains(&lower.as_str()) {
                    if self.tokens.get(self.at) != Some(&Token::Open) {
                        return Err(Fault::Syntax);
                    }
                    self.at += 1;
                    let mut values = Vec::new();
                    while self.tokens.get(self.at) != Some(&Token::Close) {
                        values.push(self.expression()?);
                        if self.tokens.get(self.at) == Some(&Token::Separator) {
                            self.at += 1;
                        } else {
                            break;
                        }
                    }
                    self.close()?;
                    return call(&lower, &values);
                }
                match lower.as_str() {
                    "pi" | "π" => Ok(Number::Real(std::f64::consts::PI)),
                    "e" => Ok(Number::Real(std::f64::consts::E)),
                    "tau" | "τ" => Ok(Number::Real(std::f64::consts::TAU)),
                    "phi" | "φ" => Ok(Number::Real(std::f64::consts::GOLDEN_RATIO)),
                    _ => Err(Fault::Unknown(name)),
                }
            }
            _ => Err(Fault::Syntax),
        }
    }
}

fn round(value: Number, places: i128) -> Outcome {
    if let Number::Whole(_) = value
        && places >= 0
    {
        return Ok(value);
    }
    let places = places.clamp(-300, 300) as i32;
    if places > 15 {
        return Ok(value);
    }
    if places >= 0 {
        let (sign, value) = (value.real().signum(), value.real().abs());
        let scaled = value * 10f64.powi(places);
        let near = (scaled * (1.0 + f64::EPSILON)).round();
        let text = format!("{:.*}", places as usize, near / 10f64.powi(places));
        return Number::from_real(sign * text.parse::<f64>().map_err(|_| Fault::Undefined)?);
    }
    let unit = 10f64.powi(-places);
    Number::from_real((value.real() / unit).round() * unit)
}

fn divisor(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.saturating_abs(), b.saturating_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn call(name: &str, values: &[Number]) -> Outcome {
    let smaller = |a: Number, b: Number| if b.real() < a.real() { b } else { a };
    let larger = |a: Number, b: Number| if b.real() > a.real() { b } else { a };
    let total = || values.iter().try_fold(Number::Whole(0), |sum, value| sum.add(*value));
    let clean = |value: f64| Number::from_real(if value.abs() < 1e-15 { 0.0 } else { value });
    match (name, values) {
        ("min", [first, rest @ ..]) => return Ok(rest.iter().fold(*first, |a, b| smaller(a, *b))),
        ("max", [first, rest @ ..]) => return Ok(rest.iter().fold(*first, |a, b| larger(a, *b))),
        ("sum", _) => return total(),
        ("avg", [_, ..]) => return total()?.divide(Number::Whole(values.len() as i128)),
        ("pow", [a, b]) => return a.power(*b),
        ("mod", [a, b]) => return a.modulo(*b),
        ("fact", [a]) => return a.factorial(),
        ("round", [a]) => return round(*a, 0),
        ("round", [a, places]) => return round(*a, places.whole()?),
        ("gcd", [_, ..]) => {
            let gcd = values.iter().try_fold(0, |a, b| Ok(divisor(a, b.whole()?)))?;
            return Ok(Number::Whole(gcd));
        }
        ("lcm", [_, ..]) => {
            return values.iter().try_fold(Number::Whole(1), |a, b| {
                let (a, b) = (a.whole()?, b.whole()?);
                match divisor(a, b) {
                    0 => Ok(Number::Whole(0)),
                    gcd => Number::Whole((a / gcd).saturating_abs()).multiply(Number::Whole(b.saturating_abs())),
                }
            });
        }
        ("abs", [Number::Whole(a)]) => return Ok(Number::Whole(a.checked_abs().ok_or(Fault::Undefined)?)),
        ("floor" | "ceil" | "trunc", [Number::Whole(a)]) => return Ok(Number::Whole(*a)),
        ("sign", [a]) if a.real() == 0.0 => return Ok(Number::Whole(0)),
        ("atan2", [a, b]) => return clean(a.real().atan2(b.real())),
        ("hypot", [a, b]) => return Number::from_real(a.real().hypot(b.real())),
        ("log", [a, base]) => return Number::from_real(a.real().ln() / base.real().ln()),
        _ => {}
    }
    let [value] = values else { return Err(Fault::Syntax) };
    let value = value.real();
    match name {
        "sin" => clean(value.sin()),
        "cos" => clean(value.cos()),
        "tan" if value.cos().abs() < 1e-15 => Err(Fault::Undefined),
        "tan" => clean(value.tan()),
        _ => Number::from_real(match name {
            "sqrt" => value.sqrt(),
            "cbrt" => value.cbrt(),
            "asin" => value.asin(),
            "acos" => value.acos(),
            "atan" => value.atan(),
            "sinh" => value.sinh(),
            "cosh" => value.cosh(),
            "tanh" => value.tanh(),
            "ln" => value.ln(),
            "log" | "log10" => value.log10(),
            "log2" => value.log2(),
            "exp" => value.exp(),
            "abs" => value.abs(),
            "sign" => value.signum(),
            "floor" => value.floor(),
            "ceil" => value.ceil(),
            "trunc" => value.trunc(),
            "rad" => value.to_radians(),
            "deg" => value.to_degrees(),
            _ => return Err(Fault::Syntax),
        }),
    }
}

fn evaluate(text: &str, variables: &Variables) -> Result<(Number, String), Fault> {
    let is_function = |name: &str| FUNCTIONS.contains(&name.to_lowercase().as_str()) && !variables.contains_key(name);
    let (tokens, comma) = tokens(text, &is_function)?;
    let mut parser = Parser {
        tokens,
        at: 0,
        depth: 0,
        variables,
    };
    let value = parser.expression()?;
    if parser.at < parser.tokens.len() {
        return Err(Fault::Syntax);
    }
    Ok((value, value.show(comma)))
}

#[derive(Debug, PartialEq)]
pub struct Line {
    pub name: Option<String>,
    pub expression: Range<usize>,
    pub result: Range<usize>,
}

#[derive(Debug, PartialEq)]
pub struct Solved {
    pub value: Number,
    pub text: String,
}

pub fn read(line: &str) -> Option<Line> {
    let end = ["//", "#", "\r", "\n"].iter().filter_map(|mark| line.find(mark)).min();
    let line = line[..end.unwrap_or(line.len())].trim_end().trim_end_matches(';');
    let mut start = 0;
    let mut name = None;
    if let Some(at) = line.find('=') {
        let left = line[..at].trim();
        let left = ["let ", "var ", "const "]
            .iter()
            .find_map(|word| left.strip_prefix(word))
            .unwrap_or(left)
            .trim();
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        if left.starts_with(|c: char| c.is_alphabetic() || c == '_') && left.chars().all(is_name) {
            name = Some(left.to_owned());
            start = at + 1;
        }
    }
    let body = &line[start..];
    let expression = &body[..body.find('=').unwrap_or(body.len())];
    let from = start + expression.len() - expression.trim_start().len();
    let to = from + expression.trim().len();
    (to > from).then_some(Line {
        name,
        expression: from..to,
        result: to..line.trim_end().len().max(to),
    })
}

pub fn solve(line: &str, parts: &Line, variables: &mut Variables) -> Result<Solved, Fault> {
    let (value, text) = evaluate(&line[parts.expression.clone()], variables)?;
    if let Some(name) = &parts.name {
        variables.insert(name.clone(), value);
    }
    Ok(Solved { value, text })
}

pub fn collect(text: &str) -> Variables {
    let mut variables = Variables::new();
    for line in text.lines().filter(|line| line.len() < 1000 && line.contains('=')) {
        if let Some(parts) = read(line).filter(|parts| parts.name.is_some()) {
            let _ = solve(line, &parts, &mut variables);
        }
    }
    variables
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> String {
        match evaluate(text, &collect("rate = 5\nlet x = rate * 2 = 10\nfoo = bar\n")) {
            Ok((_, text)) => text,
            Err(fault) => format!("{fault:?}"),
        }
    }

    #[test]
    fn arithmetic() {
        for (text, expected) in [
            ("0.1+0.2", "0.3"),
            ("0.3 - 0.1*3", "0"),
            ("2+3*4^2", "50"),
            ("-2^2", "-4"),
            ("2^-1", "0.5"),
            ("2^3^2", "512"),
            ("7/2", "3.5"),
            ("1/3", "0.333333333333333"),
            ("200+10%", "220"),
            ("200-10%", "180"),
            ("50%", "0.5"),
            ("10 % 3", "1"),
            ("-7 mod 3", "2"),
            ("10%*3", "0.3"),
            ("2(3+1)", "8"),
            ("2pi", "6.28318530717959"),
            ("5!", "120"),
            ("2**100", "1267650600228229401496703205376"),
            ("1e30*10", "1e31"),
            ("1.5e-10", "1.5e-10"),
            ("19.99*3", "59.97"),
            ("1.005*1000", "1005"),
            ("123456789012345678901234567890+1", "123456789012345678901234567891"),
        ] {
            assert_eq!(run(text), expected, "{text}");
        }
    }

    #[test]
    fn bases_functions_and_names() {
        for (text, expected) in [
            ("0xFF & 0b1111 | 0o20", "31"),
            ("1<<10 >> 2", "256"),
            ("5 xor 1", "4"),
            ("~0", "-1"),
            ("sqrt(16)+Max(1, 2, 3)", "7"),
            ("round(2.675, 2)", "2.68"),
            ("round(-2.5)", "-3"),
            ("round(1234,-2)", "1200"),
            ("sin(pi)", "0"),
            ("log(1000)", "3"),
            ("log(8, 2)", "3"),
            ("gcd(12, 18) + lcm(4, 6)", "18"),
            ("avg(1;2;4,5)", "2,5"),
            ("x + rate", "15"),
            ("nope+1", "Unknown(\"nope\")"),
            ("1/0", "ZeroDivision"),
            ("sqrt(-1)", "Undefined"),
        ] {
            assert_eq!(run(text), expected, "{text}");
        }
    }

    #[test]
    fn separators() {
        for (text, expected) in [
            ("1,234.5+1", "1235.5"),
            ("1.234,5+1", "1235,5"),
            ("1,5*2", "3"),
            ("1,5*3", "4,5"),
            ("1,234+1", "1235"),
            ("1.234+1", "2.234"),
            ("1.234+0,5", "1234,5"),
            ("1,234,567+0", "1234567"),
            ("1_000*2", "2000"),
            ("1,23,4", "Syntax"),
        ] {
            assert_eq!(run(text), expected, "{text}");
        }
    }

    #[test]
    fn bad_input_is_an_error() {
        for text in [
            "", "(", ")", "1+", "*2", "max(", "sqrt", "2 3", "é", "1..2", "0x", "a b", "max()", "%", "!", "1;2", "0xé",
        ] {
            assert!(evaluate(text, &Variables::new()).is_err(), "{text}");
        }
        for mark in ["(", "-", "2^", "sqrt("] {
            assert!(evaluate(&mark.repeat(20_000), &Variables::new()).is_err());
        }
        assert_eq!(run("9^9^9^9"), "Undefined");
        assert_eq!(run("1<<500"), "Undefined");
    }

    #[test]
    fn lines() {
        let parts = |line: &str| {
            let found = read(line)?;
            Some((
                found.name,
                line[found.expression].to_owned(),
                line[found.result].to_owned(),
            ))
        };
        assert_eq!(parts(" 1+2 = 9 // old").unwrap(), (None, "1+2".into(), " = 9".into()));
        assert_eq!(
            parts("è = 2*3 = 6\r\n").unwrap(),
            (Some("è".into()), "2*3".into(), " = 6".into())
        );
        assert_eq!(
            parts("const y = 7 * 2; // code").unwrap(),
            (Some("y".into()), "7 * 2".into(), "".into())
        );
        assert_eq!(parts("x ="), None);
        assert_eq!(parts("# note"), None);
    }
}
