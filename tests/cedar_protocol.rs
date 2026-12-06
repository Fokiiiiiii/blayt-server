#[path = "support/cedar_client.rs"]
mod cedar;

use blayt_server::{
    cedar_proto::{
        messages::{CltGtHeartbeat, GCltGetShopList, GtCltHeartbeat, ProtoMessage},
        msg_id,
    },
    game_db::GameDb,
    tcp_server,
};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{net::TcpStream, time::timeout};

fn db_path() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "cedar-protocol-{}-{nonce}-{}.redb",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

async fn server() -> (
    std::net::SocketAddr,
    tokio::task::JoinHandle<std::io::Result<()>>,
    GameDb,
    PathBuf,
) {
    let path = db_path();
    let db = GameDb::open(&path).unwrap();
    let (address, listener) = tcp_server::listen(0).await.unwrap();
    let task = tokio::spawn(tcp_server::run(listener, db.clone()));
    (address, task, db, path)
}

async fn wait_op(stream: &mut TcpStream, request: u16) -> u32 {
    use blayt_server::cedar_proto::messages::GCltOpResult;
    loop {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_OP_RESULT {
            let result = GCltOpResult::decode(&body).unwrap();
            if result.msg_id == u32::from(request) {
                return result.result;
            }
        }
    }
}

