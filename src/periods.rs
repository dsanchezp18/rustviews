//! Dates used as observation labels and in `smpl`.

/// The first and last day a period covers, each written as yyyymmdd. Reads
/// `2001`, `2001q2`, `2001m7`, `2001-07` and `2001-07-15`.
pub fn days(text: &str) -> Option<(u32, u32)> {
    let text = text.trim().to_ascii_lowercase();
    let mut parts = text.splitn(2, ['q', 'm', '-']);
    let year_text = parts.next()?;
    if year_text.len() != 4 || !year_text.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let year: u32 = year_text.parse().ok().filter(|y| *y != 0)?;
    let months = |first: u32, last: u32| {
        let start = year * 10_000 + first * 100 + 1;
        (start, year * 10_000 + last * 100 + month_days(year, last))
    };

    let Some(rest) = parts.next() else {
        return Some(months(1, 12));
    };
    let separator = text.chars().nth(4)?;
    if separator == '-' {
        let mut numbers = rest.split('-');
        let month: u32 = numbers.next()?.parse().ok().filter(|m| (1..=12).contains(m))?;
        return match numbers.next() {
            None => Some(months(month, month)),
            Some(day) => {
                let day: u32 = day.parse().ok().filter(|d| (1..=month_days(year, month)).contains(d))?;
                if numbers.next().is_some() {
                    return None;
                }
                let date = year * 10_000 + month * 100 + day;
                Some((date, date))
            }
        };
    }

    let number: u32 = rest.parse().ok()?;
    match separator {
        'q' if (1..=4).contains(&number) => Some(months(3 * number - 2, 3 * number)),
        'm' if (1..=12).contains(&number) => Some(months(number, number)),
        _ => None,
    }
}

fn month_days(year: u32, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::days;

    #[test]
    fn period_end_dates_match_the_gregorian_calendar() {
        assert_eq!(days("2000m2"), Some((20000201, 20000229)));
        assert_eq!(days("1900-02"), Some((19000201, 19000228)));
        assert_eq!(days("2024Q2"), Some((20240401, 20240630)));
        assert_eq!(days("2024"), Some((20240101, 20241231)));
    }

    #[test]
    fn invalid_dates_are_not_parsed_as_valid_periods() {
        for value in ["2023-02-29", "2024-02-30", "2024-04-31", "2024-01-01-2", "0000", "+123", "2024q0", "2024m13"] {
            assert_eq!(days(value), None, "{value}");
        }
        assert_eq!(days("2024-02-29"), Some((20240229, 20240229)));
    }
}
