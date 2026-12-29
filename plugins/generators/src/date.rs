const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];

pub const PATTERNS: [&str; 15] = [
    "YYYY-MM-DD HH:mm:ss",
    "YYYY-MM-DD HH:mm",
    "YYYY-MM-DD",
    "YYYY-MM-DDTHH:mm:ssZ",
    "UTC",
    "ddd, DD MMM YYYY HH:mm:ss ZZ",
    "DD/MM/YYYY HH:mm",
    "DD/MM/YYYY",
    "MM/DD/YYYY",
    "DD.MM.YYYY",
    "YYYYMMDD_HHmmss",
    "YYYYMMDD",
    "HH:mm:ss",
    "HH:mm",
    "X",
];

pub fn format(pattern: &str, seconds: i64, offset: i32) -> String {
    if pattern == "UTC" {
        return format("YYYY-MM-DDTHH:mm:ss", seconds, 0) + "Z";
    }
    let local = seconds.saturating_add(i64::from(offset));
    let (days, clock) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    let (year, month, day) = civil(days);
    let sign = if offset < 0 { '-' } else { '+' };
    let (hours, minutes) = (offset.abs() / 3600, offset.abs() / 60 % 60);
    let mut text = String::new();
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        if let Some(quoted) = rest.strip_prefix('[')
            && let Some(end) = quoted.find(']')
        {
            text.push_str(&quoted[..end]);
            rest = &quoted[end + 1..];
            continue;
        }
        let tokens = [
            ("YYYY", format!("{year:04}")),
            ("YY", format!("{:02}", year.rem_euclid(100))),
            ("MMM", MONTHS[month as usize - 1].to_owned()),
            ("MM", format!("{month:02}")),
            ("DD", format!("{day:02}")),
            ("ddd", DAYS[days.rem_euclid(7) as usize].to_owned()),
            ("HH", format!("{:02}", clock / 3600)),
            ("hh", format!("{:02}", (clock / 3600 + 11) % 12 + 1)),
            ("mm", format!("{:02}", clock / 60 % 60)),
            ("ss", format!("{:02}", clock % 60)),
            ("ZZ", format!("{sign}{hours:02}{minutes:02}")),
            ("Z", format!("{sign}{hours:02}:{minutes:02}")),
            ("A", if clock < 43_200 { "AM" } else { "PM" }.to_owned()),
            ("X", seconds.to_string()),
        ];
        match tokens.into_iter().find(|(token, _)| rest.starts_with(token)) {
            Some((token, value)) => {
                text.push_str(&value);
                rest = &rest[token.len()..];
            }
            None => {
                text.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    text
}

fn civil(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let part = (5 * day_of_year + 2) / 153;
    let month = if part < 10 { part + 3 } else { part - 9 };
    (
        year_of_era + era * 400 + i64::from(month <= 2),
        month,
        day_of_year - (153 * part + 2) / 5 + 1,
    )
}

#[cfg(test)]
mod tests {
    use super::format;

    #[test]
    fn patterns() {
        let at = 1_709_210_096;
        assert_eq!(format("YYYY-MM-DDTHH:mm:ssZ", at, 3600), "2024-02-29T13:34:56+01:00");
        assert_eq!(format("UTC", at, 3600), "2024-02-29T12:34:56Z");
        assert_eq!(
            format("ddd, DD MMM YYYY HH:mm:ss ZZ", at, -12_600),
            "Thu, 29 Feb 2024 09:04:56 -0330"
        );
        assert_eq!(format("[Day] DD è hh A X", 0, 0), "Day 01 è 12 AM 0");
        assert_eq!(format("[", at, 0), "[");
    }
}