#[tokio::test]
async fn encrypted_session_returns_plaintext_heartbeat_and_all_starter_shops() {
    let (address, task, db, path) = server().await;
    let (mut stream, mut cipher) = timeout(Duration::from_secs(5), cedar::login(address))
        .await
        .unwrap();
    let timestamp = 1_735_689_600_123;
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_GT_HEARTBEAT,
        &CltGtHeartbeat { time: timestamp }.encode(),
    )
    .await;
    let (id, payload) = loop {
        let frame = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if frame.0 == msg_id::GT_CLT_HEARTBEAT {
            break frame;
        }
    };
    assert_eq!(id, msg_id::GT_CLT_HEARTBEAT);
    let heartbeat = GtCltHeartbeat::decode(&payload).unwrap();
    assert_eq!(heartbeat.client_time, timestamp);
    assert!(heartbeat.server_time > 0);

    cedar::send(&mut stream, &mut cipher, msg_id::CLT_G_GET_SHOP_LIST, &[]).await;
    let mut shop_ids = None;
    for _ in 0..4 {
        let (id, payload) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_GET_SHOP_LIST {
            shop_ids = Some(GCltGetShopList::decode(&payload).unwrap().shop_id);
            break;
        }
    }
    let shop_ids = shop_ids.expect("shop list response missing");
    assert_eq!(shop_ids.len(), 27);
    assert!(shop_ids.contains(&90300) && shop_ids.contains(&90301));
    task.abort();
    let _ = task.await;
    drop(stream);
    drop(db);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn captured_handshake_frame_rekeys_for_encrypted_login() {
    use blayt_server::cedar_proto::messages::CltLLogin;
    use blayt_server::cedar_wire::{Rc4Cipher, dh64};
    let (address, task, db, path) = server().await;
    let mut stream = TcpStream::connect(address).await.unwrap();
    let captured = [
        0x82, 0xb5, 0xf3, 0x93, 0x90, 0x5a, 0x76, 0xbd, 0xc0, 0x1b, 0x38, 0x61, 0x5f, 0xe4, 0xc2,
        0x16, 0x8a,
    ];
    cedar::write_all(&mut stream, &(captured.len() as u32).to_le_bytes())
        .await
        .unwrap();
    cedar::write_all(&mut stream, &captured).await.unwrap();
    let (id, payload) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(id, msg_id::GT_CLT_HANDSHAKE);
    let handshake = blayt_server::cedar_proto::messages::GtCltHandshake::decode(&payload).unwrap();
    let secret =
        dh64::shared_secret(9_220_641_078_176_806_306, handshake.server_public_key).unwrap();
    let mut cipher = Rc4Cipher::new(&secret.to_le_bytes());
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_L_LOGIN,
        &CltLLogin {
            login_type: 1,
            login_datas: vec!["captured-account".into()],
            ..Default::default()
        }
        .encode(),
    )
    .await;
    let mut ready = false;
    for _ in 0..64 {
        let (id, _) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_LOGIN_READY {
            ready = true;
            break;
        }
    }
    assert!(ready, "post-rekey encrypted login was not accepted");
    task.abort();
    let _ = task.await;
    drop(stream);
    drop(db);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn bad_connections_close_without_affecting_following_valid_sessions() {
    let (address, task, db, path) = server().await;
    let mut oversized = TcpStream::connect(address).await.unwrap();
    cedar::write_all(&mut oversized, &(1_048_577_u32).to_le_bytes())
        .await
        .unwrap();
    let mut one = [0];
    assert!(
        timeout(
            Duration::from_secs(5),
            cedar::read_exact(&mut oversized, &mut one)
        )
        .await
        .unwrap()
        .is_err()
    );

    let mut garbage = TcpStream::connect(address).await.unwrap();
    cedar::write_all(&mut garbage, &2_u32.to_le_bytes())
        .await
        .unwrap();
    cedar::write_all(&mut garbage, &[0xff, 0xff]).await.unwrap();
    assert!(
        timeout(
            Duration::from_secs(5),
            cedar::read_exact(&mut garbage, &mut one)
        )
        .await
        .unwrap()
        .is_err()
    );

    let mut invalid = {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let mut cipher =
            blayt_server::cedar_wire::Rc4Cipher::new(&blayt_server::cedar_wire::INITIAL_RC4_KEY);
        let mut frame = Vec::new();
        blayt_server::cedar_wire::append_client_frame(
            &mut frame,
            &mut cipher,
            msg_id::CLT_GT_HANDSHAKE,
            0,
            &blayt_server::cedar_proto::messages::CltGtHandshake {
                server_id: 1,
                client_public_key: 0,
            }
            .encode(),
        )
        .unwrap();
        cedar::write_all(&mut stream, &frame).await.unwrap();
        stream
    };
    assert!(
        timeout(
            Duration::from_secs(5),
            cedar::read_exact(&mut invalid, &mut one)
        )
        .await
        .unwrap()
        .is_err()
    );
    let (mut valid, mut valid_cipher) = timeout(Duration::from_secs(5), cedar::login(address))
        .await
        .unwrap();
    cedar::send(
        &mut valid,
        &mut valid_cipher,
        msg_id::CLT_GT_HEARTBEAT,
        &CltGtHeartbeat { time: 77 }.encode(),
    )
    .await;
    let (id, body) = loop {
        let frame = timeout(Duration::from_secs(5), cedar::read_message(&mut valid))
            .await
            .unwrap()
            .unwrap();
        if frame.0 == msg_id::GT_CLT_HEARTBEAT {
            break frame;
        }
    };
    assert_eq!(id, msg_id::GT_CLT_HEARTBEAT);
    assert_eq!(GtCltHeartbeat::decode(&body).unwrap().client_time, 77);
    task.abort();
    let _ = task.await;
    drop(valid);
    drop(db);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn shop_content_mail_welcome_and_unknown_game_messages_are_supported() {
    use blayt_server::cedar_proto::{
        messages::{
            CltGGetShopContent, CltMlMailRequest, GCltOpResult, GCltShopDatas, MlCltMailData,
        },
        op_result,
    };
    let (address, task, db, path) = server().await;
    let (mut stream, mut cipher) = cedar::login(address).await;
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_GET_SHOP_CONTENT,
        &CltGGetShopContent { shop_id: 90300 }.encode(),
    )
    .await;
    let mut content = None;
    for _ in 0..64 {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_SHOP_DATAS {
            content = Some(GCltShopDatas::decode(&body).unwrap());
            break;
        }
    }
    assert_eq!(content.unwrap().shop_id, 90300);
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_ML_MAIL_REQUEST,
        &CltMlMailRequest { need_all: true }.encode(),
    )
    .await;
    let mut mails = None;
    for _ in 0..64 {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::ML_CLT_MAIL_DATA {
            mails = Some(MlCltMailData::decode(&body).unwrap().mails);
            break;
        }
    }
    let mails = mails.expect("welcome mail data missing");
    assert_eq!(mails.len(), 2);
    assert!(
        mails
            .iter()
            .all(|mail| !mail.title.is_ascii() || !mail.body.is_ascii())
    );
    use blayt_server::cedar_proto::messages::{
        CltMlClaimMailItems, CltMlDeleteMail, CltMlOpenMail, GCltItemList, MlCltMailInfo,
    };
    let first_mail = mails[0].id;
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_ML_OPEN_MAIL,
        &CltMlOpenMail { id: first_mail }.encode(),
    )
    .await;
    let mut opened = None;
    for _ in 0..64 {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::ML_CLT_MAIL_DATA {
            opened = Some(MlCltMailData::decode(&body).unwrap());
            break;
        }
    }
    assert!(
        opened
            .unwrap()
            .mails
            .iter()
            .any(|mail| mail.id == first_mail)
    );
    assert_eq!(
        wait_op(&mut stream, msg_id::CLT_ML_OPEN_MAIL).await,
        op_result::OK
    );
    let ids: Vec<u64> = mails.iter().map(|mail| mail.id).collect();
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_ML_CLAIM_MAIL_ITEMS,
        &CltMlClaimMailItems {
            mail_id: ids.clone(),
        }
        .encode(),
    )
    .await;
    let mut got_items = false;
    let mut got_mail_update = false;
    for _ in 0..64 {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_ITEM_LIST {
            got_items = !GCltItemList::decode(&body).unwrap().item_id.is_empty();
        }
        if id == msg_id::ML_CLT_MAIL_DATA {
            got_mail_update = MlCltMailData::decode(&body).unwrap().mails.len() == 2;
        }
        if id == msg_id::ML_CLT_MAIL_INFO {
            assert_eq!(MlCltMailInfo::decode(&body).unwrap().count, 2);
        }
        if id == msg_id::G_CLT_OP_RESULT
            && GCltOpResult::decode(&body).unwrap().msg_id
                == u32::from(msg_id::CLT_ML_CLAIM_MAIL_ITEMS)
        {
            break;
        }
    }
    assert!(got_items && got_mail_update);
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_ML_CLAIM_MAIL_ITEMS,
        &CltMlClaimMailItems { mail_id: ids }.encode(),
    )
    .await;
    let mut repeated_award = false;
    let repeated_result = loop {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_ITEM_LIST {
            repeated_award = true;
        }
        if id == msg_id::G_CLT_OP_RESULT {
            let result = GCltOpResult::decode(&body).unwrap();
            if result.msg_id == u32::from(msg_id::CLT_ML_CLAIM_MAIL_ITEMS) {
                break result.result;
            }
        }
    };
    assert_eq!(repeated_result, op_result::OK);
    assert!(
        !repeated_award,
        "repeated claim must not award the same mail items twice"
    );
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_ML_DELETE_MAIL,
        &CltMlDeleteMail {
            mail_id: first_mail,
        }
        .encode(),
    )
    .await;
    let mut deleted_count = None;
    for _ in 0..64 {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::ML_CLT_MAIL_INFO {
            deleted_count = Some(MlCltMailInfo::decode(&body).unwrap().count);
        }
        if id == msg_id::G_CLT_OP_RESULT
            && GCltOpResult::decode(&body).unwrap().msg_id == u32::from(msg_id::CLT_ML_DELETE_MAIL)
        {
            break;
        }
    }
    assert_eq!(deleted_count, Some(1));

    let unknown = 0x7ffe;
    cedar::send(&mut stream, &mut cipher, unknown, &[]).await;
    let mut fallback = None;
    for _ in 0..64 {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_OP_RESULT {
            let op = GCltOpResult::decode(&body).unwrap();
            if op.msg_id == u32::from(unknown) {
                fallback = Some(op.result);
                break;
            }
        }
    }
    assert_eq!(fallback, Some(op_result::OK));
    task.abort();
    let _ = task.await;
    drop(stream);
    drop(db);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn shop_purchase_raffle_character_upgrade_and_guide_progress_flows() {
    use blayt_server::cedar_proto::{
        messages::{
            CltGCharacterUpgrade, CltGGetShopContent, CltGNewGuideProgress, CltGRaffle,
            CltGRaffleLog, CltGShopPurchase, GCltActorItem, GCltOpResult, GCltRaffleLog,
            GCltShopDatas,
        },
        op_result,
    };
    let (address, task, db, path) = server().await;
    let (mut stream, mut cipher) = cedar::login(address).await;

    let purchase = CltGShopPurchase {
        shop_id: 90300,
        index: 0,
        count: 1,
        item_id: 9030013,
    };
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_SHOP_PURCHASE,
        &purchase.encode(),
    )
    .await;
    let mut actor_items = None;
    let purchase_result = loop {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_ACTOR_ITEM {
            actor_items = Some(GCltActorItem::decode(&body).unwrap());
        }
        if id == msg_id::G_CLT_OP_RESULT {
            let result = GCltOpResult::decode(&body).unwrap();
            if result.msg_id == u32::from(msg_id::CLT_G_SHOP_PURCHASE) {
                break result.result;
            }
        }
    };
    assert_eq!(purchase_result, op_result::OK);
    let purchased_items = actor_items.expect("purchase item snapshot missing");
    assert_eq!(
        purchased_items
            .infos
            .iter()
            .find(|item| item.id == 1)
            .unwrap()
            .count,
        5_000
    );
    assert_eq!(
        purchased_items
            .infos
            .iter()
            .find(|item| item.id == 40013)
            .unwrap()
            .count,
        1
    );
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_GET_SHOP_CONTENT,
        &CltGGetShopContent { shop_id: 90300 }.encode(),
    )
    .await;
    let mut purchased = None;
    for _ in 0..64 {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_SHOP_DATAS {
            purchased = Some(GCltShopDatas::decode(&body).unwrap());
            break;
        }
    }
    assert_eq!(
        purchased
            .unwrap()
            .items
            .iter()
            .find(|item| item.id == 9030013)
            .unwrap()
            .purchased_count,
        1
    );
    assert_eq!(
        wait_op(&mut stream, msg_id::CLT_G_GET_SHOP_CONTENT).await,
        op_result::OK
    );
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_SHOP_PURCHASE,
        &CltGShopPurchase {
            index: 999,
            item_id: 777777,
            count: 1_000,
            ..purchase
        }
        .encode(),
    )
    .await;
    assert_eq!(
        wait_op(&mut stream, msg_id::CLT_G_SHOP_PURCHASE).await,
        op_result::SHOP_ITEM_NOT_ENOUGH
    );

    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_RAFFLE,
        &CltGRaffle {
            id: 320001,
            count: 1,
            ..Default::default()
        }
        .encode(),
    )
    .await;
    let mut actor_raffle = None;
    let raffle_op = loop {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_ACTOR_RAFFLE {
            actor_raffle =
                Some(blayt_server::cedar_proto::messages::GCltActorRaffle::decode(&body).unwrap());
        }
        if id == msg_id::G_CLT_OP_RESULT {
            let result = GCltOpResult::decode(&body).unwrap();
            if result.msg_id == u32::from(msg_id::CLT_G_RAFFLE) {
                break result.result;
            }
        }
    };
    assert_eq!(raffle_op, op_result::OK);
    assert!(!actor_raffle.unwrap().gacha_list.is_empty());
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_RAFFLE_LOG,
        &CltGRaffleLog {
            page: 0,
            gacha_id: 320001,
        }
        .encode(),
    )
    .await;
    let mut log = None;
    for _ in 0..64 {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_RAFFLE_LOG {
            log = Some(GCltRaffleLog::decode(&body).unwrap());
            break;
        }
    }
    let log = log.unwrap();
    assert!(!log.datas.is_empty());
    assert!(log.datas.iter().all(|entry| entry.item_id != 0));
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_RAFFLE,
        &CltGRaffle {
            id: 320001,
            count: 1,
            ..Default::default()
        }
        .encode(),
    )
    .await;
    assert_eq!(
        wait_op(&mut stream, msg_id::CLT_G_RAFFLE).await,
        op_result::RAFFLE_COST_NOT_ENOUGH
    );

    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_NEW_GUIDE_PROGRESS,
        &CltGNewGuideProgress { id: 1, value: 1 }.encode(),
    )
    .await;
    assert_eq!(
        wait_op(&mut stream, msg_id::CLT_G_NEW_GUIDE_PROGRESS).await,
        op_result::OK
    );
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_CHARACTER_UPGRADE,
        &CltGCharacterUpgrade {
            character_id: 100001,
            upgrade_type: 1,
            target_level: 2,
            ..Default::default()
        }
        .encode(),
    )
    .await;
    let upgrade = wait_op(&mut stream, msg_id::CLT_G_CHARACTER_UPGRADE).await;
    assert_eq!(upgrade, op_result::OK);

    task.abort();
    let _ = task.await;
    drop(stream);
    drop(db);
    let _ = std::fs::remove_file(path);
}

