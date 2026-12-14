//! Contract tests for `PgCatalogStore`.
//!
//! `#[ignore]`d because CI has no Postgres service. Run them locally with:
//!
//! ```bash
//! DATABASE_URL=postgres://starbunk:starbunk@localhost:5432/starbunk_memory \
//!     cargo test -p headcase -- --ignored
//! ```

use headcase::catalog::builtin_library;
use headcase::store::{CatalogStore, Librarian, PgCatalogStore};
use sqlx::PgPool;
use std::sync::Arc;

#[sqlx::test(migrations = false)]
#[ignore = "needs Postgres (DATABASE_URL)"]
async fn seeds_once_and_keeps_edits(pool: PgPool) -> anyhow::Result<()> {
    let store = PgCatalogStore::init(pool.clone(), true).await?;
    // Postgres hands decks back sorted by id.
    let mut want = builtin_library();
    want.decks.sort_by(|a, b| a.id.cmp(&b.id));
    want.bundles.sort_by(|a, b| a.id.cmp(&b.id));
    assert!(
        store.load().await? == want,
        "seeded library differs from the built-in one"
    );

    let lib = Librarian::load(Arc::new(store)).await?;
    lib.save_deck("Office", "Sitcom")
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    lib.remove_bundle("everything")
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    // A restart doesn't re-seed over the edits.
    let reloaded = PgCatalogStore::init(pool, true).await?.load().await?;
    assert!(reloaded.deck("office").is_some());
    assert!(reloaded.bundle("everything").is_none());
    Ok(())
}

#[sqlx::test(migrations = false)]
#[ignore = "needs Postgres (DATABASE_URL)"]
async fn starts_empty_without_seed(pool: PgPool) -> anyhow::Result<()> {
    let store = PgCatalogStore::init(pool, false).await?;
    assert!(store.load().await?.decks.is_empty());
    Ok(())
}
