//! Integer minor-unit money helpers.

/// Format minor units for display, e.g. `format_minor(99500, "USD") == "USD 995.00"`.
/// Assumes two decimal places (all Phase 1A currencies).
pub fn format_minor(minor: i64, currency: &str) -> String {
    let sign = if minor < 0 { "-" } else { "" };
    let abs = minor.unsigned_abs();
    let units = abs / 100;
    let cents = abs % 100;
    let digits = units.to_string();
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{currency} {sign}{grouped}.{cents:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(format_minor(99500, "USD"), "USD 995.00");
        assert_eq!(format_minor(120000, "USD"), "USD 1,200.00");
        assert_eq!(format_minor(0, "USD"), "USD 0.00");
        assert_eq!(format_minor(-505, "USD"), "USD -5.05");
    }
}
