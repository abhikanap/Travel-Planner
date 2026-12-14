//! D01 planning horizon: the last eligible day is the last day of the second
//! calendar quarter following the quarter that contains `today_local`.

use chrono::{Datelike, NaiveDate};

/// Last eligible trip day for a brief entered on `today_local` (destination civil date).
///
/// 2026-12-13 (Q4) → 2027-06-30; 2027-01-01 (Q1) → 2027-09-30; 2027-04-01 (Q2) → 2027-12-31.
pub fn horizon_last_day(today_local: NaiveDate) -> NaiveDate {
    let quarter = (today_local.month0() / 3) as i32; // 0..=3
    let target = quarter + 2;
    let year = today_local.year() + target / 4;
    let target_q = (target % 4) as u32;
    // First day of the quarter after the target quarter, minus one day.
    let (ny, nm) = if target_q == 3 {
        (year + 1, 1)
    } else {
        (year, target_q * 3 + 4)
    };
    NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .expect("valid quarter boundary")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    #[test]
    fn quarter_edges() {
        assert_eq!(horizon_last_day(d("2026-12-13")), d("2027-06-30"));
        assert_eq!(horizon_last_day(d("2026-12-31")), d("2027-06-30"));
        assert_eq!(horizon_last_day(d("2026-10-01")), d("2027-06-30"));
        assert_eq!(horizon_last_day(d("2026-09-30")), d("2027-03-31"));
        assert_eq!(horizon_last_day(d("2027-01-01")), d("2027-09-30"));
        assert_eq!(horizon_last_day(d("2027-03-31")), d("2027-09-30"));
        assert_eq!(horizon_last_day(d("2027-04-01")), d("2027-12-31"));
        assert_eq!(horizon_last_day(d("2027-06-30")), d("2027-12-31"));
        assert_eq!(horizon_last_day(d("2027-07-01")), d("2028-03-31"));
        assert_eq!(horizon_last_day(d("2028-02-29")), d("2028-09-30"));
    }
}
