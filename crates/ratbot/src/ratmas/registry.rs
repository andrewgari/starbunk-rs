use serenity::all::UserId;
use std::path::{Path, PathBuf};

/// Persistent store for wishlists (keyed by year + user id) and assignments.
pub trait RatmasStore: Send + Sync {
    /// Save or overwrite a user's wishlist URL for `year`.
    fn save_wishlist(&self, year: i32, user: UserId, url: &str) -> anyhow::Result<()>;
    fn get_wishlist(&self, year: i32, user: UserId) -> anyhow::Result<Option<String>>;
    /// All users registered for `year`.
    fn registered(&self, year: i32) -> anyhow::Result<Vec<UserId>>;
    fn has_assignments(&self, year: i32) -> anyhow::Result<bool>;
    /// Persist `(giver, recipient)` pairs for `year`.
    fn save_assignments(&self, year: i32, pairs: &[(UserId, UserId)]) -> anyhow::Result<()>;
}

/// File-backed store that survives restarts. STUB: does nothing yet.
#[derive(Debug)]
pub struct FileStore {
    _path: PathBuf,
}

impl FileStore {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            _path: path.to_path_buf(),
        })
    }
}

impl RatmasStore for FileStore {
    fn save_wishlist(&self, _year: i32, _user: UserId, _url: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn get_wishlist(&self, _year: i32, _user: UserId) -> anyhow::Result<Option<String>> {
        Ok(None)
    }
    fn registered(&self, _year: i32) -> anyhow::Result<Vec<UserId>> {
        Ok(Vec::new())
    }
    fn has_assignments(&self, _year: i32) -> anyhow::Result<bool> {
        Ok(false)
    }
    fn save_assignments(&self, _year: i32, _pairs: &[(UserId, UserId)]) -> anyhow::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("ratmas-{tag}-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    const U1: UserId = UserId::new(1);
    const U2: UserId = UserId::new(2);

    #[test]
    fn save_then_get_returns_url() {
        let path = temp_path("save");
        let s = FileStore::open(&path).expect("open");
        s.save_wishlist(2026, U1, "https://amazon.com/hz/wishlist/ls/AAA")
            .expect("save");
        assert_eq!(
            s.get_wishlist(2026, U1).expect("get").as_deref(),
            Some("https://amazon.com/hz/wishlist/ls/AAA")
        );
        assert_eq!(s.registered(2026).expect("list"), vec![U1]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn resubmit_overwrites() {
        let path = temp_path("overwrite");
        let s = FileStore::open(&path).expect("open");
        s.save_wishlist(2026, U1, "https://amazon.com/old")
            .expect("save");
        s.save_wishlist(2026, U1, "https://amazon.com/new")
            .expect("save");
        assert_eq!(
            s.get_wishlist(2026, U1).expect("get").as_deref(),
            Some("https://amazon.com/new")
        );
        assert_eq!(s.registered(2026).expect("list").len(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn entries_are_keyed_by_user_and_year() {
        let path = temp_path("keys");
        let s = FileStore::open(&path).expect("open");
        s.save_wishlist(2026, U1, "https://a/1").expect("save");
        s.save_wishlist(2026, U2, "https://a/2").expect("save");
        s.save_wishlist(2027, U1, "https://a/3").expect("save");
        assert_eq!(
            s.get_wishlist(2026, U2).expect("get").as_deref(),
            Some("https://a/2")
        );
        assert_eq!(
            s.get_wishlist(2027, U1).expect("get").as_deref(),
            Some("https://a/3")
        );
        assert_eq!(s.get_wishlist(2027, U2).expect("get"), None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn storage_survives_restart() {
        let path = temp_path("restart");
        {
            let s = FileStore::open(&path).expect("open");
            s.save_wishlist(2026, U1, "https://a/1").expect("save");
            s.save_assignments(2026, &[(U1, U2), (U2, U1)])
                .expect("save");
        }
        let reopened = FileStore::open(&path).expect("reopen");
        assert_eq!(
            reopened.get_wishlist(2026, U1).expect("get").as_deref(),
            Some("https://a/1")
        );
        assert!(reopened.has_assignments(2026).expect("has"));
        assert!(!reopened.has_assignments(2027).expect("has"));
        let _ = std::fs::remove_file(&path);
    }
}
