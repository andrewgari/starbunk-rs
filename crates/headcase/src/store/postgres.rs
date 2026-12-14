//! Postgres [`CatalogStore`]. Each deck and bundle is one JSONB row, in the
//! same shape as the import/export JSON.
//!
//! Tables are created with `CREATE TABLE IF NOT EXISTS` (like covabot's
//! personality store) rather than `sqlx::migrate!`, because ragtime's
//! migrations already own the shared `_sqlx_migrations` table in this
//! database and a second migration set would collide with it.

use super::CatalogStore;
use crate::catalog::{builtin_library, Bundle, Deck, Library};
use anyhow::Context;
use sqlx::PgPool;

/// sqlx implementation over `headcase_decks` and `headcase_bundles`.
#[derive(Debug, Clone)]
pub struct PgCatalogStore {
    pool: PgPool,
}

impl PgCatalogStore {
    /// Create the tables if needed. When both are empty and `seed` is true,
    /// store the built-in sample decks.
    pub async fn init(pool: PgPool, seed: bool) -> anyhow::Result<Self> {
        for ddl in [
            "CREATE TABLE IF NOT EXISTS headcase_decks (
                id TEXT PRIMARY KEY, body JSONB NOT NULL,
                updated_at TIMESTAMPTZ NOT NULL DEFAULT now())",
            "CREATE TABLE IF NOT EXISTS headcase_bundles (
                id TEXT PRIMARY KEY, body JSONB NOT NULL,
                updated_at TIMESTAMPTZ NOT NULL DEFAULT now())",
        ] {
            sqlx::query(ddl)
                .execute(&pool)
                .await
                .context("create headcase tables")?;
        }
        let store = Self { pool };
        if seed {
            let (decks,): (i64,) = sqlx::query_as("SELECT count(*) FROM headcase_decks")
                .fetch_one(&store.pool)
                .await?;
            let (bundles,): (i64,) = sqlx::query_as("SELECT count(*) FROM headcase_bundles")
                .fetch_one(&store.pool)
                .await?;
            if decks == 0 && bundles == 0 {
                let lib = builtin_library();
                for d in &lib.decks {
                    store.save_deck(d).await?;
                }
                for b in &lib.bundles {
                    store.save_bundle(b).await?;
                }
                tracing::info!(
                    bot = "headcase",
                    decks = lib.decks.len(),
                    "seeded built-in decks"
                );
            }
        }
        Ok(store)
    }

    async fn upsert(&self, sql: &'static str, id: &str, body: String) -> anyhow::Result<()> {
        sqlx::query(sql)
            .bind(id)
            .bind(body)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn delete(&self, sql: &'static str, id: &str) -> anyhow::Result<()> {
        sqlx::query(sql).bind(id).execute(&self.pool).await?;
        Ok(())
    }

    async fn bodies(&self, sql: &'static str) -> anyhow::Result<Vec<String>> {
        let rows: Vec<(String,)> = sqlx::query_as(sql).fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(|(b,)| b).collect())
    }
}

/// Static SQL per table (sqlx 0.9 refuses dynamically built query strings).
macro_rules! upsert_sql {
    ($table:literal) => {
        concat!(
            "INSERT INTO ",
            $table,
            " (id, body, updated_at) VALUES ($1, $2::jsonb, now()) ",
            "ON CONFLICT (id) DO UPDATE SET body = EXCLUDED.body, updated_at = now()"
        )
    };
}

#[async_trait::async_trait]
impl CatalogStore for PgCatalogStore {
    #[tracing::instrument(skip(self))]
    async fn load(&self) -> anyhow::Result<Library> {
        let mut lib = Library::default();
        for body in self
            .bodies("SELECT body::text FROM headcase_decks ORDER BY id")
            .await?
        {
            lib.decks
                .push(serde_json::from_str(&body).context("bad deck row")?);
        }
        for body in self
            .bodies("SELECT body::text FROM headcase_bundles ORDER BY id")
            .await?
        {
            lib.bundles
                .push(serde_json::from_str(&body).context("bad bundle row")?);
        }
        Ok(lib)
    }

    async fn save_deck(&self, deck: &Deck) -> anyhow::Result<()> {
        self.upsert(
            upsert_sql!("headcase_decks"),
            &deck.id,
            serde_json::to_string(deck)?,
        )
        .await
    }

    async fn delete_deck(&self, id: &str) -> anyhow::Result<()> {
        self.delete("DELETE FROM headcase_decks WHERE id = $1", id)
            .await
    }

    async fn save_bundle(&self, bundle: &Bundle) -> anyhow::Result<()> {
        self.upsert(
            upsert_sql!("headcase_bundles"),
            &bundle.id,
            serde_json::to_string(bundle)?,
        )
        .await
    }

    async fn delete_bundle(&self, id: &str) -> anyhow::Result<()> {
        self.delete("DELETE FROM headcase_bundles WHERE id = $1", id)
            .await
    }
}
