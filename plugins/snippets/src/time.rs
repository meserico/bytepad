pub fn split(seconds: i64) -> (String, String) {
    let (days, clock) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * part + 2) / 5 + 1;
    let month = if part < 10 { part + 3 } else { part - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (
        format!("{year:04}-{month:02}-{day:02}"),
        format!("{:02}:{:02}:{:02}", clock / 3600, clock / 60 % 60, clock % 60),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn calendar() {
        let text = |seconds| {
            let (date, clock) = super::split(seconds);
            format!("{date} {clock}")
        };
        assert_eq!(text(0), "1970-01-01 00:00:00");
        assert_eq!(text(1_709_210_096), "2024-02-29 12:34:56");
        assert_eq!(text(-1), "1969-12-31 23:59:59");
    }
}
