/// Current calendar year, computed at runtime.
pub fn current_year() -> i32 {
    0
}

/// Name of the participant role for `year`, e.g. `ratmas-2026`.
pub fn role_name(_year: i32) -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    #[test]
    fn role_name_is_ratmas_dash_year() {
        assert_eq!(role_name(2026), "ratmas-2026");
        assert_eq!(role_name(2031), "ratmas-2031");
    }

    #[test]
    fn current_year_is_computed_at_runtime() {
        assert_eq!(current_year(), chrono::Utc::now().year());
    }
}
