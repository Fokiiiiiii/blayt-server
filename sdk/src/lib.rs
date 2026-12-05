use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Profile {
    pub player_id: String,
    pub display_name: String,
    pub training_materials_e: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Team {
    pub name: String,
    pub commander_id: u32,
    pub member_ids: Vec<u32>,
    pub vehicle_id: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct UpdateProfile {
    pub display_name: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ProgressList {
    pub stages: Vec<StageProgress>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct StageProgress {
    pub stage_id: String,
    pub state: StageState,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StageState {
    Started,
    Completed,
    Failed,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct UpdateProgress {
    pub state: StageState,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct CompleteMission {
    pub units: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct MissionCompletion {
    pub progress: StageProgress,
    pub training_materials_e: u32,
    pub unit_affinity: BTreeMap<String, u32>,
    #[serde(default)]
    pub rewards_pending: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ApiError {
    pub code: String,
}

#[cfg(feature = "client")]
mod client;
#[cfg(feature = "client")]
pub use client::{Client, ClientError};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json, to_value};

    #[test]
    fn local_wire_shapes() {
        let profile = Profile {
            player_id: "local".into(),
            display_name: "Guest".into(),
            training_materials_e: 1920,
        };
        assert_eq!(
            to_value(profile).unwrap(),
            json!({
                "player_id": "local",
                "display_name": "Guest",
                "training_materials_e": 1920
            })
        );
        let update = UpdateProfile {
            display_name: "Player".into(),
        };
        assert_eq!(to_value(update).unwrap(), json!({"display_name": "Player"}));
        let progress: ProgressList = from_value(json!({
            "stages": [{"stage_id": "stage-1", "state": "started"}]
        }))
        .unwrap();
        assert_eq!(progress.stages[0].state, StageState::Started);
        let update = UpdateProgress {
            state: StageState::Started,
        };
        assert_eq!(to_value(update).unwrap(), json!({"state": "started"}));
        let submission = CompleteMission {
            units: vec!["unit-1".into(), "unit-2".into()],
        };
        assert_eq!(
            to_value(submission).unwrap(),
            json!({"units": ["unit-1", "unit-2"]})
        );
        let completion: MissionCompletion = from_value(json!({
            "progress": {"stage_id": "0-1", "state": "completed"},
            "training_materials_e": 1920,
            "unit_affinity": {"unit-1": 40, "unit-2": 40}
        }))
        .unwrap();
        assert_eq!(completion.progress.state, StageState::Completed);
        assert_eq!(completion.training_materials_e, 1920);
        assert_eq!(completion.unit_affinity["unit-1"], 40);
    }
}
