use crate::game_db::{DbResult, GameDb};
use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use blayt_sdk::{
    ApiError, CompleteMission, MissionCompletion, Profile, ProgressList, StageProgress, Team,
    UpdateProfile, UpdateProgress,
};
use std::{io, net::Ipv4Addr};
use tokio::net::TcpListener;

pub async fn listen(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await
}

pub async fn listen_addr(addr: std::net::SocketAddr) -> io::Result<TcpListener> {
    TcpListener::bind(addr).await
}

pub fn router(db: GameDb) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/v1/guests", post(profile))
        .route("/v1/me", get(profile))
        .route("/v1/me/profile", put(update_profile))
        .route("/v1/me/team", get(team).put(save_team))
        .route("/v1/me/progress", get(progress))
        .route("/v1/me/progress/{stage_id}", put(update_progress))
        .route(
            "/v1/me/missions/{stage_id}/complete",
            post(complete_mission),
        )
        .layer(DefaultBodyLimit::max(4096))
        .with_state(db)
}

async fn health() -> (StatusCode, Json<serde_json::Value>) {
    (StatusCode::OK, Json(serde_json::json!({"status": "ok"})))
}

async fn profile(State(db): State<GameDb>) -> Result<Json<serde_json::Value>, Response> {
    run(move || db.profile_json()).await
}

async fn team(State(db): State<GameDb>) -> Result<Json<Option<Team>>, Response> {
    run(move || db.team()).await
}

async fn save_team(
    State(db): State<GameDb>,
    body: Result<Json<Team>, JsonRejection>,
) -> Result<Json<Team>, Response> {
    let Json(team) = body.map_err(invalid_body)?;
    run(move || db.save_team(team)).await
}

async fn update_profile(
    State(db): State<GameDb>,
    body: Result<Json<UpdateProfile>, JsonRejection>,
) -> Result<Json<Profile>, Response> {
    let Json(body) = body.map_err(invalid_body)?;
    let name = body.display_name.trim();
    if name.is_empty() || name.len() > 128 {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_display_name"));
    }
    let name = name.to_owned();
    run(move || db.update_profile(name)).await
}

async fn progress(State(db): State<GameDb>) -> Result<Json<ProgressList>, Response> {
    run(move || db.progress()).await
}

async fn update_progress(
    State(db): State<GameDb>,
    stage_id: Result<Path<String>, PathRejection>,
    body: Result<Json<UpdateProgress>, JsonRejection>,
) -> Result<Json<StageProgress>, Response> {
    let invalid_stage = || error(StatusCode::BAD_REQUEST, "invalid_stage_id");
    let Path(stage_id) = stage_id.map_err(|_| invalid_stage())?;
    if !(1..=64).contains(&stage_id.len())
        || !stage_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(invalid_stage());
    }
    let Json(body) = body.map_err(invalid_body)?;
    run(move || db.update_progress(stage_id, body.state)).await
}

async fn complete_mission(
    State(db): State<GameDb>,
    stage_id: Result<Path<String>, PathRejection>,
    body: Result<Json<CompleteMission>, JsonRejection>,
) -> Result<Json<MissionCompletion>, Response> {
    let Path(stage_id) =
        stage_id.map_err(|_| error(StatusCode::BAD_REQUEST, "invalid_stage_id"))?;
    if !(1..=64).contains(&stage_id.len())
        || !stage_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_stage_id"));
    }
    let Json(body) = body.map_err(invalid_body)?;
    if body.units.is_empty()
        || body.units.iter().any(|unit| {
            !(1..=64).contains(&unit.len())
                || !unit
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':')
        })
    {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_units"));
    }
    run(move || db.complete_mission(stage_id, body)).await
}

async fn run<T: Send + 'static>(
    f: impl FnOnce() -> DbResult<T> + Send + 'static,
) -> Result<Json<T>, Response> {
    let storage_error = || error(StatusCode::INTERNAL_SERVER_ERROR, "storage_error");
    let value = tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| storage_error())?;
    value.map(Json).map_err(|_| storage_error())
}

fn invalid_body(rejection: JsonRejection) -> Response {
    error(rejection.status(), "invalid_body")
}

fn error(status: StatusCode, code: &str) -> Response {
    (status, Json(ApiError { code: code.into() })).into_response()
}
