use chrono::Datelike;

/// Current calendar year, computed at runtime.
pub fn current_year() -> i32 {
    chrono::Utc::now().year()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    #[test]
    fn current_year_is_computed_at_runtime() {
        assert_eq!(current_year(), chrono::Utc::now().year());
    }
}
