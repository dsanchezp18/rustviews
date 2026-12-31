//! Dates used as observation labels and in `smpl`.

/// The first and last day a period covers, each written as yyyymmdd. Reads
/// `2001`, `2001q2`, `2001m7`, `2001-07` and `2001-07-15`.
pub fn days(text: &str) -> Option<(u32, u32)> {
    let text = text.trim().to_ascii_lowercase();
    let mut parts = text.splitn(2, ['q', 'm', '-']);
    let year_text = parts.next()?;
    if year_text.len() != 4 {
        return None;
    }
    let year: u32 = year_text.parse().ok()?;
    let months = |first: u32, last: u32| {
        let start = year * 10_000 + first * 100 + 1;
        (start, year * 10_000 + last * 100 + 31)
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
                let day: u32 = day.parse().ok().filter(|d| (1..=31).contains(d))?;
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
