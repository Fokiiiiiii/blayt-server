use blayt_sdk::{
    CompleteMission, MissionCompletion, Profile, ProgressList, StageProgress, StageState, Team,
};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    path::Path,
    sync::Arc,
};

const PLAYER_STATE: TableDefinition<&str, &[u8]> = TableDefinition::new("local_player_state");
const LOCAL: &str = "local";

pub type DbResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Clone, Debug)]
pub struct GameLoginSnapshot {
    pub frames: Vec<(u16, Vec<u8>)>,
}

#[derive(Clone)]
pub struct GameDb(Arc<Database>);

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
struct CharacterRecord {
    level: u32,
    exp: u32,
    break_level: u32,
    awake_level: u32,
    likely_exp: u32,
    likely_level: u32,
    skill_level: [u32; 3],
    skin_id: u32,
    is_check: u32,
    locked: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
struct VehicleRecord {
    components: [u32; 4],
    paint_set: Vec<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
struct CedarTeamRecord {
    name: String,
    icon: u32,
    commander_id: u32,
    member_ids: Vec<u32>,
    player_skills: Vec<u32>,
    vehicle_id: Option<u32>,
}

impl From<&Team> for CedarTeamRecord {
    fn from(team: &Team) -> Self {
        Self {
            name: team.name.clone(),
            icon: 0,
            commander_id: team.commander_id,
            member_ids: team.member_ids.clone(),
            player_skills: Vec::new(),
            vehicle_id: team.vehicle_id,
        }
    }
}

impl From<&CedarTeamRecord> for Team {
    fn from(team: &CedarTeamRecord) -> Self {
        Self {
            name: team.name.clone(),
            commander_id: team.commander_id,
            member_ids: team.member_ids.clone(),
            vehicle_id: team.vehicle_id,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
struct LevelRecord {
    stars: u32,
    clear_count: u32,
    best_star_index: Vec<u32>,
    #[serde(default = "BTreeSet::new")]
    claimed_star_rewards: BTreeSet<u32>,
    #[serde(default = "u32::default")]
    sweep_day: u32,
    #[serde(default = "u32::default")]
    sweep_day_count: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct RaffleLogRecord {
    pub gacha_id: u32,
    pub item_id: u32,
    pub count: u32,
    pub timestamp: u64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct PvpFightRecordData {
    pub actor_id: u32,
    pub nickname: String,
    pub head_icon: u32,
    pub level: u32,
    pub win: u32,
    pub score_change: i32,
    pub time: u32,
    pub medal_gold: u32,
    pub medal_silver: u32,
    pub medal_copper: u32,
    pub self_fight_power: u32,
    pub rank_change: i32,
    pub is_attack: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct MailRecord {
    pub id: u64,
    pub title: String,
    pub content: String,
    pub items: BTreeMap<u32, u32>,
    pub opened: bool,
    pub claimed: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
struct DispatchRecord {
    status: u32,
    character_ids: Vec<u32>,
    finish_time: u64,
    #[serde(default)]
    first_claimed: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
struct MonthlyPassRecord {
    expires_at: u32,
    last_claim_day: u32,
}

fn default_actor_id() -> u32 {
    1_115_694_581
}
fn default_account_id() -> String {
    LOCAL.to_owned()
}
fn default_level() -> u32 {
    1
}
fn default_head_icon() -> u32 {
    10_000_101
}
fn default_avatar() -> u32 {
    10_000_000
}
fn default_items() -> BTreeMap<u32, u32> {
    [
        (1, 5000),
        (2, 0),
        (3, 0),
        (4, 250),
        (10_000_101, 1),
        (10_000_201, 1),
        (10_000_301, 1),
        (10_000_401, 1),
        (10_000_501, 1),
        (10_001_101, 1),
        (1_110_001, 1),
        (1_210_001, 1),
        (1_210_003, 1),
        (1_210_010, 1),
    ]
    .into_iter()
    .collect()
}
fn default_characters() -> BTreeMap<u32, CharacterRecord> {
    [100001, 100002, 100003, 100004, 100005, 100011]
        .into_iter()
        .map(|id| {
            (
                id,
                CharacterRecord {
                    level: 1,
                    exp: 0,
                    break_level: 0,
                    awake_level: 0,
                    likely_exp: 0,
                    likely_level: 1,
                    skill_level: [1; 3],
                    skin_id: 1,
                    is_check: 0,
                    locked: false,
                },
            )
        })
        .collect()
}
fn default_vehicles() -> BTreeMap<u32, VehicleRecord> {
    [(
        300008,
        VehicleRecord {
            components: [0; 4],
            paint_set: Vec::new(),
        },
    )]
    .into()
}
fn default_logic_vars() -> BTreeMap<u32, u32> {
    [(15, 40001), (17, 1), (25, 0), (208, 1)].into()
}
fn default_player_skills() -> BTreeMap<u32, u32> {
    [(911, 1)].into()
}
fn default_unlocked_avatars() -> BTreeSet<u32> {
    [
        10_000_000, 10_000_101, 10_000_201, 10_000_301, 10_000_401, 10_000_501, 10_001_101,
    ]
    .into()
}
fn default_unlocked_heads() -> Vec<i32> {
    vec![10_000_103, 10_000_603]
}
fn default_welcome_mails() -> Vec<MailRecord> {
    vec![
        MailRecord {
            id: 1,
            title: "サービス開始のお礼".into(),
            content: "同志准尉\n\n本日、『コールサイン - KEDR』は正式にサービス開始いたしました。\n数多くの准尉にご着任いただいたことを、心より歓迎いたします。\n\n着任を記念し、支援物資をご用意いたしました。\nメールに添付しておりますので、お受け取りください。\n\n今後とも『コールサイン - KEDR』をよろしくお願いいたします。".into(),
            items: BTreeMap::from([(1_110_001, 10), (8, 2)]),
            opened: false,
            claimed: false,
        },
        MailRecord {
            id: 2,
            title: "事前登録15万人突破記念報酬".into(),
            content: "同志准尉\n\n『コールサイン - KEDR』の事前登録は、15万人を突破いたしました。\nご登録いただいた、そして応援してくださったすべての准尉に、心より感謝申し上げます。\n\n事前登録達成報酬は、メールに添付しておりますので、お受け取りください。\n\n今後とも『コールサイン - KEDR』をよろしくお願いいたします。".into(),
            items: BTreeMap::from([
                (1_110_001, 13),
                (1, 500_000),
                (3, 20_000),
                (8, 5),
                (100_086, 1),
                (12, 1_000),
                (300_009, 1),
            ]),
            opened: false,
            claimed: false,
        },
    ]
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct PlayerState {
    display_name: String,
    stages: BTreeMap<String, StageState>,
    #[serde(default = "BTreeSet::new")]
    pending_rewards: BTreeSet<String>,
    #[serde(default = "u32::default")]
    training_materials_e: u32,
    #[serde(default = "BTreeMap::new")]
    unit_affinity: BTreeMap<String, u32>,
    #[serde(default = "Option::default")]
    team: Option<Team>,

    #[serde(default = "default_actor_id")]
    actor_id: u32,
    #[serde(default = "default_account_id")]
    account_id: String,
    #[serde(default = "u64::default")]
    account_uid: u64,
    #[serde(default = "String::new")]
    login_key: String,
    #[serde(default = "default_level")]
    level: u32,
    #[serde(default = "u32::default")]
    exp: u32,
    #[serde(default = "default_head_icon")]
    head_icon: u32,
    #[serde(default = "default_avatar")]
    avatar: u32,
    #[serde(default = "u32::default")]
    birthday: u32,
    #[serde(default = "String::new")]
    bio: String,
    #[serde(default = "u32::default")]
    create_time: u32,
    #[serde(default = "u32::default")]
    last_login: u32,
    #[serde(default = "u32::default")]
    last_logout: u32,
    #[serde(default = "u32::default")]
    set_nick_time: u32,
    #[serde(default = "u32::default")]
    login_type: u32,
    #[serde(default = "u32::default")]
    total_online_time: u32,
    #[serde(default = "String::new")]
    last_ip: String,

    #[serde(default = "default_items")]
    items: BTreeMap<u32, u32>,
    #[serde(default = "default_characters")]
    characters: BTreeMap<u32, CharacterRecord>,
    #[serde(default = "default_vehicles")]
    vehicles: BTreeMap<u32, VehicleRecord>,
    #[serde(default = "BTreeMap::new")]
    teams: BTreeMap<u32, CedarTeamRecord>,
    #[serde(default = "BTreeMap::new")]
    levels: BTreeMap<u32, LevelRecord>,
    #[serde(default = "u32::default")]
    last_enter_id: u32,
    #[serde(default = "u32::default")]
    last_enter_time: u32,
    #[serde(default = "default_logic_vars")]
    logic_vars: BTreeMap<u32, u32>,
    #[serde(default = "BTreeMap::new")]
    purchased_shop_counts: BTreeMap<u32, u32>,
    #[serde(default = "BTreeMap::new")]
    shop_refresh_counts: BTreeMap<u32, u32>,
    #[serde(default = "BTreeMap::new")]
    tasks: BTreeMap<u32, u32>,
    #[serde(default = "default_player_skills")]
    player_skills: BTreeMap<u32, u32>,
    #[serde(default = "default_unlocked_avatars")]
    unlocked_avatars: BTreeSet<u32>,
    #[serde(default = "default_unlocked_heads")]
    unlocked_heads: Vec<i32>,
    #[serde(default = "BTreeSet::new")]
    collected_music: BTreeSet<u32>,
    #[serde(default = "BTreeMap::new")]
    raffle_counts: BTreeMap<u32, u32>,
    #[serde(default = "Vec::new")]
    raffle_logs: Vec<RaffleLogRecord>,
    #[serde(default = "default_welcome_mails")]
    mails: Vec<MailRecord>,
    #[serde(default = "BTreeMap::new")]
    dispatches: BTreeMap<u32, DispatchRecord>,
    #[serde(default = "BTreeMap::new")]
    group_rewards: BTreeMap<u32, u32>,
    #[serde(default = "BTreeSet::new")]
    checked_items: BTreeSet<u32>,
    #[serde(default = "BTreeSet::new")]
    redeemed_gift_codes: BTreeSet<String>,
    #[serde(default = "Vec::new")]
    pvp_attack_team: Vec<u32>,
    #[serde(default = "Vec::new")]
    pvp_defence_team: Vec<u32>,
    #[serde(default = "default_pvp_score")]
    pvp_score: u32,
    #[serde(default = "default_legacy_mission_policy")]
    sdk_treats_legacy_completed_missions_as_already_paid: bool,
    #[serde(default = "BTreeSet::new")]
    processed_transactions: BTreeSet<String>,
    #[serde(default = "BTreeMap::new")]
    monthly_passes: BTreeMap<u32, MonthlyPassRecord>,
    #[serde(default = "u32::default")]
    last_sign_day: u32,
    #[serde(default = "BTreeMap::new")]
    task_event_counts: BTreeMap<u32, u32>,
    #[serde(default)]
    purchase_age_tier: i32,
    #[serde(default = "BTreeSet::new")]
    unlocked_skins: BTreeSet<u32>,
    #[serde(default = "u32::default")]
    stamina_recover_at: u32,
    #[serde(default = "BTreeMap::new")]
    vehicle_components: BTreeMap<u32, BTreeSet<u32>>,
    #[serde(default = "BTreeSet::new")]
    training_cleared: BTreeSet<u32>,
    #[serde(default = "default_level")]
    battle_pass_level: u32,
    #[serde(default = "u32::default")]
    battle_pass_exp: u32,
    #[serde(default)]
    battle_pass_is_advanced: bool,
    #[serde(default = "BTreeSet::new")]
    battle_pass_claimed_free: BTreeSet<u32>,
    #[serde(default = "BTreeSet::new")]
    battle_pass_claimed_paid: BTreeSet<u32>,
    #[serde(default = "BTreeSet::new")]
    bought_albums: BTreeSet<u32>,
    #[serde(default = "u32::default")]
    last_enter_team_index: u32,
    #[serde(default = "u32::default")]
    last_shop_reset_day: u32,
    #[serde(default = "u32::default")]
    last_shop_reset_week: u32,
    #[serde(default = "u32::default")]
    last_task_reset_day: u32,
    #[serde(default = "u32::default")]
    last_task_reset_week: u32,
    #[serde(default = "Option::default")]
    training_team: Option<CedarTeamRecord>,
    #[serde(default = "u32::default")]
    pvp_commander_id: u32,
    #[serde(default = "Vec::new")]
    pvp_player_skills: Vec<u32>,
    #[serde(default = "Option::default")]
    pvp_team_data: Option<CedarTeamRecord>,
    #[serde(default = "Vec::new")]
    pvp_records: Vec<PvpFightRecordData>,
    #[serde(default = "u32::default")]
    energy_purchase_day: u32,
    #[serde(default = "u32::default")]
    energy_purchase_count: u32,
    #[serde(default = "u32::default")]
    battle_pass_week: u32,
    #[serde(default = "u32::default")]
    battle_pass_week_exp: u32,
}

fn default_pvp_score() -> u32 {
    1000
}
fn default_legacy_mission_policy() -> bool {
    true
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            display_name: "Guest".into(),
            stages: BTreeMap::new(),
            pending_rewards: BTreeSet::new(),
            training_materials_e: 0,
            unit_affinity: BTreeMap::new(),
            team: None,
            actor_id: default_actor_id(),
            account_id: default_account_id(),
            account_uid: 0,
            login_key: String::new(),
            level: 1,
            exp: 0,
            head_icon: default_head_icon(),
            avatar: default_avatar(),
            birthday: 0,
            bio: String::new(),
            create_time: 0,
            last_login: 0,
            last_logout: 0,
            set_nick_time: 0,
            login_type: 0,
            total_online_time: 0,
            last_ip: String::new(),
            items: default_items(),
            characters: default_characters(),
            vehicles: default_vehicles(),
            teams: BTreeMap::new(),
            levels: BTreeMap::new(),
            last_enter_id: 0,
            last_enter_time: 0,
            logic_vars: default_logic_vars(),
            purchased_shop_counts: BTreeMap::new(),
            shop_refresh_counts: BTreeMap::new(),
            tasks: BTreeMap::new(),
            player_skills: default_player_skills(),
            unlocked_avatars: default_unlocked_avatars(),
            unlocked_heads: default_unlocked_heads(),
            collected_music: BTreeSet::new(),
            raffle_counts: BTreeMap::new(),
            raffle_logs: Vec::new(),
            mails: default_welcome_mails(),
            dispatches: BTreeMap::new(),
            group_rewards: BTreeMap::new(),
            checked_items: BTreeSet::new(),
            redeemed_gift_codes: BTreeSet::new(),
            pvp_attack_team: Vec::new(),
            pvp_defence_team: Vec::new(),
            pvp_score: 1000,
            sdk_treats_legacy_completed_missions_as_already_paid: true,
            processed_transactions: BTreeSet::new(),
            monthly_passes: BTreeMap::new(),
            last_sign_day: 0,
            task_event_counts: BTreeMap::new(),
            purchase_age_tier: 0,
            unlocked_skins: BTreeSet::new(),
            stamina_recover_at: 0,
            vehicle_components: BTreeMap::new(),
            training_cleared: BTreeSet::new(),
            battle_pass_level: 1,
            battle_pass_exp: 0,
            battle_pass_is_advanced: false,
            battle_pass_claimed_free: BTreeSet::new(),
            battle_pass_claimed_paid: BTreeSet::new(),
            bought_albums: BTreeSet::new(),
            last_enter_team_index: 0,
            last_shop_reset_day: 0,
            last_shop_reset_week: 0,
            last_task_reset_day: 0,
            last_task_reset_week: 0,
            training_team: None,
            pvp_commander_id: 0,
            pvp_player_skills: Vec::new(),
            pvp_team_data: None,
            pvp_records: Vec::new(),
            energy_purchase_day: 0,
            energy_purchase_count: 0,
            battle_pass_week: 0,
            battle_pass_week_exp: 0,
        }
    }
}

impl PlayerState {
    fn item_count(&self, id: u32) -> u32 {
        if id == 3 {
            self.training_materials_e
        } else {
            *self.items.get(&id).unwrap_or(&0)
        }
    }

    fn set_item_count(&mut self, id: u32, count: u32) {
        if id == 3 {
            self.training_materials_e = count;
            self.items.insert(3, count);
        } else {
            self.items.insert(id, count);
        }
    }

    fn apply_actor_exp(&mut self, gained_exp: u32) {
        if gained_exp == 0 {
            return;
        }
        self.exp = self.exp.saturating_add(gained_exp);
        let levels = crate::master_data::MasterData::global().actor_levels();
        let target_level = levels
            .iter()
            .filter(|entry| entry.level > 0 && self.exp >= entry.exp)
            .map(|entry| entry.level)
            .max()
            .unwrap_or(1)
            .max(self.level);
        if target_level > self.level {
            let bonus_energy: u32 = levels
                .iter()
                .filter(|entry| entry.level > self.level && entry.level <= target_level)
                .map(|entry| entry.reward_energy)
                .sum();
            if bonus_energy > 0 {
                let next_stamina = self.item_count(4).saturating_add(bonus_energy);
                self.set_item_count(4, next_stamina);
            }
            self.level = target_level;
        }
    }

    fn recover_stamina(&mut self, now: u32) {
        let master = crate::master_data::MasterData::global();
        let interval = master.stamina_recover_interval_secs();
        let cap = master.max_stamina_for_level(self.level);
        let current = self.item_count(4);
        if current >= cap {
            self.stamina_recover_at = now;
            return;
        }
        if self.stamina_recover_at == 0 || self.stamina_recover_at > now {
            self.stamina_recover_at = now;
            return;
        }
        let elapsed = now - self.stamina_recover_at;
        let gained = elapsed / interval;
        if gained > 0 {
            let next = current.saturating_add(gained).min(cap);
            self.set_item_count(4, next);
            if next >= cap {
                self.stamina_recover_at = now;
            } else {
                self.stamina_recover_at += gained * interval;
            }
        }
    }

    fn grant_unit_reward(&mut self, id: u32, count: u32) -> DbResult<()> {
        if count == 0 {
            return Ok(());
        }
        let master = crate::master_data::MasterData::global();
        if id == 1000 {
            self.apply_actor_exp(count);
            return Ok(());
        }
        let bp_point_item = master
            .battle_pass(40001)
            .map(|bp| bp.point_item)
            .unwrap_or(1_220_001);
        if id == bp_point_item {
            let max_level = master
                .battle_pass(40001)
                .map(|bp| bp.max_level)
                .unwrap_or(70)
                .max(1);
            let week_cap = master
                .battle_pass(40001)
                .map(|bp| bp.week_exp_max)
                .unwrap_or(1600);
            let req = master
                .global_config
                .battle_pass_level_up_requirement
                .max(100);
            let addable = if week_cap > 0 {
                count.min(week_cap.saturating_sub(self.battle_pass_week_exp))
            } else {
                count
            };
            self.battle_pass_week_exp = self.battle_pass_week_exp.saturating_add(addable);
            self.battle_pass_exp = self.battle_pass_exp.saturating_add(addable);
            while self.battle_pass_level < max_level && self.battle_pass_exp >= req {
                self.battle_pass_exp -= req;
                self.battle_pass_level += 1;
            }
            if self.battle_pass_level >= max_level {
                self.battle_pass_exp = 0;
            }
            return Ok(());
        }
        if master
            .global_config
            .battle_pass_purchase_item_id
            .contains(&id)
            || matches!(id, 1_220_002..=1_220_004)
        {
            self.battle_pass_is_advanced = true;
            if matches!(id, 1_220_003 | 1_220_004) {
                let max_level = master
                    .battle_pass(40001)
                    .map(|bp| bp.max_level)
                    .unwrap_or(70);
                self.battle_pass_level = self.battle_pass_level.saturating_add(10).min(max_level);
            }
            return Ok(());
        }
        if let Some(character_def) = master.character(id) {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.characters.entry(id) {
                entry.insert(CharacterRecord {
                    level: 1,
                    exp: 0,
                    awake_level: 0,
                    likely_exp: 0,
                    likely_level: 1,
                    break_level: 0,
                    skill_level: [1, 1, 1],
                    skin_id: master.default_skin_for_character(id),
                    is_check: 0,
                    locked: false,
                });
            } else if character_def.exchange_piece > 0 {
                let gain = character_def.exchange_count.max(1).saturating_mul(count);
                let total = self
                    .item_count(character_def.exchange_piece)
                    .checked_add(gain)
                    .ok_or("item count overflow")?;
                self.set_item_count(character_def.exchange_piece, total);
            }
            return Ok(());
        }
        if master.vehicle(id).is_some() || (300_000..400_000).contains(&id) {
            self.vehicles.entry(id).or_insert_with(|| VehicleRecord {
                components: [0, 0, 0, 0],
                paint_set: vec![0],
            });
            return Ok(());
        }
        if let Some(skin) = master.skin(id).or_else(|| master.skin_by_item(id)) {
            self.unlocked_skins.insert(skin.id);
            if skin.item_id > 0 {
                let total = self
                    .item_count(skin.item_id)
                    .checked_add(count)
                    .ok_or("item count overflow")?;
                self.set_item_count(skin.item_id, total);
            }
            return Ok(());
        }
        let total = self
            .item_count(id)
            .checked_add(count)
            .ok_or("item count overflow")?;
        self.set_item_count(id, total);
        Ok(())
    }

    fn sync_daily_weekly_resets(&mut self, now: u32) {
        let master = crate::master_data::MasterData::global();
        let change_hour = master.daily_change_hour();
        let day = business_day(now, change_hour);
        let week = business_week(now, change_hour);
        if self.last_shop_reset_day == 0 {
            self.last_shop_reset_day = day;
        }
        if self.last_shop_reset_week == 0 {
            self.last_shop_reset_week = week;
        }
        if self.last_task_reset_day == 0 {
            self.last_task_reset_day = day;
        }
        if self.last_task_reset_week == 0 {
            self.last_task_reset_week = week;
        }
        if self.energy_purchase_day != day {
            self.energy_purchase_day = day;
            self.energy_purchase_count = 0;
        }
        if self.battle_pass_week != week {
            self.battle_pass_week = week;
            self.battle_pass_week_exp = 0;
        }
        let shop_day_changed = self.last_shop_reset_day != day;
        let shop_week_changed = self.last_shop_reset_week != week;
        if shop_day_changed || shop_week_changed {
            for good in &master.shop_goods {
                let should_reset = (shop_day_changed && good.refresh_type == 1)
                    || (shop_week_changed && good.refresh_type == 2);
                if should_reset {
                    self.purchased_shop_counts.remove(&good.id);
                }
            }
            for shop in &master.shops {
                let should_reset = (shop_day_changed && shop.refresh_type == 1)
                    || (shop_week_changed && shop.refresh_type == 2);
                if should_reset {
                    self.shop_refresh_counts.remove(&shop.id);
                }
            }
            self.last_shop_reset_day = day;
            self.last_shop_reset_week = week;
        }
        let task_day_changed = self.last_task_reset_day != day;
        let task_week_changed = self.last_task_reset_week != week;
        if task_day_changed || task_week_changed {
            for task in &master.tasks {
                let should_reset = (task_day_changed && task.task_refresh_type == 1)
                    || (task_week_changed && task.task_refresh_type == 2);
                if should_reset {
                    self.tasks
                        .insert(task.id, crate::cedar_proto::task_status::NEW_TASK);
                    if task.count_id > 0 {
                        self.task_event_counts.remove(&task.count_id);
                    }
                }
            }
            self.last_task_reset_day = day;
            self.last_task_reset_week = week;
        }
    }

    fn apply_character_likability_exp(
        &mut self,
        role_id: u32,
        gain: u32,
    ) -> DbResult<Vec<(u32, u32)>> {
        if gain == 0 {
            return Ok(Vec::new());
        }
        let master = crate::master_data::MasterData::global();
        let Some(character) = self.characters.get_mut(&role_id) else {
            return Ok(Vec::new());
        };
        character.likely_exp = character
            .likely_exp
            .checked_add(gain)
            .ok_or("character likely experience overflow")?;
        let mut rewards = Vec::new();
        while character.likely_level < 10 {
            let next_level = character.likely_level + 1;
            let Some(def) = master.character_likability(role_id, next_level) else {
                break;
            };
            if def.likability_exp == 0 || character.likely_exp < def.likability_exp {
                break;
            }
            character.likely_exp -= def.likability_exp;
            character.likely_level = next_level;
            for r in &def.reward_items {
                if r.id > 0 && r.count > 0 {
                    rewards.push((r.id, r.count));
                }
            }
        }
        for &(id, count) in &rewards {
            self.grant_unit_reward(id, count)?;
        }
        Ok(rewards)
    }

    fn sync_task_statuses(&mut self) {
        let master = crate::master_data::MasterData::global();
        let task_ids: Vec<u32> = self.tasks.keys().copied().collect();
        for task_id in task_ids {
            if self.tasks.get(&task_id).copied() != Some(crate::cedar_proto::task_status::NEW_TASK)
            {
                continue;
            }
            if let Some(task_def) = master.task(task_id) {
                let target = task_def.check_param1.max(1);
                let progress = if task_def.count_id > 0 {
                    self.task_event_counts
                        .get(&task_def.count_id)
                        .copied()
                        .unwrap_or(0)
                } else {
                    target
                };
                if progress >= target {
                    self.tasks
                        .insert(task_id, crate::cedar_proto::task_status::DONE);
                }
            }
        }
    }

    fn sync_cedar_state(&mut self) {
        self.items.insert(3, self.training_materials_e);
        if let Some(team) = &self.team {
            let mut record = CedarTeamRecord::from(team);
            if let Some(existing) = self.teams.get(&0) {
                record.icon = existing.icon;
                record.player_skills = existing.player_skills.clone();
            }
            self.teams.insert(0, record);
        }
        for (stage_id, level_id) in stage_level_ids() {
            if self.stages.get(*stage_id) == Some(&StageState::Completed) {
                let entry = self.levels.entry(*level_id).or_default();
                entry.clear_count = entry.clear_count.max(1);
            }
        }
    }

    fn profile(self) -> Profile {
        Profile {
            player_id: LOCAL.into(),
            display_name: self.display_name,
            training_materials_e: self.training_materials_e,
        }
    }
}

fn stage_level_ids() -> &'static [(&'static str, u32)] {
    &[
        ("0-1", 100001),
        ("0-2", 100002),
        ("0-3", 100003),
        ("0-4", 100004),
        ("0-5", 100005),
    ]
}

fn stage_to_level_id(stage_id: &str) -> Option<u32> {
    stage_level_ids()
        .iter()
        .find_map(|(stage, level)| (*stage == stage_id).then_some(*level))
}

fn level_id_to_stage(level_id: u32) -> Option<&'static str> {
    stage_level_ids()
        .iter()
        .find_map(|(stage, id)| (*id == level_id).then_some(*stage))
}

fn now_unix_seconds() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs().min(u32::MAX as u64) as u32)
        .unwrap_or_default()
}

fn business_day(now: u32, change_hour: u32) -> u32 {
    now.saturating_sub(change_hour.saturating_mul(3600)) / 86_400
}

fn business_week(now: u32, change_hour: u32) -> u32 {
    (business_day(now, change_hour).saturating_add(3)) / 7
}

impl GameDb {
    pub fn open(path: impl AsRef<Path>) -> DbResult<Self> {
        let db = if path.as_ref().try_exists()? {
            Database::open(path)?
        } else {
            Database::create(path)?
        };
        let tx = db.begin_write()?;
        {
            let mut table = tx.open_table(PLAYER_STATE)?;
            if table.get(LOCAL)?.is_none() {
                let mut player = PlayerState::default();
                player.sync_cedar_state();
                table.insert(LOCAL, serde_json::to_vec(&player)?.as_slice())?;
            }
        }
        tx.commit()?;
        Ok(Self(Arc::new(db)))
    }

    pub fn record_gate_login(
        &self,
        account: &str,
        login_type: u32,
        ip: &str,
        login_key: &str,
    ) -> DbResult<String> {
        self.update(|player| {
            let now = now_unix_seconds();
            player.account_id = account.to_owned();
            player.login_type = login_type;
            player.last_ip = ip.to_owned();
            player.login_key = login_key.to_owned();
            player.last_login = now;
            if player.create_time == 0 {
                player.create_time = now;
            }
            login_key.to_owned()
        })
    }

    pub fn build_game_login_snapshot(&self, login_key: &str) -> DbResult<GameLoginSnapshot> {
        use crate::cedar_proto::{messages::*, msg_id};
        let now = now_unix_seconds();
        let player = self.update(|player| {
            player.recover_stamina(now);
            player.sync_daily_weekly_resets(now);
            for d in player.dispatches.values_mut() {
                if d.status == crate::cedar_proto::dispatch_status::DSTATUS_RUNING
                    && d.finish_time <= u64::from(now)
                {
                    d.status = crate::cedar_proto::dispatch_status::DSTATUS_FINISH;
                }
            }
            player.clone()
        })?;
        let mut frames = Vec::new();
        macro_rules! push {
            ($id:ident, $value:expr) => {
                frames.push((msg_id::$id, $value.encode()));
            };
        }
        frames.push((121, BCltLegionBattleStatus::default().encode()));
        push!(
            G_CLT_ACTOR_BASE,
            GCltActorBase {
                is_all: true,
                prop_id: vec![
                    crate::cedar_proto::actor_prop::ACTOR_ID,
                    crate::cedar_proto::actor_prop::HEAD_ICON,
                    crate::cedar_proto::actor_prop::LEVEL,
                    crate::cedar_proto::actor_prop::EXP,
                    crate::cedar_proto::actor_prop::CREATE_TIME,
                    crate::cedar_proto::actor_prop::LAST_LOGIN,
                    crate::cedar_proto::actor_prop::SET_NICK_TIME,
                    crate::cedar_proto::actor_prop::LOGOUT_TIME,
                    crate::cedar_proto::actor_prop::AVATAR,
                    crate::cedar_proto::actor_prop::BIRTHDAY,
                    crate::cedar_proto::actor_prop::ALOGIN_TYPE,
                    crate::cedar_proto::actor_prop::TOTAL_ONLINE_TIME,
                ],
                prop_value: vec![
                    player.actor_id,
                    player.head_icon,
                    player.level,
                    player.exp,
                    player.create_time,
                    player.last_login,
                    player.set_nick_time,
                    player.last_logout,
                    player.avatar,
                    player.birthday,
                    player.login_type,
                    player.total_online_time
                ],
                sprop_id: vec![
                    crate::cedar_proto::actor_prop::ACCOUNT_ID,
                    crate::cedar_proto::actor_prop::NICKNAME,
                    crate::cedar_proto::actor_prop::DESC,
                    crate::cedar_proto::actor_prop::IP
                ],
                sprop_value: vec![
                    player.account_id.clone(),
                    player.display_name.clone(),
                    player.bio.clone(),
                    player.last_ip.clone()
                ],
            }
        );
        push!(
            G_CLT_ACTOR_ITEM,
            GCltActorItem {
                is_all: true,
                infos: player
                    .items
                    .iter()
                    .map(|(id, count)| MsgItemInfo {
                        id: *id,
                        count: if *id == 3 {
                            player.training_materials_e
                        } else {
                            *count
                        },
                        is_check: u32::from(player.checked_items.contains(id)),
                        ..Default::default()
                    })
                    .collect(),
            }
        );
        push!(
            G_CLT_ACTOR_CHARACTER,
            GCltActorCharacter {
                is_all: true,
                infos: player
                    .characters
                    .iter()
                    .map(|(id, c)| MsgCharacterInfo {
                        id: *id,
                        exp: c.exp,
                        level: c.level,
                        break_level: c.break_level,
                        awake_level: c.awake_level,
                        likely_exp: c.likely_exp,
                        likely_level: c.likely_level,
                        skill_level: c.skill_level.to_vec(),
                        skin_id: c.skin_id,
                        is_check: c.is_check,
                    })
                    .collect(),
                vehicles: player
                    .vehicles
                    .iter()
                    .map(|(id, v)| MsgVehicleInfo {
                        id: *id,
                        components: v.components.iter().map(|n| i64::from(*n)).collect(),
                        paint_set: v.paint_set.clone(),
                    })
                    .collect(),
            }
        );
        push!(G_CLT_ACTOR_LEGION, GCltActorLegion::default());
        push!(
            G_CLT_ACTOR_PLAYER_SKILL,
            GCltActorPlayerSkill {
                clear: true,
                skills: player
                    .player_skills
                    .iter()
                    .map(|(id, level)| MsgSkillLevel {
                        id: *id,
                        level: *level
                    })
                    .collect(),
            }
        );
        push!(
            G_CLT_ACTOR_RAFFLE,
            GCltActorRaffle {
                clear: true,
                counts: player
                    .raffle_counts
                    .iter()
                    .map(|(id, n)| MsgRaffleCount {
                        gacha_id: *id,
                        total: *n,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }
        );
        let team_infos = if player.teams.is_empty() {
            vec![MsgTeamInfo {
                index: 0,
                name: "默认队伍".into(),
                icon: 510_010,
                commander: 100_001,
                unit_ids: vec![100_004, 100_002, 100_003, 100_005, 300_008],
                player_skills: vec![911],
            }]
        } else {
            player
                .teams
                .iter()
                .map(|(index, t)| {
                    let mut unit_ids = t.member_ids.clone();
                    if let Some(vehicle_id) = t.vehicle_id.filter(|&id| id > 0)
                        && !unit_ids.contains(&vehicle_id)
                    {
                        unit_ids.push(vehicle_id);
                    }
                    MsgTeamInfo {
                        index: *index,
                        name: t.name.clone(),
                        icon: t.icon,
                        commander: t.commander_id,
                        unit_ids,
                        player_skills: t.player_skills.clone(),
                    }
                })
                .collect()
        };
        push!(
            G_CLT_ACTOR_TEAM,
            GCltActorTeam {
                is_all: true,
                infos: team_infos,
                ..Default::default()
            }
        );
        let mut logic_vars = player.logic_vars.clone();
        let today = now / 86_400;
        if let Some((pass_id, pass)) = player
            .monthly_passes
            .iter()
            .find(|(_, pass)| pass.expires_at >= now)
        {
            logic_vars.insert(crate::cedar_proto::logic_id::MONTHLY_PASS_ID, *pass_id);
            logic_vars.insert(
                crate::cedar_proto::logic_id::MONTHLY_PASS_VALIDITY,
                pass.expires_at,
            );
            logic_vars.insert(
                crate::cedar_proto::logic_id::MONTHLY_PASS_REWARD_STATUS,
                u32::from(pass.last_claim_day == today),
            );
            logic_vars.insert(
                crate::cedar_proto::logic_id::MONTHLY_PASS_CLAIM_TIME,
                pass.last_claim_day.saturating_mul(86_400),
            );
        }
        logic_vars.insert(crate::cedar_proto::logic_id::BATTLE_PASS_ID, 40001);
        logic_vars.insert(
            crate::cedar_proto::logic_id::BATTLE_PASS_LEVEL,
            player.battle_pass_level,
        );
        logic_vars.insert(
            crate::cedar_proto::logic_id::BATTLE_PASS_EXP,
            player.battle_pass_exp,
        );
        logic_vars.insert(
            crate::cedar_proto::logic_id::BATTLE_PASS_IS_ADVANCED,
            u32::from(player.battle_pass_is_advanced),
        );
        logic_vars.insert(
            crate::cedar_proto::logic_id::EXCHANGE_ITEM_COUNT,
            player.energy_purchase_count,
        );
        logic_vars.insert(
            crate::cedar_proto::logic_id::BATTLE_PASS_WEEK_EXP_LIMIT,
            player.battle_pass_week_exp,
        );
        logic_vars.insert(
            crate::cedar_proto::logic_id::BATTLE_PASS_REWARD_LEVEL,
            player
                .battle_pass_claimed_free
                .iter()
                .copied()
                .max()
                .unwrap_or(0),
        );
        logic_vars.insert(
            crate::cedar_proto::logic_id::BATTLE_PASS_ADVANCED_REWARD_LEVEL,
            player
                .battle_pass_claimed_paid
                .iter()
                .copied()
                .max()
                .unwrap_or(0),
        );
        push!(
            G_CLT_ACTOR_LOGIC,
            GCltActorLogic {
                is_all: true,
                datas: logic_vars
                    .iter()
                    .map(|(id, value)| MsgLogicUint {
                        id: *id,
                        value: *value
                    })
                    .collect()
            }
        );
        push!(
            G_CLT_ACTOR_PVP,
            GCltActorPvp {
                datas: MsgPvpDefenceData {
                    commander: if player.pvp_commander_id > 0 {
                        player.pvp_commander_id
                    } else {
                        player.pvp_defence_team.first().copied().unwrap_or_default()
                    },
                    unit_ids: player.pvp_defence_team.clone(),
                    player_skills: if !player.pvp_player_skills.is_empty() {
                        player.pvp_player_skills.clone()
                    } else {
                        player.player_skills.keys().copied().collect()
                    },
                    ..Default::default()
                }
                .encode(),
                atk_data: MsgPvpAtkData {
                    commander: if player.pvp_commander_id > 0 {
                        player.pvp_commander_id
                    } else {
                        player.pvp_attack_team.first().copied().unwrap_or_default()
                    },
                    unit_ids: player.pvp_attack_team.clone(),
                    player_skills: if !player.pvp_player_skills.is_empty() {
                        player.pvp_player_skills.clone()
                    } else {
                        player.player_skills.keys().copied().collect()
                    },
                    ..Default::default()
                }
                .encode(),
                last_season_score: player.pvp_score,
                ..Default::default()
            }
        );
        let today_day = business_day(
            now,
            crate::master_data::MasterData::global().daily_change_hour(),
        );
        push!(
            G_CLT_ACTOR_LEVEL,
            GCltActorLevel {
                is_all: true,
                last_enter_id: player.last_enter_id,
                last_enter_time: player.last_enter_time,
                infos: player
                    .levels
                    .iter()
                    .map(|(id, l)| {
                        let has_stars = crate::master_data::MasterData::global()
                            .level(*id)
                            .is_none_or(|def| !def.star_task_id.is_empty());
                        let star_statuses: Vec<u32> = if has_stars {
                            (1..=3)
                                .map(|s| {
                                    if l.claimed_star_rewards.contains(&s) {
                                        crate::cedar_proto::level_star_status::LSS_REWARDED
                                    } else if l.stars >= s {
                                        crate::cedar_proto::level_star_status::LSS_DONE
                                    } else {
                                        crate::cedar_proto::level_star_status::LSS_NONE
                                    }
                                })
                                .collect()
                        } else {
                            vec![0, 0, 0]
                        };
                        MsgLevelInfo {
                            id: *id,
                            is_passed: l.clear_count > 0 || l.stars > 0,
                            star: l.best_star_index.clone(),
                            stars_task_reward: star_statuses.clone(),
                            total_collect_starts_reward: star_statuses,
                            sweep_day_pass_count: if l.sweep_day == today_day {
                                l.sweep_day_count
                            } else {
                                0
                            },
                            ..Default::default()
                        }
                    })
                    .collect(),
                groups: player
                    .group_rewards
                    .iter()
                    .map(|(id, reward_index)| MsgGroupInfo {
                        id: *id,
                        reward_index: *reward_index,
                    })
                    .collect(),
                ..Default::default()
            }
        );
        push!(
            G_CLT_ACTOR_PURCHASE,
            GCltActorPurchase {
                datas: player
                    .purchased_shop_counts
                    .iter()
                    .map(|(id, count)| MsgPurchaseData {
                        id: *id,
                        count: *count
                    })
                    .collect(),
                age_tier: player.purchase_age_tier,
                ..Default::default()
            }
        );
        let sign_days = player
            .logic_vars
            .get(&crate::cedar_proto::logic_id::SIGN_COUNT)
            .copied()
            .unwrap_or(0);
        let login_days = player.logic_vars.get(&208).copied().unwrap_or(1);
        let activities = crate::master_data::MasterData::global()
            .activities
            .iter()
            .map(|act| MsgActorActivity {
                id: act.id,
                start_time: now.saturating_sub(86_400),
                end_time: now.saturating_add(30 * 86_400),
                status: 1,
                activity_sign: (act.activity_type == 1).then_some(MsgActivitySign {
                    sign_day: sign_days,
                    login_day: login_days,
                }),
                activity_task: (act.activity_type == 2)
                    .then_some(MsgActivityTask { reward_index: 0 }),
                first_time_recharge: None,
            })
            .collect();
        push!(
            G_CLT_ACTOR_ACTIVITY,
            GCltActorActivity {
                is_all: true,
                activities,
            }
        );
        push!(
            G_CLT_ACTOR_MUSIC_BOX,
            GCltActorMusicBox {
                collection_list: player.collected_music.iter().copied().collect()
            }
        );
        push!(
            G_CLT_ACTOR_AVATAR,
            GCltActorAvatar {
                is_all: true,
                infos: player
                    .unlocked_avatars
                    .iter()
                    .map(|id| MsgAvatarInfo { id: *id })
                    .collect()
            }
        );
        push!(
            G_CLT_ACTOR_TASK,
            GCltActorTask {
                is_all: true,
                infos: player
                    .tasks
                    .iter()
                    .map(|(id, status)| MsgTaskInfo {
                        id: *id,
                        status: *status
                    })
                    .collect(),
                counts: player
                    .task_event_counts
                    .iter()
                    .map(|(id, count)| MsgTaskCount {
                        id: *id,
                        count: *count,
                    })
                    .collect(),
                ..Default::default()
            }
        );
        push!(G_CLT_ACTOR_LEGION_PVE, GCltActorLegionPve::default());
        push!(
            G_CLT_ACTOR_DISPATCH,
            GCltActorDispatch {
                infos: player
                    .dispatches
                    .iter()
                    .map(|(id, d)| MsgDispatchInfo {
                        id: *id,
                        status: d.status as i32,
                        end_time: d.finish_time.min(u64::from(u32::MAX)) as u32,
                        teams: vec![MsgTeamInfo {
                            unit_ids: d.character_ids.clone(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    })
                    .collect()
            }
        );
        push!(
            G_CLT_LOGIN_KEY,
            GCltLoginKey {
                key_str: login_key.to_owned(),
                server_id: 1
            }
        );
        push!(G_CLT_LOGIN_RESULT, GCltLoginResult { result: 0 });
        push!(
            G_CLT_UNLOCK_HEAD_IDLIST,
            GCltUnlockHeadIdList {
                head_unlock_ids: player.unlocked_heads.clone()
            }
        );
        push!(G_CLT_CHARACTER_MODIFY_ID, GCltCharacterModifyId::default());
        push!(
            ML_CLT_MAIL_INFO,
            MlCltMailInfo {
                count: player.mails.len() as u32
            }
        );
        Ok(GameLoginSnapshot { frames })
    }

    pub fn cedar_set_nickname(&self, nickname: &str) -> DbResult<Vec<(u16, Vec<u8>)>> {
        use crate::cedar_proto::messages::ProtoMessage;
        let set_nick_time = now_unix_seconds();
        self.update(|player| {
            player.display_name = nickname.to_owned();
            player.set_nick_time = set_nick_time;
        })?;
        let message = crate::cedar_proto::messages::GCltActorBase {
            is_all: false,
            prop_id: vec![crate::cedar_proto::actor_prop::SET_NICK_TIME],
            prop_value: vec![set_nick_time],
            sprop_id: vec![crate::cedar_proto::actor_prop::NICKNAME],
            sprop_value: vec![nickname.to_owned()],
        };
        Ok(vec![(
            crate::cedar_proto::msg_id::G_CLT_ACTOR_BASE,
            message.encode(),
        )])
    }

    pub fn cedar_set_actor_base(&self, birthday: u32, bio: &str) -> DbResult<()> {
        self.update(|player| {
            player.birthday = birthday;
            player.bio = bio.to_owned();
        })
    }

    pub fn cedar_set_head_icon(&self, id: u32) -> DbResult<()> {
        self.update(|player| {
            player.head_icon = id;
        })
    }

    pub fn cedar_set_avatar(&self, id: u32) -> DbResult<()> {
        let master = crate::master_data::MasterData::global();
        let skin = master.skin(id).cloned();
        self.update(|player| {
            player.avatar = id;
            player.unlocked_avatars.insert(id);
            if let Some(skin) = &skin {
                player.unlocked_skins.insert(skin.id);
                if let Some(character) = player.characters.get_mut(&skin.role_id) {
                    character.skin_id = skin.skin_id;
                }
            }
        })
    }

    pub fn cedar_set_lock_status(&self, value: u32) -> DbResult<()> {
        self.update(|player| {
            player
                .logic_vars
                .insert(crate::cedar_proto::logic_id::LOCK_STATUS, value);
        })
    }

    pub fn cedar_set_new_guide(&self, id: u32, value: u32) -> DbResult<Vec<(u16, Vec<u8>)>> {
        use crate::cedar_proto::messages::ProtoMessage;
        self.update(|player| {
            player.logic_vars.insert(id, value);
        })?;
        let message = crate::cedar_proto::messages::GCltActorLogic {
            is_all: false,
            datas: vec![crate::cedar_proto::messages::MsgLogicUint { id, value }],
        };
        Ok(vec![(
            crate::cedar_proto::msg_id::G_CLT_ACTOR_LOGIC,
            message.encode(),
        )])
    }

    pub fn cedar_create_team(
        &self,
        req: &crate::cedar_proto::messages::CltGCreateTeam,
    ) -> DbResult<Vec<(u16, Vec<u8>)>> {
        let team = Team {
            name: req.name.clone(),
            commander_id: req.commander,
            member_ids: req.unit_ids.clone(),
            vehicle_id: None,
        };
        let cedar_team = CedarTeamRecord {
            name: req.name.clone(),
            icon: req.icon,
            commander_id: req.commander,
            member_ids: req.unit_ids.clone(),
            player_skills: req.player_skills.clone(),
            vehicle_id: None,
        };
        self.update(|player| {
            player.teams.insert(req.index, cedar_team);
            if req.index == 0 {
                player.team = Some(team);
            }
        })?;
        let snapshot = self.build_game_login_snapshot("")?;
        Ok(snapshot
            .frames
            .into_iter()
            .filter(|(id, _)| *id == crate::cedar_proto::msg_id::G_CLT_ACTOR_TEAM)
            .collect())
    }

    pub fn cedar_use_item(&self, id: u32, count: u32) -> DbResult<Vec<(u32, u32)>> {
        self.cedar_use_item_batch(&[(id, count, 0)])
    }

    pub fn cedar_use_item_with_param(
        &self,
        id: u32,
        count: u32,
        param: u32,
    ) -> DbResult<Vec<(u32, u32)>> {
        self.cedar_use_item_batch(&[(id, count, param)])
    }

    pub fn cedar_set_purchase_age_tier(&self, age_tier: i32) -> DbResult<bool> {
        if age_tier < 0 {
            return Ok(false);
        }
        self.update(|player| {
            player.purchase_age_tier = age_tier;
            true
        })
    }

    pub fn cedar_grant_all_characters_maxed(&self) -> DbResult<usize> {
        let master = crate::master_data::MasterData::global();
        self.update(|player| {
            for character in &master.characters {
                let role_id = character.role_id;
                let default_skin = master.default_skin_for_character(role_id);
                let entry = player.characters.entry(role_id).or_default();
                entry.level = entry.level.max(60);
                entry.break_level = entry.break_level.max(4);
                entry.awake_level = entry.awake_level.max(4);
                entry.likely_level = entry.likely_level.max(10);
                entry.likely_exp = entry.likely_exp.max(3910);
                entry.skill_level = [8, 8, 8];
                if entry.skin_id == 0 || entry.skin_id > 100 {
                    entry.skin_id = default_skin;
                }
            }
            master.characters.len()
        })
    }

    pub fn cedar_grant_all_vehicles_weapons_and_skins(&self) -> DbResult<(usize, usize, usize)> {
        let master = crate::master_data::MasterData::global();
        self.update(|player| {
            for vehicle in &master.vehicles {
                let entry = player
                    .vehicles
                    .entry(vehicle.id)
                    .or_insert_with(|| VehicleRecord {
                        components: [0; 4],
                        paint_set: Vec::new(),
                    });
                let comp_set = player.vehicle_components.entry(vehicle.id).or_default();
                for comp in &master.vehicle_components {
                    if comp.vehicle_id == vehicle.id {
                        comp_set.insert(comp.component_id);
                        let slot = comp.component_type.saturating_sub(1) as usize;
                        if slot < 4 && comp.component_id > entry.components[slot] {
                            entry.components[slot] = comp.component_id;
                        }
                    }
                }
                for paint in &master.vehicle_paints {
                    if (paint.host_vehicle == 0 || paint.host_vehicle == vehicle.id)
                        && !entry.paint_set.contains(&paint.paint_id)
                    {
                        entry.paint_set.push(paint.paint_id);
                    }
                }
            }
            for paint in &master.vehicle_paints {
                if paint.item_id > 0 && player.item_count(paint.item_id) == 0 {
                    player.set_item_count(paint.item_id, 1);
                }
            }
            for skin in &master.skins {
                player.unlocked_skins.insert(skin.id);
                player.unlocked_avatars.insert(skin.id);
                if let Ok(head_id) = i32::try_from(skin.id)
                    && !player.unlocked_heads.contains(&head_id)
                {
                    player.unlocked_heads.push(head_id);
                }
                if skin.item_id > 0 && player.item_count(skin.item_id) == 0 {
                    player.set_item_count(skin.item_id, 1);
                }
            }
            for item in &master.items {
                if matches!(item.item_type, 6 | 7) && player.item_count(item.id) == 0 {
                    player.set_item_count(item.id, 1);
                }
            }
            for skill in &master.player_skills {
                player.player_skills.entry(skill.id).or_insert(1);
            }
            (
                master.vehicles.len(),
                master.vehicle_components.len(),
                master.skins.len(),
            )
        })
    }

    pub fn cedar_max_rank_and_clear_all_levels(&self) -> DbResult<(u32, usize)> {
        let master = crate::master_data::MasterData::global();
        let (max_level, max_exp, max_energy) = master
            .actor_levels()
            .iter()
            .max_by_key(|entry| entry.level)
            .map(|entry| (entry.level, entry.exp, entry.max_energy))
            .unwrap_or((60, 58070, 500));
        self.update(|player| {
            player.level = player.level.max(max_level);
            player.exp = player.exp.max(max_exp);
            if player.item_count(4) < max_energy {
                player.set_item_count(4, max_energy);
            }
            player.last_enter_id = 0;
            for level_def in &master.levels {
                let has_stars = !level_def.star_task_id.is_empty();
                let entry = player.levels.entry(level_def.id).or_default();
                entry.clear_count = entry.clear_count.max(1);
                if has_stars {
                    entry.stars = 3;
                    entry.best_star_index = vec![1, 1, 1];
                } else {
                    entry.best_star_index = vec![0, 0, 0];
                }
            }
            (player.level, player.levels.len())
        })
    }

    pub fn verify_login_key(&self, login_key: &str) -> DbResult<bool> {
        let player = self.read()?;
        Ok(player.login_key.is_empty() || player.login_key == login_key)
    }

    pub fn cedar_iap_purchase(
        &self,
        transaction_id: &str,
        rewards: &[(u32, u32)],
        extra_rewards: &[(u32, u32)],
        purchase_id: Option<u32>,
        max_count: u32,
        monthly_pass_id: Option<u32>,
    ) -> DbResult<bool> {
        self.cedar_iap_purchase_qty(
            transaction_id,
            rewards,
            extra_rewards,
            purchase_id,
            max_count,
            monthly_pass_id,
            1,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn cedar_iap_purchase_qty(
        &self,
        transaction_id: &str,
        rewards: &[(u32, u32)],
        extra_rewards: &[(u32, u32)],
        purchase_id: Option<u32>,
        max_count: u32,
        monthly_pass_id: Option<u32>,
        quantity: u32,
    ) -> DbResult<bool> {
        let quantity = quantity.max(1);
        let master = crate::master_data::MasterData::global();
        self.update_result(|player| {
            if !transaction_id.is_empty()
                && !player
                    .processed_transactions
                    .insert(transaction_id.to_owned())
            {
                return Ok(false);
            }
            let prev_count = purchase_id
                .and_then(|id| player.purchased_shop_counts.get(&id).copied())
                .unwrap_or(0);
            let next_count = prev_count
                .checked_add(quantity)
                .ok_or("purchase count overflow")?;
            if max_count > 0 && next_count > max_count {
                return Err("purchase max count limit".into());
            }
            for &(item_id, count) in rewards {
                player.grant_unit_reward(item_id, count.saturating_mul(quantity))?;
            }
            if prev_count == 0 {
                for &(item_id, count) in extra_rewards {
                    player.grant_unit_reward(item_id, count)?;
                }
            }
            if let Some(id) = purchase_id {
                player.purchased_shop_counts.insert(id, next_count);
            }
            if let Some(pass_id) = monthly_pass_id {
                let now = now_unix_seconds();
                let max_days = master.global_config.monthly_pass_max_time.max(180);
                let max_end = now.saturating_add(max_days.saturating_mul(86_400));
                let entry = player.monthly_passes.entry(pass_id).or_default();
                let base = entry.expires_at.max(now);
                entry.expires_at = base
                    .saturating_add(quantity.saturating_mul(30 * 86_400))
                    .min(max_end);
                if let Some(pass_def) = master.monthly_pass(pass_id) {
                    for reward in &pass_def.directly_extra_rewards {
                        player
                            .grant_unit_reward(reward.id, reward.count.saturating_mul(quantity))?;
                    }
                }
            }
            Ok(true)
        })
    }

    pub fn cedar_claim_monthly_pass(&self, pass_id: u32, rewards: &[(u32, u32)]) -> DbResult<bool> {
        let now = now_unix_seconds();
        let today = now / 86_400;
        self.update_result(|player| {
            let pass = player
                .monthly_passes
                .get_mut(&pass_id)
                .ok_or("monthly pass not owned")?;
            if pass.expires_at < now {
                return Err("monthly pass expired".into());
            }
            if pass.last_claim_day == today {
                return Err("monthly pass already claimed today".into());
            }
            pass.last_claim_day = today;
            for &(item_id, count) in rewards {
                if item_id == 1000 {
                    player.apply_actor_exp(count);
                } else {
                    let total = player
                        .item_count(item_id)
                        .checked_add(count)
                        .ok_or("item count overflow")?;
                    player.set_item_count(item_id, total);
                }
            }
            Ok(true)
        })
    }

    pub fn cedar_grant_items(
        &self,
        rewards: &[(u32, u32)],
        purchase_id: Option<u32>,
    ) -> DbResult<()> {
        self.update(|player| {
            for &(item_id, count) in rewards {
                if item_id == 1000 {
                    player.apply_actor_exp(count);
                } else {
                    player
                        .set_item_count(item_id, player.item_count(item_id).saturating_add(count));
                }
            }
            if let Some(id) = purchase_id {
                let count = player
                    .purchased_shop_counts
                    .get(&id)
                    .copied()
                    .unwrap_or_default();
                player
                    .purchased_shop_counts
                    .insert(id, count.saturating_add(1));
            }
        })
    }

    fn cedar_use_item_batch(&self, items: &[(u32, u32, u32)]) -> DbResult<Vec<(u32, u32)>> {
        let master = crate::master_data::MasterData::global();
        let now = now_unix_seconds();
        self.update_result(|player| {
            player.recover_stamina(now);
            let mut granted = Vec::new();
            for &(id, count, param) in items {
                if count == 0 {
                    return Err("item use count must be positive".into());
                }
                if let Some(skin) = master.skin(id).or_else(|| master.skin_by_item(id)) {
                    player.unlocked_skins.insert(skin.id);
                    player.unlocked_avatars.insert(skin.id);
                    if let Ok(head_id) = i32::try_from(skin.id)
                        && !player.unlocked_heads.contains(&head_id)
                    {
                        player.unlocked_heads.push(head_id);
                    }
                    if let Some(character) = player.characters.get_mut(&skin.role_id) {
                        character.skin_id = skin.skin_id;
                    }
                    if player.item_count(id) == 0 {
                        player.set_item_count(id, 1);
                    }
                    continue;
                }
                let item_def = master.item(id).ok_or("item config not found")?;
                if item_def.max_use_count > 0 && count > item_def.max_use_count {
                    return Err("item use count exceeds limit".into());
                }
                let remaining = player
                    .item_count(id)
                    .checked_sub(count)
                    .ok_or("insufficient item count")?;
                player.set_item_count(id, remaining);
                if item_def.item_type == 5 && item_def.param1 == 3 {
                    let sel = item_def
                        .selections
                        .get(param as usize)
                        .or_else(|| item_def.selections.iter().find(|s| s.id == param))
                        .or_else(|| item_def.selections.first())
                        .ok_or("selection reward not found")?;
                    let reward_count = sel.count.saturating_mul(count);
                    player.grant_unit_reward(sel.id, reward_count)?;
                    granted.push((sel.id, reward_count));
                } else if item_def.item_type == 5 && item_def.param1 == 2 && item_def.param2 > 0 {
                    let reward_id = item_def.param2 as u32;
                    let unit_count = if item_def.param3 > 0 {
                        item_def.param3 as u32
                    } else {
                        1
                    };
                    let reward_count = unit_count.saturating_mul(count);
                    player.grant_unit_reward(reward_id, reward_count)?;
                    granted.push((reward_id, reward_count));
                } else if item_def.param2 > 0 && item_def.param3 > 0 {
                    let reward_id = item_def.param2 as u32;
                    let reward_count = (item_def.param3 as u32).saturating_mul(count);
                    player.grant_unit_reward(reward_id, reward_count)?;
                    granted.push((reward_id, reward_count));
                } else if item_def.param1 > 0 {
                    let resolved = master.resolve_rewards(&[item_def.param1 as u32]);
                    if !resolved.is_empty() {
                        for (reward_id, reward_count) in resolved {
                            let total_count = reward_count.saturating_mul(count);
                            player.grant_unit_reward(reward_id, total_count)?;
                            granted.push((reward_id, total_count));
                        }
                    }
                } else if let Some(sel) = item_def
                    .selections
                    .get(param as usize)
                    .or_else(|| item_def.selections.iter().find(|s| s.id == param))
                    .or_else(|| item_def.selections.first())
                {
                    let reward_count = sel.count.saturating_mul(count);
                    player.grant_unit_reward(sel.id, reward_count)?;
                    granted.push((sel.id, reward_count));
                }
            }
            Ok(granted)
        })
    }

    pub fn cedar_get_mails(&self, need_all: bool) -> DbResult<Vec<MailRecord>> {
        let player = self.read()?;
        Ok(player
            .mails
            .into_iter()
            .filter(|mail| need_all || !mail.opened)
            .collect())
    }

    pub fn cedar_open_mail(&self, id: u64) -> DbResult<()> {
        self.update_result(|player| {
            let mail = player
                .mails
                .iter_mut()
                .find(|mail| mail.id == id)
                .ok_or("mail not found")?;
            mail.opened = true;
            Ok(())
        })
    }

    pub fn cedar_claim_mail_items(&self, ids: &[u64]) -> DbResult<Vec<(u32, u32)>> {
        let requested: BTreeSet<u64> = ids.iter().copied().collect();
        self.update_result(|player| {
            let mut granted = BTreeMap::<u32, u32>::new();
            for id in &requested {
                let rewards = match player
                    .mails
                    .iter()
                    .find(|mail| mail.id == *id && !mail.claimed)
                {
                    Some(mail) => mail
                        .items
                        .iter()
                        .map(|(item, count)| (*item, *count))
                        .collect::<Vec<_>>(),
                    None => continue,
                };
                for (item_id, count) in rewards {
                    player.grant_unit_reward(item_id, count)?;
                    *granted.entry(item_id).or_default() += count;
                }
                if let Some(mail) = player.mails.iter_mut().find(|mail| mail.id == *id) {
                    mail.claimed = true;
                }
            }
            Ok(granted.into_iter().collect())
        })
    }

    pub fn cedar_delete_mail(&self, ids: &[u64]) -> DbResult<()> {
        let requested: BTreeSet<u64> = ids.iter().copied().collect();
        self.update(|player| {
            player.mails.retain(|mail| {
                !requested.contains(&mail.id) || (!mail.items.is_empty() && !mail.claimed)
            });
        })
    }

    pub fn cedar_enter_level(
        &self,
        level_id: u32,
        team_index: u32,
    ) -> DbResult<Vec<(u16, Vec<u8>)>> {
        let master = crate::master_data::MasterData::global();
        let master_level = master.level(level_id);
        let parent_id = master_level.map(|level| level.parent_level_id).unwrap_or(0);
        let cost = master_level
            .map(|level| {
                level
                    .cost_items
                    .first()
                    .map(|item| (item.id, item.count))
                    .unwrap_or((4, 0))
            })
            .unwrap_or((4, 10));
        let now = now_unix_seconds();
        self.update_result(|player| {
            player.recover_stamina(now);
            if parent_id > 0
                && player
                    .levels
                    .get(&parent_id)
                    .is_none_or(|l| l.clear_count == 0 && l.stars == 0)
            {
                return Err("prerequisite level not cleared".into());
            }
            if let Some(lvl) = master_level
                && !lvl.unlocks.trim().is_empty()
            {
                let cleared: BTreeSet<u32> = player
                    .levels
                    .iter()
                    .filter_map(|(id, r)| (r.clear_count > 0 || r.stars > 0).then_some(*id))
                    .collect();
                if !master.check_unlock(&lvl.unlocks, player.level, &cleared) {
                    return Err("level unlock condition not met".into());
                }
            }
            if cost.1 > 0 {
                let balance = player
                    .item_count(cost.0)
                    .checked_sub(cost.1)
                    .ok_or("insufficient stamina")?;
                player.set_item_count(cost.0, balance);
            }
            player.last_enter_id = level_id;
            player.last_enter_time = now;
            player.last_enter_team_index = team_index;
            Ok(())
        })?;
        let snapshot = self.build_game_login_snapshot("")?;
        Ok(snapshot
            .frames
            .into_iter()
            .filter(|(id, _)| *id == 12 || *id == 15)
            .collect())
    }

    pub fn cedar_exit_level(
        &self,
        level_id: u32,
        is_success: bool,
        star_index: &[u32],
        guid: &str,
    ) -> DbResult<Vec<(u16, Vec<u8>)>> {
        use crate::cedar_proto::messages::ProtoMessage;
        let mut rewards = Vec::new();
        let master_level = crate::master_data::MasterData::global()
            .level(level_id)
            .cloned();
        self.update_result(|player| {
            if player.last_enter_id != level_id {
                return Err("no matching active battle".into());
            }
            player.last_enter_id = 0;
            if !is_success {
                return Ok(());
            }
            let first_clear = player
                .levels
                .get(&level_id)
                .is_none_or(|record| record.clear_count == 0 && record.stars == 0);
            let level = player.levels.entry(level_id).or_default();
            level.clear_count = level.clear_count.saturating_add(1);
            let stars = star_index.iter().filter(|star| **star != 0).count() as u32;
            level.stars = level.stars.max(stars);
            let old_stars = level
                .best_star_index
                .iter()
                .filter(|star| **star != 0)
                .count() as u32;
            if stars >= old_stars {
                level.best_star_index = star_index.to_vec();
            }
            if let Some(stage_id) = level_id_to_stage(level_id) {
                player
                    .stages
                    .insert(stage_id.to_owned(), StageState::Completed);
                if first_clear {
                    player.grant_unit_reward(3, 1920)?;
                    rewards.push((3, 1920));
                }
            }
            let mut granted_master_exp = false;
            if let Some(master_level) = &master_level {
                let reward_ids = master_level
                    .normal_reward_id
                    .iter()
                    .chain(
                        first_clear
                            .then_some(&master_level.first_reward_id)
                            .into_iter()
                            .flatten(),
                    )
                    .copied()
                    .collect::<Vec<_>>();
                for (item_id, count) in
                    crate::master_data::MasterData::global().resolve_rewards(&reward_ids)
                {
                    if item_id == 1000 {
                        player.apply_actor_exp(count);
                        granted_master_exp = true;
                        continue;
                    }
                    player.grant_unit_reward(item_id, count)?;
                    rewards.push((item_id, count));
                }
                if first_clear && master_level.settle_likability > 0 {
                    let members = player
                        .teams
                        .get(&player.last_enter_team_index)
                        .or_else(|| player.teams.get(&0))
                        .map(|team| team.member_ids.clone())
                        .unwrap_or_default();
                    for id in members {
                        let extra = player
                            .apply_character_likability_exp(id, master_level.settle_likability)?;
                        rewards.extend(extra);
                    }
                }
            }
            if first_clear {
                if !granted_master_exp {
                    player.apply_actor_exp(40);
                }
                let already_granted_likability = master_level
                    .as_ref()
                    .is_some_and(|level| level.settle_likability > 0);
                if !already_granted_likability {
                    let members = player
                        .teams
                        .get(&0)
                        .map(|team| team.member_ids.clone())
                        .unwrap_or_default();
                    for id in members {
                        if let Some(character) = player.characters.get_mut(&id) {
                            character.likely_exp = character
                                .likely_exp
                                .checked_add(40)
                                .ok_or("character likely experience overflow")?;
                        }
                    }
                }
            }
            Ok(())
        })?;
        let mut frames: Vec<_> = self
            .build_game_login_snapshot("")?
            .frames
            .into_iter()
            .filter(|(id, _)| matches!(*id, 11 | 12 | 13 | 18))
            .collect();
        let mut battle_items = Vec::new();
        if !rewards.is_empty() {
            let item_list = crate::cedar_proto::messages::GCltItemList {
                item_source: crate::cedar_proto::item_source::LEVEL_PASS_FIRST,
                source_id: level_id,
                item_id: rewards.iter().map(|(id, _)| *id).collect(),
                item_count: rewards.iter().map(|(_, count)| *count).collect(),
                index: 0,
            };
            frames.push((
                crate::cedar_proto::msg_id::G_CLT_ITEM_LIST,
                item_list.encode(),
            ));
            battle_items.push(item_list);
        }
        let battle = crate::cedar_proto::messages::GCltBattleResult {
            g_uid: guid.to_owned(),
            result: if is_success {
                crate::cedar_proto::op_result::OK
            } else {
                1
            },
            items: battle_items,
            ..Default::default()
        };
        frames.push((
            crate::cedar_proto::msg_id::G_CLT_BATTLE_RESULT,
            battle.encode(),
        ));
        Ok(frames)
    }

    pub fn cedar_character_upgrade(
        &self,
        req: &crate::cedar_proto::messages::CltGCharacterUpgrade,
    ) -> DbResult<Vec<(u16, Vec<u8>)>> {
        let master = crate::master_data::MasterData::global();
        self.update_result(|player| {
            let mut costs: Vec<(u32, u32)> = Vec::new();
            {
                let character = player
                    .characters
                    .get(&req.character_id)
                    .ok_or("character not found")?;
                match req.upgrade_type {
                    crate::cedar_proto::upgrade_type::UT_LEVEL => {
                        if req.target_level <= character.level {
                            return Err("target level must exceed current level".into());
                        }
                        let level_limit = master
                            .character_break(req.character_id, character.break_level)
                            .map(|b| b.level_limit)
                            .unwrap_or(60);
                        if req.target_level > level_limit {
                            return Err("character level exceeds break limit".into());
                        }
                        let template_id = master
                            .character(req.character_id)
                            .map(|c| c.start_star)
                            .unwrap_or(1);
                        let mut total_gold = 0u32;
                        for lvl in (character.level + 1)..=req.target_level {
                            if let Some(def) = master.character_level(template_id, lvl) {
                                total_gold = total_gold.saturating_add(def.gold);
                            }
                        }
                        if total_gold > 0 {
                            costs.push((1, total_gold));
                        }
                    }
                    crate::cedar_proto::upgrade_type::UT_BREAK => {
                        if req.target_level <= character.break_level {
                            return Err("target break level must exceed current".into());
                        }
                        if let Some(def) =
                            master.character_break(req.character_id, req.target_level)
                        {
                            for c in &def.cost_items {
                                costs.push((c.id, c.count));
                            }
                        }
                    }
                    crate::cedar_proto::upgrade_type::UT_ULTRA_SKILL => {
                        let current_skill = *character
                            .skill_level
                            .get(req.skill_index as usize)
                            .ok_or("skill index out of range")?;
                        if req.target_level <= current_skill {
                            return Err("target skill level must exceed current".into());
                        }
                        if let Some(def) = master.character_skill(
                            req.character_id,
                            req.skill_index,
                            req.target_level,
                        ) {
                            for c in &def.cost_items {
                                costs.push((c.id, c.count));
                            }
                        }
                    }
                    crate::cedar_proto::upgrade_type::UT_AWAKE => {
                        if req.target_level <= character.awake_level {
                            return Err("target awake level must exceed current".into());
                        }
                        if let Some(def) =
                            master.character_awake(req.character_id, req.target_level)
                        {
                            for c in &def.cost_items {
                                costs.push((c.id, c.count));
                            }
                        }
                    }
                    _ => return Err("unsupported character upgrade type".into()),
                }
            }
            for &(id, count) in &costs {
                let balance = player
                    .item_count(id)
                    .checked_sub(count)
                    .ok_or("insufficient upgrade material")?;
                player.set_item_count(id, balance);
            }
            let character = player
                .characters
                .get_mut(&req.character_id)
                .ok_or("character not found")?;
            match req.upgrade_type {
                crate::cedar_proto::upgrade_type::UT_LEVEL => character.level = req.target_level,
                crate::cedar_proto::upgrade_type::UT_BREAK => {
                    character.break_level = req.target_level
                }
                crate::cedar_proto::upgrade_type::UT_ULTRA_SKILL => {
                    let slot = character
                        .skill_level
                        .get_mut(req.skill_index as usize)
                        .ok_or("skill index out of range")?;
                    *slot = req.target_level;
                }
                crate::cedar_proto::upgrade_type::UT_AWAKE => {
                    character.awake_level = req.target_level
                }
                _ => unreachable!(),
            }
            Ok(())
        })?;
        let snapshot = self.build_game_login_snapshot("")?;
        Ok(snapshot
            .frames
            .into_iter()
            .filter(|(id, _)| *id == 12 || *id == 13)
            .collect())
    }

    pub fn cedar_player_skill_upgrade(&self, skill_id: u32, level: u32) -> DbResult<()> {
        self.update(|player| {
            player.player_skills.insert(skill_id, level);
        })
    }

    pub fn cedar_shop_purchase(
        &self,
        shop_id: u32,
        good: &crate::master_data::ShopGoodDef,
        count: u32,
    ) -> DbResult<u32> {
        let is_skin = crate::master_data::MasterData::global()
            .skin_by_item(good.item_id)
            .or_else(|| crate::master_data::MasterData::global().skin(good.item_id))
            .is_some();
        self.update_result(|player| {
            if is_skin && player.unlocked_skins.contains(&good.item_id) {
                return Err("skin already owned".into());
            }
            if let Some(skin) = crate::master_data::MasterData::global().skin_by_item(good.item_id)
                && player.unlocked_skins.contains(&skin.id)
            {
                return Err("skin already owned".into());
            }
            let total_cost = good
                .price_count
                .checked_mul(count)
                .ok_or("shop cost overflow")?;
            let total_items = good
                .item_count
                .checked_mul(count)
                .ok_or("item count overflow")?;
            let purchased = player
                .purchased_shop_counts
                .get(&good.id)
                .copied()
                .unwrap_or_default()
                .checked_add(count)
                .ok_or("shop purchase count overflow")?;
            if good.max_purchase_count > 0 && purchased > good.max_purchase_count as u32 {
                return Err("shop purchase limit reached".into());
            }
            let balance = player
                .item_count(good.price_id)
                .checked_sub(total_cost)
                .ok_or("insufficient shop currency")?;
            player.set_item_count(good.price_id, balance);
            player.grant_unit_reward(good.item_id, total_items)?;
            player.purchased_shop_counts.insert(good.id, purchased);
            player.shop_refresh_counts.entry(shop_id).or_default();
            Ok(purchased)
        })
    }

    pub fn cedar_raffle(&self, req: &crate::cedar_proto::messages::CltGRaffle) -> DbResult<()> {
        self.cedar_raffle_with_rewards(req, &[], &[])
    }

    pub fn cedar_raffle_with_rewards(
        &self,
        req: &crate::cedar_proto::messages::CltGRaffle,
        costs: &[(u32, u32)],
        rewards: &[(u32, u32)],
    ) -> DbResult<()> {
        if rewards.is_empty() {
            return Err("raffle pool is empty".into());
        }
        self.update_result(|player| {
            for (id, count) in costs {
                let balance = player
                    .item_count(*id)
                    .checked_sub(*count)
                    .ok_or("insufficient raffle currency")?;
                player.set_item_count(*id, balance);
            }
            for (id, count) in rewards {
                player.grant_unit_reward(*id, *count)?;
                player.raffle_logs.push(RaffleLogRecord {
                    gacha_id: req.id,
                    item_id: *id,
                    count: *count,
                    timestamp: u64::from(now_unix_seconds()),
                });
            }
            if let Some(gacha) = crate::master_data::MasterData::global().gacha(req.id)
                && gacha.patio_coin > 0
                && req.count > 0
            {
                player.grant_unit_reward(gacha.patio_coin, req.count)?;
            }
            let count = player.raffle_counts.entry(req.id).or_default();
            *count = count
                .checked_add(req.count)
                .ok_or("raffle count overflow")?;
            Ok(())
        })
    }

    pub fn cedar_sweep_level(&self, level_id: u32, count: u32) -> DbResult<Vec<(u16, Vec<u8>)>> {
        if count == 0 {
            return Err("sweep count must be positive".into());
        }
        let master = crate::master_data::MasterData::global();
        let master_level = master.level(level_id).cloned();
        let cost = master_level
            .as_ref()
            .map(|level| {
                level
                    .cost_items
                    .first()
                    .map(|item| (item.id, item.count))
                    .unwrap_or((4, 0))
            })
            .unwrap_or((4, 10));
        let max_sweep = master_level
            .as_ref()
            .map(|level| level.max_sweeping_number)
            .unwrap_or(0);
        let total_cost = cost
            .1
            .checked_mul(count)
            .ok_or("sweep stamina cost overflow")?;
        let now = now_unix_seconds();
        let today = business_day(now, master.daily_change_hour());
        self.update_result(|player| {
            player.recover_stamina(now);
            let stage_id = level_id_to_stage(level_id);
            let cleared = player
                .levels
                .get(&level_id)
                .is_some_and(|level| level.clear_count > 0 || level.stars > 0);
            if !cleared {
                return Err("level not cleared".into());
            }
            let balance = player
                .item_count(cost.0)
                .checked_sub(total_cost)
                .ok_or("insufficient stamina")?;
            let level = player.levels.entry(level_id).or_default();
            if level.sweep_day != today {
                level.sweep_day = today;
                level.sweep_day_count = 0;
            }
            let next_sweep = level
                .sweep_day_count
                .checked_add(count)
                .ok_or("sweep count overflow")?;
            if max_sweep > 0 && next_sweep > max_sweep {
                return Err("daily sweep limit reached".into());
            }
            level.sweep_day_count = next_sweep;
            level.clear_count = level
                .clear_count
                .checked_add(count)
                .ok_or("level clear count overflow")?;
            player.set_item_count(cost.0, balance);
            if let Some(stage) = stage_id {
                player.stages.insert(stage.into(), StageState::Completed);
            }
            if let Some(master_level) = &master_level {
                for (item_id, item_count) in crate::master_data::MasterData::global()
                    .resolve_rewards(&master_level.normal_reward_id)
                {
                    let total_gain = item_count.saturating_mul(count);
                    player.grant_unit_reward(item_id, total_gain)?;
                }
            }
            Ok(())
        })?;
        Ok(self
            .build_game_login_snapshot("")?
            .frames
            .into_iter()
            .filter(|(id, _)| matches!(*id, 11 | 12 | 13 | 18))
            .collect())
    }

    pub fn cedar_level_star_reward(&self, level_id: u32, star: u32) -> DbResult<bool> {
        let rewards = crate::master_data::MasterData::global().level_star_rewards(level_id, star);
        self.update_result(|player| {
            let level = player
                .levels
                .get_mut(&level_id)
                .ok_or("level not cleared")?;
            if star == 0 || level.stars < star {
                return Err("star requirement not met".into());
            }
            if !level.claimed_star_rewards.insert(star) {
                return Ok(false);
            }
            for (item_id, count) in &rewards {
                player.grant_unit_reward(*item_id, *count)?;
            }
            Ok(true)
        })
    }

    pub fn cedar_group_reward(&self, group_id: u32, star: u32) -> DbResult<bool> {
        let master = crate::master_data::MasterData::global();
        let group = master
            .level_group(group_id)
            .ok_or("level group not found")?
            .clone();
        self.update_result(|player| {
            let previous = player
                .group_rewards
                .get(&group_id)
                .copied()
                .unwrap_or_default();
            if star <= previous {
                return Ok(false);
            }
            let total_stars: u32 = player
                .levels
                .iter()
                .filter(|(lvl_id, _)| {
                    master
                        .level(**lvl_id)
                        .is_some_and(|l| l.level_group_id == group_id)
                })
                .map(|(_, l)| l.stars)
                .sum();
            if total_stars < star {
                return Err("group star requirement not met".into());
            }
            for (idx, &threshold) in group.star_list.iter().enumerate() {
                if threshold > previous
                    && threshold <= star
                    && let Some(&reward_id) = group.rewards.get(idx)
                {
                    for (item_id, count) in master.resolve_rewards(&[reward_id]) {
                        player.grant_unit_reward(item_id, count)?;
                    }
                }
            }
            player.group_rewards.insert(group_id, star);
            Ok(true)
        })
    }

    pub fn cedar_check_character(&self, character_id: u32) -> DbResult<()> {
        self.update_result(|player| {
            let character = player
                .characters
                .get_mut(&character_id)
                .ok_or("character not found")?;
            character.is_check = 1;
            Ok(())
        })
    }

    pub fn cedar_check_item(&self, item_id: u32) -> DbResult<()> {
        self.update(|player| {
            player.checked_items.insert(item_id);
        })
    }

    pub fn cedar_character_collect_reward(&self, faction: u32) -> DbResult<Vec<(u32, u32)>> {
        self.update_result(|player| {
            let key = 10_000 + faction;
            if player.logic_vars.contains_key(&key) {
                return Err("character collect reward already claimed".into());
            }
            player.logic_vars.insert(key, 1);
            let rewards = vec![(2, 50)];
            for &(id, count) in &rewards {
                player.grant_unit_reward(id, count)?;
            }
            Ok(rewards)
        })
    }

    pub fn cedar_claim_battle_pass_reward(&self) -> DbResult<Vec<(u32, u32)>> {
        let master = crate::master_data::MasterData::global();
        self.update_result(|player| {
            let mut granted = Vec::new();
            for lvl in 1..=player.battle_pass_level {
                if let Some(def) = master.battle_pass_reward(40001, lvl) {
                    if player.battle_pass_claimed_free.insert(lvl) {
                        for r in &def.basic_reward {
                            player.grant_unit_reward(r.id, r.count)?;
                            granted.push((r.id, r.count));
                        }
                    }
                    if player.battle_pass_is_advanced && player.battle_pass_claimed_paid.insert(lvl)
                    {
                        for r in &def.advanced_reward {
                            player.grant_unit_reward(r.id, r.count)?;
                            granted.push((r.id, r.count));
                        }
                    }
                }
            }
            Ok(granted)
        })
    }

    pub fn cedar_buy_battle_pass_level(&self, levels: u32) -> DbResult<u32> {
        let levels = levels.max(1);
        let master = crate::master_data::MasterData::global();
        let max_level = master
            .battle_pass(40001)
            .map(|bp| bp.max_level)
            .unwrap_or(70);
        let (price_id, unit_price) = master.battle_pass_level_purchase_price();
        self.update_result(|player| {
            if player.battle_pass_level >= max_level {
                return Err("battle pass already at max level".into());
            }
            let actual_levels = levels.min(max_level - player.battle_pass_level);
            let cost = unit_price.saturating_mul(actual_levels);
            let balance = player
                .item_count(price_id)
                .checked_sub(cost)
                .ok_or("insufficient diamonds")?;
            player.set_item_count(price_id, balance);
            player.battle_pass_level = player
                .battle_pass_level
                .saturating_add(actual_levels)
                .min(max_level);
            Ok(player.battle_pass_level)
        })
    }

    pub fn cedar_exit_training_level(
        &self,
        training_id: u32,
        is_success: bool,
    ) -> DbResult<Vec<(u32, u32)>> {
        let master = crate::master_data::MasterData::global();
        self.update_result(|player| {
            if !is_success {
                return Ok(Vec::new());
            }
            let first = player.training_cleared.insert(training_id);
            if !first {
                return Ok(Vec::new());
            }
            let mut reward_ids = Vec::new();
            if let Some(training) = master.training_level(training_id) {
                reward_ids.extend_from_slice(&training.special_reward_id);
                if let Some(lvl) = master.level(training.level_id) {
                    reward_ids.extend_from_slice(&lvl.first_reward_id);
                }
            } else if let Some(lvl) = master.level(training_id) {
                reward_ids.extend_from_slice(&lvl.first_reward_id);
            }
            let rewards = master.resolve_rewards(&reward_ids);
            for &(id, count) in &rewards {
                player.grant_unit_reward(id, count)?;
            }
            Ok(rewards)
        })
    }

    pub fn cedar_vehicle_dev(&self, vehicle_id: u32, component_id: u32) -> DbResult<()> {
        self.cedar_vehicle_dev_batch(vehicle_id, &[component_id])
    }

    pub fn cedar_vehicle_dev_batch(&self, vehicle_id: u32, component_ids: &[u32]) -> DbResult<()> {
        let master = crate::master_data::MasterData::global();
        self.update_result(|player| {
            if !player.vehicles.contains_key(&vehicle_id) {
                return Err("vehicle not found".into());
            }
            for &component_id in component_ids {
                if let Some(comp) = master.vehicle_component(component_id) {
                    if comp.vehicle_id != 0 && comp.vehicle_id != vehicle_id {
                        return Err("component does not belong to vehicle".into());
                    }
                    for cost in &comp.upgrade_cost {
                        let balance = player
                            .item_count(cost.id)
                            .checked_sub(cost.count)
                            .ok_or("insufficient vehicle component cost")?;
                        player.set_item_count(cost.id, balance);
                    }
                }
                player
                    .vehicle_components
                    .entry(vehicle_id)
                    .or_default()
                    .insert(component_id);
                if let Some(vehicle) = player.vehicles.get_mut(&vehicle_id) {
                    let slot = master
                        .vehicle_component(component_id)
                        .map(|c| c.component_type.saturating_sub(1) as usize)
                        .unwrap_or(0)
                        .min(3);
                    vehicle.components[slot] = component_id;
                }
            }
            Ok(())
        })
    }

    pub fn cedar_vehicle_buy_paint(&self, vehicle_id: u32, paint_id: u32) -> DbResult<()> {
        let master = crate::master_data::MasterData::global();
        let paint = master.vehicle_paint(paint_id);
        self.update_result(|player| {
            if !player.vehicles.contains_key(&vehicle_id) {
                return Err("vehicle not found".into());
            }
            if let Some(paint) = paint {
                if paint.host_vehicle != 0 && paint.host_vehicle != vehicle_id {
                    return Err("paint does not belong to vehicle".into());
                }
                for cost in &paint.paint_cost {
                    let balance = player
                        .item_count(cost.id)
                        .checked_sub(cost.count)
                        .ok_or("insufficient paint cost")?;
                    player.set_item_count(cost.id, balance);
                }
            }
            if let Some(vehicle) = player.vehicles.get_mut(&vehicle_id)
                && !vehicle.paint_set.contains(&paint_id)
            {
                vehicle.paint_set.push(paint_id);
            }
            Ok(())
        })
    }

    pub fn cedar_vehicle_set_paint(&self, vehicle_id: u32, paint_ids: &[u32]) -> DbResult<()> {
        self.update_result(|player| {
            let vehicle = player
                .vehicles
                .get_mut(&vehicle_id)
                .ok_or("vehicle not found")?;
            vehicle.paint_set = paint_ids.to_vec();
            Ok(())
        })
    }

    pub fn cedar_exchange_item(
        &self,
        costs: &[(u32, u32)],
        rewards: &[(u32, u32)],
    ) -> DbResult<()> {
        self.apply_item_exchange(costs, rewards)
    }

    pub fn cedar_disassemble_item(
        &self,
        costs: &[(u32, u32)],
        rewards: &[(u32, u32)],
    ) -> DbResult<()> {
        self.apply_item_exchange(costs, rewards)
    }

    pub fn cedar_patio_exchange(
        &self,
        costs: &[(u32, u32)],
        rewards: &[(u32, u32)],
    ) -> DbResult<()> {
        self.apply_item_exchange(costs, rewards)
    }

    fn apply_item_exchange(&self, costs: &[(u32, u32)], rewards: &[(u32, u32)]) -> DbResult<()> {
        self.update_result(|player| {
            for (id, count) in costs {
                let balance = player
                    .item_count(*id)
                    .checked_sub(*count)
                    .ok_or("insufficient item count")?;
                player.set_item_count(*id, balance);
            }
            for (id, count) in rewards {
                player.grant_unit_reward(*id, *count)?;
            }
            Ok(())
        })
    }

    pub fn cedar_get_shop_list(&self) -> DbResult<BTreeMap<u32, u32>> {
        Ok(self.read()?.purchased_shop_counts)
    }

    pub fn cedar_get_shop_content(&self, _shop_id: u32) -> DbResult<BTreeMap<u32, u32>> {
        self.cedar_get_shop_list()
    }

    pub fn cedar_refresh_shop(&self, shop_id: u32) -> DbResult<u32> {
        let master = crate::master_data::MasterData::global();
        let shop = master.shop(shop_id);
        let good_ids: Vec<u32> = master.shop_goods(shop_id).iter().map(|g| g.id).collect();
        self.update_result(|player| {
            let current = player
                .shop_refresh_counts
                .get(&shop_id)
                .copied()
                .unwrap_or(0);
            if let Some(shop) = shop {
                if shop.hand_refresh == 0 {
                    return Err("shop cannot be manually refreshed".into());
                }
                if !shop.shop_refresh_cost_list.is_empty() && shop.shop_refresh_item_id > 0 {
                    let cost = shop
                        .shop_refresh_cost_list
                        .get(current as usize)
                        .copied()
                        .or_else(|| shop.shop_refresh_cost_list.last().copied())
                        .unwrap_or(0);
                    if cost > 0 {
                        let balance = player
                            .item_count(shop.shop_refresh_item_id)
                            .checked_sub(cost)
                            .ok_or("insufficient shop refresh currency")?;
                        player.set_item_count(shop.shop_refresh_item_id, balance);
                    }
                }
            }
            for good_id in &good_ids {
                player.purchased_shop_counts.remove(good_id);
            }
            let next = current.saturating_add(1);
            player.shop_refresh_counts.insert(shop_id, next);
            Ok(next)
        })
    }

    pub fn cedar_raffle_log(&self, page: u32, gacha_id: u32) -> DbResult<Vec<RaffleLogRecord>> {
        let start = (page as usize).saturating_mul(20);
        Ok(self
            .read()?
            .raffle_logs
            .into_iter()
            .filter(|entry| gacha_id == 0 || entry.gacha_id == gacha_id)
            .skip(start)
            .take(20)
            .collect())
    }

    pub fn cedar_claim_task(&self, task_id: u32) -> DbResult<bool> {
        let reward_ids = crate::master_data::MasterData::global()
            .task(task_id)
            .map(|task| task.reward_id.clone())
            .unwrap_or_default();
        let rewards = crate::master_data::MasterData::global().resolve_rewards(&reward_ids);
        self.update_result(|player| {
            player.sync_task_statuses();
            let status = player.tasks.entry(task_id).or_default();
            if *status != crate::cedar_proto::task_status::DONE {
                return Ok(false);
            }
            *status = crate::cedar_proto::task_status::TSCLAIMED;
            for (item_id, count) in &rewards {
                player.grant_unit_reward(*item_id, *count)?;
            }
            Ok(true)
        })
    }

    pub fn cedar_claim_all_tasks(&self) -> DbResult<u32> {
        self.cedar_claim_all_tasks_filtered(0, &[])
    }

    pub fn cedar_claim_all_tasks_filtered(
        &self,
        task_type: u32,
        task_types: &[u32],
    ) -> DbResult<u32> {
        let master = crate::master_data::MasterData::global();
        self.update_result(|player| {
            player.sync_task_statuses();
            let task_ids = player
                .tasks
                .iter()
                .filter_map(|(id, status)| {
                    if *status != crate::cedar_proto::task_status::DONE {
                        return None;
                    }
                    if task_type == 0 && task_types.is_empty() {
                        return Some(*id);
                    }
                    let func_type = master.task(*id).map(|t| t.function_type).unwrap_or(0);
                    let matches = (task_type != 0 && func_type == task_type)
                        || task_types.contains(&func_type);
                    matches.then_some(*id)
                })
                .collect::<Vec<_>>();
            for id in &task_ids {
                player
                    .tasks
                    .insert(*id, crate::cedar_proto::task_status::TSCLAIMED);
                let reward_ids = master
                    .task(*id)
                    .map(|task| task.reward_id.clone())
                    .unwrap_or_default();
                for (item_id, count) in master.resolve_rewards(&reward_ids) {
                    player.grant_unit_reward(item_id, count)?;
                }
            }
            Ok(task_ids.len() as u32)
        })
    }

    pub fn cedar_post_task(&self, task_id: i32) -> DbResult<()> {
        let id = u32::try_from(task_id).map_err(|_| "task id must be nonnegative")?;
        self.update(|player| {
            player
                .tasks
                .entry(id)
                .or_insert(crate::cedar_proto::task_status::NEW_TASK);
            player.sync_task_statuses();
        })
    }

    pub fn cedar_task_event_count(&self, event_id: u32, count: u32) -> DbResult<u32> {
        self.update_result(|player| {
            let total = player
                .task_event_counts
                .get(&event_id)
                .copied()
                .unwrap_or_default()
                .checked_add(count)
                .ok_or("task event count overflow")?;
            player.task_event_counts.insert(event_id, total);
            player.sync_task_statuses();
            Ok(total)
        })
    }

    pub fn cedar_sign_in(&self) -> DbResult<u32> {
        let today = now_unix_seconds() / 86_400;
        self.update_result(|player| {
            if player.last_sign_day == today {
                return Err("already signed in today".into());
            }
            player.last_sign_day = today;
            let days = player.logic_vars.entry(208).or_insert(0);
            *days = days.saturating_add(1);
            let sign_count = player
                .logic_vars
                .entry(crate::cedar_proto::logic_id::SIGN_COUNT)
                .or_default();
            *sign_count = sign_count.saturating_add(1);
            let count = *sign_count;
            let rewards = crate::master_data::MasterData::global()
                .sign_in_rewards(count.saturating_sub(1) as usize);
            for (item_id, amount) in rewards {
                player.grant_unit_reward(item_id, amount)?;
            }
            Ok(count)
        })
    }

    pub fn cedar_collect_music_box(&self, id: u32, is_collect: bool) -> DbResult<bool> {
        self.update(|player| {
            if is_collect {
                player.collected_music.insert(id)
            } else {
                player.collected_music.remove(&id)
            }
        })
    }

    pub fn cedar_gift_code(&self, code: &str) -> DbResult<Vec<(u32, u32)>> {
        if code.trim().is_empty() {
            return Err("gift code is empty".into());
        }
        self.update_result(|player| {
            if !player.redeemed_gift_codes.insert(code.to_owned()) {
                return Err("gift code already redeemed".into());
            }
            let rewards = vec![(2, 100), (1, 10_000)];
            for &(id, count) in &rewards {
                player.grant_unit_reward(id, count)?;
            }
            Ok(rewards)
        })
    }

    pub fn cedar_buy_album(&self, id: u32) -> DbResult<bool> {
        let master = crate::master_data::MasterData::global();
        let album = master.music_album(id);
        self.update_result(|player| {
            if !player.bought_albums.insert(id) {
                return Ok(false);
            }
            if let Some(album) = album {
                for cost in &album.cost_items {
                    let balance = player
                        .item_count(cost.id)
                        .checked_sub(cost.count)
                        .ok_or("insufficient album currency")?;
                    player.set_item_count(cost.id, balance);
                }
                if album.item_id > 0 {
                    player.grant_unit_reward(album.item_id, 1)?;
                }
            }
            Ok(true)
        })
    }

    pub fn cedar_exchange_energy(&self, count: u32) -> DbResult<(u32, u32)> {
        let count = count.max(1);
        let master = crate::master_data::MasterData::global();
        let now = now_unix_seconds();
        let day = business_day(now, master.daily_change_hour());
        let daily_limit = master.global_config.energy_daily_purchase_limit.max(5);
        self.update_result(|player| {
            player.recover_stamina(now);
            if player.energy_purchase_day != day {
                player.energy_purchase_day = day;
                player.energy_purchase_count = 0;
            }
            let next_count = player
                .energy_purchase_count
                .checked_add(count)
                .ok_or("energy purchase overflow")?;
            if next_count > daily_limit {
                return Err("daily energy purchase limit reached".into());
            }
            let mut total_energy = 0u32;
            for step in (player.energy_purchase_count + 1)..=next_count {
                let def = master
                    .energy_purchase(step)
                    .ok_or("energy purchase config not found")?;
                let balance = player
                    .item_count(def.purchase_item)
                    .checked_sub(def.price)
                    .ok_or("insufficient currency for energy purchase")?;
                player.set_item_count(def.purchase_item, balance);
                total_energy = total_energy.saturating_add(def.energy_point_get);
            }
            let energy_id = master.global_config.energy_point_id.max(4);
            player.grant_unit_reward(energy_id, total_energy)?;
            player.energy_purchase_count = next_count;
            Ok((next_count, total_energy))
        })
    }

    pub fn cedar_create_training_team(
        &self,
        commander: u32,
        member_ids: Vec<u32>,
        player_skills: Vec<u32>,
    ) -> DbResult<()> {
        self.update(|player| {
            player.training_team = Some(CedarTeamRecord {
                name: "Training".to_owned(),
                icon: 0,
                commander_id: commander,
                member_ids,
                player_skills,
                vehicle_id: None,
            });
        })
    }

    pub fn cedar_set_pvp_team(
        &self,
        commander: u32,
        unit_ids: Vec<u32>,
        player_skills: Vec<u32>,
    ) -> DbResult<()> {
        self.update(|player| {
            player.pvp_commander_id = commander;
            player.pvp_attack_team = unit_ids.clone();
            player.pvp_defence_team = unit_ids.clone();
            player.pvp_player_skills = player_skills.clone();
            player.pvp_team_data = Some(CedarTeamRecord {
                name: "PvP".to_owned(),
                icon: 0,
                commander_id: commander,
                member_ids: unit_ids,
                player_skills,
                vehicle_id: None,
            });
        })
    }

    pub fn cedar_record_pvp_result(&self, rival_id: u32, is_win: bool) -> DbResult<(u32, i32)> {
        let now = now_unix_seconds();
        self.update(|player| {
            let delta: i32 = if is_win { 25 } else { -15 };
            if delta >= 0 {
                player.pvp_score = player.pvp_score.saturating_add(delta as u32);
            } else {
                player.pvp_score = player.pvp_score.saturating_sub(delta.unsigned_abs());
            }
            player.pvp_records.push(PvpFightRecordData {
                actor_id: rival_id,
                nickname: format!("Rival_{rival_id}"),
                head_icon: 10_000_101,
                level: player.level,
                win: u32::from(is_win),
                score_change: delta,
                time: now,
                medal_gold: 0,
                medal_silver: 0,
                medal_copper: 0,
                self_fight_power: 1000,
                rank_change: if is_win { 1 } else { -1 },
                is_attack: 1,
            });
            (player.pvp_score, delta)
        })
    }

    pub fn cedar_get_pvp_records(&self) -> DbResult<Vec<PvpFightRecordData>> {
        Ok(self.read()?.pvp_records)
    }

    pub fn cedar_pvp_info(&self) -> DbResult<u32> {
        Ok(self.read()?.pvp_score)
    }

    pub fn cedar_set_pvp_score(&self, score: u32) -> DbResult<()> {
        self.update(|player| {
            player.pvp_score = score;
        })
    }

    pub fn cedar_set_pvp_attack_team(&self, ids: &[u32]) -> DbResult<()> {
        self.update(|player| {
            player.pvp_attack_team = ids.to_vec();
        })
    }

    pub fn cedar_set_pvp_defence_team(&self, ids: &[u32]) -> DbResult<()> {
        self.update(|player| {
            player.pvp_defence_team = ids.to_vec();
        })
    }

    pub fn cedar_dispatch_start(
        &self,
        id: u32,
        character_ids: &[u32],
        duration_secs: u32,
    ) -> DbResult<()> {
        let master_duration = crate::master_data::MasterData::global()
            .dispatch(id)
            .map(|d| d.dispatch_time)
            .filter(|&t| t > 0)
            .unwrap_or(duration_secs);
        self.update_result(|player| {
            let existing = player.dispatches.get(&id);
            if existing.is_some_and(|dispatch| {
                dispatch.status == crate::cedar_proto::dispatch_status::DSTATUS_RUNING
            }) {
                return Err("dispatch already running".into());
            }
            let preserved_chars = if character_ids.is_empty() {
                existing
                    .map(|d| d.character_ids.clone())
                    .unwrap_or_default()
            } else {
                character_ids.to_vec()
            };
            let first_claimed = existing.is_some_and(|d| d.first_claimed);
            player.dispatches.insert(
                id,
                DispatchRecord {
                    status: crate::cedar_proto::dispatch_status::DSTATUS_RUNING,
                    character_ids: preserved_chars,
                    finish_time: u64::from(now_unix_seconds())
                        .saturating_add(u64::from(master_duration)),
                    first_claimed,
                },
            );
            Ok(())
        })
    }

    pub fn cedar_dispatch_cancel(&self, id: u32) -> DbResult<bool> {
        self.update(|player| player.dispatches.remove(&id).is_some())
    }

    pub fn cedar_dispatch_claim(&self, id: u32) -> DbResult<bool> {
        self.cedar_dispatch_claim_rewards(id).map(|_| true)
    }

    pub fn cedar_dispatch_claim_rewards(&self, id: u32) -> DbResult<Vec<(u32, u32)>> {
        let dispatch_def = crate::master_data::MasterData::global()
            .dispatch(id)
            .cloned();
        self.update_result(|player| {
            let dispatch = player.dispatches.get_mut(&id).ok_or("dispatch not found")?;
            if dispatch.status != crate::cedar_proto::dispatch_status::DSTATUS_RUNING
                && dispatch.status != crate::cedar_proto::dispatch_status::DSTATUS_FINISH
            {
                return Err("dispatch is not running".into());
            }
            if dispatch.finish_time > u64::from(now_unix_seconds()) {
                return Err("dispatch is not finished".into());
            }
            let is_first = !dispatch.first_claimed;
            dispatch.status = crate::cedar_proto::dispatch_status::DSTATUS_CLAIM;
            dispatch.first_claimed = true;
            let mut granted = Vec::new();
            if let Some(def) = &dispatch_def {
                let mut reward_ids = Vec::new();
                if is_first {
                    reward_ids.extend_from_slice(&def.first_reward_id);
                }
                reward_ids.extend_from_slice(&def.normal_reward_id);
                reward_ids.extend_from_slice(&def.reward_id);
                for (item_id, count) in
                    crate::master_data::MasterData::global().resolve_rewards(&reward_ids)
                {
                    player.grant_unit_reward(item_id, count)?;
                    granted.push((item_id, count));
                }
            }
            Ok(granted)
        })
    }

    pub fn cedar_dispatch_accelerate(&self, id: u32, seconds: u32) -> DbResult<u64> {
        self.update_result(|player| {
            let dispatch = player.dispatches.get_mut(&id).ok_or("dispatch not found")?;
            dispatch.finish_time = dispatch.finish_time.saturating_sub(u64::from(seconds));
            if dispatch.finish_time <= u64::from(now_unix_seconds()) {
                dispatch.status = crate::cedar_proto::dispatch_status::DSTATUS_FINISH;
            }
            Ok(dispatch.finish_time)
        })
    }

    pub fn cedar_dispatch_create_team(
        &self,
        req: &crate::cedar_proto::messages::CltGCreateDispatchTeam,
    ) -> DbResult<Vec<(u16, Vec<u8>)>> {
        self.update_result(|player| {
            for team in &req.teams {
                let id = req
                    .region_id
                    .checked_add(team.index)
                    .ok_or("dispatch team id overflow")?;
                let first_claimed = player.dispatches.get(&id).is_some_and(|d| d.first_claimed);
                player.dispatches.insert(
                    id,
                    DispatchRecord {
                        status: crate::cedar_proto::dispatch_status::DSTATUS_NONE,
                        character_ids: team.unit_ids.clone(),
                        finish_time: 0,
                        first_claimed,
                    },
                );
            }
            Ok(())
        })?;
        Ok(self
            .build_game_login_snapshot("")?
            .frames
            .into_iter()
            .filter(|(id, _)| *id == crate::cedar_proto::msg_id::G_CLT_ACTOR_DISPATCH)
            .collect())
    }

    pub fn cedar_use_items(
        &self,
        req: &crate::cedar_proto::messages::CltGUseItems,
    ) -> DbResult<Vec<(u32, u32)>> {
        if req.ids.len() != req.counts.len() {
            return Err("item ids and counts differ in length".into());
        }
        let pairs: Vec<_> = req
            .ids
            .iter()
            .copied()
            .zip(req.counts.iter().copied())
            .map(|(id, count)| (id, count, 0))
            .collect();
        self.cedar_use_item_batch(&pairs)
    }

    pub fn cedar_vehicle_upgrade(
        &self,
        req: &crate::cedar_proto::messages::CltGVehicleUpgrade,
    ) -> DbResult<()> {
        if req.upgrade_type.len() != req.upgrade_count.len() {
            return Err("vehicle upgrade types and counts differ in length".into());
        }
        self.update_result(|player| {
            let vehicle = player
                .vehicles
                .get_mut(&req.vehicle_id)
                .ok_or("vehicle not found")?;
            for (component_index, amount) in req.upgrade_type.iter().zip(&req.upgrade_count) {
                let component = vehicle
                    .components
                    .get_mut(*component_index as usize)
                    .ok_or("vehicle component index out of range")?;
                *component = component
                    .checked_add(*amount)
                    .ok_or("vehicle component overflow")?;
            }
            Ok(())
        })
    }

    pub fn cedar_player_updates(&self) -> DbResult<Vec<u8>> {
        let player = self.read()?;
        let mut frames = Vec::new();
        crate::cedar_wire::append_player_updates(
            &mut frames,
            &player.display_name,
            player.training_materials_e,
            player.team.as_ref(),
        )?;
        Ok(frames)
    }

    pub(crate) fn profile(&self) -> DbResult<Profile> {
        Ok(self.read()?.profile())
    }

    pub(crate) fn profile_json(&self) -> DbResult<serde_json::Value> {
        let profile = self.profile()?;
        let unit_affinity = self.read()?.unit_affinity;
        Ok(serde_json::json!({
            "player_id": profile.player_id,
            "display_name": profile.display_name,
            "training_materials_e": profile.training_materials_e,
            "unit_affinity": unit_affinity,
        }))
    }

    pub(crate) fn update_profile(&self, display_name: String) -> DbResult<Profile> {
        self.update(|player| {
            player.display_name = display_name;
            player.set_nick_time = now_unix_seconds();
            Profile {
                player_id: LOCAL.into(),
                display_name: player.display_name.clone(),
                training_materials_e: player.training_materials_e,
            }
        })
    }

    pub(crate) fn team(&self) -> DbResult<Option<Team>> {
        let player = self.read()?;
        if let Some(team) = player.team {
            return Ok(Some(team));
        }
        Ok(player.teams.get(&0).map(Team::from))
    }

    pub(crate) fn save_team(&self, team: Team) -> DbResult<Team> {
        self.update(|player| {
            let mut record = CedarTeamRecord::from(&team);
            if let Some(existing) = player.teams.get(&0) {
                record.icon = existing.icon;
                record.player_skills = existing.player_skills.clone();
            }
            player.teams.insert(0, record);
            player.team = Some(team.clone());
            team
        })
    }

    pub(crate) fn progress(&self) -> DbResult<ProgressList> {
        let stages = self
            .read()?
            .stages
            .into_iter()
            .map(|(stage_id, state)| StageProgress { stage_id, state })
            .collect();
        Ok(ProgressList { stages })
    }

    pub(crate) fn update_progress(
        &self,
        stage_id: String,
        state: StageState,
    ) -> DbResult<StageProgress> {
        self.update(|player| {
            let was_completed = player.stages.get(&stage_id) == Some(&StageState::Completed);
            let state = if was_completed {
                StageState::Completed
            } else {
                state
            };
            if state == StageState::Completed && !was_completed {
                player.pending_rewards.insert(stage_id.clone());
            }
            player.stages.insert(stage_id.clone(), state);
            if state == StageState::Completed
                && let Some(level_id) = stage_to_level_id(&stage_id)
            {
                let entry = player.levels.entry(level_id).or_default();
                entry.stars = entry.stars.max(1);
            }
            StageProgress { stage_id, state }
        })
    }

    pub(crate) fn complete_mission(
        &self,
        stage_id: String,
        mission: CompleteMission,
    ) -> DbResult<MissionCompletion> {
        let tx = self.0.begin_write()?;
        let completion = {
            let mut table = tx.open_table(PLAYER_STATE)?;
            let mut player = load(&table)?;
            let already_completed = player.stages.get(&stage_id) == Some(&StageState::Completed);
            let rewardable = stage_to_level_id(&stage_id).is_some();
            let should_award =
                rewardable && (!already_completed || player.pending_rewards.contains(&stage_id));

            if should_award {
                player.training_materials_e = player
                    .training_materials_e
                    .checked_add(1920)
                    .ok_or("training materials overflow")?;
                player.items.insert(3, player.training_materials_e);
                player.apply_actor_exp(40);
                let mut participants = BTreeSet::new();
                for unit in mission.units {
                    if !participants.insert(unit.clone()) {
                        continue;
                    }
                    let affinity = player.unit_affinity.entry(unit.clone()).or_default();
                    *affinity = affinity.checked_add(40).ok_or("unit affinity overflow")?;
                    if let Some(character_id) = unit
                        .strip_prefix("character:")
                        .and_then(|id| id.parse::<u32>().ok())
                        .or_else(|| unit.parse::<u32>().ok())
                        && let Some(character) = player.characters.get_mut(&character_id)
                    {
                        character.likely_exp = character
                            .likely_exp
                            .checked_add(40)
                            .ok_or("character likely experience overflow")?;
                    }
                }
                player.pending_rewards.remove(&stage_id);
            } else if !rewardable {
                player.pending_rewards.insert(stage_id.clone());
            }

            player
                .stages
                .insert(stage_id.clone(), StageState::Completed);
            if let Some(level_id) = stage_to_level_id(&stage_id) {
                let level = player.levels.entry(level_id).or_default();
                if should_award {
                    level.clear_count = level.clear_count.saturating_add(1);
                }
                level.stars = level.stars.max(1);
                if level.best_star_index.is_empty() {
                    level.best_star_index.push(1);
                }
            }
            player.sync_cedar_state();
            let result = MissionCompletion {
                progress: StageProgress {
                    stage_id: stage_id.clone(),
                    state: StageState::Completed,
                },
                training_materials_e: player.training_materials_e,
                unit_affinity: player.unit_affinity.clone(),
                rewards_pending: player.pending_rewards.contains(&stage_id),
            };
            table.insert(LOCAL, serde_json::to_vec(&player)?.as_slice())?;
            result
        };
        tx.commit()?;
        Ok(completion)
    }

    fn read(&self) -> DbResult<PlayerState> {
        let table = self.0.begin_read()?.open_table(PLAYER_STATE)?;
        load(&table)
    }

    fn update<T>(&self, change: impl FnOnce(&mut PlayerState) -> T) -> DbResult<T> {
        let tx = self.0.begin_write()?;
        let result = {
            let mut table = tx.open_table(PLAYER_STATE)?;
            let mut player = load(&table)?;
            let result = change(&mut player);
            player.sync_cedar_state();
            table.insert(LOCAL, serde_json::to_vec(&player)?.as_slice())?;
            result
        };
        tx.commit()?;
        Ok(result)
    }

    fn update_result<T>(
        &self,
        change: impl FnOnce(&mut PlayerState) -> DbResult<T>,
    ) -> DbResult<T> {
        let tx = self.0.begin_write()?;
        let result = {
            let mut table = tx.open_table(PLAYER_STATE)?;
            let mut player = load(&table)?;
            let result = change(&mut player)?;
            player.sync_cedar_state();
            table.insert(LOCAL, serde_json::to_vec(&player)?.as_slice())?;
            result
        };
        tx.commit()?;
        Ok(result)
    }
}

fn load(table: &impl ReadableTable<&'static str, &'static [u8]>) -> DbResult<PlayerState> {
    let record = table.get(LOCAL)?.ok_or("local player state missing")?;
    let mut player: PlayerState = serde_json::from_slice(record.value())?;
    player.sync_cedar_state();
    Ok(player)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_state_loads_with_cedar_defaults() {
        let player: PlayerState = serde_json::from_str(
            r#"{"display_name":"Guest","stages":{},"pending_rewards":[],"training_materials_e":0,"unit_affinity":{},"team":null}"#,
        )
        .unwrap();

        assert_eq!(player.account_id, LOCAL);
        assert_eq!(player.actor_id, 1_115_694_581);
        assert_eq!(player.level, 1);
        assert_eq!(player.item_count(3), 0);
        assert_eq!(player.items.get(&1), Some(&5000));
        assert!(player.sdk_treats_legacy_completed_missions_as_already_paid);
    }

    #[test]
    fn seeded_cedar_state_has_starter_characters_and_vehicle() {
        let player = PlayerState::default();

        assert_eq!(player.items.get(&4), Some(&250));
        assert_eq!(player.characters.len(), 6);
        assert_eq!(player.characters[&100001].likely_level, 1);
        assert_eq!(player.vehicles[&300008].components, [0; 4]);
        assert!(player.unlocked_avatars.contains(&10_000_000));
        assert_eq!(player.pvp_score, 1000);
    }

    #[test]
    fn open_seeds_guest_and_login_snapshot_contains_required_frames() {
        let path = std::env::temp_dir().join(format!(
            "blayt-login-{}-{}.redb",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let db = GameDb::open(&path).unwrap();
            assert_eq!(db.profile().unwrap().display_name, "Guest");
            assert!(db.progress().unwrap().stages.is_empty());
            assert!(db.team().unwrap().is_none());
            assert_eq!(db.read().unwrap().items[&3], 0);
            let key = db
                .record_gate_login("local", 1, "127.0.0.1", "login-key")
                .unwrap();
            assert_eq!(key, "login-key");
            let snapshot = db.build_game_login_snapshot(&key).unwrap();
            let ids: Vec<_> = snapshot.frames.iter().map(|(id, _)| *id).collect();
            assert_eq!(
                ids,
                vec![
                    121, 11, 12, 13, 88, 44, 21, 26, 15, 51, 18, 57, 147, 152, 185, 16, 171, 164,
                    36, 9, 187, 188, 31
                ]
            );
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn cedar_team_creation_preserves_extended_fields_and_http_slot_zero() {
        let path = std::env::temp_dir().join(format!(
            "blayt-team-create-{}-{}.redb",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let db = GameDb::open(&path).unwrap();
            let req = crate::cedar_proto::messages::CltGCreateTeam {
                index: 0,
                name: "cedar team".into(),
                icon: 123,
                commander: 100001,
                unit_ids: vec![100001, 100002, 100003, 100004],
                player_skills: vec![911],
                page: 0,
            };
            let delta = db.cedar_create_team(&req).unwrap();
            let player = db.read().unwrap();
            assert_eq!(player.team.as_ref().unwrap().name, "cedar team");
            assert_eq!(player.teams[&0].icon, 123);
            assert_eq!(player.teams[&0].player_skills, vec![911]);
            assert!(delta.iter().any(|(id, _)| *id == 26));
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn http_team_profile_and_mission_state_round_trip_to_cedar_state() {
        let path = std::env::temp_dir().join(format!(
            "blayt-game-db-{}-{}.redb",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let db = GameDb::open(&path).unwrap();
            db.update_profile("Player".into()).unwrap();
            db.save_team(Team {
                name: "starter".into(),
                commander_id: 100001,
                member_ids: vec![100001, 100002, 100003, 100004],
                vehicle_id: Some(300008),
            })
            .unwrap();
            db.update_progress("0-3".into(), StageState::Completed)
                .unwrap();
            db.complete_mission(
                "0-3".into(),
                CompleteMission {
                    units: vec!["character:100001".into(), "100002".into()],
                },
            )
            .unwrap();
            let player = db.read().unwrap();
            assert_eq!(player.display_name, "Player");
            assert_eq!(player.teams[&0].member_ids.len(), 4);
            assert_eq!(player.items[&3], 1920);
            assert_eq!(player.levels[&100003].stars, 1);
            assert_eq!(player.characters[&100001].likely_exp, 40);
        }
        {
            let db = GameDb::open(&path).unwrap();
            let player = db.read().unwrap();
            assert_eq!(player.team.as_ref().unwrap().name, "starter");
            assert_eq!(player.training_materials_e, player.items[&3]);
            assert!(player.levels[&100003].clear_count >= 1);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn mail_open_claim_and_delete_are_idempotent() {
        let path = std::env::temp_dir().join(format!(
            "blayt-mail-{}-{}.redb",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let db = GameDb::open(&path).unwrap();
            db.update(|player| {
                player.mails[0].items.insert(1, 25);
            })
            .unwrap();
            db.cedar_open_mail(1).unwrap();
            db.cedar_open_mail(1).unwrap();
            db.cedar_claim_mail_items(&[1]).unwrap();
            db.cedar_claim_mail_items(&[1]).unwrap();
            assert_eq!(db.read().unwrap().item_count(1), 5025);
            assert!(db.cedar_get_mails(true).unwrap()[0].claimed);
            db.cedar_delete_mail(&[1]).unwrap();
            db.cedar_delete_mail(&[1]).unwrap();
            assert_eq!(db.cedar_get_mails(true).unwrap().len(), 1);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn shop_raffle_and_character_changes_survive_reopen() {
        use crate::cedar_proto::messages::{CltGCharacterUpgrade, CltGRaffle};
        let path = std::env::temp_dir().join(format!(
            "blayt-purchases-{}-{}.redb",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let db = GameDb::open(&path).unwrap();
            assert_eq!(
                db.cedar_shop_purchase(
                    7,
                    &crate::master_data::ShopGoodDef {
                        id: 777,
                        item_id: 777,
                        item_count: 1,
                        price_id: 1,
                        price_count: 3,
                        ..Default::default()
                    },
                    2
                )
                .unwrap(),
                2
            );
            db.cedar_raffle_with_rewards(
                &CltGRaffle {
                    id: 9,
                    count: 1,
                    ..Default::default()
                },
                &[(1, 10)],
                &[(888, 1)],
            )
            .unwrap();
            db.cedar_character_upgrade(&CltGCharacterUpgrade {
                character_id: 100001,
                upgrade_type: crate::cedar_proto::upgrade_type::UT_LEVEL,
                target_level: 4,
                skill_index: 0,
            })
            .unwrap();
        }
        {
            let db = GameDb::open(&path).unwrap();
            let player = db.read().unwrap();
            assert_eq!(player.item_count(1), 4384);
            assert_eq!(player.item_count(777), 2);
            assert_eq!(player.purchased_shop_counts[&777], 2);
            assert_eq!(player.raffle_counts[&9], 1);
            assert_eq!(player.item_count(888), 1);
            assert_eq!(player.characters[&100001].level, 4);
            assert_eq!(player.raffle_logs.len(), 1);
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn cedar_level_clear_maps_progress_and_pays_first_clear_once() {
        use crate::cedar_proto::messages::{GCltBattleResult, ProtoMessage};
        let path = std::env::temp_dir().join(format!(
            "blayt-level-{}-{}.redb",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let db = GameDb::open(&path).unwrap();
            db.save_team(Team {
                name: "starter".into(),
                commander_id: 100001,
                member_ids: vec![100001],
                vehicle_id: None,
            })
            .unwrap();
            db.update_progress("0-2".into(), StageState::Completed)
                .unwrap();
            db.cedar_enter_level(100003, 0).unwrap();
            let first = db
                .cedar_exit_level(100003, true, &[1, 1, 1], "run-1")
                .unwrap();
            db.cedar_enter_level(100003, 0).unwrap();
            db.cedar_exit_level(100003, true, &[1, 1, 1], "run-2")
                .unwrap();
            let player = db.read().unwrap();
            assert_eq!(player.stages.get("0-3"), Some(&StageState::Completed));
            assert_eq!(player.items[&3], 3840);
            assert_eq!(player.characters[&100001].likely_exp, 40);
            assert!(player.exp >= 200);
            assert!(player.level >= 3);
            assert_eq!(player.levels[&100003].clear_count, 2);
            assert!(first.iter().any(|(id, _)| *id == 23));
            let battle_payload = first
                .iter()
                .find(|(id, _)| *id == 186)
                .map(|(_, payload)| payload)
                .expect("battle result frame missing");
            let battle = GCltBattleResult::decode(battle_payload).unwrap();
            assert_eq!(battle.result, crate::cedar_proto::op_result::OK);
            assert_eq!(battle.items.len(), 1);
            assert!(battle.items[0].item_id.contains(&3));
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn audit_fixes_enforce_limits_rewards_and_state() {
        let path = std::env::temp_dir().join(format!(
            "blayt-audit-{}-{}.redb",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let db = GameDb::open(&path).unwrap();
            assert!(!db.cedar_set_purchase_age_tier(-1).unwrap());
            assert!(db.cedar_set_purchase_age_tier(2).unwrap());
            assert_eq!(db.read().unwrap().purchase_age_tier, 2);

            db.update(|player| {
                player
                    .tasks
                    .insert(101, crate::cedar_proto::task_status::NEW_TASK);
                player
                    .tasks
                    .insert(102, crate::cedar_proto::task_status::DONE);
            })
            .unwrap();
            assert!(!db.cedar_claim_task(101).unwrap());
            assert!(db.cedar_claim_task(102).unwrap());
            assert_eq!(
                db.read().unwrap().tasks[&102],
                crate::cedar_proto::task_status::TSCLAIMED
            );

            db.update(|player| {
                player.dispatches.insert(
                    101,
                    DispatchRecord {
                        status: crate::cedar_proto::dispatch_status::DSTATUS_NONE,
                        character_ids: vec![100001, 100002],
                        finish_time: 0,
                        first_claimed: false,
                    },
                );
            })
            .unwrap();
            db.cedar_dispatch_start(101, &[], 3600).unwrap();
            assert_eq!(
                db.read().unwrap().dispatches[&101].character_ids,
                vec![100001, 100002]
            );

            let mails = db.cedar_get_mails(true).unwrap();
            let mail_id = mails[0].id;
            db.cedar_delete_mail(&[mail_id]).unwrap();
            assert!(
                db.cedar_get_mails(true)
                    .unwrap()
                    .iter()
                    .any(|m| m.id == mail_id)
            );
            let mail2_id = mails[1].id;
            db.cedar_claim_mail_items(&[mail2_id]).unwrap();
            let after_mail = db.read().unwrap();
            assert!(after_mail.characters.contains_key(&100086));
            assert!(after_mail.vehicles.contains_key(&300009));

            db.cedar_enter_level(300002, 0).unwrap();
            db.cedar_exit_level(300002, true, &[0, 0, 0], "starless-1")
                .unwrap();
            let diamonds_after_first = db.read().unwrap().item_count(2);
            db.cedar_enter_level(300002, 0).unwrap();
            db.cedar_exit_level(300002, true, &[0, 0, 0], "starless-2")
                .unwrap();
            assert_eq!(db.read().unwrap().item_count(2), diamonds_after_first);

            let stamina_before = db.read().unwrap().item_count(4);
            let used = db.cedar_use_item(8, 1).unwrap();
            assert_eq!(used, vec![(4, 100)]);
            assert_eq!(db.read().unwrap().item_count(4), stamina_before + 100);

            db.cedar_dispatch_accelerate(101, 22_000).unwrap();
            assert_eq!(
                db.read().unwrap().dispatches[&101].status,
                crate::cedar_proto::dispatch_status::DSTATUS_FINISH
            );
            assert!(db.cedar_dispatch_claim(101).unwrap());

            assert!(
                db.cedar_iap_purchase("tx-once-1", &[(2, 60)], &[], Some(9030001), 1, None)
                    .unwrap()
            );
            assert!(
                db.cedar_iap_purchase("tx-once-2", &[(2, 60)], &[], Some(9030001), 1, None)
                    .is_err()
            );

            let granted_count = db.cedar_grant_all_characters_maxed().unwrap();
            assert_eq!(granted_count, 68);
            let after_max = db.read().unwrap();
            assert_eq!(after_max.characters.len(), 68);
            for c in after_max.characters.values() {
                assert_eq!(c.awake_level, 4);
                assert_eq!(c.break_level, 4);
                assert_eq!(c.level, 60);
                assert_eq!(c.likely_level, 10);
                assert_eq!(c.likely_exp, 3910);
                assert_eq!(c.skill_level, [8, 8, 8]);
            }
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn audit_phase2_and_3_fixes_hold() {
        let path = std::env::temp_dir().join(format!("blayt-audit23-{}.redb", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let db = GameDb::open(&path).unwrap();
            let master = crate::master_data::MasterData::global();
            assert!(!master.check_unlock("ActorLevel(99)", 1, &BTreeSet::new()));
            assert!(master.check_unlock(
                "ActorLevel(10)|LevelPass(100001)",
                10,
                &BTreeSet::from([100001])
            ));
            for (_, count) in master.resolve_rewards(&[9000011]) {
                assert!(count > 0);
            }

            db.cedar_grant_items(&[(2, 2000), (1, 100_000)], None)
                .unwrap();

            let bp_lvl = db.cedar_buy_battle_pass_level(2).unwrap();
            assert_eq!(bp_lvl, 3);
            assert_eq!(db.read().unwrap().item_count(2), 1800);

            db.cedar_grant_items(&[(1_220_001, 250), (1_220_002, 1)], None)
                .unwrap();
            {
                let mut p = db.read().unwrap();
                p.grant_unit_reward(1_220_001, 250).unwrap();
                p.grant_unit_reward(1_220_002, 1).unwrap();
                assert!(p.battle_pass_is_advanced);
                assert!(p.battle_pass_level >= 3);
            }

            let (_, energy_gained) = db.cedar_exchange_energy(1).unwrap();
            assert_eq!(energy_gained, 50);

            db.cedar_vehicle_set_paint(300008, &[1]).unwrap();
            assert_eq!(db.read().unwrap().vehicles[&300008].paint_set, vec![1]);

            db.cedar_set_pvp_team(100001, vec![100001, 100002], vec![911])
                .unwrap();
            let (score, delta) = db.cedar_record_pvp_result(900001, true).unwrap();
            assert_eq!(score, 1025);
            assert_eq!(delta, 25);
            assert_eq!(db.cedar_get_pvp_records().unwrap().len(), 1);

            assert!(
                db.cedar_iap_purchase_qty(
                    "tx-qty-over",
                    &[(2, 60)],
                    &[],
                    Some(9030002),
                    1,
                    None,
                    2,
                )
                .is_err()
            );

            assert!(
                db.cedar_character_upgrade(&crate::cedar_proto::messages::CltGCharacterUpgrade {
                    character_id: 100001,
                    upgrade_type: crate::cedar_proto::upgrade_type::UT_LEVEL,
                    target_level: 1,
                    skill_index: 0,
                })
                .is_err()
            );

            let (v_cnt, c_cnt, s_cnt) = db.cedar_grant_all_vehicles_weapons_and_skins().unwrap();
            assert_eq!(v_cnt, master.vehicles.len());
            assert_eq!(c_cnt, master.vehicle_components.len());
            assert_eq!(s_cnt, master.skins.len());
            let after_all = db.read().unwrap();
            assert_eq!(after_all.vehicles.len(), master.vehicles.len());
            assert_eq!(after_all.unlocked_skins.len(), master.skins.len());
            assert!(
                master
                    .skins
                    .iter()
                    .all(|s| after_all.unlocked_avatars.contains(&s.id))
            );
            assert!(
                master
                    .skins
                    .iter()
                    .all(|s| after_all.unlocked_heads.contains(&(s.id as i32)))
            );
            assert!(
                after_all.vehicles[&300056]
                    .components
                    .iter()
                    .any(|&c| c > 0)
            );
            db.cedar_use_item_with_param(10000103, 1, 0).unwrap();
            let after_skin = db.read().unwrap();
            assert_eq!(after_skin.characters[&100001].skin_id, 3);
            assert_eq!(after_skin.item_count(10000103), 1);

            let (max_rank, cleared_levels) = db.cedar_max_rank_and_clear_all_levels().unwrap();
            assert_eq!(max_rank, 60);
            assert_eq!(cleared_levels, master.levels.len());
            let after_clear = db.read().unwrap();
            assert_eq!(after_clear.level, 60);
            assert_eq!(after_clear.exp, 58070);
            assert_eq!(after_clear.levels[&100001].stars, 3);
            assert_eq!(after_clear.levels[&100001].best_star_index, vec![1, 1, 1]);
            assert!(after_clear.levels[&300002].clear_count >= 1);
            assert_eq!(after_clear.levels[&300002].stars, 0);
        }
        std::fs::remove_file(path).unwrap();
    }
}
