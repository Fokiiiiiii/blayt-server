use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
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
    #[serde(rename = "SingleCost")]
    pub single_cost: CostDef,
    #[serde(rename = "PatioItemList")]
    pub patio_item_list: Vec<u32>,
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
    #[serde(rename = "RewardID")]
    pub reward_id: Vec<u32>,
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
    #[serde(rename = "PhxhProductID")]
    pub phxh_product_id: String,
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
            .map(|r| (r.item_id, r.min_count.max(1)))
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