#[tokio::test]
async fn iap_monthly_pass_and_activity_requests_return_rewards_and_success() {
    use blayt_server::cedar_proto::{
        item_source,
        messages::{
            CltGActivityRequest, CltGClaimMonthlyPassReward, CltGInAppPrePurchase,
            CltGInAppPurchase, GCltActorActivity, GCltActorItem, GCltItemList, GCltOpResult,
        },
        msg_id, op_result,
    };

    let (address, task, db, path) = server().await;
    let (mut stream, mut cipher) = cedar::login(address).await;

    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_IN_APP_PRE_PURCHASE,
        &CltGInAppPrePurchase {
            product_id: "9010101".into(),
            goods_id: 9010101,
            item_id: 9010101,
            ..Default::default()
        }
        .encode(),
    )
    .await;
    let pre_purchase = loop {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_OP_RESULT {
            let result = GCltOpResult::decode(&body).unwrap();
            if result.msg_id == u32::from(msg_id::CLT_G_IN_APP_PRE_PURCHASE) {
                break result;
            }
        }
    };
    assert_eq!(pre_purchase.result, op_result::PURCHASE_DEBUG_RUN);
    assert_eq!(pre_purchase.param, 9010101);

    let (product_id, expected_item, expected_count) = ("9010101", 1230001, 1);
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_IN_APP_PURCHASE,
        &CltGInAppPurchase {
            transaction_id: format!("tx-{product_id}"),
            product_id: product_id.into(),
            ..Default::default()
        }
        .encode(),
    )
    .await;
    let mut actor_items = None;
    let mut item_list = None;
    let result = loop {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_ACTOR_ITEM {
            actor_items = Some(GCltActorItem::decode(&body).unwrap());
        }
        if id == msg_id::G_CLT_ITEM_LIST {
            item_list = Some(GCltItemList::decode(&body).unwrap());
        }
        if id == msg_id::G_CLT_OP_RESULT {
            let result = GCltOpResult::decode(&body).unwrap();
            if result.msg_id == u32::from(msg_id::CLT_G_IN_APP_PURCHASE) {
                break result;
            }
        }
    };
    assert_eq!(result.result, op_result::OK);
    assert_eq!(result.transaction_id, format!("tx-{product_id}"));
    assert!(
        actor_items
            .unwrap()
            .infos
            .iter()
            .any(|item| item.id == expected_item && item.count >= expected_count)
    );
    let list = item_list.unwrap();
    assert_eq!(list.item_source, item_source::PHXH_PAYMENT);
    assert!(list.item_id.contains(&expected_item));
    assert!(list.item_count.contains(&expected_count));

    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_IN_APP_PURCHASE,
        &CltGInAppPurchase {
            transaction_id: "tx-unknown-iap".into(),
            product_id: "unknown-iap".into(),
            ..Default::default()
        }
        .encode(),
    )
    .await;
    assert_ne!(
        wait_op(&mut stream, msg_id::CLT_G_IN_APP_PURCHASE).await,
        op_result::OK
    );
    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_IN_APP_PURCHASE,
        &CltGInAppPurchase {
            transaction_id: format!("tx-{product_id}"),
            product_id: product_id.into(),
            ..Default::default()
        }
        .encode(),
    )
    .await;
    assert_ne!(
        wait_op(&mut stream, msg_id::CLT_G_IN_APP_PURCHASE).await,
        op_result::OK
    );

    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_CLAIM_MONTHLY_PASS_REWARD,
        &CltGClaimMonthlyPassReward { pass_id: 101 }.encode(),
    )
    .await;
    let mut month_items = None;
    let monthly_result = loop {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_ACTOR_ITEM {
            month_items = Some(GCltActorItem::decode(&body).unwrap());
        }
        if id == msg_id::G_CLT_OP_RESULT {
            let result = GCltOpResult::decode(&body).unwrap();
            if result.msg_id == u32::from(msg_id::CLT_G_CLAIM_MONTHLY_PASS_REWARD) {
                break result;
            }
        }
    };
    assert_eq!(monthly_result.result, op_result::OK);
    let month_items = month_items.unwrap();
    assert!(
        month_items
            .infos
            .iter()
            .any(|item| item.id == 2 && item.count >= 80)
    );
    assert!(
        month_items
            .infos
            .iter()
            .any(|item| item.id == 4 && item.count >= 60)
    );

    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_ACTIVITY_REQUEST,
        &CltGActivityRequest {
            activity_id: 0,
            param: 0,
        }
        .encode(),
    )
    .await;
    let mut activity = None;
    let activity_result = loop {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_ACTOR_ACTIVITY {
            activity = Some(GCltActorActivity::decode(&body).unwrap());
        }
        if id == msg_id::G_CLT_OP_RESULT {
            let result = GCltOpResult::decode(&body).unwrap();
            if result.msg_id == u32::from(msg_id::CLT_G_ACTIVITY_REQUEST) {
                break result;
            }
        }
    };
    assert_eq!(activity_result.result, op_result::OK);
    assert!(!activity.unwrap().activities.is_empty());

    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_SET_PURCHASE_AGE_TIER,
        &blayt_server::cedar_proto::messages::CltGSetPurchaseAgeTier { age_tier: 2 }.encode(),
    )
    .await;
    let mut purchase_state = None;
    let age_result = loop {
        let (id, body) = timeout(Duration::from_secs(5), cedar::read_message(&mut stream))
            .await
            .unwrap()
            .unwrap();
        if id == msg_id::G_CLT_ACTOR_PURCHASE {
            purchase_state = Some(
                blayt_server::cedar_proto::messages::GCltActorPurchase::decode(&body).unwrap(),
            );
        }
        if id == msg_id::G_CLT_OP_RESULT {
            let result = GCltOpResult::decode(&body).unwrap();
            if result.msg_id == u32::from(msg_id::CLT_G_SET_PURCHASE_AGE_TIER) {
                break result;
            }
        }
    };
    assert_eq!(age_result.result, op_result::OK);
    assert_eq!(purchase_state.unwrap().age_tier, 2);

    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_SET_PURCHASE_AGE_TIER,
        &blayt_server::cedar_proto::messages::CltGSetPurchaseAgeTier { age_tier: -1 }.encode(),
    )
    .await;
    assert_eq!(
        wait_op(&mut stream, msg_id::CLT_G_SET_PURCHASE_AGE_TIER).await,
        op_result::PURCHASE_AGE_TIER_INVALID
    );

    cedar::send(
        &mut stream,
        &mut cipher,
        msg_id::CLT_G_LEGION_PVE_BATTLE_DATA,
        &blayt_server::cedar_proto::messages::CltGLegionPveBattleData::default().encode(),
    )
    .await;
    assert_eq!(
        wait_op(&mut stream, msg_id::CLT_G_LEGION_PVE_BATTLE_DATA).await,
        op_result::OK
    );

    task.abort();
    let _ = task.await;
    drop(stream);
    drop(db);
    let _ = std::fs::remove_file(path);
}
