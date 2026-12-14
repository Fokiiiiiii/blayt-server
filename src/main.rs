use blayt_server::{api, game_db::GameDb, tcp_server};
use std::{env, path::PathBuf};

fn env_parse<T>(name: &str, default: T) -> Result<T, Box<dyn std::error::Error + Send + Sync>>
where
    T: std::str::FromStr,
    T::Err: std::error::Error + Send + Sync + 'static,
{
    match env::var(name) {
        Ok(value) => Ok(value.parse()?),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(error) => Err(Box::new(error)),
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use std::net::{Ipv4Addr, SocketAddr};

    let path = env::var_os("BLAYT_DB_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("work/game.redb"));
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }

    let http_port = env_parse("BLAYT_PORT", 3000_u16)?;
    let tcp_port = env_parse("BLAYT_TCP_PORT", 32011_u16)?;
    let http_addr = env_parse(
        "BLAYT_HTTP_ADDR",
        SocketAddr::from((Ipv4Addr::LOCALHOST, http_port)),
    )?;
    let tcp_addr = env_parse(
        "BLAYT_TCP_ADDR",
        SocketAddr::from((Ipv4Addr::LOCALHOST, tcp_port)),
    )?;

    blayt_server::master_data::MasterData::init_global()?;
    let listener = api::listen_addr(http_addr).await?;
    let (_, tcp_listener) = tcp_server::listen_addr(tcp_addr).await?;
    let db = GameDb::open(path)?;
    if env::var("BLAYT_GRANT_ALL_MAXED").as_deref() == Ok("1") {
        db.cedar_grant_all_characters_maxed()?;
        db.cedar_grant_all_vehicles_weapons_and_skins()?;
        db.cedar_max_rank_and_clear_all_levels()?;
    }
    tokio::try_join!(
        axum::serve(listener, api::router(db.clone())),
        tcp_server::run(tcp_listener, db)
    )?;
    Ok(())
}
