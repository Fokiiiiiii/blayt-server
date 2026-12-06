use blayt_sdk::{
    Client, CompleteMission, Profile, StageProgress, StageState, Team, UpdateProfile,
    UpdateProgress,
};
use blayt_server::{api, game_db::GameDb};
use redb::ReadableDatabase;
use std::{
    net::{IpAddr, Ipv4Addr},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{sync::oneshot, task::JoinHandle};

async fn start(path: &Path) -> (Client, oneshot::Sender<()>, JoinHandle<()>, GameDb) {
    let db = GameDb::open(path).unwrap();
    let listener = api::listen(0).await.unwrap();
    let address = listener.local_addr().unwrap();
    assert_eq!(address.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    let client = Client::new(address.port()).unwrap();
    let (stop, shutdown) = oneshot::channel();
    let server_db = db.clone();
    let server = tokio::spawn(async move {
        axum::serve(listener, api::router(server_db))
            .with_graceful_shutdown(async {
                let _ = shutdown.await;
            })
            .await
            .unwrap();
    });
    (client, stop, server, db)
}

fn test_db() -> PathBuf {
    static NEXT_DB_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let sequence = NEXT_DB_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let work = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("work");
    std::fs::create_dir_all(&work).unwrap();
    work.join(format!(
        "single-player-{}-{nonce}-{sequence}.redb",
        std::process::id()
    ))
}

fn assert_player_updates(db: &GameDb, name: &str, encoded_balance: &[u8]) {
    use blayt_server::cedar_wire::{next_frame, split_server_message};

    let frames = db.cedar_player_updates().unwrap();
    let (profile, rest) = next_frame(&frames).unwrap();
    let expected_base = blayt_server::cedar_proto::messages::GCltActorBase {
        sprop_id: vec![blayt_server::cedar_proto::actor_prop::NICKNAME],
        sprop_value: vec![name.to_owned()],
        ..Default::default()
    };
    let expected_name = blayt_server::cedar_proto::messages::ProtoMessage::encode(&expected_base);
    assert_eq!(
        split_server_message(profile).unwrap(),
        (11, expected_name.as_slice())
    );
    let (inventory, rest) = next_frame(rest).unwrap();
    let item = [vec![0x08, 3, 0x10], encoded_balance.to_vec()].concat();
    let expected_inventory = [vec![0x12, item.len() as u8], item].concat();
    assert_eq!(
        split_server_message(inventory).unwrap(),
        (12, expected_inventory.as_slice())
    );
    assert!(rest.is_empty());
}

#[tokio::test]
async fn sdk_completes_missions_awards_once_and_persists_after_restart() {
    let path = test_db();
    let (client, stop, server, db) = start(&path).await;
    let guest = Profile {
        player_id: "local".into(),
        display_name: "Guest".into(),
        training_materials_e: 0,
    };
    assert_eq!(client.me().await.unwrap(), guest);
    assert_eq!(client.open_guest().await.unwrap(), guest);
    assert!(client.progress().await.unwrap().stages.is_empty());
    assert!(
        client
            .update_profile(UpdateProfile {
                display_name: "   ".into()
            })
            .await
            .is_err()
    );
    let profile = client
        .update_profile(UpdateProfile {
            display_name: "  Local Player  ".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        profile,
        Profile {
            player_id: "local".into(),
            display_name: "Local Player".into(),
            training_materials_e: 0,
        }
    );
    assert_eq!(client.open_guest().await.unwrap(), profile);
    assert_player_updates(&db, "Local Player", &[0]);

    assert_eq!(
        client
            .update_progress(
                "0-1",
                UpdateProgress {
                    state: StageState::Completed
                }
            )
            .await
            .unwrap(),
        StageProgress {
            stage_id: "0-1".into(),
            state: StageState::Completed
        }
    );
    assert!(
        client
            .update_progress(
                "0-1",
                UpdateProgress {
                    state: StageState::Started
                }
            )
            .await
            .is_ok()
    );

    let first = client
        .complete_mission(
            "0-1",
            CompleteMission {
                units: vec!["unit-a".into()],
            },
        )
        .await
        .unwrap();
    assert_eq!(
        first.progress,
        StageProgress {
            stage_id: "0-1".into(),
            state: StageState::Completed
        }
    );
    assert_eq!(first.training_materials_e, 1920);
    assert_player_updates(&db, "Local Player", &[0x80, 0x0f]);
    assert_eq!(
        first.unit_affinity,
        std::collections::BTreeMap::from([("unit-a".into(), 40)])
    );

    let duplicate = client
        .complete_mission(
            "0-1",
            CompleteMission {
                units: vec!["unit-a".into()],
            },
        )
        .await
        .unwrap();
    assert_eq!(duplicate.progress, first.progress);
    assert_eq!(duplicate.training_materials_e, 1920);
    assert_eq!(duplicate.unit_affinity, first.unit_affinity);
    assert_eq!(client.me().await.unwrap().training_materials_e, 1920);

    let second = client
        .complete_mission(
            "0-2",
            CompleteMission {
                units: vec!["unit-a".into(), "unit-b".into()],
            },
        )
        .await
        .unwrap();
    assert_eq!(second.training_materials_e, 3840);
    assert_player_updates(&db, "Local Player", &[0x80, 0x1e]);
    assert_eq!(
        second.unit_affinity,
        std::collections::BTreeMap::from([("unit-a".into(), 80), ("unit-b".into(), 40)])
    );
    assert_eq!(client.me().await.unwrap().training_materials_e, 3840);

    for state in [StageState::Started, StageState::Failed] {
        let after_complete = client
            .update_progress("0-1", UpdateProgress { state })
            .await
            .unwrap();
        assert_eq!(after_complete, first.progress);
    }

    let failed = client
        .update_progress(
            "0-3",
            UpdateProgress {
                state: StageState::Failed,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        failed,
        StageProgress {
            stage_id: "0-3".into(),
            state: StageState::Failed,
        }
    );
    assert!(
        client
            .complete_mission("0-3", CompleteMission { units: vec![] })
            .await
            .is_err()
    );

    assert_eq!(client.me().await.unwrap().training_materials_e, 3840);

    let third = client
        .complete_mission(
            "0-4",
            CompleteMission {
                units: vec!["unit-a".into(), "unit-b".into(), "unit-c".into()],
            },
        )
        .await
        .unwrap();
    assert_eq!(
        third.progress,
        StageProgress {
            stage_id: "0-4".into(),
            state: StageState::Completed,
        }
    );
    assert_eq!(third.training_materials_e, 5760);
    assert_player_updates(&db, "Local Player", &[0x80, 0x2d]);
    assert_eq!(
        third.unit_affinity,
        std::collections::BTreeMap::from([
            ("unit-a".into(), 120),
            ("unit-b".into(), 80),
            ("unit-c".into(), 40),
        ])
    );

    let party = CompleteMission {
        units: ["unit-a", "unit-b", "unit-c", "unit-d", "unit-e"]
            .map(String::from)
            .to_vec(),
    };
    let fourth = client.complete_mission("0-5", party.clone()).await.unwrap();
    assert_eq!(
        fourth.progress,
        StageProgress {
            stage_id: "0-5".into(),
            state: StageState::Completed,
        }
    );
    assert_eq!(fourth.training_materials_e, 7680);
    assert_player_updates(&db, "Local Player", &[0x80, 0x3c]);
    assert_eq!(
        fourth.unit_affinity,
        std::collections::BTreeMap::from([
            ("unit-a".into(), 160),
            ("unit-b".into(), 120),
            ("unit-c".into(), 80),
            ("unit-d".into(), 40),
            ("unit-e".into(), 40),
        ])
    );
    assert_eq!(
        client.complete_mission("0-5", party.clone()).await.unwrap(),
        fourth
    );

    drop(client);
    stop.send(()).unwrap();
    server.await.unwrap();
    drop(db);

    let (client, stop, server, _db) = start(&path).await;
    assert_eq!(
        client.me().await.unwrap(),
        Profile {
            player_id: "local".into(),
            display_name: "Local Player".into(),
            training_materials_e: 7680,
        }
    );
    assert_eq!(
        client.progress().await.unwrap().stages,
        vec![
            StageProgress {
                stage_id: "0-1".into(),
                state: StageState::Completed
            },
            StageProgress {
                stage_id: "0-2".into(),
                state: StageState::Completed
            },
            failed,
            third.progress,
            fourth.progress.clone(),
        ]
    );
    let duplicate_after_restart = client.complete_mission("0-5", party).await.unwrap();
    assert_eq!(duplicate_after_restart, fourth);

    drop(client);
    stop.send(()).unwrap();
    server.await.unwrap();
    drop(_db);
    let state: serde_json::Value = {
        let db = redb::Database::open(&path).unwrap();
        let tx = db.begin_read().unwrap();
        let table = tx
            .open_table(redb::TableDefinition::<&str, &[u8]>::new(
                "local_player_state",
            ))
            .unwrap();
        serde_json::from_slice(table.get("local").unwrap().unwrap().value()).unwrap()
    };
    assert_eq!(
        state["unit_affinity"],
        serde_json::json!({"unit-a": 160, "unit-b": 120, "unit-c": 80, "unit-d": 40, "unit-e": 40})
    );
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn sdk_saves_default_team_and_preserves_existing_state_after_restart() {
    let path = test_db();
    let (client, stop, server, _db) = start(&path).await;
    assert_eq!(client.team().await.unwrap(), None);

    client
        .update_profile(UpdateProfile {
            display_name: "Saved Player".into(),
        })
        .await
        .unwrap();
    let progress = client
        .complete_mission(
            "0-1",
            CompleteMission {
                units: vec!["unit-a".into()],
            },
        )
        .await
        .unwrap();
    let profile = client.me().await.unwrap();
    let before_team_frames = _db.cedar_player_updates().unwrap();
    let team = Team {
        name: "Default".into(),
        commander_id: 101,
        member_ids: vec![201, 202, 203, 204],
        vehicle_id: None,
    };
    assert_eq!(client.save_team(team.clone()).await.unwrap(), team);
    assert_eq!(client.team().await.unwrap(), Some(team.clone()));
    let saved_frames = _db.cedar_player_updates().unwrap();
    assert_eq!(
        &saved_frames[..before_team_frames.len()],
        before_team_frames
    );
    let (profile_frame, rest) = blayt_server::cedar_wire::next_frame(&saved_frames).unwrap();
    assert_eq!(
        blayt_server::cedar_wire::split_server_message(profile_frame)
            .unwrap()
            .0,
        11
    );
    let (inventory_frame, rest) = blayt_server::cedar_wire::next_frame(rest).unwrap();
    assert_eq!(
        blayt_server::cedar_wire::split_server_message(inventory_frame)
            .unwrap()
            .0,
        12
    );
    let (team_frame, rest) = blayt_server::cedar_wire::next_frame(rest).unwrap();
    assert!(rest.is_empty());
    assert_eq!(
        blayt_server::cedar_wire::split_server_message(team_frame).unwrap(),
        (
            26,
            &[
                0x12, 22, 0x12, 7, b'D', b'e', b'f', b'a', b'u', b'l', b't', 0x20, 101, 0x2a, 9,
                0xc9, 1, 0xca, 1, 0xcb, 1, 0xcc, 1, 0
            ][..]
        )
    );

    drop(client);
    stop.send(()).unwrap();
    server.await.unwrap();
    drop(_db);

    let (client, stop, server, _db) = start(&path).await;
    assert_eq!(client.team().await.unwrap(), Some(team.clone()));
    assert_eq!(client.me().await.unwrap(), profile);
    let changed_team = Team {
        vehicle_id: Some(301),
        ..team.clone()
    };
    assert_eq!(
        client.save_team(changed_team.clone()).await.unwrap(),
        changed_team
    );
    let changed_frames = _db.cedar_player_updates().unwrap();
    assert_eq!(
        &changed_frames[..before_team_frames.len()],
        before_team_frames
    );
    let (_, rest) = blayt_server::cedar_wire::next_frame(&changed_frames).unwrap();
    let (_, rest) = blayt_server::cedar_wire::next_frame(rest).unwrap();
    let (team_frame, rest) = blayt_server::cedar_wire::next_frame(rest).unwrap();
    assert!(rest.is_empty());
    assert_eq!(
        blayt_server::cedar_wire::split_server_message(team_frame).unwrap(),
        (
            26,
            &[
                0x12, 23, 0x12, 7, b'D', b'e', b'f', b'a', b'u', b'l', b't', 0x20, 101, 0x2a, 10,
                0xc9, 1, 0xca, 1, 0xcb, 1, 0xcc, 1, 0xad, 2
            ][..]
        )
    );
    assert_eq!(client.team().await.unwrap(), Some(changed_team));
    let other_team = Team {
        name: "Other".into(),
        commander_id: 7,
        member_ids: vec![8, 9, 10],
        vehicle_id: Some(11),
    };
    assert_eq!(
        client.save_team(other_team.clone()).await.unwrap(),
        other_team
    );
    assert_eq!(client.team().await.unwrap(), Some(other_team));
    let other_frames = _db.cedar_player_updates().unwrap();
    let (_, rest) = blayt_server::cedar_wire::next_frame(&other_frames).unwrap();
    let (_, rest) = blayt_server::cedar_wire::next_frame(rest).unwrap();
    assert!(blayt_server::cedar_wire::next_frame(rest).is_none());
    assert_eq!(
        client.progress().await.unwrap().stages,
        vec![progress.progress]
    );

    drop(client);
    stop.send(()).unwrap();
    server.await.unwrap();
    drop(_db);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn sdk_persists_unknown_missions_and_awards_put_completions_once() {
    let path = test_db();
    let (client, stop, server, db) = start(&path).await;
    let mission = CompleteMission {
        units: vec!["unit-a".into()],
    };

    let unknown = client
        .complete_mission("1-1", mission.clone())
        .await
        .unwrap();
    assert_eq!(
        unknown.progress,
        StageProgress {
            stage_id: "1-1".into(),
            state: StageState::Completed,
        }
    );
    assert!(unknown.rewards_pending);
    assert_eq!(unknown.training_materials_e, 0);
    assert!(unknown.unit_affinity.is_empty());
    assert_eq!(client.me().await.unwrap().training_materials_e, 0);

    drop(client);
    stop.send(()).unwrap();
    server.await.unwrap();
    drop(db);

    let (client, stop, server, _db) = start(&path).await;
    let unknown_after_restart = client
        .complete_mission("1-1", mission.clone())
        .await
        .unwrap();
    assert!(unknown_after_restart.rewards_pending);
    assert_eq!(unknown_after_restart.training_materials_e, 0);
    assert_eq!(client.me().await.unwrap().training_materials_e, 0);

    assert_eq!(
        client
            .update_progress(
                "0-1",
                UpdateProgress {
                    state: StageState::Completed,
                },
            )
            .await
            .unwrap()
            .state,
        StageState::Completed
    );
    let awarded = client
        .complete_mission("0-1", mission.clone())
        .await
        .unwrap();
    assert!(!awarded.rewards_pending);
    assert_eq!(awarded.training_materials_e, 1920);
    assert_eq!(awarded.unit_affinity["unit-a"], 40);

    let duplicate = client.complete_mission("0-1", mission).await.unwrap();
    assert_eq!(duplicate, awarded);
    assert_eq!(client.me().await.unwrap().training_materials_e, 1920);

    drop(client);
    stop.send(()).unwrap();
    server.await.unwrap();
    drop(_db);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn sdk_treats_legacy_completed_missions_as_already_paid() {
    let path = test_db();
    {
        let db = redb::Database::create(&path).unwrap();
        let tx = db.begin_write().unwrap();
        {
            let mut table = tx
                .open_table(redb::TableDefinition::<&str, &[u8]>::new(
                    "local_player_state",
                ))
                .unwrap();
            let legacy = serde_json::json!({
                "display_name": "Guest",
                "stages": {"0-1": "completed"},
                "training_materials_e": 1920,
                "unit_affinity": {"unit-a": 40},
                "team": null
            });
            table
                .insert("local", serde_json::to_vec(&legacy).unwrap().as_slice())
                .unwrap();
        }
        tx.commit().unwrap();
    }

    let (client, stop, server, db) = start(&path).await;
    let completion = client
        .complete_mission(
            "0-1",
            CompleteMission {
                units: vec!["unit-a".into()],
            },
        )
        .await
        .unwrap();
    assert!(!completion.rewards_pending);
    assert_eq!(completion.training_materials_e, 1920);
    assert_eq!(completion.unit_affinity["unit-a"], 40);
    assert_eq!(client.me().await.unwrap().training_materials_e, 1920);

    drop(client);
    stop.send(()).unwrap();
    server.await.unwrap();
    drop(db);
    std::fs::remove_file(path).unwrap();
}
