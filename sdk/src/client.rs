use crate::{
    ApiError, CompleteMission, MissionCompletion, Profile, ProgressList, StageProgress, Team,
    UpdateProfile, UpdateProgress,
};
use reqwest::{Method, RequestBuilder};
use serde::de::DeserializeOwned;
use std::{error::Error as StdError, fmt, time::Duration};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug)]
pub enum ClientError {
    InvalidStageId,
    Transport,
    Api { status: u16, error: ApiError },
    HttpStatus { status: u16 },
    Decode,
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidStageId => f.write_str("invalid stage ID"),
            Self::Transport => f.write_str("HTTP transport failure"),
            Self::Api { status, error } => write!(f, "API error ({status}): {}", error.code),
            Self::HttpStatus { status } => write!(f, "unexpected HTTP status: {status}"),
            Self::Decode => f.write_str("invalid response body"),
        }
    }
}

impl StdError for ClientError {}

#[derive(Clone, Debug)]
pub struct Client {
    http: reqwest::Client,
    port: u16,
}

impl Client {
    pub fn new(port: u16) -> Result<Self, ClientError> {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .map_err(|_| ClientError::Transport)?;
        Ok(Self { http, port })
    }

    pub async fn open_guest(&self) -> Result<Profile, ClientError> {
        send(self.request(Method::POST, "/v1/guests")).await
    }

    pub async fn me(&self) -> Result<Profile, ClientError> {
        send(self.request(Method::GET, "/v1/me")).await
    }

    pub async fn update_profile(&self, update: UpdateProfile) -> Result<Profile, ClientError> {
        send(self.request(Method::PUT, "/v1/me/profile").json(&update)).await
    }

    pub async fn team(&self) -> Result<Option<Team>, ClientError> {
        send(self.request(Method::GET, "/v1/me/team")).await
    }

    pub async fn save_team(&self, team: Team) -> Result<Team, ClientError> {
        send(self.request(Method::PUT, "/v1/me/team").json(&team)).await
    }

    pub async fn progress(&self) -> Result<ProgressList, ClientError> {
        send(self.request(Method::GET, "/v1/me/progress")).await
    }

    pub async fn update_progress(
        &self,
        stage_id: &str,
        update: UpdateProgress,
    ) -> Result<StageProgress, ClientError> {
        if !valid_stage_id(stage_id) {
            return Err(ClientError::InvalidStageId);
        }
        let path = format!("/v1/me/progress/{stage_id}");
        send(self.request(Method::PUT, &path).json(&update)).await
    }

    pub async fn complete_mission(
        &self,
        stage_id: &str,
        submission: CompleteMission,
    ) -> Result<MissionCompletion, ClientError> {
        if !valid_stage_id(stage_id) {
            return Err(ClientError::InvalidStageId);
        }
        let path = format!("/v1/me/missions/{stage_id}/complete");
        send(self.request(Method::POST, &path).json(&submission)).await
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("http://127.0.0.1:{}{path}", self.port))
    }
}

fn valid_stage_id(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

async fn send<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, ClientError> {
    let response = request.send().await.map_err(|_| ClientError::Transport)?;
    let status = response.status();
    if status.is_success() {
        return response.json().await.map_err(|_| ClientError::Decode);
    }

    let status = status.as_u16();
    match response.json::<ApiError>().await {
        Ok(error) => Err(ClientError::Api { status, error }),
        Err(_) => Err(ClientError::HttpStatus { status }),
    }
}
