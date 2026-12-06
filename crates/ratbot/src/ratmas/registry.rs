use serde::{Deserialize, Serialize};
use serenity::all::UserId;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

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

#[derive(Debug, Default, Serialize, Deserialize)]
struct Data {
    wishlists: BTreeMap<i32, BTreeMap<u64, String>>,
    assignments: BTreeMap<i32, Vec<(u64, u64)>>,
}

/// JSON-file-backed store that survives restarts. Writes are atomic
/// (temp file + rename).
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
    data: Mutex<Data>,
}

impl FileStore {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let data = match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Data::default(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self {
            path: path.to_path_buf(),
            data: Mutex::new(data),
        })
    }

    fn lock(&self) -> anyhow::Result<std::sync::MutexGuard<'_, Data>> {
        self.data
            .lock()
            .map_err(|_| anyhow::anyhow!("ratmas store lock poisoned"))
    }

    fn persist(&self, data: &Data) -> anyhow::Result<()> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut tmp = self.path.clone().into_os_string();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        std::fs::write(&tmp, serde_json::to_vec_pretty(data)?)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

impl RatmasStore for FileStore {
    fn save_wishlist(&self, year: i32, user: UserId, url: &str) -> anyhow::Result<()> {
        let mut data = self.lock()?;
        data.wishlists
            .entry(year)
            .or_default()
            .insert(user.get(), url.to_string());
        self.persist(&data)
    }
    fn get_wishlist(&self, year: i32, user: UserId) -> anyhow::Result<Option<String>> {
        let data = self.lock()?;
        Ok(data
            .wishlists
            .get(&year)
            .and_then(|m| m.get(&user.get()))
            .cloned())
    }
    fn registered(&self, year: i32) -> anyhow::Result<Vec<UserId>> {
        let data = self.lock()?;
        Ok(data
            .wishlists
            .get(&year)
            .map(|m| m.keys().map(|&id| UserId::new(id)).collect())
            .unwrap_or_default())
    }
    fn has_assignments(&self, year: i32) -> anyhow::Result<bool> {
        Ok(self.lock()?.assignments.contains_key(&year))
    }
    fn save_assignments(&self, year: i32, pairs: &[(UserId, UserId)]) -> anyhow::Result<()> {
        let mut data = self.lock()?;
        data.assignments.insert(
            year,
            pairs.iter().map(|(g, r)| (g.get(), r.get())).collect(),
        );
        self.persist(&data)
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
