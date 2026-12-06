use std::time::{SystemTime, UNIX_EPOCH};

use crate::{
    cedar_proto::{item_source, messages::ProtoMessage, msg_id, op_result},
    cedar_wire::{self, DH64_PRIME, INITIAL_RC4_KEY, Rc4Cipher, dh64},
    game_db::GameDb,
};

const MAX_FRAME_LEN: usize = 1_048_576;
const FALLBACK_LOGIN_KEY: &str = "34890b4d-1046-4d4c-955d-b2fa4f724f25";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionPhase {
    AwaitingHandshake,
    Handshaked,
    GateLoggedIn,
    Active,
}

pub struct CedarSession {
    db: GameDb,
    peer_ip: String,
    cipher: Rc4Cipher,
    buffer: Vec<u8>,
    pending_error: Option<String>,
    login_key: String,
    phase: SessionPhase,
    active_level_id: Option<u32>,
    active_training_id: Option<u32>,
}

impl CedarSession {
    pub fn new(db: GameDb, peer_ip: String) -> Self {
        Self {
            db,
            peer_ip,
            cipher: Rc4Cipher::new(&INITIAL_RC4_KEY),
            buffer: Vec::new(),
            pending_error: None,
            login_key: FALLBACK_LOGIN_KEY.to_owned(),
            phase: SessionPhase::AwaitingHandshake,
            active_level_id: None,
            active_training_id: None,
        }
    }

    pub fn phase(&self) -> SessionPhase {
        self.phase
    }

    pub fn feed_bytes(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        if let Some(err) = self.pending_error.take() {
            return Err(err);
        }
        self.buffer.extend_from_slice(bytes);
        let mut outgoing = Vec::new();
        loop {
            if self.buffer.len() < 4 {
                break;
            }
            let frame_len = u32::from_le_bytes(self.buffer[..4].try_into().unwrap()) as usize;
            if frame_len > MAX_FRAME_LEN {
                let err = format!("Cedar frame exceeds {MAX_FRAME_LEN} bytes");
                if outgoing.is_empty() {
                    return Err(err);
                }
                self.pending_error = Some(err);
                break;
            }
            let total_len = frame_len + 4;
            if self.buffer.len() < total_len {
                break;
            }
            let mut plain = self.buffer[4..total_len].to_vec();
            self.buffer.drain(..total_len);
            self.cipher.apply_keystream(&mut plain);
            let Some(message) = cedar_wire::split_client_message(&plain) else {
                let err = "Cedar frame is shorter than its message header".to_owned();
                if outgoing.is_empty() {
                    return Err(err);
                }
                self.pending_error = Some(err);
                break;
            };
            match self.dispatch(message.msg_id, message.body) {
                Ok(frames) => outgoing.extend(frames),
                Err(err) => {
                    if outgoing.is_empty() {
                        return Err(err);
                    }
                    self.pending_error = Some(err);
                    break;
                }
            }
        }
        Ok(outgoing)
    }

