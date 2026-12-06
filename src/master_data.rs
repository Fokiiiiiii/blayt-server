use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

fn master_dir() -> PathBuf {
    std::env::var_os("BLAYT_MASTER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("data/master"))
}

fn try_load_table<T: for<'de> Deserialize<'de>>(dir: &Path, name: &str) -> Result<Vec<T>, String> {
    let path = dir.join(format!("{name}.json"));
    let data = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_slice(&data).map_err(|error| format!("{}: {error}", path.display()))
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ShopDef {
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "RefreshType")]
    pub refresh_type: u32,
    #[serde(rename = "HandRefresh")]
    pub hand_refresh: u32,
    #[serde(rename = "ShopRefreshItemId")]
    pub shop_refresh_item_id: u32,
    #[serde(rename = "ShopRefreshCostList")]
    pub shop_refresh_cost_list: Vec<u32>,
    #[serde(rename = "SellOutHidden")]
    pub sell_out_hidden: u32,
    #[serde(rename = "NameLocal")]
    pub name_local: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ShopGoodDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "ItemID")]
    pub item_id: u32,
    #[serde(rename = "ItemCount")]
    pub item_count: u32,
    #[serde(rename = "PriceID")]
    pub price_id: u32,
    #[serde(rename = "PriceCount")]
    pub price_count: u32,
    #[serde(rename = "MaxPurchaseCount")]
    pub max_purchase_count: i32,
    #[serde(rename = "CurrencyShopID")]
    pub currency_shop_id: u32,
    #[serde(rename = "RefreshType")]
    pub refresh_type: u32,
    #[serde(rename = "SellOutHidden")]
    pub sell_out_hidden: u32,
    #[serde(rename = "NameLocal")]
    pub name_local: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GachaDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "PoolId")]
    pub pool_id: u32,
    #[serde(rename = "TicketItemID")]
    pub ticket_item_id: u32,
    #[serde(rename = "TenTicketItemID")]
    pub ten_ticket_item_id: u32,
    #[serde(rename = "SingleCost")]
    pub single_cost: CostDef,
    #[serde(rename = "PatioCoin")]
    pub patio_coin: u32,
    #[serde(rename = "PatioPrice")]
    pub patio_price: u32,
    #[serde(rename = "PatioItemList")]
    pub patio_item_list: Vec<u32>,
    #[serde(rename = "PriceId")]
    pub price_id: Vec<u32>,
    #[serde(rename = "MaxCount")]
    pub max_count: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GachaRateUpDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "ListCharacterId")]
    pub list_character_id: Vec<u32>,
    #[serde(rename = "Percentage")]
    pub percentage: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CostDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "Count")]
    pub count: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GachaOpenDef {
    #[serde(rename = "Id")]
    pub id: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LevelDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "ParentLevelId")]
    pub parent_level_id: u32,
    #[serde(rename = "Unlocks")]
    pub unlocks: String,
    #[serde(rename = "MaxSweepingNumbert")]
    pub max_sweeping_number: u32,
    #[serde(rename = "CostItems")]
    pub cost_items: Vec<CostDef>,
    #[serde(rename = "NormalRewardID")]
    pub normal_reward_id: Vec<u32>,
    #[serde(rename = "FristRewardID")]
    pub first_reward_id: Vec<u32>,
    #[serde(rename = "StarRewardID_1")]
    pub star_reward_id_1: Vec<u32>,
    #[serde(rename = "StarRewardID_2")]
    pub star_reward_id_2: Vec<u32>,
    #[serde(rename = "StarRewardID_3")]
    pub star_reward_id_3: Vec<u32>,
    #[serde(rename = "SettleLikability")]
    pub settle_likability: u32,
    #[serde(rename = "levelGroupID")]
    pub level_group_id: u32,
    #[serde(rename = "StarTaskId")]
    pub star_task_id: Vec<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LevelGroupDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "ChapterID")]
    pub chapter_id: u32,
    #[serde(rename = "LevelDifficulty")]
    pub level_difficulty: u32,
    #[serde(rename = "StarList")]
    pub star_list: Vec<u32>,
    #[serde(rename = "Rewards")]
    pub rewards: Vec<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RewardDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "ItemID")]
    pub item_id: u32,
    #[serde(rename = "MinCount")]
    pub min_count: u32,
    #[serde(rename = "MaxCount")]
    pub max_count: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TaskDef {
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "FunctionType")]
    pub function_type: u32,
    #[serde(rename = "TaskRefreshType")]
    pub task_refresh_type: u32,
    #[serde(rename = "CountID")]
    pub count_id: u32,
    #[serde(rename = "RewardID")]
    pub reward_id: Vec<u32>,
    #[serde(rename = "PreTaskID")]
    pub pre_task_id: u32,
    #[serde(rename = "CheckParam1")]
    pub check_param1: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DispatchDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "DispatchTime")]
    pub dispatch_time: u32,
    #[serde(rename = "FirstRewardID")]
    pub first_reward_id: Vec<u32>,
    #[serde(rename = "NormalRewardID")]
    pub normal_reward_id: Vec<u32>,
    #[serde(rename = "RewardID")]
    pub reward_id: Vec<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SignRewardDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "Count")]
    pub count: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ActivitySignDef {
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "Rewards")]
    pub rewards: Vec<SignRewardDef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct IapProductDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "ItemID")]
    pub item_id: Vec<u32>,
    #[serde(rename = "ItemCount")]
    pub item_count: Vec<u32>,
    #[serde(rename = "IsFirstDouble")]
    pub is_first_double: u32,
    #[serde(rename = "ExtraItemCount")]
    pub extra_item_count: Vec<u32>,
    #[serde(rename = "MaxCount")]
    pub max_count: u32,
    #[serde(rename = "ShowInShop")]
    pub show_in_shop: bool,
    #[serde(rename = "PhxhProductID")]
    pub phxh_product_id: String,
    #[serde(rename = "NameLocal")]
    pub name_local: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MonthlyPassDef {
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "PassProductID")]
    pub pass_product_id: u32,
    #[serde(rename = "DirectlyExtraRewards")]
    pub directly_extra_rewards: Vec<SignRewardDef>,
    #[serde(rename = "DailyRewards")]
    pub daily_rewards: Vec<SignRewardDef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ActivityDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "Type")]
    pub activity_type: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ItemDef {
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "Rarity")]
    pub rarity: u32,
    #[serde(rename = "Type")]
    pub item_type: u32,
    #[serde(rename = "StorageType")]
    pub storage_type: u32,
    #[serde(rename = "Param1")]
    pub param1: i32,
    #[serde(rename = "Param2")]
    pub param2: i32,
    #[serde(rename = "Param3")]
    pub param3: i32,
    #[serde(rename = "Selections")]
    pub selections: Vec<CostDef>,
    #[serde(rename = "ExchangeParam")]
    pub exchange_param: Vec<u32>,
    #[serde(rename = "DisassembleParam")]
    pub disassemble_param: Vec<u32>,
    #[serde(rename = "MaxUseCount")]
    pub max_use_count: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SkinDef {
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "SkinID")]
    pub skin_id: u32,
    #[serde(rename = "RoleID")]
    pub role_id: u32,
    #[serde(rename = "UnlockType")]
    pub unlock_type: u32,
    #[serde(rename = "ItemID")]
    pub item_id: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct VehicleDef {
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "VehicleType")]
    pub vehicle_type: u32,
    #[serde(rename = "WeaponId")]
    pub weapon_id: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct VehicleComponentDef {
    #[serde(rename = "ComponentID")]
    pub component_id: u32,
    #[serde(rename = "VehicleID")]
    pub vehicle_id: u32,
    #[serde(rename = "ComponentType")]
    pub component_type: u32,
    #[serde(rename = "UpgradeCost")]
    pub upgrade_cost: Vec<CostDef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TrainingLevelDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "LevelID")]
    pub level_id: u32,
    #[serde(rename = "SpecialRewardID")]
    pub special_reward_id: Vec<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct BattlePassRewardDef {
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "PassLevel")]
    pub pass_level: u32,
    #[serde(rename = "BasicReward")]
    pub basic_reward: Vec<CostDef>,
    #[serde(rename = "AdvancedReward")]
    pub advanced_reward: Vec<CostDef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GlobalConfigDef {
    #[serde(rename = "DailyChangeHour")]
    pub daily_change_hour: u32,
    #[serde(rename = "EnergyPointID")]
    pub energy_point_id: u32,
    #[serde(rename = "EnergyDailyPurchaseLimit")]
    pub energy_daily_purchase_limit: u32,
    #[serde(rename = "EnergyPointRecoverTime")]
    pub energy_point_recover_time: u32,
    #[serde(rename = "BattlePassLevelUpRequirement")]
    pub battle_pass_level_up_requirement: u32,
    #[serde(rename = "BattlePassLevelPurchasePrice")]
    pub battle_pass_level_purchase_price: Vec<u32>,
    #[serde(rename = "BattlePassPurchaseItemID")]
    pub battle_pass_purchase_item_id: Vec<u32>,
    #[serde(rename = "MonthlyPassMaxTime")]
    pub monthly_pass_max_time: u32,
    #[serde(rename = "DEFAULT_SKIN_ID")]
    pub default_skin_id: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CharacterLevelDef {
    #[serde(rename = "TemplateID")]
    pub template_id: u32,
    #[serde(rename = "Level")]
    pub level: u32,
    #[serde(rename = "EXP")]
    pub exp: u32,
    #[serde(rename = "Gold")]
    pub gold: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CharacterBreakDef {
    #[serde(rename = "RoleID")]
    pub role_id: u32,
    #[serde(rename = "BreakLevel")]
    pub break_level: u32,
    #[serde(rename = "LevelLimit")]
    pub level_limit: u32,
    #[serde(rename = "CostItems")]
    pub cost_items: Vec<CostDef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CharacterAwakeDef {
    #[serde(rename = "RoleID")]
    pub role_id: u32,
    #[serde(rename = "AwakingLevel")]
    pub awaking_level: u32,
    #[serde(rename = "CostItems")]
    pub cost_items: Vec<CostDef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CharacterSkillDef {
    #[serde(rename = "RoleID")]
    pub role_id: u32,
    #[serde(rename = "SkillIndex")]
    pub skill_index: u32,
    #[serde(rename = "SkillLevel")]
    pub skill_level: u32,
    #[serde(rename = "CostItems")]
    pub cost_items: Vec<CostDef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CharacterLikabilityDef {
    #[serde(rename = "RoleID")]
    pub role_id: u32,
    #[serde(rename = "LikabilityLevel")]
    pub likability_level: u32,
    #[serde(rename = "LikabilityExp")]
    pub likability_exp: u32,
    #[serde(rename = "RewardItems")]
    pub reward_items: Vec<CostDef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct BattlePassDef {
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "WeekExpMax")]
    pub week_exp_max: u32,
    #[serde(rename = "PointItem")]
    pub point_item: u32,
    #[serde(rename = "MaxLevel")]
    pub max_level: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EnergyPurchaseDef {
    #[serde(rename = "Count")]
    pub count: u32,
    #[serde(rename = "PurchaseItem")]
    pub purchase_item: u32,
    #[serde(rename = "Price")]
    pub price: u32,
    #[serde(rename = "EnergyPointGet")]
    pub energy_point_get: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MusicAlbumDef {
    #[serde(rename = "Id")]
    pub id: u32,
    #[serde(rename = "DefaultUnlock")]
    pub default_unlock: bool,
    #[serde(rename = "ItemID")]
    pub item_id: u32,
    #[serde(rename = "CostItems")]
    pub cost_items: Vec<CostDef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct VehiclePaintDef {
    #[serde(rename = "PaintID")]
    pub paint_id: u32,
    #[serde(rename = "ItemID")]
    pub item_id: u32,
    #[serde(rename = "PaintType")]
    pub paint_type: u32,
    #[serde(rename = "HostVehicle")]
    pub host_vehicle: u32,
    #[serde(rename = "UnlockType")]
    pub unlock_type: u32,
    #[serde(rename = "PaintCost")]
    pub paint_cost: Vec<CostDef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PlayerSkillDef {
    #[serde(rename = "ID")]
    pub id: u32,
    #[serde(rename = "Unlock")]
    pub unlock: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CharacterDef {
    #[serde(rename = "RoleID")]
    pub role_id: u32,
    #[serde(rename = "NameID")]
    pub name_id: String,
    #[serde(rename = "StartStar")]
    pub start_star: u32,
    #[serde(rename = "WeaponId")]
    pub weapon_id: u32,
    #[serde(rename = "ExchangePiece")]
    pub exchange_piece: u32,
    #[serde(rename = "ExchangeCount")]
    pub exchange_count: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ActorLevelDef {
    #[serde(rename = "Level")]
    pub level: u32,
    #[serde(rename = "Exp")]
    pub exp: u32,
    #[serde(rename = "MaxEnergy")]
    pub max_energy: u32,
    #[serde(rename = "RewardEnergy")]
    pub reward_energy: u32,
}

pub struct MasterData {
    pub shops: Vec<ShopDef>,
    pub actor_levels: Vec<ActorLevelDef>,
    pub shop_goods: Vec<ShopGoodDef>,
    pub gacha: Vec<GachaDef>,
    pub levels: Vec<LevelDef>,
    pub level_groups: Vec<LevelGroupDef>,
    pub rewards: Vec<RewardDef>,
    pub tasks: Vec<TaskDef>,
    pub dispatches: Vec<DispatchDef>,
    pub activity_sign: Vec<ActivitySignDef>,
    pub items: Vec<ItemDef>,
    pub characters: Vec<CharacterDef>,
    pub iap_products: Vec<IapProductDef>,
    pub monthly_passes: Vec<MonthlyPassDef>,
    pub activities: Vec<ActivityDef>,
    pub skins: Vec<SkinDef>,
    pub vehicles: Vec<VehicleDef>,
    pub vehicle_components: Vec<VehicleComponentDef>,
    pub training_levels: Vec<TrainingLevelDef>,
    pub battle_pass_rewards: Vec<BattlePassRewardDef>,
    pub battle_passes: Vec<BattlePassDef>,
    pub character_levels: Vec<CharacterLevelDef>,
    pub character_breaks: Vec<CharacterBreakDef>,
    pub character_awakes: Vec<CharacterAwakeDef>,
    pub character_skills: Vec<CharacterSkillDef>,
    pub character_likabilities: Vec<CharacterLikabilityDef>,
    pub energy_purchases: Vec<EnergyPurchaseDef>,
    pub music_albums: Vec<MusicAlbumDef>,
    pub vehicle_paints: Vec<VehiclePaintDef>,
    pub player_skills: Vec<PlayerSkillDef>,
    pub global_config: GlobalConfigDef,
    gacha_by_id: BTreeMap<u32, usize>,
    levels_by_id: BTreeMap<u32, usize>,
    groups_by_id: BTreeMap<u32, usize>,
    tasks_by_id: BTreeMap<u32, usize>,
    dispatches_by_id: BTreeMap<u32, usize>,
    items_by_id: BTreeMap<u32, usize>,
    characters_by_id: BTreeMap<u32, usize>,
    open_gacha_ids: Vec<u32>,
    rewards_by_id: HashMap<u32, Vec<usize>>,
    gacha_rate_up_by_id: BTreeMap<u32, GachaRateUpDef>,
}

static MASTER: OnceLock<MasterData> = OnceLock::new();

impl MasterData {
    pub fn init_global() -> Result<&'static Self, String> {
        if let Some(master) = MASTER.get() {
            return Ok(master);
        }
        let loaded = Self::try_load(&master_dir())?;
        let _ = MASTER.set(loaded);
        Ok(MASTER.get().expect("master data initialized"))
    }

    pub fn global() -> &'static Self {
        Self::init_global().unwrap_or_else(|error| panic!("failed to load master data: {error}"))
    }

    pub fn try_load(dir: &Path) -> Result<Self, String> {
        let shops: Vec<ShopDef> = try_load_table(dir, "shops")?;
        let mut actor_levels: Vec<ActorLevelDef> = try_load_table(dir, "actor_levels")?;
        actor_levels.sort_by_key(|entry| entry.level);
        let shop_goods = try_load_table(dir, "shop_goods")?;
        let gacha: Vec<GachaDef> = try_load_table(dir, "gacha")?;
        let gacha_rate_up: Vec<GachaRateUpDef> = try_load_table(dir, "gacha_rate_up")?;
        let open_gacha_ids = try_load_table::<GachaOpenDef>(dir, "gacha_open")?
            .into_iter()
            .map(|entry| entry.id)
            .collect();
        let levels: Vec<LevelDef> = try_load_table(dir, "levels")?;
        let level_groups: Vec<LevelGroupDef> = try_load_table(dir, "level_groups")?;
        let rewards: Vec<RewardDef> = try_load_table(dir, "rewards")?;
        let tasks: Vec<TaskDef> = try_load_table(dir, "tasks")?;
        let dispatches: Vec<DispatchDef> = try_load_table(dir, "dispatches")?;
        let activity_sign: Vec<ActivitySignDef> = try_load_table(dir, "activity_sign")?;
        let items: Vec<ItemDef> = try_load_table(dir, "items")?;
        let characters: Vec<CharacterDef> = try_load_table(dir, "characters")?;
        let iap_products = try_load_table(dir, "iap_products")?;
        let monthly_passes = try_load_table(dir, "monthly_pass")?;
        let activities = try_load_table(dir, "activities")?;
        let skins: Vec<SkinDef> = try_load_table(dir, "skins")?;
        let vehicles: Vec<VehicleDef> = try_load_table(dir, "vehicles")?;
        let vehicle_components: Vec<VehicleComponentDef> =
            try_load_table(dir, "vehicle_components")?;
        let training_levels: Vec<TrainingLevelDef> = try_load_table(dir, "training_levels")?;
        let battle_pass_rewards: Vec<BattlePassRewardDef> =
            try_load_table(dir, "battle_pass_rewards")?;
        let battle_passes: Vec<BattlePassDef> = try_load_table(dir, "battle_pass")?;
        let character_levels: Vec<CharacterLevelDef> = try_load_table(dir, "character_levels")?;
        let character_breaks: Vec<CharacterBreakDef> = try_load_table(dir, "character_break")?;
        let character_awakes: Vec<CharacterAwakeDef> = try_load_table(dir, "character_awake")?;
        let character_skills: Vec<CharacterSkillDef> = try_load_table(dir, "character_skills")?;
        let character_likabilities: Vec<CharacterLikabilityDef> =
            try_load_table(dir, "character_likability")?;
        let energy_purchases: Vec<EnergyPurchaseDef> = try_load_table(dir, "energy_purchase")?;
        let music_albums: Vec<MusicAlbumDef> = try_load_table(dir, "music_albums")?;
        let vehicle_paints: Vec<VehiclePaintDef> = try_load_table(dir, "vehicle_paints")?;
        let player_skills: Vec<PlayerSkillDef> = try_load_table(dir, "player_skills")?;
        let global_configs: Vec<GlobalConfigDef> = try_load_table(dir, "global_config")?;
        let global_config = global_configs.into_iter().next().unwrap_or_default();
        let gacha_rate_up_by_id = gacha_rate_up
            .into_iter()
            .map(|entry| (entry.id, entry))
            .collect();
        let gacha_by_id = gacha
            .iter()
            .enumerate()
            .map(|(i, value)| (value.id, i))
            .collect();
        let levels_by_id = levels
            .iter()
            .enumerate()
            .map(|(i, value)| (value.id, i))
            .collect();
        let groups_by_id = level_groups
            .iter()
            .enumerate()
            .map(|(i, value)| (value.id, i))
            .collect();
        let tasks_by_id = tasks
            .iter()
            .enumerate()
            .map(|(i, value)| (value.id, i))
            .collect();
        let dispatches_by_id = dispatches
            .iter()
            .enumerate()
            .map(|(i, value)| (value.id, i))
            .collect();
        let items_by_id = items
            .iter()
            .enumerate()
            .map(|(i, value)| (value.id, i))
            .collect();
        let characters_by_id = characters
            .iter()
            .enumerate()
            .map(|(i, value)| (value.role_id, i))
            .collect();
        let mut rewards_by_id = HashMap::<u32, Vec<usize>>::new();
        for (index, reward) in rewards.iter().enumerate() {
            rewards_by_id.entry(reward.id).or_default().push(index);
        }
        Ok(Self {
            shops,
            actor_levels,
            shop_goods,
            gacha,
            levels,
            level_groups,
            rewards,
            tasks,
            dispatches,
            activity_sign,
            items,
            characters,
            iap_products,
            monthly_passes,
            activities,
            skins,
            vehicles,
            vehicle_components,
            training_levels,
            battle_pass_rewards,
            battle_passes,
            character_levels,
            character_breaks,
            character_awakes,
            character_skills,
            character_likabilities,
            energy_purchases,
            music_albums,
            vehicle_paints,
            player_skills,
            global_config,
            gacha_by_id,
            levels_by_id,
            groups_by_id,
            tasks_by_id,
            dispatches_by_id,
            items_by_id,
            characters_by_id,
            open_gacha_ids,
            rewards_by_id,
            gacha_rate_up_by_id,
        })
    }

    pub fn shop_ids(&self) -> Vec<u32> {
        self.shops.iter().map(|shop| shop.id).collect()
    }

    pub fn shop_goods(&self, shop_id: u32) -> Vec<&ShopGoodDef> {
        self.shop_goods
            .iter()
            .filter(|good| good.id / 100 == shop_id || good.currency_shop_id == shop_id)
            .collect()
    }

    pub fn shop_good(&self, shop_id: u32, good_id: u32, index: usize) -> Option<&ShopGoodDef> {
        self.shop_goods(shop_id)
            .into_iter()
            .find(|good| good.id == good_id)
            .or_else(|| self.shop_goods(shop_id).get(index).copied())
    }

    pub fn gacha(&self, id: u32) -> Option<&GachaDef> {
        self.gacha_by_id.get(&id).map(|i| &self.gacha[*i])
    }
    pub fn active_gacha_ids(&self) -> Vec<u32> {
        self.open_gacha_ids.clone()
    }
    pub fn resolve_rewards(&self, reward_ids: &[u32]) -> Vec<(u32, u32)> {
        reward_ids
            .iter()
            .flat_map(|id| self.rewards_by_id.get(id).into_iter().flatten())
            .map(|i| &self.rewards[*i])
            .filter_map(|r| {
                let count = if r.min_count > 0 {
                    r.min_count
                } else {
                    r.max_count
                };
                (r.item_id > 0 && count > 0).then_some((r.item_id, count))
            })
            .collect()
    }
    pub fn level(&self, id: u32) -> Option<&LevelDef> {
        self.levels_by_id.get(&id).map(|i| &self.levels[*i])
    }
    pub fn level_group(&self, id: u32) -> Option<&LevelGroupDef> {
        self.groups_by_id.get(&id).map(|i| &self.level_groups[*i])
    }
    pub fn task(&self, id: u32) -> Option<&TaskDef> {
        self.tasks_by_id.get(&id).map(|i| &self.tasks[*i])
    }
    pub fn dispatch(&self, id: u32) -> Option<&DispatchDef> {
        self.dispatches_by_id.get(&id).map(|i| &self.dispatches[*i])
    }
    pub fn sign_in_rewards(&self, day_index: usize) -> Vec<(u32, u32)> {
        self.activity_sign
            .first()
            .filter(|sign| !sign.rewards.is_empty())
            .map(|sign| {
                let r = &sign.rewards[day_index % sign.rewards.len()];
                vec![(r.id, r.count)]
            })
            .unwrap_or_default()
    }

    pub fn resolve_gacha_pool(&self, gacha_id: u32) -> Vec<(u32, u32)> {
        let Some(gacha) = self.gacha(gacha_id) else {
            return Vec::new();
        };
        let from_rewards = self.resolve_rewards(&[gacha.pool_id]);
        if !from_rewards.is_empty() {
            return from_rewards;
        }
        let mut candidates = Vec::new();
        if let Some(rate_up) = self.gacha_rate_up_by_id.get(&gacha_id) {
            for &char_id in &rate_up.list_character_id {
                if !candidates.contains(&char_id) {
                    candidates.push(char_id);
                }
            }
        }
        for &char_id in &gacha.patio_item_list {
            if !candidates.contains(&char_id) {
                candidates.push(char_id);
            }
        }
        if candidates.is_empty() {
            for character in &self.characters {
                candidates.push(character.role_id);
            }
        }
        candidates.into_iter().map(|id| (id, 1)).collect()
    }

    pub fn level_star_rewards(&self, level_id: u32, star: u32) -> Vec<(u32, u32)> {
        let Some(level) = self.level(level_id) else {
            return Vec::new();
        };
        let reward_ids = match star {
            1 => &level.star_reward_id_1,
            2 => &level.star_reward_id_2,
            3 => &level.star_reward_id_3,
            _ => return Vec::new(),
        };
        self.resolve_rewards(reward_ids)
    }

    pub fn group_star_rewards(&self, group_id: u32, star: u32) -> Vec<(u32, u32)> {
        let Some(group) = self.level_group(group_id) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        for (idx, &threshold) in group.star_list.iter().enumerate() {
            if star >= threshold
                && let Some(&reward_id) = group.rewards.get(idx)
            {
                items.extend(self.resolve_rewards(&[reward_id]));
            }
        }
        items
    }
    pub fn item(&self, id: u32) -> Option<&ItemDef> {
        self.items_by_id.get(&id).map(|i| &self.items[*i])
    }
    pub fn character(&self, role_id: u32) -> Option<&CharacterDef> {
        self.characters_by_id
            .get(&role_id)
            .map(|i| &self.characters[*i])
    }

    pub fn iap_product(&self, product_id: &str, numeric_id: Option<u32>) -> Option<&IapProductDef> {
        self.iap_products.iter().find(|product| {
            product.phxh_product_id == product_id
                || product.id.to_string() == product_id
                || Some(product.id) == numeric_id
        })
    }
    pub fn monthly_pass(&self, pass_id: u32) -> Option<&MonthlyPassDef> {
        self.monthly_passes.iter().find(|pass| pass.id == pass_id)
    }

    pub fn monthly_pass_by_product(&self, product_id: u32) -> Option<&MonthlyPassDef> {
        self.monthly_passes
            .iter()
            .find(|pass| pass.pass_product_id == product_id)
    }
    pub fn activity_ids(&self) -> Vec<u32> {
        self.activities.iter().map(|activity| activity.id).collect()
    }

    pub fn actor_levels(&self) -> &[ActorLevelDef] {
        &self.actor_levels
    }

    pub fn shop(&self, id: u32) -> Option<&ShopDef> {
        self.shops.iter().find(|shop| shop.id == id)
    }

    pub fn skin(&self, id: u32) -> Option<&SkinDef> {
        self.skins.iter().find(|s| s.id == id)
    }

    pub fn skin_by_item(&self, item_id: u32) -> Option<&SkinDef> {
        if item_id == 0 {
            return None;
        }
        self.skins.iter().find(|s| s.item_id == item_id)
    }

    pub fn default_skin_for_character(&self, role_id: u32) -> u32 {
        self.skins
            .iter()
            .find(|s| s.role_id == role_id && s.skin_id == 1)
            .map(|s| s.skin_id)
            .unwrap_or(1)
    }

    pub fn vehicle(&self, id: u32) -> Option<&VehicleDef> {
        self.vehicles.iter().find(|v| v.id == id)
    }

    pub fn vehicle_component(&self, component_id: u32) -> Option<&VehicleComponentDef> {
        self.vehicle_components
            .iter()
            .find(|c| c.component_id == component_id)
    }

    pub fn training_level(&self, id: u32) -> Option<&TrainingLevelDef> {
        self.training_levels.iter().find(|t| t.id == id)
    }

    pub fn battle_pass_reward(&self, id: u32, level: u32) -> Option<&BattlePassRewardDef> {
        self.battle_pass_rewards
            .iter()
            .find(|r| (id == 0 || r.id == id) && r.pass_level == level)
    }

    pub fn stamina_recover_interval_secs(&self) -> u32 {
        self.global_config.energy_point_recover_time.max(1)
    }

    pub fn max_stamina_for_level(&self, level: u32) -> u32 {
        self.actor_levels
            .iter()
            .find(|a| a.level == level)
            .map(|a| a.max_energy)
            .filter(|&e| e > 0)
            .unwrap_or(120)
    }

    pub fn character_level(&self, template_id: u32, level: u32) -> Option<&CharacterLevelDef> {
        self.character_levels
            .iter()
            .find(|c| c.template_id == template_id && c.level == level)
            .or_else(|| self.character_levels.iter().find(|c| c.level == level))
    }

    pub fn character_break(&self, role_id: u32, break_level: u32) -> Option<&CharacterBreakDef> {
        self.character_breaks
            .iter()
            .find(|c| c.role_id == role_id && c.break_level == break_level)
    }

    pub fn character_awake(&self, role_id: u32, awake_level: u32) -> Option<&CharacterAwakeDef> {
        self.character_awakes
            .iter()
            .find(|c| c.role_id == role_id && c.awaking_level == awake_level)
    }

    pub fn character_skill(
        &self,
        role_id: u32,
        skill_index: u32,
        skill_level: u32,
    ) -> Option<&CharacterSkillDef> {
        self.character_skills.iter().find(|c| {
            c.role_id == role_id && c.skill_index == skill_index && c.skill_level == skill_level
        })
    }

    pub fn character_likability(
        &self,
        role_id: u32,
        level: u32,
    ) -> Option<&CharacterLikabilityDef> {
        self.character_likabilities
            .iter()
            .find(|c| c.role_id == role_id && c.likability_level == level)
            .or_else(|| {
                self.character_likabilities
                    .iter()
                    .find(|c| c.likability_level == level)
            })
    }

    pub fn battle_pass(&self, id: u32) -> Option<&BattlePassDef> {
        self.battle_passes.iter().find(|bp| id == 0 || bp.id == id)
    }

    pub fn energy_purchase(&self, count: u32) -> Option<&EnergyPurchaseDef> {
        self.energy_purchases
            .iter()
            .find(|e| e.count == count)
            .or_else(|| self.energy_purchases.last())
    }

    pub fn music_album(&self, id: u32) -> Option<&MusicAlbumDef> {
        self.music_albums.iter().find(|a| a.id == id)
    }

    pub fn vehicle_paint(&self, paint_id: u32) -> Option<&VehiclePaintDef> {
        self.vehicle_paints.iter().find(|p| p.paint_id == paint_id)
    }

    pub fn player_skill(&self, id: u32) -> Option<&PlayerSkillDef> {
        self.player_skills.iter().find(|s| s.id == id)
    }

    pub fn daily_change_hour(&self) -> u32 {
        if self.global_config.daily_change_hour >= 24 {
            5
        } else {
            self.global_config.daily_change_hour
        }
    }

    pub fn battle_pass_level_purchase_price(&self) -> (u32, u32) {
        match self
            .global_config
            .battle_pass_level_purchase_price
            .as_slice()
        {
            [id, count, ..] if *id > 0 && *count > 0 => (*id, *count),
            _ => (2, 100),
        }
    }

    pub fn check_unlock(
        &self,
        cond: &str,
        player_level: u32,
        cleared_levels: &BTreeSet<u32>,
    ) -> bool {
        let trimmed = cond.trim();
        if trimmed.is_empty() {
            return true;
        }
        trimmed.split('|').all(|part| {
            let p = part.trim();
            if p.is_empty() {
                return true;
            }
            if let Some(inner) = p
                .strip_prefix("ActorLevel(")
                .and_then(|s| s.strip_suffix(')'))
            {
                if let Ok(req) = inner.trim().parse::<u32>() {
                    return player_level >= req;
                }
            } else if let Some(inner) = p
                .strip_prefix("LevelPass(")
                .and_then(|s| s.strip_suffix(')'))
                && let Ok(level_id) = inner.trim().parse::<u32>()
            {
                return cleared_levels.contains(&level_id);
            }
            true
        })
    }

    pub fn roll_gacha(&self, gacha_id: u32, count: u32, seed: u64) -> Vec<(u32, u32)> {
        let Some(gacha) = self.gacha(gacha_id) else {
            return Vec::new();
        };
        let from_rewards = self.resolve_rewards(&[gacha.pool_id]);
        if !from_rewards.is_empty() {
            return (0..count)
                .map(|i| {
                    let mut z = seed
                        .wrapping_add(u64::from(gacha_id))
                        .wrapping_add((u64::from(i) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                    z ^= z >> 31;
                    from_rewards[(z as usize) % from_rewards.len()]
                })
                .collect();
        }
        let rate_up = self.gacha_rate_up_by_id.get(&gacha_id);
        let rate_up_chars: &[u32] = rate_up
            .map(|r| r.list_character_id.as_slice())
            .unwrap_or(&[]);
        let rate_up_bps = rate_up
            .map(|r| (r.percentage.clamp(0.0, 1.0) * 10_000.0).round() as u64)
            .unwrap_or(0);
        let mut normal_candidates = Vec::new();
        for &char_id in &gacha.patio_item_list {
            if !normal_candidates.contains(&char_id) {
                normal_candidates.push(char_id);
            }
        }
        for c in &self.characters {
            if c.start_star < 5 && !normal_candidates.contains(&c.role_id) {
                normal_candidates.push(c.role_id);
            }
        }
        if normal_candidates.is_empty() {
            for &char_id in rate_up_chars {
                if !normal_candidates.contains(&char_id) {
                    normal_candidates.push(char_id);
                }
            }
        }
        if normal_candidates.is_empty() {
            for c in &self.characters {
                normal_candidates.push(c.role_id);
            }
        }
        if normal_candidates.is_empty() && rate_up_chars.is_empty() {
            return Vec::new();
        }
        (0..count)
            .map(|i| {
                let mut z = seed
                    .wrapping_add(u64::from(gacha_id))
                    .wrapping_add((u64::from(i) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                z ^= z >> 31;
                if !rate_up_chars.is_empty() && rate_up_bps > 0 && (z % 10_000) < rate_up_bps {
                    let pick = ((z >> 16) as usize) % rate_up_chars.len();
                    (rate_up_chars[pick], 1)
                } else {
                    let pick = ((z >> 16) as usize) % normal_candidates.len();
                    (normal_candidates[pick], 1)
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::MasterData;

    #[test]
    fn global_loads_real_master_tables_and_resolves_lookups() {
        let master = MasterData::global();
        assert_eq!(master.shops.len(), 27);
        assert_eq!(master.shop_goods.len(), 168);
        assert_eq!(master.gacha.len(), 33);
        assert_eq!(master.levels.len(), 504);
        assert_eq!(master.rewards.len(), 3323);
        assert_eq!(master.items.len(), 746);
        assert_eq!(master.characters.len(), 68);
        assert_eq!(master.shop_ids().len(), 27);
        assert!(master.gacha(320001).is_some());
        assert!(master.level(100001).is_some());
        assert!(master.item(3).is_some());
        for gacha in &master.gacha {
            assert!(
                !master.resolve_gacha_pool(gacha.id).is_empty(),
                "gacha {} pool should not be empty",
                gacha.id
            );
        }
    }
}
