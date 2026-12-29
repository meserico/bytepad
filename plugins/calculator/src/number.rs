#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Whole(i128),
    Real(f64),
}

use Number::{Real, Whole};

#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    Syntax,
    ZeroDivision,
    Undefined,
    Unknown(String),
}

pub type Outcome = Result<Number, Fault>;

impl Number {
    pub fn real(self) -> f64 {
        match self {
            Whole(value) => value as f64,
            Real(value) => value,
        }
    }

    pub fn from_real(value: f64) -> Outcome {
        if !value.is_finite() {
            Err(Fault::Undefined)
        } else if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
            Ok(Whole(value as i128))
        } else {
            Ok(Real(value))
        }
    }

    pub fn whole(self) -> Result<i128, Fault> {
        match self {
            Whole(value) => Ok(value),
            Real(_) => Err(Fault::Undefined),
        }
    }

    fn join(self, other: Self, exact: fn(i128, i128) -> Option<i128>, real: fn(f64, f64) -> f64) -> Outcome {
        if let (Whole(a), Whole(b)) = (self, other)
            && let Some(value) = exact(a, b)
        {
            return Ok(Whole(value));
        }
        Self::from_real(real(self.real(), other.real()))
    }

    pub fn add(self, other: Self) -> Outcome {
        let sum = self.join(other, i128::checked_add, |a, b| a + b)?;
        let size = self.real().abs().max(other.real().abs());
        Ok(match sum {
            Real(value) if value.abs() < size * 1e-15 => Whole(0),
            sum => sum,
        })
    }

    pub fn negate(self) -> Outcome {
        Whole(0).join(self, i128::checked_sub, |_, value| -value)
    }

    pub fn multiply(self, other: Self) -> Outcome {
        self.join(other, i128::checked_mul, |a, b| a * b)
    }

    pub fn divide(self, other: Self) -> Outcome {
        if other.real() == 0.0 {
            return Err(Fault::ZeroDivision);
        }
        let exact = |a: i128, b: i128| a.checked_div(b).filter(|value| value.checked_mul(b) == Some(a));
        self.join(other, exact, |a, b| a / b)
    }

    pub fn modulo(self, other: Self) -> Outcome {
        if other.real() == 0.0 {
            return Err(Fault::ZeroDivision);
        }
        let exact = |a: i128, b: i128| {
            let rest = a.checked_rem(b)?;
            Some(if rest != 0 && (rest < 0) != (b < 0) {
                rest + b
            } else {
                rest
            })
        };
        self.join(other, exact, |a, b| a - b * (a / b).floor())
    }

    pub fn power(self, other: Self) -> Outcome {
        let exact = |a: i128, b: i128| a.checked_pow(u32::try_from(b).ok()?);
        self.join(other, exact, f64::powf)
    }

    pub fn factorial(self) -> Outcome {
        let count = self.whole()?;
        if !(0..=170).contains(&count) {
            return Err(Fault::Undefined);
        }
        (1..=count).try_fold(Whole(1), |product, factor| product.multiply(Whole(factor)))
    }

    pub fn show(self, comma: bool) -> String {
        let value = match self {
            Whole(value) => return value.to_string(),
            Real(value) => value,
        };
        let digits = format!("{value:.14e}");
        let (mantissa, exponent) = digits.split_once('e').unwrap_or((&digits, "0"));
        let exponent: i32 = exponent.parse().unwrap_or(0);
        let trim = |text: &str| match text.contains('.') {
            true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
            false => text.to_owned(),
        };
        let text = if (-7..15).contains(&exponent) {
            trim(&format!("{value:.*}", (14 - exponent).max(0) as usize))
        } else {
            format!("{}e{exponent}", trim(mantissa))
        };
        if comma { text.replace('.', ",") } else { text }
    }
}
