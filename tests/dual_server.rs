use blayt_sdk::{Client, StageState};
use blayt_server::{
    api,
    cedar_proto::{
        messages::{
            CltGCreateTeam, CltGEnterLevel, CltGExitLevel, CltGPostFightData, CltGSetNickname,
            GCltBattleResult, GCltOpResult, ProtoMessage,
        },
        msg_id,
    },
    game_db::GameDb,
    tcp_server,
};
use std::{
    io,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{net::TcpStream, time::timeout};

fn test_db_path() -> PathBuf {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "dual-server-{}-{nonce}-{}.redb",
        std::process::id(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    ))
}

#[path = "support/cedar_client.rs"]
mod cedar_client;
use cedar_client::{
    login as cedar_login, read_message as read_server_message, send as send_client_message,
    write_all,
};

#[tokio::test]
async fn http_and_tcp_share_profile_without_interfering() {
    let path = test_db_path();
    let db = GameDb::open(&path).unwrap();
    let http_listener = api::listen(0).await.unwrap();
    let (tcp_address, tcp_listener) = tcp_server::listen(0).await.unwrap();
    let http_address = http_listener.local_addr().unwrap();

    let http_db = db.clone();
    let http_server = tokio::spawn(async move {
        axum::serve(http_listener, api::router(http_db))
            .await
            .unwrap();
    });
    let tcp_server = tokio::spawn(tcp_server::run(tcp_listener, db.clone()));
    let client = Client::new(http_address.port()).unwrap();

    let (mut stream, mut cipher) = timeout(Duration::from_secs(5), cedar_login(tcp_address))
        .await
        .expect("Cedar login timed out");
    send_client_message(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_SET_NICKNAME,
        &CltGSetNickname {
            nickname: "Shared Cedar Player".into(),
            ..Default::default()
        }
        .encode(),
    )
    .await;

    let mut nickname_result = false;
    while !nickname_result {
        let (id, body) = timeout(Duration::from_secs(5), read_server_message(&mut stream))
            .await
            .expect("TCP profile update timed out")
            .unwrap();
        if id == msg_id::G_CLT_OP_RESULT {
            let result = GCltOpResult::decode(&body).unwrap();
            nickname_result = result.msg_id == u32::from(msg_id::CLT_G_SET_NICKNAME);
            if nickname_result {
                assert_eq!(result.result, 0);
            }
        }
    }

    let profile = timeout(Duration::from_secs(5), client.me())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(profile.display_name, "Shared Cedar Player");

    let mut health = TcpStream::connect(http_address).await.unwrap();
    write_all(
        &mut health,
        b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )
    .await
    .unwrap();
    let mut response = Vec::new();
    let mut buffer = [0; 1024];
    loop {
        health.readable().await.unwrap();
        match health.try_read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => response.extend_from_slice(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
            Err(error) => panic!("health request failed: {error}"),
        }
    }
    let response = String::from_utf8(response).unwrap();
    assert!(response.starts_with("HTTP/1.1 200 OK"));
    assert!(response.contains("{\"status\":\"ok\"}"));

    drop(stream);
    tokio::time::sleep(Duration::from_millis(50)).await;
    http_server.abort();
    tcp_server.abort();
    let _ = http_server.await;
    let _ = tcp_server.await;
    drop(db);

    let reopened = GameDb::open(&path).unwrap();
    let http_listener = api::listen(0).await.unwrap();
    let (tcp_address, tcp_listener) = tcp_server::listen(0).await.unwrap();
    let http_address = http_listener.local_addr().unwrap();
    let http_db = reopened.clone();
    let http_server = tokio::spawn(async move {
        axum::serve(http_listener, api::router(http_db))
            .await
            .unwrap();
    });
    let tcp_server = tokio::spawn(tcp_server::run(tcp_listener, reopened.clone()));
    let restarted_client = Client::new(http_address.port()).unwrap();
    assert_eq!(
        restarted_client.me().await.unwrap().display_name,
        "Shared Cedar Player"
    );
    let (reconnected, _) = cedar_login(tcp_address).await;
    drop(reconnected);
    http_server.abort();
    tcp_server.abort();
    let _ = http_server.await;
    let _ = tcp_server.await;
    drop(reopened);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn cedar_team_and_first_clear_are_visible_over_http() {
    let path = test_db_path();
    let db = GameDb::open(&path).unwrap();
    let http_listener = api::listen(0).await.unwrap();
    let (tcp_address, tcp_listener) = tcp_server::listen(0).await.unwrap();
    let http_address = http_listener.local_addr().unwrap();
    let http_db = db.clone();
    let http_server = tokio::spawn(async move {
        axum::serve(http_listener, api::router(http_db))
            .await
            .unwrap();
    });
    let tcp_server = tokio::spawn(tcp_server::run(tcp_listener, db.clone()));
    let client = Client::new(http_address.port()).unwrap();
    let (mut stream, mut cipher) = cedar_login(tcp_address).await;
    send_client_message(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_CREATE_TEAM,
        &CltGCreateTeam {
            index: 0,
            name: "Cedar Team".into(),
            commander: 1001,
            unit_ids: vec![1001, 1002, 1003, 1004],
            ..Default::default()
        }
        .encode(),
    )
    .await;
    loop {
        let (id, _) = timeout(Duration::from_secs(5), read_server_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_OP_RESULT {
            break;
        }
    }
    assert_eq!(
        client.team().await.unwrap().unwrap().member_ids,
        vec![1001, 1002, 1003, 1004]
    );
    send_client_message(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_ENTER_LEVEL,
        &CltGEnterLevel {
            level_id: 100001,
            ..Default::default()
        }
        .encode(),
    )
    .await;
    send_client_message(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_POST_FIGHT_DATA,
        &CltGPostFightData::default().encode(),
    )
    .await;
    send_client_message(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_EXIT_LEVEL,
        &CltGExitLevel {
            is_success: true,
            ..Default::default()
        }
        .encode(),
    )
    .await;
    let mut result = None;
    for _ in 0..64 {
        let (id, body) = timeout(Duration::from_secs(5), read_server_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_BATTLE_RESULT {
            result = Some(GCltBattleResult::decode(&body).unwrap());
            break;
        }
    }
    let result = result.expect("first clear battle result missing");
    assert_eq!(result.result, 0);
    assert!(!result.items.is_empty());
    let profile = client.me().await.unwrap();
    assert_eq!(profile.training_materials_e, 1920);
    let progress = client.progress().await.unwrap();
    assert!(
        progress
            .stages
            .iter()
            .any(|s| s.stage_id == "0-1" && s.state == StageState::Completed)
    );
    let mut profile_request = TcpStream::connect(http_address).await.unwrap();
    write_all(
        &mut profile_request,
        b"GET /v1/me HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )
    .await
    .unwrap();
    let mut raw_profile = Vec::new();
    let mut profile_buffer = [0; 2048];
    loop {
        profile_request.readable().await.unwrap();
        match profile_request.try_read(&mut profile_buffer) {
            Ok(0) => break,
            Ok(count) => raw_profile.extend_from_slice(&profile_buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
            Err(error) => panic!("profile request failed: {error}"),
        }
    }
    let raw_profile = String::from_utf8(raw_profile).unwrap();
    assert!(raw_profile.contains("\"unit_affinity\""));
    http_server.abort();
    tcp_server.abort();
    let _ = http_server.await;
    let _ = tcp_server.await;
    drop(stream);
    drop(db);
    std::fs::remove_file(path).unwrap();
}
