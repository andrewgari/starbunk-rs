#![allow(clippy::double_must_use)]
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _telemetry = starbunk::telemetry::init("ratbot")?;
    let path =
        std::env::var("RATMAS_DATA_PATH").unwrap_or_else(|_| ratbot::DEFAULT_DATA_PATH.to_string());
    let cfg = std::env::var("RATMAS_CONFIG_PATH")
        .unwrap_or_else(|_| ratbot::ratmas::config::DEFAULT_CONFIG_PATH.to_string());
    ratbot::run(std::path::Path::new(&path), std::path::Path::new(&cfg)).await
}
