//! The order of files, as people number them.

use std::cmp::Ordering;
use std::iter::Peekable;
use std::str::Chars;

/// Compares names so that `page 2` comes before `page 10`, ignoring case.
pub fn compare_names(a: &str, b: &str) -> Ordering {
    let (mut left, mut right) = (a.chars().peekable(), b.chars().peekable());
    loop {
        let order = match (left.peek(), right.peek()) {
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                let (a, b) = (number(&mut left), number(&mut right));
                // Without leading zeros, the longer one is the larger one.
                a.len().cmp(&b.len()).then(a.cmp(&b))
            }
            (Some(_), Some(_)) => {
                let lower = |chars: &mut Peekable<Chars<'_>>| {
                    let next = chars.next().into_iter();
                    next.flat_map(char::to_lowercase).collect::<String>()
                };
                lower(&mut left).cmp(&lower(&mut right))
            }
            // Those that differ only in case or zeros still have one order.
            (None, None) => return a.cmp(b),
            (left, right) => return left.is_some().cmp(&right.is_some()),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// Takes the digits that come next, without leading zeros.
fn number(chars: &mut Peekable<Chars<'_>>) -> String {
    let digits = std::iter::from_fn(|| chars.next_if(char::is_ascii_digit));
    let digits: String = digits.collect();
    digits.trim_start_matches('0').into()
}

#[cfg(test)]
mod tests {
    use super::compare_names as compare;
    use super::*;

    #[test]
    fn numbers_count_as_numbers() {
        let mut names = [
            "p10.jpg", "P2.jpg", "p1.jpg", "p02b.jpg", "p2.jpg", "a/9", "p",
        ];
        names.sort_by(|a, b| compare(a, b));
        let sorted = [
            "a/9", "p", "p1.jpg", "P2.jpg", "p2.jpg", "p02b.jpg", "p10.jpg",
        ];
        assert_eq!(names, sorted);
        assert_eq!(compare("1", "01"), Ordering::Greater);
        assert_eq!(compare("Ỷ 9", "ỷ 10"), Ordering::Less);
    }
}
