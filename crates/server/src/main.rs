use anyhow::{Context, Result, bail};
use retailos_server::{AppState, admin, app, config::Config};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

const USAGE: &str = "usage:
  retailos-server                       run the API server
  retailos-server create-shop <code> <shop name> <owner name> <owner phone>
                                   (owner password from RETAILOS_OWNER_PASSWORD)
  retailos-server import-customers <shop code> <file.csv> [--commit]
                                   dry run unless --commit
  retailos-server import-candela <shop code> <export folder> [--commit]
                                   Candela CSV export (see crates/server/src/candela.rs)";

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let config = Config::from_env()?;
    let db = PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        .connect(&config.database_url)
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => serve(config, db).await,
        Some("create-shop") => {
            let [_, code, name, owner, phone] = args.as_slice() else {
                bail!("{USAGE}");
            };
            let password = std::env::var("RETAILOS_OWNER_PASSWORD")
                .context("set RETAILOS_OWNER_PASSWORD to the owner's first password")?;
            let id = admin::create_shop(&db, code, name, owner, phone, &password).await?;
            println!("created shop {code} ({id})");
            Ok(())
        }
        Some("import-customers") => {
            let (code, file) = match args.as_slice() {
                [_, code, file] | [_, code, file, _] => (code, file),
                _ => bail!("{USAGE}"),
            };
            let commit = args.get(3).map(String::as_str) == Some("--commit");
            let text = std::fs::read_to_string(file).with_context(|| format!("reading {file}"))?;
            let report = admin::import_customers(&db, code, &text, commit).await?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            if !report.errors.is_empty() || !report.rejected.is_empty() {
                bail!("import has errors; nothing was written");
            }
            Ok(())
        }
        Some("import-candela") => {
            let (code, dir) = match args.as_slice() {
                [_, code, dir] | [_, code, dir, _] => (code, dir),
                _ => bail!("{USAGE}"),
            };
            let commit = args.get(3).map(String::as_str) == Some("--commit");
            let report = retailos_server::candela::import_candela(
                &db,
                code,
                std::path::Path::new(dir),
                commit,
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            if commit && !report.committed {
                bail!("import not committed: fix the skipped or rejected rows above");
            }
            Ok(())
        }
        Some(_) => bail!("{USAGE}"),
    }
}

async fn serve(config: Config, db: sqlx::PgPool) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(config.bind_addr).await?;
    tracing::info!(addr = %config.bind_addr, "retailos-server listening");
    axum::serve(
        listener,
        app(AppState::new(db)).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

async fn shutdown_signal() {
    if let Err(err) = tokio::signal::ctrl_c().await {
        tracing::error!(%err, "failed to listen for shutdown signal");
    }
}