    fn dispatch(&mut self, id: u16, body: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        use crate::cedar_proto::messages::*;
        if id != msg_id::CLT_GT_HEARTBEAT {
            eprintln!("RECV msg_id={id} len={}", body.len());
        }
        let db = &self.db;
        if id != msg_id::CLT_GT_HANDSHAKE
            && id != msg_id::CLT_GT_HEARTBEAT
            && self.phase == SessionPhase::AwaitingHandshake
        {
            return Err("Cedar handshake required before other messages".into());
        }
        if !matches!(
            id,
            msg_id::CLT_GT_HANDSHAKE
                | msg_id::CLT_GT_HEARTBEAT
                | msg_id::CLT_L_LOGIN
                | msg_id::CLT_G_LOGIN
                | msg_id::CLT_G_RELOGIN
        ) && self.phase != SessionPhase::Active
        {
            return Err("Cedar login required before game messages".into());
        }
        match id {
            msg_id::CLT_GT_HANDSHAKE => {
                if self.phase != SessionPhase::AwaitingHandshake {
                    return Err("Cedar handshake already completed".into());
                }
                let req = decode::<CltGtHandshake>(body)?;
                if req.client_public_key <= 1 || req.client_public_key >= DH64_PRIME - 1 {
                    return Err("Cedar handshake public key is out of range".into());
                }
                let (private, public) = dh64::generate_keypair();
                let secret = dh64::shared_secret(private, req.client_public_key)
                    .ok_or_else(|| "invalid Cedar handshake public key".to_owned())?;
                let response = encode_frame(
                    msg_id::GT_CLT_HANDSHAKE,
                    &GtCltHandshake {
                        server_id: req.server_id,
                        server_public_key: public,
                    },
                )?;
                self.cipher = Rc4Cipher::new(&secret.to_le_bytes());
                self.phase = SessionPhase::Handshaked;
                Ok(vec![response])
            }
            msg_id::CLT_GT_HEARTBEAT => {
                let req = decode::<CltGtHeartbeat>(body)?;
                Ok(vec![encode_frame(
                    msg_id::GT_CLT_HEARTBEAT,
                    &GtCltHeartbeat {
                        client_time: req.time,
                        server_time: now_unix_millis(),
                    },
                )?])
            }
            msg_id::CLT_L_LOGIN => {
                let req = decode::<CltLLogin>(body)?;
                let account = req
                    .login_datas
                    .iter()
                    .find(|s| !s.is_empty())
                    .or_else(|| (!req.identity_key.is_empty()).then_some(&req.identity_key))
                    .map(String::as_str)
                    .unwrap_or("local");
                let ip = if req.ip.is_empty() {
                    self.peer_ip.as_str()
                } else {
                    req.ip.as_str()
                };
                let login_key = if req.login_key.is_empty() {
                    FALLBACK_LOGIN_KEY
                } else {
                    &req.login_key
                };
                db.record_gate_login(account, req.login_type, ip, login_key)
                    .map_err(db_error)?;
                self.login_key = login_key.to_owned();
                self.phase = SessionPhase::GateLoggedIn;
                Ok(vec![encode_frame(
                    msg_id::G_CLT_LOGIN_READY,
                    &GCltLoginReady,
                )?])
            }
            msg_id::CLT_G_RELOGIN => {
                let req = decode::<CltGRelogin>(body)?;
                if !req.login_key.is_empty() {
                    if !db.verify_login_key(&req.login_key).map_err(db_error)? {
                        return Err("invalid relogin key".into());
                    }
                    self.login_key = req.login_key;
                } else if self.phase != SessionPhase::GateLoggedIn {
                    return Err("relogin requires login key".into());
                }
                self.game_login()
            }
            msg_id::CLT_G_LOGIN => {
                if self.phase != SessionPhase::GateLoggedIn && self.phase != SessionPhase::Active {
                    return Err("gate login required before game login".into());
                }
                self.game_login()
            }
            msg_id::CLT_G_SET_NICKNAME => {
                let req = decode::<CltGSetNickname>(body)?;
                let mut frames = db.cedar_set_nickname(&req.nickname).map_err(db_error)?;
                frames.push(op_frame(id, op_result::OK));
                encode_frames(frames)
            }
            msg_id::CLT_G_SET_ACTOR_BASE => {
                let req = decode::<CltGSetActorBase>(body)?;
                db.cedar_set_actor_base(req.birthday, &req.desc)
                    .map_err(db_error)?;
                with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_BASE)?], id)
            }
            msg_id::CLT_G_SET_HEADICON => {
                let req = decode::<CltGSetHeadicon>(body)?;
                db.cedar_set_head_icon(req.id).map_err(db_error)?;
                with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_BASE)?], id)
            }
            msg_id::CLT_G_SET_AVATAR => {
                let req = decode::<CltGSetAvatar>(body)?;
                db.cedar_set_avatar(req.id).map_err(db_error)?;
                with_op(
                    vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_BASE)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_AVATAR)?,
                    ],
                    id,
                )
            }
            msg_id::CLT_G_SET_LOCK_STATUS => {
                let req = decode::<CltGSetLockStatus>(body)?;
                db.cedar_set_lock_status(req.value).map_err(db_error)?;
                with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_LOGIC)?], id)
            }
            msg_id::CLT_G_STRING_CHECK => {
                let _ = decode::<CltGStringCheck>(body)?;
                encode_frames(vec![op_frame(id, op_result::OK)])
            }
            msg_id::CLT_G_NEW_GUIDE_PROGRESS => {
                let req = decode::<CltGNewGuideProgress>(body)?;
                with_op(
                    db.cedar_set_new_guide(req.id, req.value)
                        .map_err(db_error)?,
                    id,
                )
            }
            msg_id::CLT_G_CREATE_TEAM => {
                let req = decode::<CltGCreateTeam>(body)?;
                with_op(db.cedar_create_team(&req).map_err(db_error)?, id)
            }
            msg_id::CLT_G_CREATE_TRAINING_TEAM => {
                let req = decode::<CltGCreateTrainingTeam>(body)?;
                let unit_ids: Vec<u32> = req.teams.iter().map(|t| t.unit_id).collect();
                let commander = unit_ids.first().copied().unwrap_or(100_001);
                db.cedar_create_training_team(commander, unit_ids, req.player_skill_id)
                    .map_err(db_error)?;
                encode_frames(vec![op_frame(id, op_result::OK)])
            }
            msg_id::CLT_G_ENTER_LEVEL => {
                let req = decode::<CltGEnterLevel>(body)?;
                match db.cedar_enter_level(req.level_id, req.team_index) {
                    Ok(mut frames) => {
                        self.active_level_id = Some(req.level_id);
                        frames.insert(0, op_frame(id, op_result::OK));
                        encode_frames(frames)
                    }
                    Err(error) if error.to_string().contains("prerequisite") => {
                        encode_frames(vec![op_frame(id, op_result::LEVEL_NOT_OPEN)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, op_result::LEVEL_ITEM_NOT_ENOUGH)]),
                }
            }
            msg_id::CLT_G_EXIT_LEVEL => {
                let req = decode::<CltGExitLevel>(body)?;
                let Some(level_id) = self.active_level_id.or_else(|| {
                    db.build_game_login_snapshot("").ok().and_then(|snapshot| {
                        snapshot
                            .frames
                            .into_iter()
                            .find(|(frame_id, _)| *frame_id == msg_id::G_CLT_ACTOR_LEVEL)
                            .and_then(|(_, bytes)| GCltActorLevel::decode(&bytes).ok())
                            .map(|level| level.last_enter_id)
                            .filter(|level_id| *level_id > 0)
                    })
                }) else {
                    return encode_frames(vec![op_frame(id, op_result::LEVEL_EXIT_INVALID)]);
                };
                match db.cedar_exit_level(level_id, req.is_success, &req.star_index, &req.guid) {
                    Ok(mut frames) => {
                        self.active_level_id = None;
                        frames.push(op_frame(id, op_result::OK));
                        encode_frames(frames)
                    }
                    Err(_) => encode_frames(vec![op_frame(id, op_result::LEVEL_EXIT_INVALID)]),
                }
            }
            msg_id::CLT_G_LEVEL_SWEEP => {
                let req = decode::<CltGLevelSweep>(body)?;
                match db.cedar_sweep_level(req.level_id, req.count) {
                    Ok(frames) => with_op(frames, id),
                    Err(error) if error.to_string().contains("cleared") => {
                        encode_frames(vec![op_frame(id, op_result::LEVEL_NOT_PASSED)])
                    }
                    Err(error) if error.to_string().contains("limit") => {
                        encode_frames(vec![op_frame(id, op_result::LEVEL_DAILY_COUNT_LIMIT)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, op_result::LEVEL_ITEM_NOT_ENOUGH)]),
                }
            }
            msg_id::CLT_G_LEVEL_STAR_REWARD => {
                let req = decode::<CltGLevelStarReward>(body)?;
                match db.cedar_level_star_reward(req.level_id, req.level_star) {
                    Ok(_) => with_op(
                        vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_LEVEL)?,
                        ],
                        id,
                    ),
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_G_GROUP_REWARD => {
                let req = decode::<CltGGroupReward>(body)?;
                match db.cedar_group_reward(req.group_id, req.star) {
                    Ok(_) => with_op(
                        vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_LEVEL)?,
                        ],
                        id,
                    ),
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_G_ENTER_TRAINING_LEVEL => {
                let req = decode::<CltGEnterTrainingLevel>(body)?;
                self.active_training_id = Some(req.level_id);
                encode_frames(vec![op_frame(id, op_result::OK)])
            }
            msg_id::CLT_G_EXIT_TRAINING_LEVEL => {
                let req = decode::<CltGExitTrainingLevel>(body)?;
                let training_id = self.active_training_id.take().unwrap_or(0);
                let rewards = if training_id > 0 {
                    db.cedar_exit_training_level(training_id, req.is_success)
                        .map_err(db_error)?
                } else {
                    Vec::new()
                };
                let mut frames = Vec::new();
                let mut battle_items = Vec::new();
                if !rewards.is_empty() {
                    frames.push(player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?);
                    let list = GCltItemList {
                        item_source: item_source::LEVEL_PASS_FIRST,
                        source_id: training_id,
                        item_id: rewards.iter().map(|(i, _)| *i).collect(),
                        item_count: rewards.iter().map(|(_, c)| *c).collect(),
                        ..Default::default()
                    };
                    frames.push((msg_id::G_CLT_ITEM_LIST, list.encode()));
                    battle_items.push(list);
                }
                frames.push((
                    msg_id::G_CLT_BATTLE_RESULT,
                    GCltBattleResult {
                        g_uid: req.guid,
                        result: if req.is_success { op_result::OK } else { 1 },
                        items: battle_items,
                        ..Default::default()
                    }
                    .encode(),
                ));
                frames.push(op_frame(id, op_result::OK));
                encode_frames(frames)
            }
            msg_id::CLT_G_GET_SHOP_LIST => {
                let purchases = db.cedar_get_shop_list().map_err(db_error)?;
                let shop_ids = crate::master_data::MasterData::global().shop_ids();
                let shop_data = shop_ids
                    .iter()
                    .map(|shop_id| starter_shop_data(*shop_id, &purchases))
                    .collect();
                encode_frames(vec![
                    (
                        msg_id::G_CLT_GET_SHOP_LIST,
                        GCltGetShopList {
                            shop_id: shop_ids,
                            shop_data,
                        }
                        .encode(),
                    ),
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_GET_SHOP_CONTENT => {
                let req = decode::<CltGGetShopContent>(body)?;
                let purchases = db.cedar_get_shop_content(req.shop_id).map_err(db_error)?;
                encode_frames(vec![
                    (
                        msg_id::G_CLT_SHOP_DATAS,
                        starter_shop_data(req.shop_id, &purchases).encode(),
                    ),
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_SHOP_PURCHASE => {
                let req = decode::<CltGShopPurchase>(body)?;
                let good = crate::master_data::MasterData::global().shop_good(
                    req.shop_id,
                    req.item_id,
                    req.index as usize,
                );
                let Some(good) = good else {
                    return encode_frames(vec![op_frame(id, op_result::SHOP_ITEM_NOT_ENOUGH)]);
                };
                let count = req.count.max(1);
                match db.cedar_shop_purchase(req.shop_id, good, count) {
                    Ok(_) => {
                        let mut frames: Vec<_> = db
                            .build_game_login_snapshot("")
                            .map_err(db_error)?
                            .frames
                            .into_iter()
                            .filter(|(frame_id, _)| {
                                *frame_id == msg_id::G_CLT_ACTOR_ITEM
                                    || *frame_id == msg_id::G_CLT_ACTOR_PURCHASE
                            })
                            .collect();
                        frames.push((
                            msg_id::G_CLT_SHOP_DATAS,
                            starter_shop_data(
                                req.shop_id,
                                &db.cedar_get_shop_list().map_err(db_error)?,
                            )
                            .encode(),
                        ));
                        frames.push((
                            msg_id::G_CLT_ITEM_LIST,
                            GCltItemList {
                                item_source: item_source::SHOP_PURCHASE,
                                source_id: req.shop_id,
                                item_id: vec![good.item_id],
                                item_count: vec![good.item_count.saturating_mul(count)],
                                ..Default::default()
                            }
                            .encode(),
                        ));
                        frames.push(op_frame(id, op_result::OK));
                        encode_frames(frames)
                    }
                    Err(error)
                        if error.to_string().contains("insufficient")
                            || error.to_string().contains("limit") =>
                    {
                        encode_frames(vec![op_frame(id, op_result::SHOP_ITEM_NOT_ENOUGH)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_G_REFRESH_SHOP => {
                let req = decode::<CltGRefreshShop>(body)?;
                match db.cedar_refresh_shop(req.shop_id) {
                    Ok(_) => {
                        let purchases = db.cedar_get_shop_list().map_err(db_error)?;
                        let mut frames = vec![player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?];
                        frames.push((
                            msg_id::G_CLT_SHOP_DATAS,
                            starter_shop_data(req.shop_id, &purchases).encode(),
                        ));
                        frames.push(op_frame(id, op_result::OK));
                        encode_frames(frames)
                    }
                    Err(error) if error.to_string().contains("insufficient") => {
                        encode_frames(vec![op_frame(id, op_result::SHOP_ITEM_NOT_ENOUGH)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_ML_MAIL_REQUEST => {
                let req = decode::<CltMlMailRequest>(body)?;
                let mails = db.cedar_get_mails(req.need_all).map_err(db_error)?;
                let messages = mail_messages(mails);
                encode_frames(vec![(
                    msg_id::ML_CLT_MAIL_DATA,
                    MlCltMailData {
                        clean: true,
                        mails: messages,
                    }
                    .encode(),
                )])
            }
            msg_id::CLT_ML_OPEN_MAIL => {
                let req = decode::<CltMlOpenMail>(body)?;
                db.cedar_open_mail(req.id).map_err(db_error)?;
                let mails = mail_messages(db.cedar_get_mails(true).map_err(db_error)?);
                encode_frames(vec![
                    (
                        msg_id::ML_CLT_MAIL_DATA,
                        MlCltMailData {
                            clean: false,
                            mails,
                        }
                        .encode(),
                    ),
                    mail_op(id, vec![req.id]),
                ])
            }
            msg_id::CLT_ML_CLAIM_MAIL_ITEMS | msg_id::CLT_ML_CLAIM_BATTLE_PASS_MAIL_ITEMS => {
                let req = decode::<CltMlClaimMailItems>(body)?;
                let rewards = db.cedar_claim_mail_items(&req.mail_id).map_err(db_error)?;
                let remaining = db.cedar_get_mails(true).map_err(db_error)?;
                let mut frames = vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                    player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                ];
                if !rewards.is_empty() {
                    frames.push((
                        msg_id::G_CLT_ITEM_LIST,
                        GCltItemList {
                            item_source: item_source::MAIL_ITEM,
                            item_id: rewards.iter().map(|(item, _)| *item).collect(),
                            item_count: rewards.iter().map(|(_, count)| *count).collect(),
                            ..Default::default()
                        }
                        .encode(),
                    ));
                }
                frames.push((
                    msg_id::ML_CLT_MAIL_DATA,
                    MlCltMailData {
                        clean: false,
                        mails: mail_messages(remaining.clone()),
                    }
                    .encode(),
                ));
                frames.push((
                    msg_id::ML_CLT_MAIL_INFO,
                    MlCltMailInfo {
                        count: remaining.len() as u32,
                    }
                    .encode(),
                ));
                frames.push(mail_op(id, req.mail_id));
                encode_frames(frames)
            }
            msg_id::CLT_ML_DELETE_MAIL => {
                let req = decode::<CltMlDeleteMail>(body)?;
                let ids = vec![req.mail_id];
                db.cedar_delete_mail(&ids).map_err(db_error)?;
                let remaining = db.cedar_get_mails(true).map_err(db_error)?;
                encode_frames(vec![
                    (
                        msg_id::ML_CLT_MAIL_DATA,
                        MlCltMailData {
                            clean: false,
                            mails: mail_messages(remaining.clone()),
                        }
                        .encode(),
                    ),
                    (
                        msg_id::ML_CLT_MAIL_INFO,
                        MlCltMailInfo {
                            count: remaining.len() as u32,
                        }
                        .encode(),
                    ),
                    mail_op(id, ids),
                ])
            }
            msg_id::CLT_G_CHARACTER_UPGRADE => {
                let req = decode::<CltGCharacterUpgrade>(body)?;
                match db.cedar_character_upgrade(&req) {
                    Ok(frames) => with_op(frames, id),
                    Err(error) if error.to_string().contains("insufficient") => {
                        encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_G_CHECK_CHARACTER => {
                let req = decode::<CltGCheckCharacter>(body)?;
                db.cedar_check_character(req.character_id)
                    .map_err(db_error)?;
                with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?], id)
            }
            msg_id::CLT_G_CHECK_ITEM => {
                let req = decode::<CltGCheckItem>(body)?;
                db.cedar_check_item(req.item_id).map_err(db_error)?;
                with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?], id)
            }
            msg_id::CLT_G_CHARACTER_COLLECT_REWARD => {
                let req = decode::<CltGCharacterCollectReward>(body)?;
                match db.cedar_character_collect_reward(req.faction) {
                    Ok(rewards) => encode_frames(vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_LOGIC)?,
                        (
                            msg_id::G_CLT_ITEM_LIST,
                            GCltItemList {
                                item_id: rewards.iter().map(|(i, _)| *i).collect(),
                                item_count: rewards.iter().map(|(_, c)| *c).collect(),
                                ..Default::default()
                            }
                            .encode(),
                        ),
                        op_frame(id, op_result::OK),
                    ]),
                    Err(_) => encode_frames(vec![op_frame(
                        id,
                        op_result::CHARACTER_COLLECT_REWARD_ALREADY_CLAIMED,
                    )]),
                }
            }
            msg_id::CLT_G_PLAYER_SKILL_UPGRADE => {
                let req = decode::<CltGPlayerSkillUpgrade>(body)?;
                let master = crate::master_data::MasterData::global();
                if let Some(skill_def) = master.player_skill(req.skill_id)
                    && !skill_def.unlock.trim().is_empty()
                {
                    let snap = db.build_game_login_snapshot("").map_err(db_error)?;
                    let player_level = snap
                        .frames
                        .iter()
                        .find(|(fid, _)| *fid == msg_id::G_CLT_ACTOR_BASE)
                        .and_then(|(_, b)| GCltActorBase::decode(b).ok())
                        .and_then(|base| {
                            base.prop_id
                                .iter()
                                .position(|&p| p == crate::cedar_proto::actor_prop::LEVEL)
                                .and_then(|idx| base.prop_value.get(idx).copied())
                        })
                        .unwrap_or(1);
                    let cleared: std::collections::BTreeSet<u32> = snap
                        .frames
                        .iter()
                        .find(|(fid, _)| *fid == msg_id::G_CLT_ACTOR_LEVEL)
                        .and_then(|(_, b)| GCltActorLevel::decode(b).ok())
                        .map(|lvl| {
                            lvl.infos
                                .into_iter()
                                .filter(|info| info.is_passed)
                                .map(|info| info.id)
                                .collect()
                        })
                        .unwrap_or_default();
                    if !master.check_unlock(&skill_def.unlock, player_level, &cleared) {
                        return encode_frames(vec![op_frame(id, 1)]);
                    }
                }
                db.cedar_player_skill_upgrade(req.skill_id, req.level)
                    .map_err(db_error)?;
                with_op(
                    vec![player_delta(db, msg_id::G_CLT_ACTOR_PLAYER_SKILL)?],
                    id,
                )
            }
            msg_id::CLT_G_VEHICLE_UPGRADE => {
                let req = decode::<CltGVehicleUpgrade>(body)?;
                match db.cedar_vehicle_upgrade(&req) {
                    Ok(()) => with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?], id),
                    Err(error) if error.to_string().contains("insufficient") => {
                        encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_G_VEHICLE_BUY_PAINT => {
                let req = decode::<CltGVehicleBuyPaint>(body)?;
                match db.cedar_vehicle_buy_paint(req.vehicle_id, req.paint_id) {
                    Ok(()) => with_op(
                        vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                        ],
                        id,
                    ),
                    Err(error) if error.to_string().contains("insufficient") => {
                        encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_G_VEHICLE_SET_PAINT => {
                let req = decode::<CltGVehicleSetPaint>(body)?;
                match db.cedar_vehicle_set_paint(req.vehicle_id, &[req.paint_id]) {
                    Ok(()) => with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?], id),
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_G_USE_ITEM => {
                let req = decode::<CltGUseItem>(body)?;
                match db.cedar_use_item_with_param(req.id, req.count, req.param) {
                    Ok(rewards) => {
                        let mut frames = vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                        ];
                        if !rewards.is_empty() {
                            frames.push((
                                msg_id::G_CLT_ITEM_LIST,
                                GCltItemList {
                                    item_source: item_source::USE_ITEM,
                                    source_id: req.id,
                                    item_id: rewards.iter().map(|(i, _)| *i).collect(),
                                    item_count: rewards.iter().map(|(_, c)| *c).collect(),
                                    ..Default::default()
                                }
                                .encode(),
                            ));
                        }
                        with_op(frames, id)
                    }
                    Err(error) if error.to_string().contains("insufficient") => {
                        encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, op_result::ITEM_CANNOT_USE)]),
                }
            }
            msg_id::CLT_G_USE_ITEMS => {
                let req = decode::<CltGUseItems>(body)?;
                match db.cedar_use_items(&req) {
                    Ok(rewards) => {
                        let mut frames = vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                        ];
                        if !rewards.is_empty() {
                            frames.push((
                                msg_id::G_CLT_ITEM_LIST,
                                GCltItemList {
                                    item_source: item_source::USE_ITEM,
                                    item_id: rewards.iter().map(|(i, _)| *i).collect(),
                                    item_count: rewards.iter().map(|(_, c)| *c).collect(),
                                    ..Default::default()
                                }
                                .encode(),
                            ));
                        }
                        with_op(frames, id)
                    }
                    Err(error) if error.to_string().contains("insufficient") => {
                        encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, op_result::ITEM_CANNOT_USE)]),
                }
            }
            msg_id::CLT_G_RAFFLE_LOG => {
                let req = decode::<CltGRaffleLog>(body)?;
                let datas = db
                    .cedar_raffle_log(req.page, req.gacha_id)
                    .map_err(db_error)?
                    .into_iter()
                    .map(|entry| MsgRaffleData {
                        item_id: entry.item_id,
                        time: entry.timestamp.min(u64::from(u32::MAX)) as u32,
                        no: entry.count,
                    })
                    .collect();
                encode_frames(vec![
                    (msg_id::G_CLT_RAFFLE_LOG, GCltRaffleLog { datas }.encode()),
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_TASK_CLAIM => {
                let req = decode::<CltGTaskClaim>(body)?;
                if !db.cedar_claim_task(req.task_id).map_err(db_error)? {
                    return encode_frames(vec![op_frame(id, op_result::ITEM_CANNOT_USE)]);
                }
                with_op(
                    vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_TASK)?,
                    ],
                    id,
                )
            }
            msg_id::CLT_G_TASK_CLAIM_ALL => {
                let req = decode::<CltGTaskClaimAll>(body)?;
                if db
                    .cedar_claim_all_tasks_filtered(req.task_type, &req.task_types)
                    .map_err(db_error)?
                    == 0
                {
                    return encode_frames(vec![op_frame(id, op_result::ITEM_CANNOT_USE)]);
                }
                with_op(
                    vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_TASK)?,
                    ],
                    id,
                )
            }
            msg_id::CLT_G_POST_TASK => {
                let req = decode::<CltGPostTask>(body)?;
                db.cedar_post_task(req.task_id).map_err(db_error)?;
                with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_TASK)?], id)
            }
            msg_id::CLT_G_TASK_EVENT_COUNT => {
                let req = decode::<CltGTaskEventCount>(body)?;
                db.cedar_task_event_count(req.count_event_id, req.count)
                    .map_err(db_error)?;
                with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_TASK)?], id)
            }
            msg_id::CLT_G_SIGN => match db.cedar_sign_in() {
                Ok(_) => with_op(
                    vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_LOGIC)?,
                    ],
                    id,
                ),
                Err(_) => encode_frames(vec![op_frame(id, op_result::SIGN_DONE)]),
            },
            msg_id::CLT_G_ACTOR_MUSIC_BOX_COLLECT => {
                let req = decode::<CltGActorMusicBoxCollect>(body)?;
                db.cedar_collect_music_box(req.id, req.is_collect)
                    .map_err(db_error)?;
                with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_MUSIC_BOX)?], id)
            }
            msg_id::CLT_G_BUY_ALBUM => {
                let req = decode::<CltGBuyAlbum>(body)?;
                match db.cedar_buy_album(req.id) {
                    Ok(_) => with_op(
                        vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_MUSIC_BOX)?,
                        ],
                        id,
                    ),
                    Err(error) if error.to_string().contains("insufficient") => {
                        encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_G_GIFT_CODE => {
                let req = decode::<CltGGiftCode>(body)?;
                match db.cedar_gift_code(&req.code) {
                    Ok(rewards) => encode_frames(vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        (
                            msg_id::G_CLT_ITEM_LIST,
                            GCltItemList {
                                item_source: item_source::GIFT_CODE,
                                item_id: rewards.iter().map(|(i, _)| *i).collect(),
                                item_count: rewards.iter().map(|(_, c)| *c).collect(),
                                ..Default::default()
                            }
                            .encode(),
                        ),
                        op_frame(id, op_result::OK),
                    ]),
                    Err(_) => encode_frames(vec![op_frame(id, op_result::GIFT_CODE_COUNT_LIMIT)]),
                }
            }
            msg_id::CLT_G_PHXH_GIFT_CODE => {
                let req = decode::<CltGPhxhGiftCode>(body)?;
                match db.cedar_gift_code(&req.code) {
                    Ok(rewards) => encode_frames(vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        (
                            msg_id::G_CLT_ITEM_LIST,
                            GCltItemList {
                                item_source: item_source::GIFT_CODE,
                                item_id: rewards.iter().map(|(i, _)| *i).collect(),
                                item_count: rewards.iter().map(|(_, c)| *c).collect(),
                                ..Default::default()
                            }
                            .encode(),
                        ),
                        op_frame(id, op_result::OK),
                    ]),
                    Err(_) => encode_frames(vec![op_frame(id, op_result::GIFT_CODE_COUNT_LIMIT)]),
                }
            }
            msg_id::CLT_G_EXCHANGE_ITEM => {
                let req = decode::<CltGExchangeItem>(body)?;
                let count = req.count.max(1);
                let master = crate::master_data::MasterData::global();
                let energy_id = master.global_config.energy_point_id.max(4);
                if req.id == energy_id || req.target_id == energy_id {
                    match db.cedar_exchange_energy(count) {
                        Ok((_, gained)) => {
                            return with_op(
                                vec![
                                    player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                                    player_delta(db, msg_id::G_CLT_ACTOR_LOGIC)?,
                                    (
                                        msg_id::G_CLT_ITEM_LIST,
                                        GCltItemList {
                                            item_source: item_source::EXCHANGE_ITEM,
                                            source_id: req.id,
                                            item_id: vec![energy_id],
                                            item_count: vec![gained],
                                            ..Default::default()
                                        }
                                        .encode(),
                                    ),
                                ],
                                id,
                            );
                        }
                        Err(error) if error.to_string().contains("limit") => {
                            return encode_frames(vec![op_frame(
                                id,
                                op_result::EXCHANGE_ITEM_STAMINA_COUNT_LIMIT,
                            )]);
                        }
                        Err(_) => {
                            return encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)]);
                        }
                    }
                }
                let mut rewards = Vec::new();
                if let Some(item) = master.item(req.id)
                    && item.exchange_param.len() >= 2
                {
                    if item.exchange_param.len() == 3 {
                        rewards.push((
                            item.exchange_param[0],
                            item.exchange_param[1].saturating_mul(count),
                        ));
                    } else {
                        for pair in item.exchange_param.as_chunks::<2>().0 {
                            rewards.push((pair[0], pair[1].saturating_mul(count)));
                        }
                    }
                } else if req.target_id > 0 {
                    rewards.push((req.target_id, count));
                }
                if rewards.is_empty() {
                    return encode_frames(vec![op_frame(id, op_result::ITEM_EXCHANGE_PARAM_ERROR)]);
                }
                match db.cedar_exchange_item(&[(req.id, count)], &rewards) {
                    Ok(()) => with_op(
                        vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                        ],
                        id,
                    ),
                    Err(_) => encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)]),
                }
            }
            msg_id::CLT_G_DISASSEMBLE_ITEM => {
                let req = decode::<CltGDisassembleItem>(body)?;
                let count = req.count.max(1);
                let master = crate::master_data::MasterData::global();
                let mut rewards = Vec::new();
                if let Some(item) = master.item(req.id) {
                    for pair in item.disassemble_param.as_chunks::<2>().0 {
                        rewards.push((pair[0], pair[1].saturating_mul(count)));
                    }
                }
                if rewards.is_empty() {
                    return encode_frames(vec![op_frame(id, op_result::ITEM_CANNOT_USE)]);
                }
                match db.cedar_disassemble_item(&[(req.id, count)], &rewards) {
                    Ok(()) => with_op(
                        vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            (
                                msg_id::G_CLT_ITEM_LIST,
                                GCltItemList {
                                    item_source: item_source::EXCHANGE_ITEM,
                                    item_id: rewards.iter().map(|(i, _)| *i).collect(),
                                    item_count: rewards.iter().map(|(_, c)| *c).collect(),
                                    ..Default::default()
                                }
                                .encode(),
                            ),
                        ],
                        id,
                    ),
                    Err(_) => encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)]),
                }
            }
            msg_id::CLT_G_PATIO_EXCHANGE => {
                let req = decode::<CltGPatioExchange>(body)?;
                let master = crate::master_data::MasterData::global();
                let Some(gacha) = master.gacha(req.gacha_id) else {
                    return encode_frames(vec![op_frame(id, op_result::ITEM_CFG_NOT_EXIST)]);
                };
                let Some(&target_id) = gacha.patio_item_list.get(req.index as usize) else {
                    return encode_frames(vec![op_frame(id, op_result::ITEM_EXCHANGE_PARAM_ERROR)]);
                };
                if gacha.patio_coin == 0 || gacha.patio_price == 0 {
                    return encode_frames(vec![op_frame(id, op_result::ITEM_CFG_ERROR)]);
                }
                match db.cedar_patio_exchange(
                    &[(gacha.patio_coin, gacha.patio_price)],
                    &[(target_id, 1)],
                ) {
                    Ok(()) => with_op(
                        vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                            (
                                msg_id::G_CLT_ITEM_LIST,
                                GCltItemList {
                                    item_source: item_source::PATIO_EXCHANGE,
                                    source_id: req.gacha_id,
                                    item_id: vec![target_id],
                                    item_count: vec![1],
                                    ..Default::default()
                                }
                                .encode(),
                            ),
                        ],
                        id,
                    ),
                    Err(_) => encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)]),
                }
            }
            msg_id::CLT_G_VEHICLE_DEVELOPMENT => {
                let req = decode::<CltGVehicleDevelopment>(body)?;
                let mut per_vehicle: std::collections::BTreeMap<u32, Vec<u32>> =
                    std::collections::BTreeMap::new();
                for (vehicle_id, component_id) in req.vehicle_ids.iter().zip(&req.component_ids) {
                    let Ok(vehicle_id) = u32::try_from(*vehicle_id) else {
                        return encode_frames(vec![op_frame(id, 1)]);
                    };
                    let Ok(component_id) = u32::try_from(*component_id) else {
                        return encode_frames(vec![op_frame(id, 1)]);
                    };
                    per_vehicle
                        .entry(vehicle_id)
                        .or_default()
                        .push(component_id);
                }
                for (vehicle_id, comp_ids) in per_vehicle {
                    match db.cedar_vehicle_dev_batch(vehicle_id, &comp_ids) {
                        Ok(()) => {}
                        Err(error) if error.to_string().contains("insufficient") => {
                            return encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)]);
                        }
                        Err(_) => return encode_frames(vec![op_frame(id, 1)]),
                    }
                }
                with_op(
                    vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                    ],
                    id,
                )
            }
            msg_id::CLT_G_RAFFLE => {
                let req = decode::<CltGRaffle>(body)?;
                let count = req.count.max(1);
                if count > 100 {
                    return encode_frames(vec![op_frame(id, op_result::RAFFLE_COST_NOT_ENOUGH)]);
                }
                let master = crate::master_data::MasterData::global();
                let Some(gacha) = master.gacha(req.id) else {
                    return encode_frames(vec![op_frame(id, op_result::RAFFLE_COST_NOT_ENOUGH)]);
                };
                let rewards = master.roll_gacha(req.id, count, now_unix_millis());
                if rewards.is_empty() {
                    return encode_frames(vec![op_frame(id, op_result::RAFFLE_COST_NOT_ENOUGH)]);
                }
                let costs = if req.is_free {
                    Vec::new()
                } else {
                    let item_snapshot = db
                        .build_game_login_snapshot("")
                        .map_err(db_error)?
                        .frames
                        .into_iter()
                        .find(|(fid, _)| *fid == msg_id::G_CLT_ACTOR_ITEM)
                        .and_then(|(_, bytes)| GCltActorItem::decode(&bytes).ok())
                        .unwrap_or_default();
                    let owned_count = |item_id: u32| -> u32 {
                        item_snapshot
                            .infos
                            .iter()
                            .find(|info| info.id == item_id)
                            .map(|info| info.count)
                            .unwrap_or(0)
                    };
                    if count == 10
                        && gacha.ten_ticket_item_id > 0
                        && owned_count(gacha.ten_ticket_item_id) >= 1
                    {
                        vec![(gacha.ten_ticket_item_id, 1)]
                    } else if gacha.ticket_item_id > 0 && owned_count(gacha.ticket_item_id) >= count
                    {
                        vec![(gacha.ticket_item_id, count)]
                    } else {
                        vec![(
                            gacha.single_cost.id,
                            gacha.single_cost.count.saturating_mul(count),
                        )]
                    }
                };
                if let Err(error) = db.cedar_raffle_with_rewards(&req, &costs, &rewards) {
                    if error.to_string().contains("insufficient") {
                        return encode_frames(vec![op_frame(
                            id,
                            op_result::RAFFLE_COST_NOT_ENOUGH,
                        )]);
                    }
                    return encode_frames(vec![op_frame(id, 1)]);
                }
                let mut raffle = player_delta(db, msg_id::G_CLT_ACTOR_RAFFLE)?;
                enrich_starter_raffle(&mut raffle.1);
                let mut frames: Vec<_> = db
                    .build_game_login_snapshot("")
                    .map_err(db_error)?
                    .frames
                    .into_iter()
                    .filter(|(frame_id, _)| {
                        *frame_id == msg_id::G_CLT_ACTOR_ITEM
                            || *frame_id == msg_id::G_CLT_ACTOR_CHARACTER
                    })
                    .collect();
                frames.insert(0, raffle);
                frames.push((
                    msg_id::G_CLT_ITEM_LIST,
                    GCltItemList {
                        item_source: item_source::RAFFLE,
                        source_id: req.id,
                        item_id: rewards.iter().map(|(item, _)| *item).collect(),
                        item_count: rewards.iter().map(|(_, count)| *count).collect(),
                        ..Default::default()
                    }
                    .encode(),
                ));
                frames.push(op_frame(id, op_result::OK));
                encode_frames(frames)
            }
            msg_id::CLT_G_SET_DEFENCE_TEAM_FOR_PVP => {
                let req = decode::<CltGSetDefenceTeamForPvp>(body)?;
                db.cedar_set_pvp_team(req.commander, req.unit_ids, req.player_skills)
                    .map_err(db_error)?;
                encode_frames(vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_PVP)?,
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_SET_ATK_TEAM_FOR_PVP => {
                let req = decode::<CltGSetAtkTeamForPvp>(body)?;
                let data = req.data.unwrap_or_default();
                db.cedar_set_pvp_team(data.commander, data.unit_ids, data.player_skills)
                    .map_err(db_error)?;
                encode_frames(vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_PVP)?,
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_PVP_INFORMATION => {
                let score = db.cedar_pvp_info().map_err(db_error)?;
                let rivals = (1..=3u32)
                    .map(|idx| {
                        let def = MsgPvpDefenceData {
                            commander: 100_001,
                            unit_ids: vec![100_001, 100_002, 100_003, 100_004],
                            player_skills: vec![911],
                            ..Default::default()
                        };
                        MsgPvpActor {
                            actor_id: 900_000 + idx,
                            nickname: format!("演習部隊{idx}"),
                            socre: score.saturating_add(idx * 10),
                            order: idx,
                            level: 10 + idx * 2,
                            defence_data: def.encode(),
                            power_score: 1200 + idx * 150,
                            head_icon: 10_000_101,
                            avatar: 10_000_101,
                            ..Default::default()
                        }
                    })
                    .collect();
                encode_frames(vec![
                    (
                        msg_id::G_CLT_PVP_INFORMATION,
                        GCltPvpInformation {
                            score,
                            order: 1,
                            rivals,
                            ..Default::default()
                        }
                        .encode(),
                    ),
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_PVP_START => {
                let _ = decode::<CltGPvpStart>(body)?;
                encode_frames(vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_PVP)?,
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_PVP_RESULT => {
                let req = decode::<CltGPvpResult>(body)?;
                db.cedar_record_pvp_result(req.key, req.is_win)
                    .map_err(db_error)?;
                encode_frames(vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_PVP)?,
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_PVP_RECORDS => {
                let datas = db
                    .cedar_get_pvp_records()
                    .map_err(db_error)?
                    .into_iter()
                    .map(|r| MsgPvpRecord {
                        actor_id: r.actor_id,
                        nickname: r.nickname,
                        head_icon: r.head_icon,
                        level: r.level,
                        win: r.win,
                        score_change: r.score_change,
                        time: r.time,
                        medal_gold: r.medal_gold,
                        medal_silver: r.medal_silver,
                        medal_copper: r.medal_copper,
                        self_fight_power: r.self_fight_power,
                        rank_change: r.rank_change,
                        is_attack: r.is_attack,
                    })
                    .collect();
                encode_frames(vec![
                    (msg_id::G_CLT_PVP_RECORDS, GCltPvpRecords { datas }.encode()),
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_MG_PVP_ORDER_LIST => {
                let _ = decode::<CltMgPvpOrderList>(body)?;
                let score = db.cedar_pvp_info().map_err(db_error)?;
                encode_frames(vec![
                    (
                        msg_id::MG_CLT_PVP_ORDER_LIST_DATA,
                        MgCltPvpOrderListData {
                            datas: vec![MsgPvpOrderData {
                                actor_id: 1,
                                nickname: "Commander".into(),
                                score,
                                level: 1,
                                head_icon: 10_000_101,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }
                        .encode(),
                    ),
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_PVP_SEASON_VIEW => encode_frames(vec![
                player_delta(db, msg_id::G_CLT_ACTOR_PVP)?,
                op_frame(id, op_result::OK),
            ]),
            msg_id::CLT_G_CREATE_DISPATCH_TEAM => {
                let req = decode::<CltGCreateDispatchTeam>(body)?;
                with_op(db.cedar_dispatch_create_team(&req).map_err(db_error)?, id)
            }
            msg_id::CLT_G_DISPATCH_START => {
                let req = decode::<CltGDispatchStart>(body)?;
                match db.cedar_dispatch_start(req.region_id, &[], 3600) {
                    Ok(()) => with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_DISPATCH)?], id),
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_G_DISPATCH_CANCEL => {
                let req = decode::<CltGDispatchCancel>(body)?;
                match db.cedar_dispatch_cancel(req.region_id) {
                    Ok(_) => with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_DISPATCH)?], id),
                    Err(_) => encode_frames(vec![op_frame(id, 1)]),
                }
            }
            msg_id::CLT_G_DISPATCH_CLAIM => {
                let req = decode::<CltGDispatchClaim>(body)?;
                match db.cedar_dispatch_claim_rewards(req.region_id) {
                    Ok(rewards) => {
                        let mut frames = vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_DISPATCH)?,
                        ];
                        if !rewards.is_empty() {
                            frames.push((
                                msg_id::G_CLT_ITEM_LIST,
                                GCltItemList {
                                    item_source: item_source::DISPATCH_LEVEL,
                                    source_id: req.region_id,
                                    item_id: rewards.iter().map(|(i, _)| *i).collect(),
                                    item_count: rewards.iter().map(|(_, c)| *c).collect(),
                                    ..Default::default()
                                }
                                .encode(),
                            ));
                        }
                        with_op(frames, id)
                    }
                    Err(_) => encode_frames(vec![op_frame(id, op_result::DISPATCH_NOT_FINISH)]),
                }
            }
            msg_id::CLT_G_DISPATCH_ACCELERATE => {
                let req = decode::<CltGDispatchAccelerate>(body)?;
                db.cedar_dispatch_accelerate(req.region_id, 60)
                    .map_err(db_error)?;
                with_op(vec![player_delta(db, msg_id::G_CLT_ACTOR_DISPATCH)?], id)
            }
            msg_id::CLT_G_POST_FIGHT_DATA => {
                let _ = decode::<CltGPostFightData>(body)?;
                Ok(Vec::new())
            }
            msg_id::CLT_G_IN_APP_PRE_PURCHASE => {
                let req = decode::<CltGInAppPrePurchase>(body)?;
                let master = crate::master_data::MasterData::global();
                let numeric_id = req
                    .product_id
                    .parse::<u32>()
                    .ok()
                    .or_else(|| (req.goods_id > 0).then_some(req.goods_id))
                    .or_else(|| (req.item_id > 0).then_some(req.item_id));
                let Some(product) = master.iap_product(&req.product_id, numeric_id) else {
                    return encode_frames(vec![op_frame(id, op_result::PURCHASE_PRODUCT_IDERROR)]);
                };
                let count = req.product_count.max(1);
                let unit_rewards: Vec<(u32, u32)> = product
                    .item_id
                    .iter()
                    .copied()
                    .zip(product.item_count.iter().copied())
                    .collect();
                let rewards: Vec<(u32, u32)> = unit_rewards
                    .iter()
                    .map(|&(item, qty)| (item, qty.saturating_mul(count)))
                    .collect();
                let extra_rewards: Vec<(u32, u32)> = if product.is_first_double > 0 {
                    product
                        .item_id
                        .iter()
                        .copied()
                        .zip(product.extra_item_count.iter().copied())
                        .collect()
                } else {
                    Vec::new()
                };
                let monthly_pass_id = master
                    .monthly_pass_by_product(product.id)
                    .or_else(|| master.monthly_pass(product.id))
                    .map(|p| p.id);
                let tx_id = format!("local-tx-{}-{}", product.id, now_unix_millis());
                match db.cedar_iap_purchase_qty(
                    &tx_id,
                    &unit_rewards,
                    &extra_rewards,
                    Some(product.id),
                    product.max_count,
                    monthly_pass_id,
                    count,
                ) {
                    Ok(true) => encode_frames(vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_LOGIC)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_PURCHASE)?,
                        (
                            msg_id::G_CLT_ITEM_LIST,
                            GCltItemList {
                                item_source: item_source::PHXH_PAYMENT,
                                item_id: rewards.iter().map(|(item, _)| *item).collect(),
                                item_count: rewards.iter().map(|(_, qty)| *qty).collect(),
                                ..Default::default()
                            }
                            .encode(),
                        ),
                        (
                            msg_id::G_CLT_OP_RESULT,
                            GCltOpResult {
                                msg_id: u32::from(id),
                                result: op_result::PURCHASE_DEBUG_RUN,
                                param: req.goods_id.max(req.item_id),
                                transaction_id: tx_id,
                                ..Default::default()
                            }
                            .encode(),
                        ),
                    ]),
                    Ok(false) => encode_frames(vec![op_frame(
                        id,
                        op_result::PURCHASE_TRANSACTION_DUPLICATE,
                    )]),
                    Err(error) if error.to_string().contains("limit") => {
                        encode_frames(vec![op_frame(id, op_result::PURCHASE_MAX_COUNT_LIMIT)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, op_result::PURCHASE_FAILED)]),
                }
            }
            msg_id::CLT_G_IN_APP_PURCHASE => {
                let req = decode::<CltGInAppPurchase>(body)?;
                let master = crate::master_data::MasterData::global();
                let numeric_id = req.product_id.parse().ok();
                let Some(product) = master.iap_product(&req.product_id, numeric_id) else {
                    return encode_frames(vec![op_frame(id, op_result::PURCHASE_PRODUCT_IDERROR)]);
                };
                let rewards: Vec<(u32, u32)> = product
                    .item_id
                    .iter()
                    .copied()
                    .zip(product.item_count.iter().copied())
                    .collect();
                let extra_rewards: Vec<(u32, u32)> = if product.is_first_double > 0 {
                    product
                        .item_id
                        .iter()
                        .copied()
                        .zip(product.extra_item_count.iter().copied())
                        .collect()
                } else {
                    Vec::new()
                };
                let monthly_pass_id = numeric_id.and_then(|pid| {
                    master
                        .monthly_pass_by_product(pid)
                        .or_else(|| master.monthly_pass(pid))
                        .map(|p| p.id)
                });
                match db.cedar_iap_purchase(
                    &req.transaction_id,
                    &rewards,
                    &extra_rewards,
                    numeric_id,
                    product.max_count,
                    monthly_pass_id,
                ) {
                    Ok(true) => {
                        let frames = vec![
                            player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_LOGIC)?,
                            player_delta(db, msg_id::G_CLT_ACTOR_PURCHASE)?,
                            (
                                msg_id::G_CLT_ITEM_LIST,
                                GCltItemList {
                                    item_source: item_source::PHXH_PAYMENT,
                                    item_id: rewards.iter().map(|(item, _)| *item).collect(),
                                    item_count: rewards.iter().map(|(_, count)| *count).collect(),
                                    ..Default::default()
                                }
                                .encode(),
                            ),
                            (
                                msg_id::G_CLT_OP_RESULT,
                                GCltOpResult {
                                    msg_id: u32::from(id),
                                    result: op_result::OK,
                                    transaction_id: req.transaction_id,
                                    ..Default::default()
                                }
                                .encode(),
                            ),
                        ];
                        encode_frames(frames)
                    }
                    Ok(false) => encode_frames(vec![op_frame(
                        id,
                        op_result::PURCHASE_TRANSACTION_DUPLICATE,
                    )]),
                    Err(error) if error.to_string().contains("limit") => {
                        encode_frames(vec![op_frame(id, op_result::PURCHASE_MAX_COUNT_LIMIT)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, op_result::PURCHASE_FAILED)]),
                }
            }
            msg_id::CLT_G_IN_APP_PURCHASE_TEST => {
                let req = decode::<CltGInAppPurchaseTest>(body)?;
                let master = crate::master_data::MasterData::global();
                let Some(product) = master.iap_product("", Some(req.id)) else {
                    return encode_frames(vec![op_frame(id, op_result::PURCHASE_PRODUCT_IDERROR)]);
                };
                let rewards: Vec<(u32, u32)> = product
                    .item_id
                    .iter()
                    .copied()
                    .zip(product.item_count.iter().copied())
                    .collect();
                let extra_rewards: Vec<(u32, u32)> = if product.is_first_double > 0 {
                    product
                        .item_id
                        .iter()
                        .copied()
                        .zip(product.extra_item_count.iter().copied())
                        .collect()
                } else {
                    Vec::new()
                };
                let monthly_pass_id = master
                    .monthly_pass_by_product(req.id)
                    .or_else(|| master.monthly_pass(req.id))
                    .map(|p| p.id);
                match db.cedar_iap_purchase(
                    "",
                    &rewards,
                    &extra_rewards,
                    Some(req.id),
                    product.max_count,
                    monthly_pass_id,
                ) {
                    Ok(_) => encode_frames(vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_LOGIC)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_PURCHASE)?,
                        (
                            msg_id::G_CLT_ITEM_LIST,
                            GCltItemList {
                                item_source: item_source::IN_APP_PURCHASE_TEST,
                                item_id: rewards.iter().map(|(item, _)| *item).collect(),
                                item_count: rewards.iter().map(|(_, count)| *count).collect(),
                                ..Default::default()
                            }
                            .encode(),
                        ),
                        op_frame(id, op_result::OK),
                    ]),
                    Err(error) if error.to_string().contains("limit") => {
                        encode_frames(vec![op_frame(id, op_result::PURCHASE_MAX_COUNT_LIMIT)])
                    }
                    Err(_) => encode_frames(vec![op_frame(id, op_result::PURCHASE_FAILED)]),
                }
            }
            msg_id::CLT_G_SET_PURCHASE_AGE_TIER => {
                let req = decode::<CltGSetPurchaseAgeTier>(body)?;
                if !db
                    .cedar_set_purchase_age_tier(req.age_tier)
                    .map_err(db_error)?
                {
                    return encode_frames(vec![op_frame(id, op_result::PURCHASE_AGE_TIER_INVALID)]);
                }
                encode_frames(vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_PURCHASE)?,
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_CLAIM_MONTHLY_PASS_REWARD => {
                let req = decode::<CltGClaimMonthlyPassReward>(body)?;
                let Some(pass) = crate::master_data::MasterData::global().monthly_pass(req.pass_id)
                else {
                    return encode_frames(vec![op_frame(id, 1)]);
                };
                let rewards: Vec<_> = pass
                    .daily_rewards
                    .iter()
                    .map(|reward| (reward.id, reward.count))
                    .collect();
                match db.cedar_claim_monthly_pass(req.pass_id, &rewards) {
                    Ok(_) => encode_frames(vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_LOGIC)?,
                        (
                            msg_id::G_CLT_ITEM_LIST,
                            GCltItemList {
                                item_source: item_source::MONTHLY_PASS_REWARD,
                                item_id: rewards.iter().map(|(item, _)| *item).collect(),
                                item_count: rewards.iter().map(|(_, count)| *count).collect(),
                                ..Default::default()
                            }
                            .encode(),
                        ),
                        op_frame(id, op_result::OK),
                    ]),
                    Err(_) => encode_frames(vec![op_frame(id, op_result::PURCHASE_FAILED)]),
                }
            }
            msg_id::CLT_G_BATTLE_PASS_REWARD => {
                let rewards = db.cedar_claim_battle_pass_reward().map_err(db_error)?;
                let mut frames = vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                    player_delta(db, msg_id::G_CLT_ACTOR_LOGIC)?,
                ];
                if !rewards.is_empty() {
                    frames.push((
                        msg_id::G_CLT_ITEM_LIST,
                        GCltItemList {
                            item_source: item_source::BATTLE_PASS,
                            item_id: rewards.iter().map(|(i, _)| *i).collect(),
                            item_count: rewards.iter().map(|(_, c)| *c).collect(),
                            ..Default::default()
                        }
                        .encode(),
                    ));
                }
                frames.push(op_frame(id, op_result::OK));
                encode_frames(frames)
            }
            msg_id::CLT_G_BUY_BATTLE_PASS_LEVEL => {
                let req = decode::<CltGBuyBattlePassLevel>(body)?;
                match db.cedar_buy_battle_pass_level(req.buy_level) {
                    Ok(_) => encode_frames(vec![
                        player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                        player_delta(db, msg_id::G_CLT_ACTOR_LOGIC)?,
                        op_frame(id, op_result::OK),
                    ]),
                    Err(_) => encode_frames(vec![op_frame(id, op_result::ITEM_NOT_ENOUGH)]),
                }
            }
            msg_id::CLT_G_BATTLE_PASS_SEASON_VIEW => encode_frames(vec![
                player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                op_frame(id, op_result::OK),
            ]),
            msg_id::CLT_G_ACTIVITY_REQUEST => {
                let _ = decode::<CltGActivityRequest>(body)?;
                let activities = crate::master_data::MasterData::global()
                    .activity_ids()
                    .into_iter()
                    .map(|activity_id| MsgActorActivity {
                        id: activity_id,
                        ..Default::default()
                    })
                    .collect();
                encode_frames(vec![
                    (
                        msg_id::G_CLT_ACTOR_ACTIVITY,
                        GCltActorActivity {
                            is_all: true,
                            activities,
                        }
                        .encode(),
                    ),
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_ADULT_AUTH => {
                let _ = decode::<CltGAdultAuth>(body)?;
                encode_frames(vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_BASE)?,
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_BIND_FACEBOOK => {
                let _ = decode::<CltGBindFacebook>(body)?;
                encode_frames(vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_BASE)?,
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_BIND_MAIL => {
                let _ = decode::<CltGBindMail>(body)?;
                encode_frames(vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_BASE)?,
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_G_TEST_INIT => encode_frames(vec![
                player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                op_frame(id, op_result::OK),
            ]),
            msg_id::CLT_G_INTERACTION => {
                let _ = decode::<CltGInteraction>(body)?;
                encode_frames(vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_ITEM)?,
                    player_delta(db, msg_id::G_CLT_ACTOR_CHARACTER)?,
                    op_frame(id, op_result::OK),
                ])
            }
            msg_id::CLT_LG_LEGION_BATTLE_SIGN_UP => encode_frames(vec![
                player_delta(db, msg_id::G_CLT_ACTOR_LEGION)?,
                op_frame(id, op_result::OK),
            ]),
            msg_id::CLT_B_ENTER_LEGION_BATTLEFIELD => encode_frames(vec![
                (121, BCltLegionBattleStatus::default().encode()),
                op_frame(id, op_result::OK),
            ]),
            msg_id::CLT_G_LEGION_PVE_BATTLE_DATA => {
                let _ = decode::<CltGLegionPveBattleData>(body)?;
                encode_frames(vec![
                    player_delta(db, msg_id::G_CLT_ACTOR_LEGION_PVE)?,
                    op_frame(id, op_result::OK),
                ])
            }
            _ => {
                eprintln!("unhandled cedar msg_id={id} body_len={}", body.len());
                encode_frames(vec![op_frame(id, op_result::OK)])
            }
        }
    }

    fn game_login(&mut self) -> Result<Vec<Vec<u8>>, String> {
        use crate::cedar_proto::messages::GCltActorLevel;
        let snapshot = self
            .db
            .build_game_login_snapshot(&self.login_key)
            .map_err(db_error)?;
        let mut frames = snapshot.frames;
        if let Some((_, payload)) = frames
            .iter_mut()
            .find(|(id, _)| *id == msg_id::G_CLT_ACTOR_LEVEL)
            && let Ok(level) = GCltActorLevel::decode(payload)
            && level.last_enter_id > 0
        {
            self.active_level_id = Some(level.last_enter_id);
        }
        for (id, payload) in &mut frames {
            if *id == msg_id::G_CLT_ACTOR_RAFFLE {
                enrich_starter_raffle(payload);
            }
        }
        self.phase = SessionPhase::Active;
        encode_frames(frames)
    }
}

fn decode<M: ProtoMessage>(bytes: &[u8]) -> Result<M, String> {
    M::decode(bytes).map_err(|error| format!("invalid Cedar protobuf: {error:?}"))
}

fn encode_frame<M: ProtoMessage>(id: u16, message: &M) -> Result<Vec<u8>, String> {
    let mut frame = Vec::new();
    cedar_wire::append_server_message(&mut frame, id, &message.encode())
        .map_err(|error| error.to_string())?;
    Ok(frame)
}

fn encode_frames(frames: Vec<(u16, Vec<u8>)>) -> Result<Vec<Vec<u8>>, String> {
    frames
        .into_iter()
        .map(|(id, payload)| {
            let mut frame = Vec::new();
            cedar_wire::append_server_message(&mut frame, id, &payload)
                .map_err(|error| error.to_string())?;
            Ok(frame)
        })
        .collect()
}

fn op_frame(msg_id: u16, result: u32) -> (u16, Vec<u8>) {
    (
        crate::cedar_proto::msg_id::G_CLT_OP_RESULT,
        crate::cedar_proto::messages::GCltOpResult {
            msg_id: u32::from(msg_id),
            result,
            ..Default::default()
        }
        .encode(),
    )
}

fn with_op(mut frames: Vec<(u16, Vec<u8>)>, id: u16) -> Result<Vec<Vec<u8>>, String> {
    frames.push(op_frame(id, crate::cedar_proto::op_result::OK));
    encode_frames(frames)
}

fn player_delta(db: &GameDb, frame_id: u16) -> Result<(u16, Vec<u8>), String> {
    db.build_game_login_snapshot("")
        .map_err(db_error)?
        .frames
        .into_iter()
        .find(|(id, _)| *id == frame_id)
        .ok_or_else(|| format!("missing player snapshot frame {frame_id}"))
}

fn starter_shop_data(
    shop_id: u32,
    purchases: &std::collections::BTreeMap<u32, u32>,
) -> crate::cedar_proto::messages::GCltShopDatas {
    use crate::cedar_proto::messages::{GCltShopDatas, MsgShopItem};
    let items = crate::master_data::MasterData::global()
        .shop_goods(shop_id)
        .into_iter()
        .map(|good| MsgShopItem {
            id: good.id,
            purchased_count: purchases.get(&good.id).copied().unwrap_or_default(),
            price_id: good.price_id,
            price_count: good.price_count,
            max_purchase_count: good.max_purchase_count,
            end_time: 1_896_742_000,
            ..Default::default()
        })
        .collect();
    GCltShopDatas {
        shop_id,
        items,
        end_time: 1_896_742_000,
        ..Default::default()
    }
}

fn mail_messages(
    records: Vec<crate::game_db::MailRecord>,
) -> Vec<crate::cedar_proto::messages::MsgMail> {
    use crate::cedar_proto::{item_source, mail_status, messages::*};
    let send_time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .min(u64::from(u32::MAX)) as u32;
    records
        .into_iter()
        .map(|mail| {
            let mail_data = MsgMailData {
                items: mail
                    .items
                    .into_iter()
                    .map(|(id, count)| MsgMailItem { id, count })
                    .collect(),
                source: item_source::MANAGER_SERVER,
                ..Default::default()
            }
            .encode();
            MsgMail {
                id: mail.id,
                send_time,
                mail_id: 3_000_201,
                mail_data,
                title: mail.title,
                body: mail.content,
                status: if mail.claimed {
                    mail_status::CLIAMED
                } else if mail.opened {
                    mail_status::OPENED
                } else {
                    mail_status::NEW
                },
                expire_time: send_time.saturating_add(3_000_000),
            }
        })
        .collect()
}

fn mail_op(id: u16, ids: Vec<u64>) -> (u16, Vec<u8>) {
    let mut result = crate::cedar_proto::messages::GCltOpResult {
        msg_id: u32::from(id),
        result: crate::cedar_proto::op_result::OK,
        ..Default::default()
    };
    result.mail_id = ids;
    (crate::cedar_proto::msg_id::G_CLT_OP_RESULT, result.encode())
}

fn enrich_starter_raffle(payload: &mut Vec<u8>) {
    use crate::cedar_proto::messages::{GCltActorRaffle, MsgRaffleCount};
    if let Ok(mut raffle) = GCltActorRaffle::decode(payload)
        && raffle.gacha_list.is_empty()
    {
        let ids = crate::master_data::MasterData::global().active_gacha_ids();
        for id in &ids {
            if !raffle.counts.iter().any(|c| c.gacha_id == *id) {
                raffle.counts.push(MsgRaffleCount {
                    gacha_id: *id,
                    raffle_count_left: 60,
                    ..Default::default()
                });
            }
        }
        raffle.gacha_time = vec![1_796_291_003; ids.len()];
        raffle.gache_end_time = vec![1_896_291_003; ids.len()];
        raffle.gacha_list = ids;
        *payload = raffle.encode();
    }
}

fn db_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn now_unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cedar_proto::messages::{
        CltGtHandshake, CltGtHeartbeat, GtCltHandshake, GtCltHeartbeat,
    };
    use std::path::PathBuf;

    fn test_db() -> (GameDb, PathBuf) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "blayt-session-{}-{}.redb",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        (GameDb::open(&path).unwrap(), path)
    }

    fn server_message(frame: &[u8]) -> (u16, Vec<u8>) {
        let (body, rest) = cedar_wire::next_frame(frame).unwrap();
        assert!(rest.is_empty());
        let (id, payload) = cedar_wire::split_server_message(body).unwrap();
        (id, payload.to_vec())
    }

    #[test]
    fn handshake_rekeys_for_heartbeat_and_outputs_plaintext_frames() {
        let (db, path) = test_db();
        let mut session = CedarSession::new(db.clone(), "127.0.0.1".into());
        let (client_private, client_public) = dh64::generate_keypair();
        let mut client_cipher = Rc4Cipher::new(&INITIAL_RC4_KEY);
        let mut packet = Vec::new();
        cedar_wire::append_client_frame(
            &mut packet,
            &mut client_cipher,
            msg_id::CLT_GT_HANDSHAKE,
            0,
            &CltGtHandshake {
                server_id: 7,
                client_public_key: client_public,
            }
            .encode(),
        )
        .unwrap();

        let frames = session.feed_bytes(&packet).unwrap();
        assert_eq!(frames.len(), 1);
        let (id, payload) = server_message(&frames[0]);
        assert_eq!(id, msg_id::GT_CLT_HANDSHAKE);
        let response = GtCltHandshake::decode(&payload).unwrap();
        assert_eq!(response.server_id, 7);
        client_cipher = Rc4Cipher::new(
            &dh64::shared_secret(client_private, response.server_public_key)
                .unwrap()
                .to_le_bytes(),
        );
        assert_eq!(session.phase(), SessionPhase::Handshaked);

        let mut packet = Vec::new();
        cedar_wire::append_client_frame(
            &mut packet,
            &mut client_cipher,
            msg_id::CLT_GT_HEARTBEAT,
            0,
            &CltGtHeartbeat { time: 123 }.encode(),
        )
        .unwrap();
        let frames = session.feed_bytes(&packet).unwrap();
        let (id, payload) = server_message(&frames[0]);
        assert_eq!(id, msg_id::GT_CLT_HEARTBEAT);
        let heartbeat = GtCltHeartbeat::decode(&payload).unwrap();
        assert_eq!(heartbeat.client_time, 123);
        assert!(heartbeat.server_time > 0);

        drop(session);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn oversized_and_short_frames_are_rejected() {
        let (db, path) = test_db();
        let mut session = CedarSession::new(db.clone(), "127.0.0.1".into());
        assert!(session.feed_bytes(&[0xff, 0xff, 0xff, 0x7f]).is_err());

        let mut session = CedarSession::new(db.clone(), "127.0.0.1".into());
        let mut cipher = Rc4Cipher::new(&INITIAL_RC4_KEY);
        let mut ciphertext = vec![0];
        cipher.apply_keystream(&mut ciphertext);
        let mut packet = Vec::new();
        cedar_wire::append_frame(&mut packet, &ciphertext).unwrap();
        assert!(session.feed_bytes(&packet).is_err());

        drop(session);
        drop(db);
        let _ = std::fs::remove_file(path);
    }
}
