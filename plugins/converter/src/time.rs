#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub milliseconds: i64,
}

const DAY: i64 = 86_400;
const LIMIT: i64 = 253_402_300_800_000;

pub fn parse(text: &str, offset: i32) -> Option<Moment> {
    let text = text.trim();
    let moment = parse_number(text).or_else(|| parse_date(text, i64::from(offset)))?;
    (moment.milliseconds.abs() < LIMIT).then_some(moment)
}

fn parse_number(text: &str) -> Option<Moment> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    if whole.is_empty() || !whole.bytes().chain(part.bytes()).all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value: i64 = whole.parse().ok()?;
    let milliseconds = match value {
        0..100_000_000_000 => value * 1000 + format!("{part:0<3}")[..3].parse::<i64>().ok()?,
        100_000_000_000..100_000_000_000_000 => value,
        100_000_000_000_000..100_000_000_000_000_000 => value / 1000,
        _ => value / 1_000_000,
    };
    Some(Moment {
        milliseconds: if text.starts_with('-') {
            -milliseconds
        } else {
            milliseconds
        },
    })
}

fn parse_date(text: &str, offset: i64) -> Option<Moment> {
    let (date, clock) = text.split_at_checked(10)?;
    let mut fields = date.split(['-', '/']);
    let mut field = || fields.next()?.parse::<i64>().ok();
    let (year, month, day) = (field()?, field()?, field()?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let longest = match month {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if !date.is_ascii() || date.as_bytes()[4].is_ascii_digit() || !(1..=longest).contains(&day) {
        return None;
    }
    let clock = clock.strip_prefix(['T', 't', ' ']).unwrap_or(clock).trim();
    let (clock, zone) = if let Some(clock) = clock.strip_suffix(['Z', 'z']) {
        (clock.trim(), 0)
    } else if let Some(at) = clock.rfind(['+', '-']) {
        let digits = clock[at + 1..].replace(':', "");
        let digits = if digits.len() == 2 { digits + "00" } else { digits };
        let value: i64 = digits.parse().ok().filter(|_| digits.len() == 4)?;
        let seconds = value / 100 * 3600 + value % 100 * 60;
        (
            clock[..at].trim(),
            if clock[at..].starts_with('-') {
                -seconds
            } else {
                seconds
            },
        )
    } else {
        (clock, offset)
    };
    let mut total = 0;
    let mut milliseconds = 0;
    if !clock.is_empty() {
        let (clock, part) = clock.split_once(['.', ',']).unwrap_or((clock, ""));
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        milliseconds = format!("{part:0<3}")[..3].parse().ok()?;
        let fields: Vec<i64> = clock.split(':').map(str::parse).collect::<Result<_, _>>().ok()?;
        let limits = [24, 60, 61];
        if !(2..=3).contains(&fields.len()) || fields.iter().zip(limits).any(|(f, limit)| !(0..limit).contains(f)) {
            return None;
        }
        for index in 0..3 {
            total = total * 60 + fields.get(index).copied().unwrap_or(0);
        }
    }
    let shifted = if month > 2 { year } else { year - 1 };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted.rem_euclid(400);
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(Moment {
        milliseconds: (days * DAY + total - zone) * 1000 + milliseconds,
    })
}

impl Moment {
    pub fn iso(self, offset: Option<i32>) -> String {
        let seconds = self.milliseconds.div_euclid(1000) + i64::from(offset.unwrap_or(0));
        let (days, clock) = (seconds.div_euclid(DAY), seconds.rem_euclid(DAY));
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let part = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * part + 2) / 5 + 1;
        let month = if part < 10 { part + 3 } else { part - 9 };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        let (hours, minutes) = (clock / 3600, clock / 60 % 60);
        let mut text = format!(
            "{year:04}-{month:02}-{day:02}T{hours:02}:{minutes:02}:{:02}",
            clock % 60
        );
        let rest = self.milliseconds.rem_euclid(1000);
        if rest > 0 {
            text.push_str(&format!(".{rest:03}"));
        }
        match offset {
            None => text.push('Z'),
            Some(offset) => {
                let sign = if offset < 0 { '-' } else { '+' };
                let offset = offset.abs();
                text.push_str(&format!("{sign}{:02}:{:02}", offset / 3600, offset / 60 % 60));
            }
        }
        text
    }

    pub fn unix(self) -> String {
        match self.milliseconds.rem_euclid(1000) {
            0 => (self.milliseconds / 1000).to_string(),
            _ => self.milliseconds.to_string(),
        }
    }
}

pub fn is_number(text: &str) -> bool {
    parse_number(text.trim()).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways() {
        let at = |text| parse(text, 3600).unwrap();
        assert_eq!(at("1709210096").iso(None), "2024-02-29T12:34:56Z");
        assert_eq!(at("1709210096").iso(Some(3600)), "2024-02-29T13:34:56+01:00");
        assert_eq!(at("1709210096123").iso(None), "2024-02-29T12:34:56.123Z");
        assert_eq!(at("-1").iso(None), "1969-12-31T23:59:59Z");
        assert_eq!(at("2024-02-29T12:34:56Z").unix(), "1709210096");
        assert_eq!(at("2024-02-29 13:34:56"), at("1709210096"));
        assert_eq!(at("2024-02-29T10:04:56.5-02:30").unix(), "1709210096500");
        assert_eq!(at("1970-01-01").unix(), "-3600");
        for bad in [
            "",
            "x",
            "2024-02-30",
            "2024-13-01",
            "2024-01-01 25:00",
            "2024-01-01 1",
            "99999999999999999999",
            "é024-01-01",
            "2024-01-01 10:00+é",
        ] {
            assert_eq!(parse(bad, 0), None, "{bad}");
        }
    }
}
