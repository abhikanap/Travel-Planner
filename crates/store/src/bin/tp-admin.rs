//! tp-admin: database administration for Travel Planner.
//!
//!   tp-admin migrate        apply migrations/ to $DATABASE_URL
//!   tp-admin seed <dir>     migrate, then seed a fixture directory (idempotent)
//!   tp-admin counts         print seeded table row counts

use std::path::PathBuf;

use anyhow::{Context, bail};

const USAGE: &str = "usage: tp-admin <migrate | seed <fixture-dir> | counts>  (reads DATABASE_URL)";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let url = std::env::var("DATABASE_URL").context("DATABASE_URL is not set")?;
    let pool = tp_store::connect(&url).await.context("connect")?;
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["migrate"] => {
            tp_store::migrate(&pool).await.context("migrate")?;
            println!("migrations applied: {}", tp_store::MIGRATOR.iter().count());
        }
        ["seed", dir] => {
            tp_store::migrate(&pool).await.context("migrate")?;
            let report = tp_store::seed_fixtures(&pool, &PathBuf::from(dir))
                .await
                .with_context(|| format!("seed {dir}"))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        ["counts"] => {
            let counts = tp_store::table_counts(&pool).await?;
            println!("{}", serde_json::to_string_pretty(&counts)?);
        }
        _ => bail!(USAGE),
    }
    Ok(())
}
