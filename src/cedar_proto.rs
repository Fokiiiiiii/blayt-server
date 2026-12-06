use std::convert::TryFrom;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireType {
    Varint,
    Fixed64,
    LengthDelimited,
    Fixed32,
}
impl WireType {
    fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Varint),
            1 => Some(Self::Fixed64),
            2 => Some(Self::LengthDelimited),
            5 => Some(Self::Fixed32),
            _ => None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PbError {
    Truncated,
    InvalidVarint,
    InvalidKey,
    InvalidWireType(u8),
    InvalidUtf8,
    LengthOverflow,
}
pub type PbResult<T> = Result<T, PbError>;

pub struct PbWriter {
    bytes: Vec<u8>,
}
impl Default for PbWriter {
    fn default() -> Self {
        Self::new()
    }
}
impl PbWriter {
    pub fn new() -> Self {
        Self { bytes: Vec::new() }
    }
    fn key(&mut self, field: u32, wire: u8) {
        if field > 0 {
            write_varint_to(&mut self.bytes, (u64::from(field) << 3) | u64::from(wire));
        }
    }
    pub fn write_u32(&mut self, f: u32, v: u32) {
        if v != 0 {
            self.key(f, 0);
            write_varint_to(&mut self.bytes, u64::from(v));
        }
    }
    pub fn write_u64(&mut self, f: u32, v: u64) {
        if v != 0 {
            self.key(f, 0);
            write_varint_to(&mut self.bytes, v);
        }
    }
    pub fn write_i32(&mut self, f: u32, v: i32) {
        if v != 0 {
            self.key(f, 0);
            write_varint_to(&mut self.bytes, v as i64 as u64);
        }
    }
    pub fn write_i64(&mut self, f: u32, v: i64) {
        if v != 0 {
            self.key(f, 0);
            write_varint_to(&mut self.bytes, v as u64);
        }
    }
    pub fn write_bool(&mut self, f: u32, v: bool) {
        if v {
            self.key(f, 0);
            self.bytes.push(1);
        }
    }
    pub fn write_bytes(&mut self, f: u32, v: &[u8]) {
        if !v.is_empty() {
            self.key(f, 2);
            write_varint_to(&mut self.bytes, v.len() as u64);
            self.bytes.extend_from_slice(v);
        }
    }
    pub fn write_str(&mut self, f: u32, v: &str) {
        self.write_bytes(f, v.as_bytes());
    }
    pub fn write_repeated_str(&mut self, f: u32, v: &str) {
        self.key(f, 2);
        write_varint_to(&mut self.bytes, v.len() as u64);
        self.bytes.extend_from_slice(v.as_bytes());
    }
    pub fn write_message(&mut self, f: u32, v: &[u8]) {
        self.key(f, 2);
        write_varint_to(&mut self.bytes, v.len() as u64);
        self.bytes.extend_from_slice(v);
    }
    pub fn write_fixed32(&mut self, f: u32, v: u32) {
        if v != 0 {
            self.key(f, 5);
            self.bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    pub fn write_f32(&mut self, f: u32, v: f32) {
        self.write_fixed32(f, v.to_bits());
    }
    pub fn write_fixed64(&mut self, f: u32, v: u64) {
        if v != 0 {
            self.key(f, 1);
            self.bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    pub fn write_f64(&mut self, f: u32, v: f64) {
        self.write_fixed64(f, v.to_bits());
    }
    pub fn write_packed_u32(&mut self, f: u32, values: &[u32]) {
        if values.is_empty() {
            return;
        }
        let mut b = Vec::new();
        for v in values {
            write_varint_to(&mut b, u64::from(*v));
        }
        self.write_bytes(f, &b);
    }
    pub fn write_packed_i64(&mut self, f: u32, values: &[i64]) {
        if values.is_empty() {
            return;
        }
        let mut b = Vec::new();
        for v in values {
            write_varint_to(&mut b, *v as u64);
        }
        self.write_bytes(f, &b);
    }
    pub fn write_packed_i32(&mut self, f: u32, values: &[i32]) {
        if values.is_empty() {
            return;
        }
        let mut b = Vec::new();
        for v in values {
            write_varint_to(&mut b, *v as i64 as u64);
        }
        self.write_bytes(f, &b);
    }
    pub fn write_packed_u64(&mut self, f: u32, values: &[u64]) {
        if values.is_empty() {
            return;
        }
        let mut b = Vec::new();
        for v in values {
            write_varint_to(&mut b, *v);
        }
        self.write_bytes(f, &b);
    }
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }
    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }
}
fn write_varint_to(out: &mut Vec<u8>, mut v: u64) {
    while v >= 128 {
        out.push((v as u8) | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

pub struct PbReader<'a> {
    data: &'a [u8],
    pos: usize,
}
impl<'a> PbReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    pub fn is_empty(&self) -> bool {
        self.pos >= self.data.len()
    }
    pub fn read_key(&mut self) -> Option<(u32, WireType)> {
        if self.is_empty() {
            return None;
        }
        let key = self.read_varint().ok()?;
        let field = u32::try_from(key >> 3).ok()?;
        if field == 0 {
            return None;
        }
        Some((field, WireType::from_tag((key & 7) as u8)?))
    }
    pub fn read_varint(&mut self) -> PbResult<u64> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let b = *self.data.get(self.pos).ok_or(PbError::Truncated)?;
            self.pos += 1;
            if shift == 63 && b > 1 {
                return Err(PbError::InvalidVarint);
            }
            value |= u64::from(b & 127) << shift;
            if b < 128 {
                return Ok(value);
            }
        }
        Err(PbError::InvalidVarint)
    }
    pub fn read_u32(&mut self) -> PbResult<u32> {
        u32::try_from(self.read_varint()?).map_err(|_| PbError::InvalidVarint)
    }
    pub fn read_u64(&mut self) -> PbResult<u64> {
        self.read_varint()
    }
    pub fn read_i32(&mut self) -> PbResult<i32> {
        Ok(self.read_varint()? as i64 as i32)
    }
    pub fn read_i64(&mut self) -> PbResult<i64> {
        Ok(self.read_varint()? as i64)
    }
    pub fn read_bool(&mut self) -> PbResult<bool> {
        Ok(self.read_varint()? != 0)
    }
    pub fn read_bytes(&mut self) -> PbResult<&'a [u8]> {
        let n = usize::try_from(self.read_varint()?).map_err(|_| PbError::LengthOverflow)?;
        let end = self.pos.checked_add(n).ok_or(PbError::LengthOverflow)?;
        let b = self.data.get(self.pos..end).ok_or(PbError::Truncated)?;
        self.pos = end;
        Ok(b)
    }
    pub fn read_str(&mut self) -> PbResult<&'a str> {
        std::str::from_utf8(self.read_bytes()?).map_err(|_| PbError::InvalidUtf8)
    }
    pub fn read_fixed32(&mut self) -> PbResult<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes(b.try_into().unwrap()))
    }
    pub fn read_f32(&mut self) -> PbResult<f32> {
        Ok(f32::from_bits(self.read_fixed32()?))
    }
    pub fn read_fixed64(&mut self) -> PbResult<u64> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes(b.try_into().unwrap()))
    }
    pub fn read_f64(&mut self) -> PbResult<f64> {
        Ok(f64::from_bits(self.read_fixed64()?))
    }
    fn take(&mut self, n: usize) -> PbResult<&'a [u8]> {
        let e = self.pos.checked_add(n).ok_or(PbError::LengthOverflow)?;
        let b = self.data.get(self.pos..e).ok_or(PbError::Truncated)?;
        self.pos = e;
        Ok(b)
    }
    pub fn skip_field(&mut self, w: WireType) -> PbResult<()> {
        match w {
            WireType::Varint => {
                self.read_varint()?;
            }
            WireType::Fixed64 => {
                self.take(8)?;
            }
            WireType::LengthDelimited => {
                self.read_bytes()?;
            }
            WireType::Fixed32 => {
                self.take(4)?;
            }
        }
        Ok(())
    }
    pub fn read_packed_varints(&mut self) -> PbResult<Vec<u64>> {
        let bytes = self.read_bytes()?;
        let mut r = PbReader::new(bytes);
        let mut values = Vec::new();
        while !r.is_empty() {
            values.push(r.read_varint()?);
        }
        Ok(values)
    }
}
pub fn decode_raw_fields(data: &[u8]) -> PbResult<Vec<(u32, WireType, Vec<u8>)>> {
    let mut r = PbReader::new(data);
    let mut out = Vec::new();
    while !r.is_empty() {
        let (f, w) = r.read_key().ok_or(PbError::InvalidKey)?;
        let value = match w {
            WireType::Varint => {
                let n = r.read_varint()?;
                let mut b = Vec::new();
                write_varint_to(&mut b, n);
                b
            }
            WireType::LengthDelimited => r.read_bytes()?.to_vec(),
            WireType::Fixed32 => r.take(4)?.to_vec(),
            WireType::Fixed64 => r.take(8)?.to_vec(),
        };
        out.push((f, w, value));
    }
    Ok(out)
}

pub mod msg_id {
    pub const NONE: u16 = 0;
    pub const CLT_GT_HANDSHAKE: u16 = 1;
    pub const GT_CLT_HANDSHAKE: u16 = 2;
    pub const CLT_GT_HEARTBEAT: u16 = 3;
    pub const GT_CLT_HEARTBEAT: u16 = 4;
    pub const GT_CLT_DISCONNECT: u16 = 5;
    pub const CLT_L_LOGIN: u16 = 6;
    pub const L_CLT_LOGIN_RESULT: u16 = 7;
    pub const G_CLT_LOGIN_RESULT: u16 = 9;
    pub const G_CLT_OP_RESULT: u16 = 10;
    pub const G_CLT_ACTOR_BASE: u16 = 11;
    pub const G_CLT_ACTOR_ITEM: u16 = 12;
    pub const G_CLT_ACTOR_CHARACTER: u16 = 13;
    pub const CLT_G_CHARACTER_UPGRADE: u16 = 14;
    pub const G_CLT_ACTOR_LOGIC: u16 = 15;
    pub const G_CLT_ACTOR_TASK: u16 = 16;
    pub const CLT_G_SET_NICKNAME: u16 = 17;
    pub const G_CLT_ACTOR_LEVEL: u16 = 18;
    pub const CLT_G_ENTER_LEVEL: u16 = 19;
    pub const CLT_G_EXIT_LEVEL: u16 = 20;
    pub const G_CLT_ACTOR_RAFFLE: u16 = 21;
    pub const CLT_G_RAFFLE: u16 = 22;
    pub const G_CLT_ITEM_LIST: u16 = 23;
    pub const CLT_G_GROUP_REWARD: u16 = 24;
    pub const CLT_G_VEHICLE_UPGRADE: u16 = 25;
    pub const G_CLT_ACTOR_TEAM: u16 = 26;
    pub const CLT_G_CREATE_TEAM: u16 = 27;
    pub const CLT_G_USE_ITEM: u16 = 28;
    pub const CLT_G_TEST_INIT: u16 = 29;
    pub const CLT_G_GIFT_CODE: u16 = 30;
    pub const ML_CLT_MAIL_INFO: u16 = 31;
    pub const CLT_ML_MAIL_REQUEST: u16 = 32;
    pub const ML_CLT_MAIL_DATA: u16 = 33;
    pub const CLT_ML_OPEN_MAIL: u16 = 34;
    pub const ML_CLT_NEW_GLOBAL_MAIL: u16 = 35;
    pub const G_CLT_LOGIN_KEY: u16 = 36;
    pub const CLT_G_RELOGIN: u16 = 37;
    pub const CLT_ML_CLAIM_MAIL_ITEMS: u16 = 38;
    pub const CLT_ML_DELETE_MAIL: u16 = 39;
    pub const CLT_G_TASK_CLAIM: u16 = 40;
    pub const CLT_G_GET_SHOP_CONTENT: u16 = 41;
    pub const G_CLT_SHOP_DATAS: u16 = 42;
    pub const CLT_G_SHOP_PURCHASE: u16 = 43;
    pub const G_CLT_ACTOR_PLAYER_SKILL: u16 = 44;
    pub const CLT_G_PLAYER_SKILL_UPGRADE: u16 = 45;
    pub const CLT_G_SET_DEFENCE_TEAM_FOR_PVP: u16 = 46;
    pub const CLT_G_PVP_INFORMATION: u16 = 47;
    pub const G_CLT_PVP_INFORMATION: u16 = 48;
    pub const CLT_G_PVP_START: u16 = 49;
    pub const CLT_G_PVP_RESULT: u16 = 50;
    pub const G_CLT_ACTOR_PVP: u16 = 51;
    pub const CLT_G_PVP_RECORDS: u16 = 52;
    pub const CLT_MG_PVP_ORDER_LIST: u16 = 53;
    pub const MG_CLT_PVP_ORDER_LIST_DATA: u16 = 54;
    pub const CLT_G_PATIO_EXCHANGE: u16 = 55;
    pub const CLT_G_IN_APP_PURCHASE: u16 = 56;
    pub const G_CLT_ACTOR_PURCHASE: u16 = 57;
    pub const CLT_G_EXCHANGE_ITEM: u16 = 58;
    pub const CLT_G_NEW_GUIDE_PROGRESS: u16 = 59;
    pub const CLT_G_SET_HEADICON: u16 = 60;
    pub const CLT_G_BUY_ALBUM: u16 = 61;
    pub const CLT_G_ADULT_AUTH: u16 = 62;
    pub const CLT_G_LEVEL_SWEEP: u16 = 63;
    pub const G_CLT_HORSE_LIGHT: u16 = 64;
    pub const CLT_G_SET_ACTOR_BASE: u16 = 65;
    pub const CLT_G_STRING_CHECK: u16 = 66;
    pub const CLT_G_IN_APP_PURCHASE_TEST: u16 = 67;
    pub const CLT_G_VEHICLE_DEVELOPMENT: u16 = 68;
    pub const CLT_G_VEHICLE_BUY_PAINT: u16 = 69;
    pub const CLT_G_VEHICLE_SET_PAINT: u16 = 70;
    pub const L_CLT_NLD_TOKEN: u16 = 71;
    pub const CLT_G_CHECK_CHARACTER: u16 = 87;
    pub const G_CLT_ACTOR_LEGION: u16 = 88;
    pub const CLT_LG_LEGION_BATTLE_SIGN_UP: u16 = 89;
    pub const G_CLT_PVP_RECORDS: u16 = 90;
    pub const CLT_G_BATTLE_PASS_REWARD: u16 = 91;
    pub const CLT_B_ENTER_LEGION_BATTLEFIELD: u16 = 92;
    pub const CLT_G_BUY_BATTLE_PASS_LEVEL: u16 = 93;
    pub const CLT_G_REFRESH_SHOP: u16 = 128;
    pub const CLT_G_CLAIM_MONTHLY_PASS_REWARD: u16 = 130;
    pub const CLT_G_SIGN: u16 = 135;
    pub const CLT_G_TASK_CLAIM_ALL: u16 = 136;
    pub const CLT_G_SET_AVATAR: u16 = 140;
    pub const CLT_G_PHXH_GIFT_CODE: u16 = 141;
    pub const CLT_G_ACTIVITY_REQUEST: u16 = 142;
    pub const CLT_G_GET_SHOP_LIST: u16 = 143;
    pub const G_CLT_GET_SHOP_LIST: u16 = 144;
    pub const CLT_G_USE_ITEMS: u16 = 145;
    pub const CLT_G_SET_LOCK_STATUS: u16 = 146;
    pub const G_CLT_ACTOR_ACTIVITY: u16 = 147;
    pub const G_CLT_LOGIN_READY: u16 = 148;
    pub const CLT_G_LOGIN: u16 = 149;
    pub const G_CLT_SHOP_RED_DOT: u16 = 150;
    pub const CLT_G_POST_FIGHT_DATA: u16 = 151;
    pub const G_CLT_ACTOR_MUSIC_BOX: u16 = 152;
    pub const CLT_G_ACTOR_MUSIC_BOX_COLLECT: u16 = 153;
    pub const CLT_G_POST_TASK: u16 = 154;
    pub const G_CLT_DAY_CHANGE: u16 = 155;
    pub const CLT_G_BIND_FACEBOOK: u16 = 156;
    pub const CLT_G_BIND_MAIL: u16 = 157;
    pub const CLT_G_CHARACTER_COLLECT_REWARD: u16 = 158;
    pub const CLT_G_ENTER_TRAINING_LEVEL: u16 = 159;
    pub const CLT_G_EXIT_TRAINING_LEVEL: u16 = 160;
    pub const G_CLT_ACTOR_DISPATCH: u16 = 164;
    pub const CLT_G_DISPATCH_START: u16 = 165;
    pub const CLT_G_DISPATCH_CANCEL: u16 = 166;
    pub const CLT_G_DISPATCH_CLAIM: u16 = 167;
    pub const CLT_G_CREATE_TRAINING_TEAM: u16 = 168;
    pub const CLT_G_DISASSEMBLE_ITEM: u16 = 169;
    pub const CLT_G_LEGION_PVE_BATTLE_DATA: u16 = 170;
    pub const G_CLT_ACTOR_LEGION_PVE: u16 = 171;
    pub const CLT_G_CREATE_DISPATCH_TEAM: u16 = 172;
    pub const CLT_G_DISPATCH_ACCELERATE: u16 = 173;
    pub const CLT_G_IN_APP_PRE_PURCHASE: u16 = 174;
    pub const CLT_G_CHECK_ITEM: u16 = 175;
    pub const CLT_G_RAFFLE_LOG: u16 = 176;
    pub const G_CLT_RAFFLE_LOG: u16 = 177;
    pub const CLT_G_PVP_SEASON_VIEW: u16 = 178;
    pub const CLT_G_TASK_EVENT_COUNT: u16 = 179;
    pub const CLT_G_LEVEL_STAR_REWARD: u16 = 180;
    pub const CLT_G_BATTLE_PASS_SEASON_VIEW: u16 = 181;
    pub const CLT_ML_CLAIM_BATTLE_PASS_MAIL_ITEMS: u16 = 182;
    pub const G_CLT_REFUND_PUNISH: u16 = 183;
    pub const CLT_G_INTERACTION: u16 = 184;
    pub const G_CLT_ACTOR_AVATAR: u16 = 185;
    pub const G_CLT_BATTLE_RESULT: u16 = 186;
    pub const G_CLT_UNLOCK_HEAD_IDLIST: u16 = 187;
    pub const G_CLT_CHARACTER_MODIFY_ID: u16 = 188;
    pub const CLT_G_SET_ATK_TEAM_FOR_PVP: u16 = 190;
    pub const CLT_G_SET_PURCHASE_AGE_TIER: u16 = 191;
}

pub mod actor_prop {
    pub const ACCOUNT_ID: u32 = 0;
    pub const ACTOR_ID: u32 = 1;
    pub const NICKNAME: u32 = 2;
    pub const HEAD_ICON: u32 = 3;
    pub const CREATE_TIME: u32 = 4;
    pub const LAST_LOGIN: u32 = 5;
    pub const SET_NICK_TIME: u32 = 6;
    pub const LOGOUT_TIME: u32 = 7;
    pub const LEVEL: u32 = 8;
    pub const EXP: u32 = 9;
    pub const LOCAL_ACCOUNT: u32 = 10;
    pub const BIRTHDAY: u32 = 11;
    pub const DESC: u32 = 12;
    pub const AVATAR: u32 = 13;
    pub const PHONE: u32 = 14;
    pub const IP: u32 = 15;
    pub const ALOGIN_TYPE: u32 = 16;
    pub const AMAIL: u32 = 17;
    pub const AFACEBOOK: u32 = 18;
    pub const AUTH_PI: u32 = 19;
    pub const TOTAL_ONLINE_TIME: u32 = 20;
    pub const LAST_PAY_TIME: u32 = 21;
    pub const TOTAL_PAY_AMOUNTS: u32 = 22;
    pub const AP_MAX: u32 = 23;
}
pub mod logic_id {
    pub const DAY_CHANGE_TIME: u32 = 0;
    pub const ENERGY_RECOVER_TIME: u32 = 4;
    pub const WEEK_CHANGE_TIME: u32 = 5;
    pub const LAST_MAIL_ID: u32 = 6;
    pub const SIGN_COUNT: u32 = 7;
    pub const MONTH_CHANGE_TIME: u32 = 8;
    pub const NEW_GUIDE_PROGRESS: u32 = 11;
    pub const ADULT_AUTH_STATUS: u32 = 12;
    pub const EXCHANGE_ITEM_COUNT: u32 = 13;
    pub const BATTLE_PASS_WEEK_EXP_LIMIT: u32 = 14;
    pub const BATTLE_PASS_ID: u32 = 15;
    pub const BATTLE_PASS_IS_ADVANCED: u32 = 16;
    pub const BATTLE_PASS_LEVEL: u32 = 17;
    pub const BATTLE_PASS_REWARD_LEVEL: u32 = 18;
    pub const BATTLE_PASS_ADVANCED_REWARD_LEVEL: u32 = 19;
    pub const BATTLE_PASS_EXP: u32 = 20;
    pub const MONTHLY_PASS_ID: u32 = 21;
    pub const MONTHLY_PASS_VALIDITY: u32 = 22;
    pub const MONTHLY_PASS_REWARD_STATUS: u32 = 23;
    pub const SIGN_TIME: u32 = 24;
    pub const NOVICE_PROCESS_ID: u32 = 25;
    pub const LOCK_STATUS: u32 = 26;
    pub const PREMIUM_END_TIME: u32 = 27;
    pub const PREMIUM_PVP_COUNT: u32 = 28;
    pub const MONTHLY_PASS_CLAIM_TIME: u32 = 29;
    pub const MONTHLY_PASS_SEND_INVALID_MAIL: u32 = 30;
    pub const FIX_VERSION: u32 = 31;
    pub const ADULT_TIME: u32 = 32;
    pub const FORBID_RENAME_STATUS: u32 = 33;
    pub const FORBID_RENAME_END_TIME: u32 = 34;
    pub const FACTION_REWARD_START: u32 = 100;
    pub const FACTION_REWARD_END: u32 = 200;
    pub const BUFF_REWARD_COUNT_RATE: u32 = 201;
    pub const BUFF_SHORTEN_DISPATCH_TIME: u32 = 202;
    pub const BUFF_ADDITIONAL_REWARDS: u32 = 203;
    pub const REFUND_PUNISHMENT_LEVEL: u32 = 204;
    pub const REFUND_PUNISHMENT_TIME: u32 = 205;
    pub const REFUND_PUNISHMENT_AMOUNT: u32 = 206;
    pub const IDENTITY_AUTH_STATUS: u32 = 207;
    pub const TOTAL_LOGIN_DAYS: u32 = 208;
    pub const CBTRECORD: u32 = 209;
    pub const BATTLE_PASS_SEASON_VIEW: u32 = 210;
    pub const CBTREBATE_STATUS: u32 = 211;
    pub const LID_MAX: u32 = 5000;
}
pub mod op_result {
    pub const OK: u32 = 0;
    pub const TOO_FAST: u32 = 1;
    pub const TXT_HAS_INVALID_CHAR: u32 = 2;
    pub const RETRY: u32 = 3;
    pub const ACTOR_DATA_NOT_EXIST: u32 = 4;
    pub const PATH_NOT_EXIST: u32 = 5;
    pub const ITEM_CFG_ERROR: u32 = 10000;
    pub const ITEM_CFG_TYPE_ERROR: u32 = 10001;
    pub const ITEM_CFG_SYSTEM_ERROR: u32 = 10002;
    pub const ITEM_CANNOT_USE: u32 = 10003;
    pub const ITEM_NOT_ENOUGH: u32 = 10004;
    pub const ITEM_SELECTED_NOT_EXIST: u32 = 10005;
    pub const ITEM_CFG_NOT_EXIST: u32 = 10006;
    pub const ITEM_EXCHANGE_PARAM_ERROR: u32 = 10007;
    pub const ITEM_ALBUM_NOT_EXIST: u32 = 10008;
    pub const ITEM_ALBUM_IS_UNLOCKED: u32 = 10009;
    pub const EXCHANGE_ITEM_STAMINA_COUNT_LIMIT: u32 = 10010;
    pub const ACTOR_LEVEL_NOT_ENOUGH: u32 = 10011;
    pub const SIGN_SCHEMA_ERROR: u32 = 10012;
    pub const SIGN_DONE: u32 = 10013;
    pub const ITEM_USE_COUNT_ERROR: u32 = 10014;
    pub const ITEM_USE_PARAM_ERROR: u32 = 10015;
    pub const CHARACTER_NOT_EXIST: u32 = 20000;
    pub const CHARACTER_LEVEL_FULL: u32 = 20001;
    pub const CHARACTER_BREAK_CFG_ERROR: u32 = 20002;
    pub const CHARACTER_UPGRADE_LEVEL_PARAM_ERROR: u32 = 20003;
    pub const CHARACTER_UPGRADE_LEVEL_EXP_NOT_ENOUGH: u32 = 20004;
    pub const CHARACTER_UPGRADE_TYPE_ERROR: u32 = 20005;
    pub const CHARACTER_BREAK_CFG_COUNT_ERROR: u32 = 20006;
    pub const CHARACTER_UPGRADE_LEVEL_ITEM_NOT_ENOUGH: u32 = 20007;
    pub const VEHICLE_NOT_EXIST: u32 = 20008;
    pub const VEHICLE_UPGRADE_TYPE_ERROR: u32 = 20009;
    pub const VEHICLE_UPGRADE_CFG_ERROR: u32 = 20010;
    pub const VEHICLE_UPGRADE_FULL: u32 = 20011;
    pub const VEHICLE_UPGRADE_COST_NOT_ENOUGH: u32 = 20012;
    pub const VEHICLE_UPGRADE_PARAM_ERROR: u32 = 20013;
    pub const CHARACTER_UPGRADE_ITEM_NOT_ENOUGH: u32 = 20014;
    pub const CHARACTER_LEVEL_INVALID: u32 = 20015;
    pub const CHARACTER_BREAK_LEVEL_INVALID: u32 = 20016;
    pub const CHARACTER_AWAKE_LEVEL_INVALID: u32 = 20017;
    pub const CHARACTER_LEVEL_CANNOT_HIGHER_THEN_ACTOR: u32 = 20018;
    pub const CHARACTER_COLLECT_REWARD_PARAM_ERROR: u32 = 20019;
    pub const CHARACTER_COLLECT_REWARD_ALREADY_CLAIMED: u32 = 20020;
    pub const CHARACTER_COLLECT_REWARD_CONFIG_ERROR: u32 = 20021;
    pub const TEAM_NAME_IS_TOO_LONG: u32 = 20113;
    pub const TEAM_CHARACTER_IDERROR: u32 = 20114;
    pub const TEAM_CHARACTER_NOT_EXIST: u32 = 20115;
    pub const TEAM_VEHICLE_NOT_EXIST: u32 = 20116;
    pub const TEAM_CREATE_INDEX_ERROR: u32 = 20117;
    pub const TEAM_NOT_EXIST: u32 = 20118;
    pub const TEAM_MEMBER_EMPTY: u32 = 20119;
    pub const TEAM_PLAYER_SKILL_IDERROR: u32 = 20120;
    pub const TEAM_PLAYER_SKILL_INVALID: u32 = 20121;
    pub const TEAM_CHARACTER_NOT_COMMANDER: u32 = 20122;
    pub const TEAM_ACTOR_LEVEL_CFG_ERROR: u32 = 20123;
    pub const TEAM_LEADERSHIP_COST_TOO_MUCH: u32 = 20124;
    pub const TEAM_MARK_NOT_EXIST: u32 = 20125;
    pub const TEAM_CHARACTER_JOB_ERROR: u32 = 20126;
    pub const TEAM_COUNT_ERROR: u32 = 20127;
    pub const TEAM_CHARACTER_COUNT_ERROR: u32 = 20128;
    pub const TEAM_JOB_COUNT_ERROR: u32 = 20129;
    pub const TEAM_FACTION_COUNT_ERROR: u32 = 20130;
    pub const TEAM_VEHICLE_COUNT_ERROR: u32 = 20131;
    pub const TEAM_TRAINING_LEVEL_ERROR: u32 = 20132;
    pub const TEAM_CHARACTER_IDS_ERROR: u32 = 20133;
    pub const UNLOCK_SCHEMA_NOTFOUND: u32 = 21000;
    pub const UNLOCK_TYPE_ERROR: u32 = 21001;
    pub const UNLOCK_CHECK_NOT_HANDLER: u32 = 21002;
    pub const UNLOCK_CHARACTER_NOT_EXIST: u32 = 21003;
    pub const LEVEL_IS_RUNNING: u32 = 22000;
    pub const LEVEL_SCHEMA_NOT_EXIST: u32 = 22001;
    pub const LEVEL_EXIT_INVALID: u32 = 22002;
    pub const LEVEL_STAR_INVALID: u32 = 22003;
    pub const LEVEL_ITEM_NOT_ENOUGH: u32 = 22004;
    pub const LEVEL_STAR_IS_TOO_LARGE: u32 = 22005;
    pub const LEVEL_CHAPTER_NOT_EXIST: u32 = 22006;
    pub const LEVEL_CHAPTER_REWARD_INDEX_ERROR: u32 = 22007;
    pub const LEVEL_CHAPTER_REWARD_INDEX_INVALID: u32 = 22008;
    pub const LEVEL_CHAPTER_REWARD_STAR_NOT_ENOUGH: u32 = 22009;
    pub const LEVEL_NOT_PASSED: u32 = 22010;
    pub const LEVEL_SWEEP_STAR_NOT_ENOUGH: u32 = 22011;
    pub const LEVEL_SWEEP_NOT_OPEN: u32 = 22012;
    pub const LEVEL_SWEEP_COUNT_ERROR: u32 = 22013;
    pub const LEVEL_NO_REWARDS: u32 = 22014;
    pub const LEVEL_NOT_OPEN: u32 = 22015;
    pub const LEVEL_CHAPTER_COUNT_ERROR: u32 = 22016;
    pub const LEVEL_WEEKLY_CHAPTER_NOT_OPEN: u32 = 22017;
    pub const LEVEL_WEEKLY_COUNT_ERROR: u32 = 22018;
    pub const LEVEL_UNITS_DATA_ERROR: u32 = 22019;
    pub const LEVEL_TASK_DATA_ERROR: u32 = 22020;
    pub const LEVEL_TRAINING_ERROR: u32 = 22021;
    pub const LEVEL_TRAINING_SCHEMA_NOT_EXIST: u32 = 22022;
    pub const LEVEL_TRAINING_PLAYER_SKILL_IDERROR: u32 = 22023;
    pub const LEVEL_UNIT_REPEAT: u32 = 22024;
    pub const LEVEL_CHARACTER_COUNT_ERROR: u32 = 22025;
    pub const LEVEL_VEHICLE_COUNT_ERROR: u32 = 22026;
    pub const LEVEL_OP_COUNT_ERROR: u32 = 22027;
    pub const LEVEL_UP_CHARACTER_NOT_EXIST: u32 = 22028;
    pub const LEVEL_DAILY_COUNT_LIMIT: u32 = 22029;
    pub const DISPATCH_NOT_FINISH: u32 = 22050;
    pub const DISPATCH_SCHEMA_NOT_EXIST: u32 = 22051;
    pub const DISPATCH_NOT_EXIST: u32 = 22052;
    pub const DISPATCH_STATUS_ERROR: u32 = 22053;
    pub const DISPATCH_TEAMS_LIMIT: u32 = 22054;
    pub const DISPATCH_SCHEMA_ERROR: u32 = 22055;
    pub const DISPATCH_TEAM_RESTRICTION_ERROR: u32 = 22056;
    pub const DISPATCH_UNIT_RUNING: u32 = 22057;
    pub const DISPATCH_NO_TEAMS: u32 = 22058;
    pub const DISPATCH_MAP_NOT_EXIST: u32 = 22059;
    pub const DISPATCH_ACCELERATION_SCHEMA_NOT_EXIST: u32 = 22060;
    pub const DISPATCH_ACCELERATION_SCHEMA_ERROR: u32 = 22061;
    pub const DISPATCH_COST_NOT_ENOUGH: u32 = 22062;
    pub const DISPATCH_TEAM_PARAM_ERROR: u32 = 22063;
    pub const DISPATCH_NOT_FINISHED: u32 = 22064;
    pub const RAFFLE_GACHA_NOT_EXIST: u32 = 23000;
    pub const RAFFLE_POOL_NOT_EXIST: u32 = 23001;
    pub const RAFFLE_POOL_NOT_UNLOCK: u32 = 23002;
    pub const RAFFLE_COST_NOT_ENOUGH: u32 = 23003;
    pub const RAFFLE_SCHEMA_ERROR: u32 = 23004;
    pub const RAFFLE_DRAW_TYPE_ERROR: u32 = 23005;
    pub const RAFFLE_FREE_DRAW_INVALID: u32 = 23006;
    pub const RAFFLE_NO_MORE_FREE_COUNT: u32 = 23007;
    pub const RAFFLE_NO_MORE_COUNT: u32 = 23008;
    pub const RAFFLE_TICKET_NOT_ENOUGH: u32 = 23009;
    pub const RAFFLE_PARAM_ERROR: u32 = 23010;
    pub const RAFFLE_NO_PATIO_EXCHANGE: u32 = 23011;
    pub const RAFFLE_PATIO_INDEX_ERROR: u32 = 23012;
    pub const RAFFLE_NOT_ENOUGH_PATIO_COIN: u32 = 23013;
    pub const RAFFLE_COUNT_ERROR: u32 = 23014;
    pub const RAFFLE_NO_DISCOUNT: u32 = 23015;
    pub const RAFFLE_DISCOUNT_NOT_OPEN: u32 = 23016;
    pub const RAFFLE_DISCOUNT_CFG_NOT_EXIST: u32 = 23017;
    pub const MAIL_WAITTING_DATA: u32 = 24000;
    pub const MAIL_NOT_EXIST: u32 = 24001;
    pub const MAIL_NO_ITEMS: u32 = 24002;
    pub const MAIL_CLIAMED: u32 = 24003;
    pub const MAIL_CANT_DELETE_NO_CLAIMED: u32 = 24004;
    pub const PLAYER_SKILL_NOT_EXIST: u32 = 25000;
    pub const PLAYER_SKILL_IS_FULL: u32 = 25001;
    pub const PLAYER_SKILL_LAYER_NOT_OPEN: u32 = 25002;
    pub const PLAYER_SKILL_LAYER_CFG_ERROR: u32 = 25003;
    pub const PLAYER_SKILL_COST_NOT_ENOUGH: u32 = 25004;
    pub const PLAYER_SKILL_PARAM_ERROR: u32 = 25005;
    pub const NICKNAME_EXIST: u32 = 30000;
    pub const TASK_SCHEMA_NOT_EXIST: u32 = 30001;
    pub const TASK_ALREADY_CLAIMED: u32 = 30002;
    pub const TASK_NOT_DONE: u32 = 30003;
    pub const TASK_CHECK_TYPE_NOT_EXIST: u32 = 30004;
    pub const TASK_ACVITIVY_NOT_RUNNING: u32 = 30005;
    pub const TASK_ACVITIVY_DAY_INVALID: u32 = 30006;
    pub const SHOP_SCHEMA_NOT_EXIST: u32 = 31000;
    pub const SHOP_GOOD_SCHEMA_NOT_EXIST: u32 = 31001;
    pub const SHOP_NOT_EXIST: u32 = 31002;
    pub const SHOP_PARAM_ERROR: u32 = 31003;
    pub const SHOP_PURCHASE_COUNT_NOT_ENOUGH: u32 = 31004;
    pub const SHOP_ITEM_NOT_ENOUGH: u32 = 31005;
    pub const SHOP_CANNOT_PAY: u32 = 31006;
    pub const SHOP_GOOD_POOL_NOT_EXIST: u32 = 31007;
    pub const SHOP_SHOP_CHANGE_TYPE_NOT_EXIST: u32 = 31008;
    pub const SHOP_CANNOT_HAND_REFRESH: u32 = 31009;
    pub const SHOP_REFRESH_COUNT_LIMIT: u32 = 31010;
    pub const SHOP_REFRESH_PARAM_ERROR: u32 = 31011;
    pub const SHOP_PURCHASE_CONDITION_NOT_ENOUGH: u32 = 31012;
    pub const SHOP_REFRESH_ERROR: u32 = 31013;
    pub const SHOP_CHECK_NOT_UNLOCK: u32 = 31014;
    pub const PVP_CHARACTER_NOT_EXIST: u32 = 32000;
    pub const PVP_VEHICLE_NOT_EXIST: u32 = 32001;
    pub const PVP_NEED_CHARACTER_OR_VEHICLE: u32 = 32002;
    pub const PVP_SYSTEM_ERROR: u32 = 32003;
    pub const PVP_ACTOR_DATA_NOT_EXIST: u32 = 32004;
    pub const PVP_TEAM_DATA_NOT_EXIST: u32 = 32005;
    pub const PVP_TOO_FAST: u32 = 32006;
    pub const PVP_NO_RIVALS_DATA: u32 = 32007;
    pub const PVP_RIVAL_SELECTED: u32 = 32008;
    pub const PVP_RIVAL_NOT_EXIST: u32 = 32009;
    pub const PVP_COST_NOT_ENOUGH: u32 = 32010;
    pub const PVP_RESULT_STATUS_ERROR: u32 = 32011;
    pub const PVP_RESULT_KEY_ERROR: u32 = 32012;
    pub const PVP_CHARACTER_DUPLICATE: u32 = 32013;
    pub const PVP_CLOSED: u32 = 32014;
    pub const PVP_VEHICLE_DUPLICATE: u32 = 32015;
    pub const PVP_CHARACTER_COUNT_ERROR: u32 = 32016;
    pub const PVP_VEHICLE_COUNT_ERROR: u32 = 32017;
    pub const PVP_BUILDING_COUNT_ERROR: u32 = 32018;
    pub const PVP_BUILDING_NOT_EXIST: u32 = 32019;
    pub const PVP_NEW_NODE: u32 = 32020;
    pub const PVP_LEVEL_ERROR: u32 = 32021;
    pub const PVP_COUNT_ERROR: u32 = 32022;
    pub const PVP_DEFENCE_DATA_NOT_EXIST: u32 = 32023;
    pub const PVP_CHEAT: u32 = 32024;
    pub const PURCHASE_IOS_SIGNED_STRING_ERROR: u32 = 40001;
    pub const PURCHASE_HTTP_ERROR: u32 = 40002;
    pub const PURCHASE_FAILED: u32 = 40003;
    pub const PURCHASE_IOS_JSON_ERROR: u32 = 40004;
    pub const PURCHASE_ACTOR_OFFLINE: u32 = 40005;
    pub const PURCHASE_PRODUCT_IDERROR: u32 = 40006;
    pub const PURCHASE_TRANSACTION_DUPLICATE: u32 = 40007;
    pub const PURCHASE_PLATFORM_INVALID: u32 = 40008;
    pub const PURCHASE_APP_ACCOUNT_TOKEN_ERROR: u32 = 40009;
    pub const PURCHASE_DEBUG_RUN: u32 = 40010;
    pub const PURCHASE_PLAYER_UNDER_EIGHTEEN: u32 = 40011;
    pub const PURCHASE_MAX_COUNT_LIMIT: u32 = 40012;
    pub const PURCHASE_LOCKED: u32 = 40013;
    pub const PURCHASE_AGE_UNCONFIRMED: u32 = 40014;
    pub const PURCHASE_AGE_TIER_INVALID: u32 = 40015;
    pub const PURCHASE_MONTHLY_AMOUNT_LIMIT: u32 = 40016;
    pub const GIFT_CODE_PARAM_ERROR: u32 = 100001;
    pub const GIFT_CODE_CODE_ERROR: u32 = 100004;
    pub const GIFT_CODE_PARAM_ERROR2: u32 = 100005;
    pub const GIFT_CODE_COUNT_LIMIT: u32 = 100006;
    pub const GIFT_CODE_OUT_OF_DATE: u32 = 100008;
    pub const GIFT_CODE_NOT_OPEN: u32 = 100009;
    pub const GIFT_CODE_OUT_OF_SERVER: u32 = 100010;
    pub const GIFT_CODE_TOO_FAST: u32 = 100011;
    pub const GIFT_CODE_NOT_ENOUGH: u32 = 100012;
    pub const GIFT_CODE_AUTH_ERROR: u32 = 100013;
    pub const GIFT_CODE_BUSY: u32 = 100014;
    pub const GIFT_CODE_SEND_ITEM_ERROR: u32 = 100015;
    pub const GIFT_CODE_CODE_INVALID: u32 = 100016;
    pub const GIFT_CODE_COUNT_LIMIT2: u32 = 100017;
    pub const GIFT_CODE_SERVER_ERROR: u32 = 100018;
    pub const GIFT_CODE_SERVER_ERROR2: u32 = 100022;
    pub const GIFT_CODE_SERVER_ERROR3: u32 = 500001;
    pub const GIFT_CODE_SERVER_ERROR4: u32 = 500002;
    pub const VEHICLE_DEVELOPMENT_PARAM_ERROR: u32 = 500003;
    pub const VEHICLE_DEVELOPMENT_CHECK_NOT_UNLOCK: u32 = 500004;
    pub const VEHICLE_DEVELOPMENT_SCHEMA_NOT_EXIST: u32 = 500005;
    pub const VEHICLE_DEVELOPMENT_COMPONENT_NOT_EXIST: u32 = 500006;
    pub const VEHICLE_PAINT_SCHEMA_NOT_EXIST: u32 = 500007;
    pub const VEHICLE_PAINT_PARAM_ERROR: u32 = 500008;
    pub const VEHICLE_PAINT_VEHICLE_NOT_EXIST: u32 = 500009;
    pub const VEHICLE_PAINT_NOT_PAINT: u32 = 500010;
    pub const VEHICLE_PAINT_UNLOCK_TYPE_ERROR: u32 = 500011;
    pub const VEHICLE_PAINT_ITEM_NOT_ENOUGH: u32 = 500012;
    pub const LEGION_NO_JOINED: u32 = 500013;
    pub const LEGION_POSITION_MISMATCH: u32 = 500014;
    pub const LEGION_NOT_EXIST: u32 = 500015;
    pub const LEGION_JOIN_LEVEL_LIMIT_ERROR: u32 = 500016;
    pub const LEGION_HAVE_APPLIED: u32 = 500017;
    pub const LEGION_ALREADY_IN: u32 = 500018;
    pub const LEGION_GET_APPLY_LIST_ERROR: u32 = 500019;
    pub const LEGION_NOT_IN_APPLY_LIST: u32 = 500020;
    pub const LEGION_EXAMINE_STATUS_ERROR: u32 = 500021;
    pub const LEGION_NO_HAND_OVER_AUTHORITY: u32 = 500022;
    pub const LEGION_UPDATE_POSITION_ERROR: u32 = 500023;
    pub const LEGION_MEMBER_NOT_FOUND: u32 = 500024;
    pub const LEGION_TRANSFER_REGIMENTAL_COMMANDER_ERROR: u32 = 500025;
    pub const LEGION_ALREADY_JOINED: u32 = 500026;
    pub const LEGION_QUIT_ERROR: u32 = 500027;
    pub const LEGION_JOIN_ERROR: u32 = 500028;
    pub const LEGION_DISMISS_SELF_ERROR: u32 = 500029;
    pub const LEGION_PART_TYPE_ERROR: u32 = 500030;
    pub const LEGION_MEMBER_FULL: u32 = 500031;
    pub const LEGION_NAME_EXIST: u32 = 500032;
    pub const LEGION_MEMBER_NOT_ENOUGH: u32 = 500033;
    pub const LEGION_BATTLE_SIGNED: u32 = 500034;
    pub const LEGION_BATTLE_CAN_NOT_SIGN_UP: u32 = 500035;
    pub const LEGION_BATTLE_SYS_ERROR: u32 = 500036;
    pub const LEGION_CANNOT_DO_IN_BATTLE: u32 = 500037;
    pub const LEGION_POSITION_COUNT_LIMIT: u32 = 500038;
    pub const LEGION_BATTLE_CAN_NOT_SET_TEAM: u32 = 500039;
    pub const LEGION_BATTLE_NOT_SIGN_UP: u32 = 500040;
    pub const LEGION_BATTLE_MEMBER_NOT_EXIST: u32 = 500041;
    pub const LEGION_BATTLE_NOT_START: u32 = 500042;
    pub const LEGION_BATTLE_TARGET_POS_INVALID: u32 = 500043;
    pub const LEGION_BATTLE_TARGET_POS_CANNOT_MOVE: u32 = 500044;
    pub const LEGION_BATTLE_COMMAND_INVALID: u32 = 500046;
    pub const LEGION_BATTLE_TARGET_ACTOR_INVALID: u32 = 500047;
    pub const LEGION_BATTLE_CANNOT_DO_COMMAND: u32 = 500048;
    pub const LEGION_TAG_COUNT_LIMIT: u32 = 500049;
    pub const LEGION_BATTLE_CLOSED: u32 = 500050;
    pub const LEGION_NAME_LEN_ERROR: u32 = 500051;
    pub const LEGION_DISMISS_REGIMENTAL_COMMANDER_ERR: u32 = 500052;
    pub const LEGION_BATTLE_LOG_END: u32 = 500053;
    pub const LEGION_NAME_TXT_HAS_INVALID_CHAR: u32 = 500054;
    pub const LEGION_YOU_ALREADY_JOINED: u32 = 500055;
    pub const LEGION_HIRE_COUNT_EMPTY: u32 = 500056;
    pub const LEGION_HIRE_COUNT_ERROR: u32 = 500057;
    pub const LEGION_HIRE_NOT_INVALID: u32 = 500058;
    pub const LEGION_IS_HIRE_POSTED: u32 = 500059;
    pub const LEGION_HIRE_NOT_POST: u32 = 500060;
    pub const LEGION_MERCENARY_FULL: u32 = 500061;
    pub const LEGION_MERCENARY_APPLY_EXIST: u32 = 500062;
    pub const LEGION_MERCENARY_DONE: u32 = 500063;
    pub const LEGION_MERCENARY_APPLE_LEVEL_NOT_ENOUGH: u32 = 500064;
    pub const LEGION_MERCENARY_APPROVE_TARGET_NOT_EXIST: u32 = 500065;
    pub const LEGION_MERCENARY_LEGION_MEMBER_CAN_NOT_APPLY: u32 = 500066;
    pub const LEGION_TARGET_IS_MERCENARY: u32 = 500067;
    pub const LEGION_MERCENARY_IS_MEMBER: u32 = 500068;
    pub const LEGION_MERCENARY_CANNOT_SIGN_UP: u32 = 500069;
    pub const LEGION_MERCENARY_NOT_SIGN_UP: u32 = 500070;
    pub const LEGION_MERCENARY_SIGN_UP_STATUS_ERROR: u32 = 500071;
    pub const LEGION_MERCENARY_NOT_FOUND: u32 = 500072;
    pub const LEGION_MERCENARY_SORT_TYPE_ERROR: u32 = 500073;
    pub const LEGION_BATTLE_CANNOT_ATTACK_IN_BUILDING: u32 = 500074;
    pub const LEGION_MEMBER_STATUS_CANNOT_SET_SELECT: u32 = 500075;
    pub const LEGION_MEMBER_STATUS_CANNOT_SET_LOCK: u32 = 500076;
    pub const LEGION_SELECT_MEMBER_NOT_EXIST: u32 = 500077;
    pub const LEGION_MERCENARY_APPLY_EXIT_CANNOT_POST: u32 = 500078;
    pub const LEGION_SELECTED_MEMBER_FULL: u32 = 500079;
    pub const LEGION_MEMBER_STATUS_CANNOT_SET_UNSELECT: u32 = 500080;
    pub const LEGION_ACCOUNT_NOT_EXIST: u32 = 500081;
    pub const BATTLE_PASS_NO_JOINED: u32 = 510050;
    pub const BATTLE_PASS_NO_REWARDS: u32 = 510051;
    pub const BATTLE_PASS_CFG_ERROR: u32 = 510052;
    pub const BATTLE_PASS_BUY_LEVEL_COST_NOT_ENOUGH: u32 = 510053;
    pub const BATTLE_PASS_BUY_LEVEL_LIMIT: u32 = 510054;
    pub const MONTHLY_PASS_ALREADY_HAVE: u32 = 510060;
    pub const MONTHLY_PASS_CFG_NOT_EXIST: u32 = 510061;
    pub const MONTHLY_PASS_NOT_QUALIFIED: u32 = 510062;
    pub const MONTHLY_PASS_CLAIM_PARAM_ERROR: u32 = 510063;
    pub const MONTHLY_PASS_AWARD_CLAIMED: u32 = 510064;
    pub const MONTHLY_PASS_PURCHASE_MAX_TIME_ERROR: u32 = 510065;
    pub const ACTIVITY_SEVEN_DAY_SIGN_NO_SIGN_VALID: u32 = 520000;
    pub const ACTIVITY_SEVEN_DAY_SIGN_NO_MORE_SIGN: u32 = 520001;
    pub const ACTIVITY_SCHEMA_ERROR: u32 = 520002;
    pub const ACTIVITY_NOT_EXIST: u32 = 520003;
    pub const ACTIVITY_NOT_RUNNING: u32 = 520004;
    pub const ACTIVITY_NO_REWARD: u32 = 520005;
    pub const VEHICLE_DEVELOPMENT_ITEM_NOT_ENOUGH: u32 = 520006;
    pub const ACCOUNT_BIND_MAIL_EXIST: u32 = 530000;
    pub const ACCOUNT_BIND_FACEBOOK_EXIST: u32 = 530001;
    pub const ACCOUNT_BIND_PARAM_ERROR: u32 = 530002;
    pub const ACCOUNT_AUTH_ERROR: u32 = 530003;
    pub const ACCOUNT_REDIS_ERROR: u32 = 530004;
    pub const ACCOUNT_DATA_ERROR: u32 = 530005;
    pub const ACCOUNT_SYSTEM_ERROR: u32 = 530006;
    pub const ACCOUNT_VERIFY_EMAIL_ERROR: u32 = 530007;
    pub const LEGION_PVE_SEASON_SCHEMA_ERROR: u32 = 540000;
    pub const LEGION_PVE_CLOSED: u32 = 540001;
    pub const LEGION_PVE_MAP_IDERROR: u32 = 540002;
    pub const LEGION_PVE_MAP_SCHEMA_ERROR: u32 = 540003;
    pub const LEGION_PVE_MAP_COST_NOT_ENOUGH: u32 = 540004;
    pub const LEGION_PVE_TEAM_COUNT_ERROR: u32 = 540005;
    pub const LEGION_PVE_TEAM_CHARACTER_SCHEMA_ERROR: u32 = 540006;
    pub const LEGION_PVE_TEAM_UNIT_DUPLICATE: u32 = 540007;
    pub const LEGION_PVE_TEAM_VEHICLE_SCHEMA_ERROR: u32 = 540008;
    pub const LEGION_PVE_TEAM_POWER_SCORE_ERROR: u32 = 540009;
    pub const LEGION_PVE_BATTLE_EXIST: u32 = 540010;
    pub const LEGION_PVE_MAP_NOT_UNLOCK: u32 = 540011;
    pub const LEGION_PVE_BATTLE_NOT_EXIST: u32 = 540012;
    pub const LEGION_PVE_CHESSMAN_SCHEMA_ERROR: u32 = 540013;
    pub const LEGION_PVE_CHESSMAN_ERROR: u32 = 540014;
    pub const LEGION_PVE_RESURRECTION_PARAM_ERROR: u32 = 540015;
    pub const LEGION_PVE_RESURRECTION_TARGET_NOT_EXIST: u32 = 540016;
    pub const LEGION_PVE_RESURRECTION_TARGET_NOT_DEAD: u32 = 540017;
    pub const LEGION_PVE_RESURRECTION_ITEM_NOT_ENOUGH: u32 = 540018;
    pub const BUFF_SCHEMA_NOT_EXIST: u32 = 550001;
    pub const PREMIUM_ACCOUNT_PURCHASE_MAX_TIME_ERROR: u32 = 560000;
    pub const PREMIUM_ACCOUNT_NOT_ACTIVATED: u32 = 560001;
    pub const IDENTITY_AUTH_FAILED: u32 = 600000;
    pub const IDENTITY_AUTH_SYSTEM_ERROR: u32 = 601001;
    pub const IDENTITY_AUTH_IP_ERROR: u32 = 601005;
    pub const IDENTITY_AUTH_PARAM_ERROR: u32 = 601012;
    pub const IDENTITY_AUTH_IDNUM_ERROR: u32 = 602001;
    pub const IDENTITY_AUTH_NAME_ERROR: u32 = 602005;
}
pub mod login_result {
    pub const SUCCESS: u32 = 0;
    pub const SYSTEM_ERROR: u32 = 1;
    pub const REDIS_ERROR: u32 = 2;
    pub const LROTHER_LOGIN: u32 = 3;
    pub const DBERROR: u32 = 4;
    pub const ACTOR_IDERROR: u32 = 5;
    pub const LOGIN_KEY_ERROR: u32 = 6;
    pub const LOGIN_LOCK: u32 = 7;
    pub const LROTHER_LOGIN_GAME: u32 = 8;
    pub const STATUS_ERROR: u32 = 9;
    pub const LOGIN_AUTH_ERROR: u32 = 10;
    pub const LOGIN_PARAM_ERROR: u32 = 11;
    pub const RELOGIN_TIMEOUT: u32 = 12;
    pub const RELOGIN_KEY_INVALID: u32 = 13;
    pub const RELOGIN_STATUS_ERROR: u32 = 14;
    pub const ACCOUNT_INVALID: u32 = 15;
    pub const SERVER_NOT_OPEN: u32 = 16;
    pub const ACCOUNT_IS_BAN: u32 = 17;
    pub const LR_TOO_FAST: u32 = 18;
    pub const MAIL_CODE_ERROR: u32 = 19;
    pub const MAIL_ACCOUNT_EXIST: u32 = 20;
    pub const MAIL_ACCOUNT_NOT_EXIST: u32 = 21;
}
pub mod level_star_status {
    pub const LSS_NONE: u32 = 0;
    pub const LSS_DONE: u32 = 1;
    pub const LSS_REWARDED: u32 = 2;
}
pub mod task_status {
    pub const TSINVALID: u32 = 0;
    pub const NEW_TASK: u32 = 1;
    pub const TSCLAIMED: u32 = 2;
    pub const DONE: u32 = 3;
}
pub mod mail_status {
    pub const NEW: u32 = 0;
    pub const OPENED: u32 = 1;
    pub const CLIAMED: u32 = 2;
}
pub mod item_source {
    pub const LEVEL_PASS_NORMAL: u32 = 0;
    pub const LEVEL_PASS_FIRST: u32 = 1;
    pub const LEVEL_PASS_STAR1: u32 = 2;
    pub const LEVEL_PASS_STAR2: u32 = 3;
    pub const LEVEL_PASS_STAR3: u32 = 4;
    pub const CHAPTER_STAR: u32 = 5;
    pub const RAFFLE: u32 = 6;
    pub const GIFT_CODE: u32 = 7;
    pub const MAIL_ITEM: u32 = 8;
    pub const TASK: u32 = 9;
    pub const SHOP_PURCHASE: u32 = 10;
    pub const PATIO_EXCHANGE: u32 = 11;
    pub const CURRENCY_SHOP: u32 = 12;
    pub const USE_ITEM: u32 = 13;
    pub const USE_ITEM_CHEST: u32 = 14;
    pub const USE_SELECTABLE_CHEST: u32 = 15;
    pub const EXCHANGE_ITEM: u32 = 16;
    pub const PVP_BATTLE: u32 = 17;
    pub const LEVEL_UP: u32 = 18;
    pub const PHXH_PAYMENT: u32 = 19;
    pub const BATTLE_PASS: u32 = 20;
    pub const BUY_MONTHLY_PASS: u32 = 21;
    pub const MONTHLY_PASS_REWARD: u32 = 22;
    pub const LEVEL_PASS_RANDOM: u32 = 23;
    pub const SIGN: u32 = 24;
    pub const ACTIVITY: u32 = 25;
    pub const LIKELY_LEVEL_UP: u32 = 26;
    pub const DAILY_REFRESH: u32 = 27;
    pub const MANAGER_SERVER: u32 = 28;
    pub const PHXH_GIFT_CODE: u32 = 29;
    pub const TEST_INIT: u32 = 30;
    pub const BUY_ALBUM: u32 = 31;
    pub const TAP_TAP_GIFT_CODE: u32 = 32;
    pub const IN_APP_PURCHASE_TEST: u32 = 33;
    pub const ADD_CHARACTER: u32 = 34;
    pub const ADD_LIKELY_EXP: u32 = 35;
    pub const VEHICLE_BUY_PAINT: u32 = 36;
    pub const OFFLINE_DURATION: u32 = 37;
    pub const SACTOR_BORN: u32 = 38;
    pub const CHARACTER_AWAKING: u32 = 39;
    pub const CHARACTER_BREAK: u32 = 40;
    pub const VEHICLE_DEVELOPMENT: u32 = 41;
    pub const UPGRADE_SKILL_LEVEL: u32 = 42;
    pub const LIKELY_EXP: u32 = 43;
    pub const REFRESH_SHOP: u32 = 44;
    pub const BUY_BATTLE_PASS_LEVEL: u32 = 45;
    pub const TASK_SYSTEM: u32 = 46;
    pub const CHARACTER_LEVEL_UP: u32 = 47;
    pub const LEGION_BATTLE_PRIZE: u32 = 48;
    pub const ITEM_OVERFLOW: u32 = 49;
    pub const LEGION_MERCENARY: u32 = 50;
    pub const CHARACTER_COLLECT: u32 = 51;
    pub const TRAINING_LEVEL: u32 = 52;
    pub const DISPATCH_LEVEL: u32 = 53;
    pub const LEGION_PVE_LOSE: u32 = 54;
    pub const LEGION_PVE_NORMAL_REWARD: u32 = 55;
    pub const LEGION_PVE_FIRST_REWARD: u32 = 56;
    pub const LEGION_PVE_MILITARY_REWARD: u32 = 57;
    pub const DISASSEMBLE_ITEM: u32 = 58;
    pub const LEGION_PVE_RESURRECTION: u32 = 59;
    pub const IS_LEGION_PVE_SEASON_CHANGE: u32 = 60;
    pub const DISPATCH_LEVEL_FIRST: u32 = 61;
    pub const DISPATCH_ACCELERATE: u32 = 62;
    pub const PATIO_COIN_EXCHANGE: u32 = 63;
    pub const PURCHASE_RAFFLE: u32 = 64;
    pub const BUY_BATTLE_PASS: u32 = 65;
    pub const BUY_UPGRADE_BATTLE_PASS: u32 = 66;
    pub const LEVEL_PASS_PREMIUM: u32 = 67;
    pub const RAFFLE_CHANGE: u32 = 68;
    pub const CBTREBATE_REWARD: u32 = 69;
    pub const BATTLE_PASS_MAIL: u32 = 70;
    pub const BUY_LEVEL_PASS_PREMIUM: u32 = 71;
    pub const SRC_FIX_VERSION: u32 = 72;
    pub const LEVEL_PASS_GOLD_VEHICLE: u32 = 73;
    pub const ACTIVITY_GACHA_END_EXCHANGE: u32 = 74;
    pub const ACTIVITY_SHOP_END_EXCHANGE: u32 = 75;
    pub const MAX: u32 = 76;
}
pub mod update_type {
    pub const UP_NONE: u32 = 0;
    pub const UP_ALL: u32 = 1;
    pub const UP_REQUEST: u32 = 2;
    pub const UP_CHANGE: u32 = 3;
    pub const UP_LOGIN: u32 = 4;
    pub const UP_NEWS: u32 = 5;
    pub const UP_CLEAR: u32 = 6;
}
pub mod disconnect_reason {
    pub const DR_NONE: u32 = 0;
    pub const FULL: u32 = 1;
    pub const HTTIMEOUT: u32 = 2;
    pub const SERVER_DOWN: u32 = 3;
    pub const MSG_INVALID: u32 = 4;
    pub const LOGIN_ERROR: u32 = 5;
    pub const DRCLIENT_LOGIN: u32 = 6;
    pub const AUTH_ERROR: u32 = 7;
    pub const PLAYER_UNDER_EIGHTEEN: u32 = 8;
    pub const DR_ACCOUNT_IS_BAN: u32 = 9;
    pub const FIGHT_DATA_ERROR: u32 = 10;
    pub const VERSION_ERROR: u32 = 11;
    pub const MSG_INVALID_NOT_ROBOT: u32 = 12;
    pub const MSG_INVALID_RELOGIN: u32 = 13;
    pub const MSG_INVALID_HANDSHAKE: u32 = 14;
    pub const MSG_INVALID_IDMAX: u32 = 15;
    pub const MSG_INVALID_IDHANDLER: u32 = 16;
    pub const MSG_INVALID_DEST: u32 = 17;
    pub const MSG_INVALID_SERVER_TYPE: u32 = 18;
}
pub mod login_type {
    pub const NONE: u32 = 0;
    pub const PHXH: u32 = 1000;
    pub const TAP_TAP: u32 = 1001;
    pub const FIREBASE: u32 = 1002;
    pub const PHXHPHONE: u32 = 1003;
    pub const BILI_BILI: u32 = 1004;
    pub const APPLE: u32 = 1005;
    pub const TOURIST: u32 = 1006;
    pub const MAIL: u32 = 1007;
    pub const HARMONY: u32 = 1008;
    pub const QUICK_SDK: u32 = 1009;
}
pub mod upgrade_type {
    pub const UT_NONE: u32 = 0;
    pub const UT_LEVEL: u32 = 1;
    pub const UT_BREAK: u32 = 2;
    pub const UT_ULTRA_SKILL: u32 = 3;
    pub const UT_AWAKE: u32 = 4;
    pub const UI_MAX: u32 = 5;
}
pub mod dispatch_status {
    pub const DSTATUS_NONE: u32 = 0;
    pub const DSTATUS_RUNING: u32 = 1;
    pub const DSTATUS_FINISH: u32 = 2;
    pub const DSTATUS_CLAIM: u32 = 3;
}
pub mod messages {
    use super::{PbReader, PbResult, PbWriter, WireType};
    pub trait ProtoMessage: Sized {
        fn encode(&self) -> Vec<u8>;
        fn decode(data: &[u8]) -> PbResult<Self>;
    }

    trait ProtoScalar: Default {
        fn write(&self, field: u32, writer: &mut PbWriter);
        fn read(&mut self, wire: WireType, reader: &mut PbReader<'_>) -> PbResult<()>;
    }
    macro_rules! scalar {
        ($ty:ty, $write:ident, $read:ident, $wire:ident) => {
            impl ProtoScalar for $ty {
                fn write(&self, f: u32, w: &mut PbWriter) {
                    w.$write(f, *self)
                }
                fn read(&mut self, t: WireType, r: &mut PbReader<'_>) -> PbResult<()> {
                    if t == WireType::$wire {
                        *self = r.$read()?;
                    } else {
                        r.skip_field(t)?;
                    }
                    Ok(())
                }
            }
        };
    }
    scalar!(u32, write_u32, read_u32, Varint);
    scalar!(u64, write_u64, read_u64, Varint);
    scalar!(i32, write_i32, read_i32, Varint);
    scalar!(i64, write_i64, read_i64, Varint);
    scalar!(bool, write_bool, read_bool, Varint);
    scalar!(f32, write_f32, read_f32, Fixed32);
    scalar!(f64, write_f64, read_f64, Fixed64);
    impl ProtoScalar for String {
        fn write(&self, f: u32, w: &mut PbWriter) {
            w.write_str(f, self)
        }
        fn read(&mut self, t: WireType, r: &mut PbReader<'_>) -> PbResult<()> {
            if t == WireType::LengthDelimited {
                *self = r.read_str()?.to_owned();
            } else {
                r.skip_field(t)?;
            }
            Ok(())
        }
    }
    trait ProtoRepeated: Default {
        fn write(&self, field: u32, w: &mut PbWriter);
        fn read(&mut self, wire: WireType, r: &mut PbReader<'_>) -> PbResult<()>;
    }
    macro_rules! repeated_varint {
        ($ty:ty,$writer:ident) => {
            impl ProtoRepeated for Vec<$ty> {
                fn write(&self, f: u32, w: &mut PbWriter) {
                    w.$writer(f, self)
                }
                fn read(&mut self, t: WireType, r: &mut PbReader<'_>) -> PbResult<()> {
                    match t {
                        WireType::LengthDelimited => {
                            for v in r.read_packed_varints()? {
                                self.push(v as $ty);
                            }
                        }
                        WireType::Varint => self.push(r.read_varint()? as $ty),
                        _ => r.skip_field(t)?,
                    }
                    Ok(())
                }
            }
        };
    }
    repeated_varint!(u32, write_packed_u32);
    repeated_varint!(u64, write_packed_u64);
    repeated_varint!(i32, write_packed_i32);
    repeated_varint!(i64, write_packed_i64);
    impl ProtoRepeated for Vec<String> {
        fn write(&self, f: u32, w: &mut PbWriter) {
            for v in self {
                w.write_repeated_str(f, v)
            }
        }
        fn read(&mut self, t: WireType, r: &mut PbReader<'_>) -> PbResult<()> {
            if t == WireType::LengthDelimited {
                self.push(r.read_str()?.to_owned());
            } else {
                r.skip_field(t)?;
            }
            Ok(())
        }
    }

    macro_rules! write_field {
        (scalar,$v:expr,$f:expr,$w:expr) => {
            ProtoScalar::write($v, $f, $w)
        };
        (repeated,$v:expr,$f:expr,$w:expr) => {
            ProtoRepeated::write($v, $f, $w)
        };
        (repeated_string,$v:expr,$f:expr,$w:expr) => {
            ProtoRepeated::write($v, $f, $w)
        };
        (bytes,$v:expr,$f:expr,$w:expr) => {
            $w.write_bytes($f, $v)
        };
        (nested,$v:expr,$f:expr,$w:expr) => {
            if let Some(m) = $v {
                $w.write_message($f, &m.encode())
            }
        };
        (repeated_nested,$v:expr,$f:expr,$w:expr) => {
            for m in $v {
                $w.write_message($f, &m.encode())
            }
        };
    }
    macro_rules! read_field {
        (scalar,$v:expr,$t:expr,$r:expr,$ty:ty) => {
            ProtoScalar::read($v, $t, $r)
        };
        (repeated,$v:expr,$t:expr,$r:expr,$ty:ty) => {
            ProtoRepeated::read($v, $t, $r)
        };
        (repeated_string,$v:expr,$t:expr,$r:expr,$ty:ty) => {
            ProtoRepeated::read($v, $t, $r)
        };
        (bytes,$v:expr,$t:expr,$r:expr,$ty:ty) => {{
            if $t == WireType::LengthDelimited {
                $v.extend_from_slice($r.read_bytes()?);
            } else {
                $r.skip_field($t)?;
            }
            Ok(())
        }};
        (nested,$v:expr,$t:expr,$r:expr,$ty:ty) => {{
            if $t == WireType::LengthDelimited {
                *$v = Some(<$ty as ProtoMessage>::decode($r.read_bytes()?)?);
            } else {
                $r.skip_field($t)?;
            }
            Ok(())
        }};
        (repeated_nested,$v:expr,$t:expr,$r:expr,$ty:ty) => {{
            if $t == WireType::LengthDelimited {
                (*$v).push(<$ty as ProtoMessage>::decode($r.read_bytes()?)?);
            } else {
                $r.skip_field($t)?;
            }
            Ok(())
        }};
    }
    macro_rules! field_type {
        (scalar,$ty:ty)=>{$ty};
        (repeated,$ty:ty)=>{$ty};
        (repeated_string,$ty:ty)=>{$ty};
        (bytes,$ty:ty)=>{$ty};
        (nested,$ty:ty)=>{Option<$ty>};
        (repeated_nested,$ty:ty)=>{Vec<$ty>};
    }

    macro_rules! proto_struct {
        ($name:ident { $($field:ident : $kind:ident ($ty:ty) = $tag:literal),* $(,)? }) => {
            #[derive(Clone,Debug,Default,PartialEq)]
            pub struct $name { $(pub $field:field_type!($kind,$ty)),* }
            impl ProtoMessage for $name {
                fn encode(&self)->Vec<u8>{let mut w=PbWriter::new();$(write_field!($kind,&self.$field,$tag,&mut w);)*w.finish()}
                fn decode(data:&[u8])->PbResult<Self>{
                    let mut r=PbReader::new(data);let mut v=Self::default();
                    while !r.is_empty(){let(f,t)=r.read_key().ok_or(super::PbError::InvalidKey)?;match f{$($tag=>read_field!($kind,&mut v.$field,t,&mut r,$ty)?,)*_=>r.skip_field(t)?}}
                    Ok(v)
                }
            }
        };
    }
    proto_struct! { CltGtHandshake {
        server_id: scalar(u32) = 1,
        client_public_key: scalar(u64) = 2
    } }
    proto_struct! { GtCltHandshake {
        server_id: scalar(u32) = 1,
        server_public_key: scalar(u64) = 2
    } }
    proto_struct! { CltGtHeartbeat {
        time: scalar(u64) = 1
    } }
    proto_struct! { GtCltHeartbeat {
        client_time: scalar(u64) = 1,
        server_time: scalar(u64) = 2
    } }
    proto_struct! { GtCltDisconnect {
        reason: scalar(i32) = 1
    } }
    proto_struct! { CltLLogin {
        login_type: scalar(u32) = 1,
        login_datas: repeated_string(Vec<String>) = 2,
        login_key: scalar(String) = 3,
        ip: scalar(String) = 4,
        platform: scalar(u32) = 5,
        identity_key: scalar(String) = 6,
        channel: scalar(String) = 7,
        adjust_adid: scalar(String) = 8,
        caid: scalar(String) = 9,
        oaid: scalar(String) = 10,
        imei: scalar(String) = 11,
        idfa: scalar(String) = 12,
        idfv: scalar(String) = 13,
        android_id: scalar(String) = 14,
        thinkdata_distinct_id: scalar(String) = 15
    } }
    proto_struct! { LCltNldToken {
        nld_token: scalar(String) = 1,
        expires: scalar(i64) = 2
    } }
    proto_struct! { LCltLoginResult {
        result: scalar(u32) = 1
    } }
    proto_struct! { GCltLoginResult {
        result: scalar(u32) = 1
    } }
    proto_struct! { GCltOpResult {
        msg_id: scalar(u32) = 1,
        result: scalar(u32) = 2,
        param: scalar(u32) = 3,
        mail_id: repeated(Vec<u64>) = 4,
        transaction_id: scalar(String) = 5
    } }
    proto_struct! { GCltActorBase {
        is_all: scalar(bool) = 1,
        prop_id: repeated(Vec<u32>) = 2,
        prop_value: repeated(Vec<u32>) = 3,
        sprop_id: repeated(Vec<u32>) = 4,
        sprop_value: repeated_string(Vec<String>) = 5
    } }
    proto_struct! { CltGSetActorBase {
        birthday: scalar(u32) = 1,
        desc: scalar(String) = 2
    } }
    proto_struct! { MsgItemInfo {
        id: scalar(u32) = 1,
        count: scalar(u32) = 2,
        time: scalar(u32) = 3,
        pos: scalar(u32) = 4,
        is_check: scalar(u32) = 5
    } }
    proto_struct! { GCltActorItem {
        is_all: scalar(bool) = 1,
        infos: repeated_nested(MsgItemInfo) = 2
    } }
    proto_struct! { MsgAvatarInfo {
        id: scalar(u32) = 1
    } }
    proto_struct! { GCltActorAvatar {
        is_all: scalar(bool) = 1,
        infos: repeated_nested(MsgAvatarInfo) = 2
    } }
    proto_struct! { MsgCharacterInfo {
        id: scalar(u32) = 1,
        exp: scalar(u32) = 2,
        level: scalar(u32) = 3,
        break_level: scalar(u32) = 4,
        awake_level: scalar(u32) = 5,
        likely_exp: scalar(u32) = 6,
        likely_level: scalar(u32) = 7,
        skill_level: repeated(Vec<u32>) = 8,
        skin_id: scalar(u32) = 9,
        is_check: scalar(u32) = 10
    } }
    proto_struct! { MsgVehicleInfo {
        id: scalar(u32) = 1,
        components: repeated(Vec<i64>) = 2,
        paint_set: repeated(Vec<u32>) = 3
    } }
    proto_struct! { GCltActorCharacter {
        is_all: scalar(bool) = 1,
        infos: repeated_nested(MsgCharacterInfo) = 2,
        vehicles: repeated_nested(MsgVehicleInfo) = 3
    } }
    proto_struct! { CltGCheckCharacter {
        character_id: scalar(u32) = 1
    } }
    proto_struct! { CltGCharacterUpgrade {
        character_id: scalar(u32) = 1,
        upgrade_type: scalar(u32) = 2,
        target_level: scalar(u32) = 3,
        skill_index: scalar(u32) = 4
    } }
    proto_struct! { MsgLogicUint {
        id: scalar(u32) = 1,
        value: scalar(u32) = 2
    } }
    proto_struct! { MsgLogicBytes {
        id: scalar(u32) = 1,
        value: bytes(Vec<u8>) = 2
    } }
    proto_struct! { GCltActorLogic {
        is_all: scalar(bool) = 1,
        datas: repeated_nested(MsgLogicUint) = 2
    } }
    proto_struct! { MsgTaskInfo {
        id: scalar(u32) = 1,
        status: scalar(u32) = 2
    } }
    proto_struct! { MsgTaskCount {
        id: scalar(u32) = 1,
        count: scalar(u32) = 2
    } }
    proto_struct! { MsgTaskActivity {
        id: scalar(u32) = 1,
        done: scalar(bool) = 2
    } }
    proto_struct! { GCltActorTask {
        is_all: scalar(bool) = 1,
        infos: repeated_nested(MsgTaskInfo) = 2,
        counts: repeated_nested(MsgTaskCount) = 3,
        activitys: repeated_nested(MsgTaskActivity) = 4
    } }
    proto_struct! { CltGSetNickname {
        nickname: scalar(String) = 1,
        scene_type: scalar(u32) = 2
    } }
    proto_struct! { MsgLevelInfo {
        id: scalar(u32) = 1,
        is_passed: scalar(bool) = 2,
        star: repeated(Vec<u32>) = 3,
        units: repeated(Vec<u32>) = 4,
        up_reward: scalar(bool) = 5,
        stars_task_reward: repeated(Vec<u32>) = 6,
        day_pass_count: scalar(u32) = 7,
        total_collect_starts_reward: repeated(Vec<u32>) = 8,
        sweep_day_pass_count: scalar(u32) = 9
    } }
    proto_struct! { MsgGroupInfo {
        id: scalar(u32) = 1,
        reward_index: scalar(u32) = 2
    } }
    proto_struct! { MsgChapterCount {
        id: scalar(u32) = 1,
        day_count: scalar(u32) = 2,
        weekly_energy_count: scalar(u32) = 3
    } }
    proto_struct! { GCltActorLevel {
        is_all: scalar(bool) = 1,
        last_enter_id: scalar(u32) = 2,
        last_enter_time: scalar(u32) = 3,
        infos: repeated_nested(MsgLevelInfo) = 4,
        groups: repeated_nested(MsgGroupInfo) = 5,
        chapter_counts: repeated_nested(MsgChapterCount) = 6,
        level_weekly_round: scalar(u32) = 7,
        level_weekly_count: scalar(u32) = 8
    } }
    proto_struct! { CltGEnterLevel {
        level_id: scalar(u32) = 1,
        team_index: scalar(u32) = 2,
        task_total: scalar(u32) = 3
    } }
    proto_struct! { MsgUnitInfo {
        id: scalar(u32) = 1,
        unit_type: scalar(i32) = 2,
        attack: scalar(i32) = 3,
        defence: scalar(i32) = 4,
        hp: scalar(i32) = 5,
        shield: scalar(i32) = 6,
        unit_id: scalar(i32) = 7
    } }
    proto_struct! { MsgInputInfo {
        unit_type: scalar(i32) = 1,
        time: scalar(i32) = 2,
        args: repeated(Vec<i32>) = 3
    } }
    proto_struct! { CltGPostFightData {
        units: repeated_nested(MsgUnitInfo) = 1,
        inputs: repeated_nested(MsgInputInfo) = 2
    } }
    proto_struct! { CltGPostTask {
        task_id: scalar(i32) = 1
    } }
    proto_struct! { CltGExitLevel {
        is_success: scalar(bool) = 1,
        star_index: repeated(Vec<u32>) = 2,
        kill_count: scalar(u32) = 3,
        guid: scalar(String) = 4
    } }
    proto_struct! { MsgRaffleCount {
        gacha_id: scalar(u32) = 1,
        free_count: scalar(u32) = 2,
        limit_ten: scalar(u32) = 3,
        limit_one: scalar(u32) = 4,
        total: scalar(u32) = 5,
        raffle_count_left: scalar(u32) = 6
    } }
    proto_struct! { GCltActorRaffle {
        clear: scalar(bool) = 1,
        counts: repeated_nested(MsgRaffleCount) = 2,
        gacha_list: repeated(Vec<u32>) = 3,
        gacha_time: repeated(Vec<u32>) = 4,
        gache_end_time: repeated(Vec<u32>) = 5,
        gacha_modify_id: scalar(i32) = 6
    } }
    proto_struct! { CltGRaffle {
        id: scalar(u32) = 1,
        is_free: scalar(bool) = 2,
        count: scalar(u32) = 3,
        is_discount: scalar(bool) = 4,
        is_test: scalar(bool) = 5
    } }
    proto_struct! { GCltItemList {
        item_source: scalar(u32) = 1,
        source_id: scalar(u32) = 2,
        item_id: repeated(Vec<u32>) = 3,
        item_count: repeated(Vec<u32>) = 4,
        index: scalar(u32) = 5
    } }
    proto_struct! { CltGCheckItem {
        item_id: scalar(u32) = 1
    } }
    proto_struct! { CltGGroupReward {
        group_id: scalar(u32) = 1,
        star: scalar(u32) = 2
    } }
    proto_struct! { CltGVehicleUpgrade {
        vehicle_id: scalar(u32) = 1,
        upgrade_type: repeated(Vec<u32>) = 2,
        upgrade_count: repeated(Vec<u32>) = 3
    } }
    proto_struct! { MsgTeamInfo {
        index: scalar(u32) = 1,
        name: scalar(String) = 2,
        icon: scalar(u32) = 3,
        commander: scalar(u32) = 4,
        unit_ids: repeated(Vec<u32>) = 5,
        player_skills: repeated(Vec<u32>) = 6
    } }
    proto_struct! { GCltActorTeam {
        is_all: scalar(bool) = 1,
        infos: repeated_nested(MsgTeamInfo) = 2,
        lb_teams: repeated_nested(MsgTeamInfo) = 3
    } }
    proto_struct! { CltGCreateTeam {
        index: scalar(u32) = 1,
        name: scalar(String) = 2,
        icon: scalar(u32) = 3,
        commander: scalar(u32) = 4,
        unit_ids: repeated(Vec<u32>) = 5,
        player_skills: repeated(Vec<u32>) = 6,
        page: scalar(u32) = 7
    } }
    proto_struct! { CltGUseItem {
        id: scalar(u32) = 1,
        count: scalar(u32) = 2,
        param: scalar(u32) = 3,
        is_push_itemlist: scalar(bool) = 4,
        sys_module: scalar(u32) = 5,
        sub_module: scalar(u32) = 6,
        nested_sub_module: scalar(u32) = 7
    } }
    proto_struct! { CltGUseItems {
        id: scalar(u32) = 1,
        ids: repeated(Vec<u32>) = 2,
        counts: repeated(Vec<u32>) = 3,
        is_push_itemlist: scalar(bool) = 4,
        sys_module: scalar(u32) = 5,
        sub_module: scalar(u32) = 6,
        nested_sub_module: scalar(u32) = 7
    } }
    proto_struct! { CltGGiftCode {
        code: scalar(String) = 1
    } }
    proto_struct! { CltGPhxhGiftCode {
        code: scalar(String) = 1
    } }
    proto_struct! { MlCltMailInfo {
        count: scalar(u32) = 1
    } }
    proto_struct! { CltMlMailRequest {
        need_all: scalar(bool) = 1
    } }
    proto_struct! { MsgMail {
        id: scalar(u64) = 1,
        send_time: scalar(u32) = 2,
        mail_id: scalar(u32) = 3,
        mail_data: bytes(Vec<u8>) = 4,
        title: scalar(String) = 5,
        body: scalar(String) = 6,
        status: scalar(u32) = 7,
        expire_time: scalar(u32) = 8
    } }
    proto_struct! { MlCltMailData {
        clean: scalar(bool) = 1,
        mails: repeated_nested(MsgMail) = 2
    } }
    proto_struct! { CltMlOpenMail {
        id: scalar(u64) = 1
    } }
    proto_struct! { MsgMailItem {
        id: scalar(u32) = 1,
        count: scalar(u32) = 2
    } }
    proto_struct! { MsgMailData {
        items: repeated_nested(MsgMailItem) = 1,
        mail_msg: repeated_string(Vec<String>) = 2,
        source: scalar(u32) = 3
    } }
    proto_struct! { GCltLoginKey {
        key_str: scalar(String) = 1,
        server_id: scalar(u32) = 2
    } }
    proto_struct! { CltGRelogin {
        actor_id: scalar(u32) = 1,
        login_key: scalar(String) = 2
    } }
    proto_struct! { CltMlClaimMailItems {
        mail_id: repeated(Vec<u64>) = 1
    } }
    proto_struct! { CltMlDeleteMail {
        mail_id: scalar(u64) = 1
    } }
    proto_struct! { CltGTaskClaim {
        task_id: scalar(u32) = 1
    } }
    proto_struct! { CltGTaskClaimAll {
        task_type: scalar(u32) = 1,
        activity_id: scalar(u32) = 2,
        task_types: repeated(Vec<u32>) = 3
    } }
    proto_struct! { GCltGetShopList {
        shop_id: repeated(Vec<u32>) = 1,
        shop_data: repeated_nested(GCltShopDatas) = 2
    } }
    proto_struct! { CltGGetShopContent {
        shop_id: scalar(u32) = 1
    } }
    proto_struct! { MsgShopItem {
        id: scalar(u32) = 1,
        purchased_count: scalar(u32) = 2,
        price_id: scalar(u32) = 3,
        price_count: scalar(u32) = 4,
        max_purchase_count: scalar(i32) = 5,
        end_time: scalar(u32) = 6,
        weight: scalar(u32) = 7,
        start_time: scalar(u32) = 8
    } }
    proto_struct! { GCltShopDatas {
        shop_id: scalar(u32) = 1,
        items: repeated_nested(MsgShopItem) = 2,
        start_time: scalar(u32) = 3,
        end_time: scalar(u32) = 4,
        hand_refresh_count: scalar(u32) = 5,
        weight: scalar(u32) = 6
    } }
    proto_struct! { CltGShopPurchase {
        shop_id: scalar(u32) = 1,
        index: scalar(u32) = 2,
        count: scalar(u32) = 3,
        item_id: scalar(u32) = 4
    } }
    proto_struct! { CltGRefreshShop {
        shop_id: scalar(u32) = 1,
        cost: scalar(u32) = 2
    } }
    proto_struct! { MsgSkillLevel {
        id: scalar(u32) = 1,
        level: scalar(u32) = 2
    } }
    proto_struct! { GCltActorPlayerSkill {
        clear: scalar(bool) = 1,
        skills: repeated_nested(MsgSkillLevel) = 2
    } }
    proto_struct! { CltGPlayerSkillUpgrade {
        skill_id: scalar(u32) = 1,
        level: scalar(u32) = 2
    } }
    proto_struct! { MsgPvpTeamData {
        commander_cell: scalar(u32) = 1,
        units_ids: repeated(Vec<u32>) = 2,
        units_cell: repeated(Vec<u32>) = 3
    } }
    proto_struct! { CltGSetDefenceTeamForPvp {
        commander: scalar(u32) = 1,
        unit_ids: repeated(Vec<u32>) = 2,
        player_skills: repeated(Vec<u32>) = 3,
        team_data: bytes(Vec<u8>) = 4
    } }
    proto_struct! { MsgPvpDefenceData {
        characters: repeated_nested(MsgCharacterInfo) = 1,
        vehicle: repeated_nested(MsgVehicleInfo) = 2,
        player_skills: repeated(Vec<u32>) = 3,
        commander: scalar(u32) = 4,
        unit_ids: repeated(Vec<u32>) = 5,
        team_data: bytes(Vec<u8>) = 6
    } }
    proto_struct! { CltGSetAtkTeamForPvp {
        data: nested(MsgPvpAtkData) = 1
    } }
    proto_struct! { MsgPvpAtkData {
        commander: scalar(u32) = 1,
        unit_ids: repeated(Vec<u32>) = 2,
        player_skills: repeated(Vec<u32>) = 3,
        team_data: bytes(Vec<u8>) = 4
    } }
    proto_struct! { MsgPvpActor {
        actor_id: scalar(u32) = 1,
        nickname: scalar(String) = 2,
        socre: scalar(u32) = 3,
        order: scalar(u32) = 4,
        level: scalar(u32) = 5,
        defence_data: bytes(Vec<u8>) = 6,
        power_score: scalar(u32) = 7,
        head_icon: scalar(u32) = 8,
        medal_gold: scalar(u32) = 9,
        medal_silver: scalar(u32) = 10,
        medal_copper: scalar(u32) = 11,
        avatar: scalar(u32) = 12
    } }
    proto_struct! { GCltPvpInformation {
        score: scalar(u32) = 1,
        order: scalar(u32) = 2,
        rivals: repeated_nested(MsgPvpActor) = 3,
        defence_win_score: scalar(u64) = 4,
        defence_loss_score: scalar(u64) = 5,
        defence_removed: scalar(bool) = 6
    } }
    proto_struct! { CltGPvpStart {
        rival_id: scalar(u32) = 1
    } }
    proto_struct! { CltGPvpResult {
        key: scalar(u32) = 1,
        is_win: scalar(bool) = 2,
        guid: scalar(String) = 3
    } }
    proto_struct! { GCltActorPvp {
        datas: bytes(Vec<u8>) = 1,
        season: scalar(u32) = 2,
        count: scalar(u32) = 3,
        win_streak: scalar(u32) = 4,
        last_enemy_power: scalar(u32) = 5,
        last_seaon: scalar(u32) = 6,
        last_win_count: scalar(u32) = 7,
        last_defence_win_count: scalar(u32) = 8,
        last_medal_gold: scalar(u32) = 9,
        last_medal_silver: scalar(u32) = 10,
        last_medal_copper: scalar(u32) = 11,
        last_season_order: scalar(u32) = 12,
        last_season_score: scalar(u32) = 13,
        season_view: scalar(u32) = 14,
        atk_data: bytes(Vec<u8>) = 15
    } }
    proto_struct! { CltMgPvpOrderList {
        offset: scalar(u32) = 1,
        count: scalar(u32) = 2
    } }
    proto_struct! { MsgPvpOrderData {
        actor_id: scalar(u32) = 1,
        nickname: scalar(String) = 2,
        score: scalar(u32) = 3,
        level: scalar(u32) = 4,
        defence_data: bytes(Vec<u8>) = 5,
        head_icon: scalar(u32) = 6,
        medal_gold: scalar(u32) = 7,
        medal_silver: scalar(u32) = 8,
        medal_copper: scalar(u32) = 9
    } }
    proto_struct! { MgCltPvpOrderListData {
        datas: repeated_nested(MsgPvpOrderData) = 1,
        my_score: scalar(u32) = 2,
        my_rank: scalar(u32) = 3
    } }
    proto_struct! { CltGPatioExchange {
        gacha_id: scalar(u32) = 1,
        index: scalar(u32) = 2
    } }
    proto_struct! { CltGInAppPurchase {
        platform: scalar(u32) = 1,
        is_sandbox: scalar(bool) = 2,
        transaction_id: scalar(String) = 3,
        product_id: scalar(String) = 4
    } }
    proto_struct! { CltGInAppPrePurchase {
        product_id: scalar(String) = 1,
        product_count: scalar(u32) = 2,
        shop_id: scalar(u32) = 3,
        goods_id: scalar(u32) = 4,
        index: scalar(u32) = 5,
        item_id: scalar(u32) = 6
    } }
    proto_struct! { MsgPurchaseData {
        id: scalar(u32) = 1,
        count: scalar(u32) = 2
    } }
    proto_struct! { GCltActorPurchase {
        uuid: scalar(String) = 1,
        datas: repeated_nested(MsgPurchaseData) = 2,
        age_tier: scalar(i32) = 3,
        monthly_pay_amount: scalar(i64) = 4,
        pay_month: scalar(u32) = 5
    } }
    proto_struct! { CltGExchangeItem {
        id: scalar(u32) = 1,
        count: scalar(u32) = 2,
        target_id: scalar(u32) = 3,
        sys_module: scalar(u32) = 4,
        sub_module: scalar(u32) = 5,
        nested_sub_module: scalar(u32) = 6
    } }
    proto_struct! { CltGDisassembleItem {
        id: scalar(u32) = 1,
        count: scalar(u32) = 2,
        sys_module: scalar(u32) = 3,
        sub_module: scalar(u32) = 4,
        nested_sub_module: scalar(u32) = 5
    } }
    proto_struct! { CltGNewGuideProgress {
        id: scalar(u32) = 1,
        value: scalar(u32) = 2
    } }
    proto_struct! { CltGSetHeadicon {
        id: scalar(u32) = 1
    } }
    proto_struct! { CltGSetAvatar {
        id: scalar(u32) = 1
    } }
    proto_struct! { CltGBuyAlbum {
        id: scalar(u32) = 1
    } }
    proto_struct! { CltGAdultAuth {
        name: scalar(String) = 1,
        id: scalar(String) = 2
    } }
    proto_struct! { CltGLevelSweep {
        level_id: scalar(u32) = 1,
        team_index: scalar(u32) = 2,
        count: scalar(u32) = 3
    } }
    proto_struct! { GCltHorseLight {
        content: scalar(String) = 1
    } }
    proto_struct! { CltGStringCheck {
        content: scalar(String) = 1
    } }
    proto_struct! { CltGInAppPurchaseTest {
        id: scalar(u32) = 1
    } }
    proto_struct! { CltGVehicleDevelopment {
        vehicle_ids: repeated(Vec<i64>) = 1,
        component_ids: repeated(Vec<i64>) = 2,
        first_node_type: scalar(u32) = 3
    } }
    proto_struct! { CltGVehicleDirectBuy {
        vehicle_id: scalar(u32) = 1
    } }
    proto_struct! { CltGVehicleBuyPaint {
        vehicle_id: scalar(u32) = 1,
        paint_id: scalar(u32) = 2
    } }
    proto_struct! { CltGVehicleSetPaint {
        vehicle_id: scalar(u32) = 1,
        paint_id: scalar(u32) = 2
    } }
    proto_struct! { MsgLegionData {
        id: scalar(u32) = 1,
        icon_id: scalar(u32) = 2,
        level: scalar(u32) = 3,
        name: scalar(String) = 4,
        tag_ids: repeated(Vec<u32>) = 5,
        member_count: scalar(u32) = 6,
        min_actor_level: scalar(u32) = 7,
        examine_type: scalar(u32) = 8,
        manifesto_id: scalar(u32) = 9
    } }
    proto_struct! { MsgLegionActorData {
        actor_id: scalar(u32) = 1,
        nickname: scalar(String) = 2,
        level: scalar(u32) = 3,
        last_logout_time: scalar(u32) = 4,
        week_contribution: scalar(u32) = 5,
        month_contribution: scalar(u32) = 6,
        position: scalar(u32) = 7,
        is_online: scalar(u32) = 8,
        is_delete: scalar(u32) = 9,
        examine_status: scalar(u32) = 10,
        last_login_time: scalar(u32) = 11
    } }
    proto_struct! { LgCltLegionBase {
        id: scalar(u32) = 1,
        name: scalar(String) = 2,
        level: scalar(u32) = 3,
        create_time: scalar(u32) = 4,
        icon_id: scalar(u32) = 5,
        tag_ids: repeated(Vec<u32>) = 6,
        min_actor_level: scalar(u32) = 7,
        examine_type: scalar(u32) = 8,
        manifesto_id: scalar(u32) = 9,
        regimental_commander_id: scalar(u32) = 10,
        legion_battle_sign_status: scalar(u32) = 11
    } }
    proto_struct! { MsgLegionMemberData {
        actor_id: scalar(u32) = 1,
        time: scalar(u32) = 2,
        position: scalar(u32) = 3
    } }
    proto_struct! { LgCltLegionMember {
        is_all: scalar(bool) = 1,
        members: repeated_nested(MsgLegionActorData) = 2
    } }
    proto_struct! { LgCltLegionApply {
        is_all: scalar(bool) = 1,
        apply_members: repeated_nested(MsgLegionActorData) = 2
    } }
    proto_struct! { MsgLegionLogData {
        log_type: scalar(u32) = 1,
        message: scalar(String) = 2,
        time: scalar(u32) = 3
    } }
    proto_struct! { LgCltLegionLog {
        is_all: scalar(bool) = 1,
        list: repeated_nested(MsgLegionLogData) = 2
    } }
    proto_struct! { CltLgLegionPart {
        part_type: scalar(u32) = 1
    } }
    proto_struct! { CltLgLegionList {
        page: scalar(u32) = 1,
        search_key: scalar(String) = 2
    } }
    proto_struct! { LgCltLegionListData {
        list: repeated_nested(MsgLegionData) = 1,
        total: scalar(u32) = 2
    } }
    proto_struct! { CltLgCreateLegion {
        info: nested(MsgLegionData) = 1
    } }
    proto_struct! { CltLgUpdateLegion {
        info: nested(MsgLegionData) = 1
    } }
    proto_struct! { CltLgJoinLegion {
        legion_id: scalar(u32) = 1
    } }
    proto_struct! { CltLgExamineJoinLegion {
        actor_id: scalar(u32) = 1,
        status: scalar(u32) = 2
    } }
    proto_struct! { CltLgUpdateMember {
        actor_id: scalar(u32) = 1,
        position: scalar(u32) = 2
    } }
    proto_struct! { CltLgDismissMember {
        actor_id: scalar(u32) = 1
    } }
    proto_struct! { MsgLgCltApplyData {
        legion_id: scalar(u32) = 1,
        status: scalar(u32) = 2,
        op_time: scalar(u32) = 3
    } }
    proto_struct! { GCltActorLegion {
        is_all: scalar(bool) = 1,
        apply: repeated_nested(MsgLgCltApplyData) = 2
    } }
    proto_struct! { CltGBuyBattlePassLevel {
        buy_level: scalar(u32) = 1,
        buy_cost: scalar(u32) = 2
    } }
    proto_struct! { BCltLegionBattlefieldInfo {
        legion_a_score: scalar(u32) = 1,
        legion_b_score: scalar(u32) = 2
    } }
    proto_struct! { MsgLBCharacter {
        id: scalar(u32) = 1,
        level: scalar(u32) = 2
    } }
    proto_struct! { MsgLBTeam {
        name: scalar(String) = 1,
        commander: scalar(u32) = 2,
        units: repeated(Vec<u32>) = 3
    } }
    proto_struct! { MsgLBMember {
        actor_id: scalar(u32) = 1,
        head_icon: scalar(u32) = 2,
        name: scalar(String) = 3,
        level: scalar(u32) = 4,
        teams: repeated_nested(MsgLBTeam) = 5,
        characters: repeated_nested(MsgLBCharacter) = 6,
        hp_max: scalar(u32) = 7,
        attack: scalar(u32) = 8,
        defence: scalar(u32) = 9,
        move_time: scalar(u32) = 10,
        team_status: scalar(u32) = 11,
        position: scalar(u32) = 12
    } }
    proto_struct! { MsgLBLegion {
        id: scalar(u32) = 1,
        name: scalar(String) = 2,
        icon: scalar(u32) = 3,
        members: repeated_nested(MsgLBMember) = 4,
        mercenary: repeated_nested(MsgLBMember) = 5
    } }
    proto_struct! { BCltLegionBattlefield {
        map_id: scalar(u32) = 1,
        start_time: scalar(u32) = 2,
        legion_a: nested(MsgLBLegion) = 3,
        legion_b: nested(MsgLBLegion) = 4,
        time_length: scalar(u32) = 5
    } }
    proto_struct! { BCltGetLegionBattleTeams {
        map_id: scalar(u32) = 1,
        members: repeated_nested(MsgLBMember) = 2,
        mercenary: repeated_nested(MsgLBMember) = 3,
        camp: scalar(u32) = 4
    } }
    proto_struct! { CltBLegionBattleCommand {
        command: scalar(u32) = 1,
        nx: scalar(u32) = 2,
        nz: scalar(u32) = 3,
        actor_id: scalar(u32) = 4
    } }
    proto_struct! { MsgLBBuilding {
        index: scalar(u32) = 1,
        id: scalar(u32) = 2,
        nx: scalar(u32) = 3,
        nz: scalar(u32) = 4,
        actors: repeated(Vec<u32>) = 5
    } }
    proto_struct! { BCltLegionBattlefieldBuilding {
        buildings: repeated_nested(MsgLBBuilding) = 1
    } }
    proto_struct! { MsgLBActor {
        id: scalar(u32) = 1,
        hunger: scalar(u32) = 2,
        hp_max: scalar(u32) = 3,
        hp_current: scalar(u32) = 4,
        attack: scalar(u32) = 5,
        speed: scalar(f64) = 6,
        command: scalar(u32) = 7,
        wx: scalar(f64) = 8,
        wz: scalar(f64) = 9,
        path_x: repeated(Vec<u32>) = 10,
        path_z: repeated(Vec<u32>) = 11,
        relive_time: scalar(u32) = 12,
        defence: scalar(u32) = 13,
        status: scalar(u32) = 14,
        base_attack: scalar(u32) = 15,
        base_defence: scalar(u32) = 16
    } }
    proto_struct! { BCltLegionBattlefieldActor {
        actors: repeated_nested(MsgLBActor) = 1
    } }
    proto_struct! { MsgLBActorUpdate {
        id: scalar(u32) = 1,
        attack: scalar(u32) = 2,
        hp: scalar(u32) = 3,
        hp_max: scalar(u32) = 4,
        hunger: scalar(u32) = 5,
        hp_recover: scalar(f32) = 6,
        defence: scalar(u32) = 7
    } }
    proto_struct! { BCltLegionBattlefieldActorUpdate {
        actors: repeated_nested(MsgLBActorUpdate) = 1
    } }
    proto_struct! { BCltLegionBattlefieldActorCommand {
        id: scalar(u32) = 1,
        command: scalar(u32) = 2,
        wx: scalar(f64) = 3,
        wz: scalar(f64) = 4,
        path_x: repeated(Vec<u32>) = 5,
        path_z: repeated(Vec<u32>) = 6,
        relive_time: scalar(u32) = 7
    } }
    proto_struct! { BCltLegionBattlefieldCombatStart {
        id: scalar(u32) = 1,
        time_pass: scalar(u32) = 2,
        attack: repeated(Vec<u32>) = 3,
        defence: repeated(Vec<u32>) = 4,
        building_pos_x: scalar(u32) = 5,
        building_pos_z: scalar(u32) = 6
    } }
    proto_struct! { BCltLegionBattlefieldCombatEnd {
        id: scalar(u32) = 1,
        attack: scalar(u32) = 2,
        defence: scalar(u32) = 3,
        result: scalar(f32) = 4,
        attack_id: repeated(Vec<u32>) = 5,
        defence_id: repeated(Vec<u32>) = 6,
        x: scalar(u32) = 7,
        z: scalar(u32) = 8,
        attack_camp: scalar(u32) = 9,
        defence_camp: scalar(u32) = 10,
        is_attack_living: scalar(bool) = 11,
        is_defence_living: scalar(bool) = 12,
        time: scalar(u32) = 13,
        is_attack_escape: scalar(bool) = 14,
        is_defence_escape: scalar(bool) = 15,
        is_cancel: scalar(bool) = 16
    } }
    proto_struct! { CltBLegionBattleCaptainOrder {
        x: scalar(u32) = 1,
        z: scalar(u32) = 2,
        order_type: scalar(u32) = 3
    } }
    proto_struct! { BCltLegionBattleCaptainOrder {
        x: scalar(u32) = 1,
        z: scalar(u32) = 2,
        camp: scalar(u32) = 3,
        order_type: scalar(u32) = 4
    } }
    proto_struct! { BCltLegionBattlefieldBuildingUpdate {
        index: scalar(u32) = 1,
        camp: scalar(u32) = 2,
        defence_count: scalar(u32) = 3,
        total_count: scalar(u32) = 4,
        actor_id: repeated(Vec<u32>) = 5
    } }
    proto_struct! { CltBLegionBattleLog {
        page: scalar(u32) = 1
    } }
    proto_struct! { MsgLBLog {
        battlefield_id: scalar(u32) = 1,
        start_time: scalar(u32) = 2,
        id_a: scalar(u32) = 3,
        name_a: scalar(String) = 4,
        icon_a: scalar(u32) = 5,
        score_a: scalar(u32) = 6,
        score_time_a: scalar(u32) = 7,
        id_b: scalar(u32) = 8,
        name_b: scalar(String) = 9,
        icon_b: scalar(u32) = 10,
        score_b: scalar(u32) = 11,
        score_time_b: scalar(u32) = 12,
        win_camp: scalar(u32) = 13
    } }
    proto_struct! { BCltLegionBattleLog {
        logs: repeated_nested(MsgLBLog) = 1
    } }
    proto_struct! { CltLgLegionPostHiring {
        count: scalar(u32) = 1,
        level: scalar(u32) = 2,
        cost: scalar(u32) = 3,
        auto_approve: scalar(bool) = 4
    } }
    proto_struct! { CltLgMercenarySignUp {
        hire_cost: scalar(u32) = 1
    } }
    proto_struct! { CltLgLegionMercenaryApply {
        legion_id: scalar(u32) = 1
    } }
    proto_struct! { CltLgLegionMercenaryApprove {
        actor_id: scalar(u32) = 1,
        accept: scalar(bool) = 2
    } }
    proto_struct! { CltLgLegionMercenaryHire {
        actor_id: scalar(u32) = 1
    } }
    proto_struct! { CltLgLegionMercenaryHireDatas {
        page: scalar(u32) = 1,
        sort_type: scalar(u32) = 2
    } }
    proto_struct! { MsgLegionMercenaryHireData {
        id: scalar(u32) = 1,
        name: scalar(String) = 2,
        level: scalar(u32) = 3,
        min_level: scalar(u32) = 4,
        total: scalar(u32) = 5,
        current: scalar(u32) = 6,
        hire_cost: scalar(u32) = 7
    } }
    proto_struct! { LgCltLegionMercenaryHireDatas {
        sort_type: scalar(u32) = 1,
        datas: repeated_nested(MsgLegionMercenaryHireData) = 2
    } }
    proto_struct! { CltLgLegionMercenarySignUpDatas {
        page: scalar(u32) = 1,
        sort_type: scalar(u32) = 2
    } }
    proto_struct! { MsgMercenarySignUpData {
        actor_id: scalar(u32) = 1,
        name: scalar(String) = 2,
        level: scalar(u32) = 3,
        kill_num: scalar(u32) = 4,
        cost: scalar(u32) = 5,
        status: scalar(u32) = 6
    } }
    proto_struct! { LgCltLegionMercenarySignUpDatas {
        sort_type: scalar(u32) = 1,
        datas: repeated_nested(MsgMercenarySignUpData) = 2
    } }
    proto_struct! { BCltLegionBattleStatus {
        status: scalar(u32) = 1
    } }
    proto_struct! { CltLgLegionMercenarySearch {
        actor_id: scalar(u32) = 1
    } }
    proto_struct! { LgCltLegionMercenarySearch {
        data: nested(MsgMercenarySignUpData) = 1
    } }
    proto_struct! { LgCltLegionMercenaryActor {
        sign_up_cost: scalar(u32) = 1,
        sign_up_status: scalar(u32) = 2,
        hire_legion_id: scalar(u32) = 3,
        hire_legion_level: scalar(u32) = 4,
        hire_legion_icon: scalar(u32) = 5,
        hire_legion_name: scalar(String) = 6
    } }
    proto_struct! { LegionBattleEndActor {
        id: scalar(u32) = 1,
        score: scalar(u32) = 2,
        dead: scalar(u32) = 3,
        kill: scalar(u32) = 4,
        score_time: scalar(u32) = 5,
        is_valid: scalar(bool) = 6
    } }
    proto_struct! { BCltLegionBattleEnd {
        win_camp: scalar(u32) = 1,
        prize_type: scalar(u32) = 2,
        legion_a: repeated_nested(LegionBattleEndActor) = 3,
        legion_b: repeated_nested(LegionBattleEndActor) = 4
    } }
    proto_struct! { CltGClaimMonthlyPassReward {
        pass_id: scalar(u32) = 1
    } }
    proto_struct! { MsgLegionMercenaryMember {
        actor_id: scalar(u32) = 1,
        name: scalar(String) = 2,
        level: scalar(u32) = 3,
        cost: scalar(u32) = 4
    } }
    proto_struct! { LgCltLegionMercenaryDatas {
        hire_cost: scalar(u32) = 1,
        total: scalar(u32) = 2,
        mercenary: repeated_nested(MsgLegionMercenaryMember) = 3,
        apply: repeated_nested(MsgLegionMercenaryMember) = 4
    } }
    proto_struct! { BCltLegionBattlefieldHexes {
        x: repeated(Vec<i32>) = 1,
        z: repeated(Vec<i32>) = 2,
        camp: repeated(Vec<i32>) = 3
    } }
    proto_struct! { MsgCombatRecord {
        attack: scalar(u32) = 1,
        defence: scalar(u32) = 2,
        result: scalar(f32) = 3,
        attack_id: repeated(Vec<u32>) = 4,
        defence_id: repeated(Vec<u32>) = 5,
        x: scalar(u32) = 6,
        z: scalar(u32) = 7,
        attack_camp: scalar(u32) = 8,
        defence_camp: scalar(u32) = 9,
        is_attack_living: scalar(bool) = 10,
        is_defence_living: scalar(bool) = 11,
        is_attack_escape: scalar(bool) = 12,
        is_defence_escape: scalar(bool) = 13,
        time: scalar(u32) = 14
    } }
    proto_struct! { BCltLegionCombatRecords {
        datas: repeated_nested(MsgCombatRecord) = 1
    } }
    proto_struct! { CltBSelectLegionBattleTeam {
        actor_id: scalar(u32) = 1,
        is_select: scalar(bool) = 2
    } }
    proto_struct! { BCltLegionBattlefieldBuildingScore {
        camp: scalar(u32) = 1,
        x: scalar(u32) = 2,
        z: scalar(u32) = 3,
        score: scalar(u32) = 4
    } }
    proto_struct! { CltGActivityRequest {
        activity_id: scalar(u32) = 1,
        param: scalar(u32) = 2
    } }
    proto_struct! { CltGSetLockStatus {
        value: scalar(u32) = 1
    } }
    proto_struct! { MsgActivitySign {
        sign_day: scalar(u32) = 1,
        login_day: scalar(u32) = 2
    } }
    proto_struct! { MsgActivityTask {
        reward_index: scalar(u32) = 1
    } }
    proto_struct! { MsgActivityFirstTimeRecharge {
        purchase_count: scalar(u32) = 1
    } }
    proto_struct! { GCltActorActivity {
        is_all: scalar(bool) = 1,
        activities: repeated_nested(MsgActorActivity) = 2
    } }
    proto_struct! { GCltShopRedDot {
        shop_id: repeated(Vec<u32>) = 1
    } }
    proto_struct! { GCltActorMusicBox {
        collection_list: repeated(Vec<u32>) = 1
    } }
    proto_struct! { CltGActorMusicBoxCollect {
        id: scalar(u32) = 1,
        is_collect: scalar(bool) = 2
    } }
    proto_struct! { CltGBindFacebook {
        fb_account: scalar(String) = 1,
        token: scalar(String) = 2
    } }
    proto_struct! { CltGBindMail {
        mail: scalar(String) = 1,
        code: scalar(String) = 2,
        code_token: scalar(String) = 3,
        password: scalar(String) = 4
    } }
    proto_struct! { MsgPvpRecord {
        actor_id: scalar(u32) = 1,
        nickname: scalar(String) = 2,
        head_icon: scalar(u32) = 3,
        level: scalar(u32) = 4,
        win: scalar(u32) = 5,
        score_change: scalar(i32) = 6,
        time: scalar(u32) = 7,
        medal_gold: scalar(u32) = 8,
        medal_silver: scalar(u32) = 9,
        medal_copper: scalar(u32) = 10,
        self_fight_power: scalar(u32) = 11,
        rank_change: scalar(i32) = 12,
        is_attack: scalar(u32) = 13
    } }
    proto_struct! { GCltPvpRecords {
        datas: repeated_nested(MsgPvpRecord) = 1
    } }
    proto_struct! { CltGCharacterCollectReward {
        faction: scalar(u32) = 1
    } }
    proto_struct! { MsgTeamsUnitInfo {
        unit_type: scalar(i32) = 1,
        unit_id: scalar(u32) = 2
    } }
    proto_struct! { CltGCreateTrainingTeam {
        training_id: scalar(u32) = 1,
        teams: repeated_nested(MsgTeamsUnitInfo) = 2,
        player_skill_id: repeated(Vec<u32>) = 3
    } }
    proto_struct! { CltGEnterTrainingLevel {
        level_id: scalar(u32) = 1
    } }
    proto_struct! { CltGExitTrainingLevel {
        is_success: scalar(bool) = 1,
        star_index: repeated(Vec<u32>) = 2,
        guid: scalar(String) = 3
    } }
    proto_struct! { MsgLegionPveTeam {
        commander: scalar(u32) = 1,
        unit_ids: repeated(Vec<u32>) = 2,
        chess_man: scalar(u32) = 3
    } }
    proto_struct! { CltGLegionPveStart {
        map_id: scalar(u32) = 1,
        teams: repeated_nested(MsgLegionPveTeam) = 2
    } }
    proto_struct! { MsgLegionPveHp {
        id: scalar(u32) = 1,
        hp: scalar(f32) = 2
    } }
    proto_struct! { CltGLegionPveEnd {
        end_type: scalar(u32) = 1,
        characters_hp: repeated_nested(MsgLegionPveHp) = 2,
        vehicle_hp: repeated_nested(MsgLegionPveHp) = 3
    } }
    proto_struct! { CltGLegionPveUseResurrectionItem {
        is_in_battle: scalar(bool) = 1,
        character_id: scalar(u32) = 2,
        vehicle_id: scalar(u32) = 3
    } }
    proto_struct! { MsgTeams {
        team: repeated(Vec<u32>) = 1
    } }
    proto_struct! { MsgPlayerSkills {
        info: repeated(Vec<u32>) = 1
    } }
    proto_struct! { MsgDispatchInfo {
        id: scalar(u32) = 1,
        status: scalar(i32) = 2,
        teams: repeated_nested(MsgTeamInfo) = 3,
        buff_id: repeated(Vec<u32>) = 4,
        end_time: scalar(u32) = 5,
        run_teams_idx: repeated(Vec<u32>) = 6,
        is_first: scalar(bool) = 7,
        start_time: scalar(u32) = 8
    } }
    proto_struct! { GCltActorDispatch {
        infos: repeated_nested(MsgDispatchInfo) = 1
    } }
    proto_struct! { MsgCreateDispatchTeam {
        index: scalar(u32) = 1,
        name: scalar(String) = 2,
        icon: scalar(u32) = 3,
        commander: scalar(u32) = 4,
        unit_ids: repeated(Vec<u32>) = 5,
        player_skills: repeated(Vec<u32>) = 6
    } }
    proto_struct! { CltGCreateDispatchTeam {
        teams: repeated_nested(MsgCreateDispatchTeam) = 1,
        region_id: scalar(u32) = 2
    } }
    proto_struct! { CltGDispatchStart {
        region_id: scalar(u32) = 1
    } }
    proto_struct! { CltGDispatchCancel {
        region_id: scalar(u32) = 1
    } }
    proto_struct! { CltGDispatchClaim {
        single_claim: scalar(bool) = 1,
        region_id: scalar(u32) = 2
    } }
    proto_struct! { CltGDispatchAccelerate {
        region_id: scalar(u32) = 1
    } }
    proto_struct! { CltGLegionPveBattleData {
        characters_hp: repeated_nested(MsgLegionPveHp) = 1,
        vehicle_hp: repeated_nested(MsgLegionPveHp) = 2,
        datas: bytes(Vec<u8>) = 3
    } }
    proto_struct! { MsgLegionPveTeamData {
        commander: scalar(u32) = 1,
        unit_ids: repeated(Vec<u32>) = 2,
        characters: repeated_nested(MsgLegionPveHp) = 3,
        vehicles: repeated_nested(MsgLegionPveHp) = 4
    } }
    proto_struct! { GCltActorLegionPve {
        season: scalar(u32) = 1,
        manual_map_id: scalar(u32) = 2,
        manual_teams: repeated_nested(MsgLegionPveTeamData) = 3,
        manual_battle_data: bytes(Vec<u8>) = 4,
        resurrection_count: scalar(u32) = 5,
        resurrection_season_count: scalar(u32) = 6,
        manual_time: scalar(u32) = 7,
        ai_map_id: scalar(u32) = 8,
        ai_teams: repeated_nested(MsgLegionPveTeamData) = 9,
        ai_start_time: scalar(u32) = 10,
        ai_end_time: scalar(u32) = 11,
        map_records: repeated(Vec<u32>) = 12,
        military_score: scalar(u32) = 13,
        military_level: scalar(u32) = 14,
        used_characters: repeated(Vec<u32>) = 15,
        used_vehicles: repeated(Vec<u32>) = 16,
        characters_hp: repeated_nested(MsgLegionPveHp) = 17,
        vehicles_hp: repeated_nested(MsgLegionPveHp) = 18,
        update_flag: scalar(u32) = 19
    } }
    proto_struct! { CltGRaffleLog {
        page: scalar(u32) = 1,
        gacha_id: scalar(u32) = 2
    } }
    proto_struct! { MsgRaffleData {
        item_id: scalar(u32) = 1,
        time: scalar(u32) = 2,
        no: scalar(u32) = 3
    } }
    proto_struct! { GCltRaffleLog {
        datas: repeated_nested(MsgRaffleData) = 1
    } }
    proto_struct! { CltGTaskEventCount {
        count_event_id: scalar(u32) = 1,
        count: scalar(u32) = 2
    } }
    proto_struct! { CltGLevelStarReward {
        level_id: scalar(u32) = 1,
        level_star: scalar(u32) = 2
    } }
    proto_struct! { GCltRefundPunish {
        level: scalar(u32) = 1,
        amount: scalar(u32) = 2,
        products: repeated_string(Vec<String>) = 3,
        countdown_end_time: scalar(u32) = 4
    } }
    proto_struct! { CltGInteraction {
        interact_scene: scalar(u32) = 1,
        interact_count: scalar(u32) = 2
    } }
    proto_struct! { GCltBattleResult {
        g_uid: scalar(String) = 1,
        result: scalar(u32) = 2,
        items: repeated_nested(GCltItemList) = 3,
        pvp_new_score: scalar(i32) = 4,
        pvp_new_rank: scalar(i32) = 5
    } }
    proto_struct! { GCltUnlockHeadIdList {
        head_unlock_ids: repeated(Vec<i32>) = 1
    } }
    proto_struct! { GCltCharacterModifyId {
        modify_id: scalar(i32) = 1
    } }
    proto_struct! { CltGSetPurchaseAgeTier {
        age_tier: scalar(i32) = 1
    } }
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct GCltLoginReady;
    impl ProtoMessage for GCltLoginReady {
        fn encode(&self) -> Vec<u8> {
            Vec::new()
        }
        fn decode(_data: &[u8]) -> PbResult<Self> {
            Ok(Self)
        }
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct MsgActorActivity {
        pub id: u32,
        pub start_time: u32,
        pub end_time: u32,
        pub status: u32,
        pub activity_sign: Option<MsgActivitySign>,
        pub activity_task: Option<MsgActivityTask>,
        pub first_time_recharge: Option<MsgActivityFirstTimeRecharge>,
    }
    impl ProtoMessage for MsgActorActivity {
        fn encode(&self) -> Vec<u8> {
            let mut w = PbWriter::new();
            w.write_u32(1, self.id);
            w.write_u32(2, self.start_time);
            w.write_u32(3, self.end_time);
            w.write_u32(4, self.status);
            if let Some(v) = &self.activity_sign {
                w.write_message(5, &v.encode())
            }
            if let Some(v) = &self.activity_task {
                w.write_message(6, &v.encode())
            }
            if let Some(v) = &self.first_time_recharge {
                w.write_message(7, &v.encode())
            }
            w.finish()
        }
        fn decode(data: &[u8]) -> PbResult<Self> {
            let mut r = PbReader::new(data);
            let mut v = Self::default();
            while let Some((f, t)) = r.read_key() {
                match f {
                    1 => ProtoScalar::read(&mut v.id, t, &mut r)?,
                    2 => ProtoScalar::read(&mut v.start_time, t, &mut r)?,
                    3 => ProtoScalar::read(&mut v.end_time, t, &mut r)?,
                    4 => ProtoScalar::read(&mut v.status, t, &mut r)?,
                    5 if t == WireType::LengthDelimited => {
                        v.activity_sign = Some(MsgActivitySign::decode(r.read_bytes()?)?)
                    }
                    6 if t == WireType::LengthDelimited => {
                        v.activity_task = Some(MsgActivityTask::decode(r.read_bytes()?)?)
                    }
                    7 if t == WireType::LengthDelimited => {
                        v.first_time_recharge =
                            Some(MsgActivityFirstTimeRecharge::decode(r.read_bytes()?)?)
                    }
                    _ => r.skip_field(t)?,
                }
            }
            Ok(v)
        }
    }

    #[cfg(test)]
    mod captured_login_payloads {
        use super::ProtoMessage;
        #[test]
        fn captured_server_login_payloads_roundtrip_exactly() {
            let cases: &[(u16, &str)] = &[
                (
                    11,
                    "0801120e01030405060708090b0d101415161a1ff5cb80940400bbf3c4d80688f5c4d80600e2f3c4d80601000000f107270000220900020a0c0e0f1112132a11717569636b73646b3a31363631383331372a0d6e6c64313131353639343538312a11717569636b73646b3a31363631383331372a002a002a0e3137352e3137372e34382e3131342a002a002a00",
                ),
                (
                    12,
                    "0801120d08f5b0e204100118bbf3c4d806120c08f1df43100118bbf3c4d806120c089aed49100118bbf3c4d806120b080410fa0118bbf3c4d806120b080110882718bbf3c4d806120d08e5ade204100118bbf3c4d806120d08adafe204100118bbf3c4d806120d0891b0e204100118bbf3c4d806120d08cdb5e204100118bbf3c4d806120c0893ed49100118bbf3c4d806120c0891ed49100118bbf3c4d806120d08c9aee204100118bbf3c4d806",
                ),
                (
                    13,
                    "0801120f08a48d061801380142030101014801120f08a58d061801380142030101014801120f08ab8d061801380142030101014801120f08a18d061801380142030101014801120f08a28d061801380142030101014801120f08a38d0618013801420301010148011a0a08e8a7121a0400000000",
                ),
                (
                    15,
                    "08011202081c1204081f1004120208181205081a10a202120408191002120808061090c0c3d8061204080c10021206080f10c1b802120408111001120208041208080510c0fdd6d8061208080810c0e8dad9061202081412020810120308d20112020813120610c094c7d806120508d00110011202080e120208121202080d",
                ),
                (
                    16,
                    "0801120708dfe4be021001120708aef4be021001120708fc83bf021001120708d9e4b1021001120708d6e4b102100112070898b4b7021001120708b0acb7021001120708feadb702100112070889d5be021001120708e0e4be02100112070897fcbe021001120708d8e4b1021001120708d4e4b1021001120708eab2b20210011207088cd5be021001120708c3ecbe021001120708fb83bf021001120708fe83bf021001120708d5e4b102100112070881bcb7021001120708e9b2b20210011207088bd5be02100112070892adb7021001120708f0c6c3021001120708e1bcb7021001120708e4b2b2021001120708adacb7021001120708f5dcbe021001120708acf4be021001120708ff86be021001120708dae4b1021001120708edc6c302100112070880bcb7021001120708f1c6c3021001120708c2ecbe021001120708e8b2b2021001120708fab4b7021001120708e7b2b2021001120708dce4be0210011207088dd5be02100112070892d5be021001120708abf4be02100112070897b4b7021001120708d1e4b1021001120708f7adb7021001120708f9adb7021001120708f3dcbe021001120708c6ecbe02100112070891fcbe021001120708f983bf021001120708afacb70210011207088fd5be02100112070891d5be021001120708c8ecbe021001120708e6bcb702100112070894adb70210011207088ad5be021001120708f4dcbe021001120708c9ecbe021001120708efc6c3021001120708aff4be0210011207088084bf021001120708e1b2b2021001120708e3b2b2021001120708aeacb702100112070893adb7021001120708dde4be021001120708e7bcb7021001120708b1acb702100112070890d5be021001120708c5ecbe021001120708fadcbe021001120708c4ecbe02100112070895fcbe021001120708d3e4b1021001120708febbb70210011207088ed5be021001120708f2dcbe021001120708f6dcbe02100112070893fcbe02100112070896fcbe02100112070895adb7021001120708d9e4be021001120708dbe4be021001120708b2f4be021001120708f986be021001120708fd86be021001120708e4bcb7021001120708f7dcbe021001120708fbadb70210011207088284bf021001120708fc86be02100112070896b4b7021001120708fdbbb70210011207088184bf021001120708fe86be021001120708ffbbb7021001120708e5b2b2021001120708f9b4b7021001120708fdadb7021001120708d2e4b1021001120708f2c6c3021001120708d7e4b1021001120708f9dcbe021001120708c7ecbe021001120708b0f4be021001120708fd83bf021001120708f5adb7021001120708c1ecbe021001120708fa86be02100112070896adb7021001120708fcadb7021001120708dae4be021001120708dee4be021001120708e3bcb702100112070891adb7021001120708f8adb7021001120708e2e4be021001120708e1e4be021001120708caecbe021001120708a9f4be021001120708fcb4b7021001120708fdb4b7021001120708fa83bf021001120708e2bcb7021001120708b1f4be02100112070899fcbe0210011207089afcbe021001120708fbb4b7021001120708aaf4be021001120708f1dcbe02100112070892fcbe02100112070894fcbe021001120708e2b2b202100112070898fcbe021001120708eec6c3021001120708ffb4b7021001120708e6b2b2021001120708f6adb7021001120708faadb7021001120708fb86be02100112070899b4b702100112070897adb7021001120708f8dcbe021001120708adf4be021001120708ff83bf02100112070895b4b7021001120708e5bcb7021001120708feb4b70210011a060881ce1810011a060896eb0110011a0608fceb0110011a06088dc10210011a0508914e10011a0608a19c0110011a0608f1c10210011a0608b5c51810011a060899c61810011a06089dcd181001",
                ),
                (18, "0801"),
                (
                    21,
                    "080112060881c413301e120608c1c002303c120608c28e03303c1a0981c413c1c002c28e03220b00c0f1c1d806c0f1c1d8062a0b00bf89ecd806bf89ecd806",
                ),
                (
                    26,
                    "0801122b120ce9bb98e8aea4e9989fe4bc8d18ba901f20a18d062a0fa48d06a28d06a38d06a58d06e8a71232028f07",
                ),
                (
                    33,
                    "080112a50408bcf3c4d8d6be89c04210bbf3c4d80618898fb70122370a0608f1df43100d0a06080110a0c21e0a06080310a09c010a04080810050a0608f68d0610010a05080c10e8070a0608e9a7121001181c2a26e4ba8be5898de799bbe98cb23135e4b887e4babae7aa81e7a0b4e8a898e5bfb5e5a0b1e985ac32a603e5908ce5bf97e58786e5b0890a0ae3808ee382b3e383bce383abe382b5e382a4e383b3202d204b454452e3808fe381aee4ba8be5898de799bbe98cb2e381afe380813135e4b887e4babae38292e7aa81e7a0b4e38184e3819fe38197e381bee38197e3819fe380820ae38194e799bbe98cb2e38184e3819fe381a0e38184e3819fe38081e3819de38197e381a6e5bf9ce68fb4e38197e381a6e3818fe381a0e38195e381a3e3819fe38199e381b9e381a6e381aee58786e5b089e381abe38081e5bf83e38288e3828ae6849fe8ac9de794b3e38197e4b88ae38192e381bee38199e380820a0ae4ba8be5898de799bbe98cb2e98194e68890e5a0b1e985ace381afe38081e383a1e383bce383abe381abe6b7bbe4bb98e38197e381a6e3818ae3828ae381bee38199e381aee381a7e38081e3818ae58f97e38191e58f96e3828ae3818fe381a0e38195e38184e380820a0ae4bb8ae5be8ce381a8e38282e3808ee382b3e383bce383abe382b5e382a4e383b3202d204b454452e3808fe38292e38288e3828de38197e3818fe3818ae9a198e38184e38184e3819fe38197e381bee38199e3808240bb8de3d90612f80308bdf3c4d8d6be89c04210bbf3c4d80618898fb70122100a0608f1df43100a0a0408081002181c2a1be382b5e383bce38393e382b9e9968be5a78be381aee3818ae7a4bc32ab03e5908ce5bf97e58786e5b0890a0ae69cace697a5e38081e3808ee382b3e383bce383abe382b5e382a4e383b3202d204b454452e3808fe381afe6ada3e5bc8fe381abe382b5e383bce38393e382b9e9968be5a78be38184e3819fe38197e381bee38197e3819fe380820ae695b0e5a49ae3818fe381aee58786e5b089e381abe38194e79d80e4bbbbe38184e3819fe381a0e38184e3819fe38193e381a8e38292e38081e5bf83e38288e3828ae6ad93e8bf8ee38184e3819fe38197e381bee38199e380820a0ae79d80e4bbbbe38292e8a898e5bfb5e38197e38081e694afe68fb4e789a9e8b387e38292e38194e794a8e6848fe38184e3819fe38197e381bee38197e3819fe380820ae383a1e383bce383abe381abe6b7bbe4bb98e38197e381a6e3818ae3828ae381bee38199e381aee381a7e38081e3818ae58f97e38191e58f96e3828ae3818fe381a0e38195e38184e380820a0ae4bb8ae5be8ce381a8e38282e3808ee382b3e383bce383abe382b5e382a4e383b3202d204b454452e3808fe38292e38288e3828de38197e3818fe3818ae9a198e38184e38184e3819fe38197e381bee38199e3808240bb8de3d906",
                ),
                (
                    36,
                    "0a20626233366166643032633561653163343738633030383065346565346438333910938a9404",
                ),
                (51, "1064"),
                (
                    57,
                    "0a2433343839306234642d313034362d346434632d393535642d62326661346637323466323528f4ae0c",
                ),
                (
                    144,
                    "0a45dbc005bdc105bec105a1c205eac305d9c005dcc005ddc005bcc105bfc105dac005f4bf05f5bf05f6bf05f7bf05f8bf05f9bf05fabf05fbbf05fcbf05c0c10585c305e9c305124b08dbc0051205088dc7a6041205088ec7a6041205088fc7a60412050890c7a60412050891c7a60412050892c7a60412050893c7a60412050894c7a60412050895c7a60418b8f68ccc06300112ba0108bdc105120508d593a704120508d693a704120508d793a704120508d893a704120508d993a704120508da93a704120508db93a704120508dc93a704120508dd93a704120508de93a704121808e493a704180b20e012280130f0b6e0d80640c0dad1d806121808e193a704180b20a001280130f0b6e0d80640c0dad1d806121808e293a704180b20a006280130f0b6e0d80640c0dad1d806121808e393a704180b20a40d280130f0b6e0d80640c0dad1d80618d5e0bad8063001127c08bec105120508b994a704120508ba94a704120508bb94a704120508bc94a704120508bd94a704120508be94a704120508bf94a704120508c094a704120508c194a704120508c294a704120508c394a704120508c494a704120508c594a704120508c694a704120508c794a704120508c894a7041885f78ccc063001121a08a1c205120508e5e1a704120508e6e1a70418b5e7e7ce063001125208eac305120508e9fea804120508eafea804120508ebfea804120508ecfea804120508edfea804120508eefea804120508effea804120508f0fea804120508f1fea804120508f2fea80418a5f78ccc063001124408d9c005120508c7c5a604120508d9c5a604120508d5c5a604120508cfc5a604120508c8c5a604120508d6c5a604120508cec5a604120508d2c5a60418a1f68ccc063001124b08dcc005120508f1c7a604120508f2c7a604120508f3c7a604120508f4c7a604120508f5c7a604120508f6c7a604120508f7c7a604120508f8c7a604120508f9c7a60418c1f68ccc063001122808ddc005120508d5c8a604120508d6c8a604120508d7c8a604120508d8c8a604188091d5ca06300112850208bcc105120508f192a704120508f292a704120508f392a704121308f492a704280130bb8de3d90640bbf3c4d806121808ff92a704180b20a40d280130f0cdd0d80640c0f1c1d8061218088093a704180b208019280130f0cdd0d80640c0f1c1d8061217088193a70418022050280130f0cdd0d80640c0f1c1d8061218088293a704180220c002280130f0cdd0d80640c0f1c1d8061218088393a7041802208804280130f0cdd0d80640c0abb7d8061218088493a7041802208407280130f0cdd0d80640c0abb7d806121808fd92a704180b20a001280130f0cdd0d80640c0f1c1d806121808fe92a704180b20a006280130f0cdd0d80640c0f1c1d80618fdd1bad8063001126008bfc1051205089d95a7041205089e95a7041205089f95a704120508a095a704120508a195a704120508a295a704120508a395a704120508a495a704120508a595a704120508a695a704120508a795a704120508a895a7041899f78ccc063001124408dac005120508a9c6a604120508aac6a604120508abc6a604120508acc6a604120508adc6a604120508aec6a604120508afc6a604120508b0c6a604188091d5ca063001",
                ),
                (
                    147,
                    "0801120508954e2001120508984e2001121208d1860310c0f1c1d80618bfc5d5d9062001120908914e20012a021001121208c1b80210c0f1c1d80618bfbafad9062001120708944e20013200120708934e20013200121108924e10bbf3c4d80618bbe8e9d8062001121208da890210c0f1c1d80618bf89ecd8062001",
                ),
                (
                    185,
                    "12050880ade204120508e5ade204120508c9aee204120508adafe20412050891b0e204120508f5b0e204120508cdb5e204",
                ),
                (187, "0a08e7ade204dbb1e204"),
                (188, "0805"),
            ];
            assert_eq!(cases.len(), 17);
            type RoundtripFn = fn(&[u8]) -> Vec<u8>;
            let types: &[RoundtripFn] = &[
                |b| super::GCltActorBase::decode(b).unwrap().encode(),
                |b| super::GCltActorItem::decode(b).unwrap().encode(),
                |b| super::GCltActorCharacter::decode(b).unwrap().encode(),
                |b| super::GCltActorLogic::decode(b).unwrap().encode(),
                |b| super::GCltActorTask::decode(b).unwrap().encode(),
                |b| super::GCltActorLevel::decode(b).unwrap().encode(),
                |b| super::GCltActorRaffle::decode(b).unwrap().encode(),
                |b| super::GCltActorTeam::decode(b).unwrap().encode(),
                |b| super::MlCltMailData::decode(b).unwrap().encode(),
                |b| super::GCltLoginKey::decode(b).unwrap().encode(),
                |b| super::GCltActorPvp::decode(b).unwrap().encode(),
                |b| super::GCltActorPurchase::decode(b).unwrap().encode(),
                |b| super::GCltGetShopList::decode(b).unwrap().encode(),
                |b| super::GCltActorActivity::decode(b).unwrap().encode(),
                |b| super::GCltActorAvatar::decode(b).unwrap().encode(),
                |b| super::GCltUnlockHeadIdList::decode(b).unwrap().encode(),
                |b| super::GCltCharacterModifyId::decode(b).unwrap().encode(),
            ];
            for (i, (_, hex)) in cases.iter().enumerate() {
                let bytes = (0..hex.len())
                    .step_by(2)
                    .map(|n| u8::from_str_radix(&hex[n..n + 2], 16).unwrap())
                    .collect::<Vec<_>>();
                assert_eq!(types[i](&bytes), bytes, "captured msgId {}", cases[i].0);
            }
            assert!(
                super::GCltBattleResult::decode(&[])
                    .unwrap()
                    .encode()
                    .is_empty()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PbReader, PbWriter, WireType};
    #[test]
    fn varints_and_length_delimited_fields_roundtrip() {
        let mut w = PbWriter::new();
        w.write_u32(1, 300);
        w.write_str(2, "cedar");
        let bytes = w.finish();
        let mut r = PbReader::new(&bytes);
        assert_eq!(r.read_key(), Some((1, WireType::Varint)));
        assert_eq!(r.read_u32().unwrap(), 300);
        assert_eq!(r.read_key(), Some((2, WireType::LengthDelimited)));
        assert_eq!(r.read_str().unwrap(), "cedar");
    }
    #[test]
    fn captured_handshake_payload_decodes_and_encodes() {
        use super::messages::{GtCltHandshake, ProtoMessage};
        let payload = [
            0x10, 0xd5, 0xa4, 0xeb, 0xf3, 0xea, 0x81, 0xea, 0x97, 0x98, 0x01,
        ];
        let decoded = GtCltHandshake::decode(&payload).unwrap();
        assert_eq!(decoded.server_public_key, 10966168398680740437);
        assert_eq!(decoded.encode(), payload);
    }

    #[test]
    fn generated_messages_roundtrip_packed_values_and_unknown_fields() {
        use super::messages::{GCltActorBase, GCltLoginKey, ProtoMessage};
        let value = GCltActorBase {
            is_all: true,
            prop_id: vec![1, 300, 42],
            prop_value: vec![7, 8, 9],
            sprop_id: vec![3],
            sprop_value: vec!["name".to_owned()],
        };
        let mut encoded = value.encode();
        encoded.extend_from_slice(&[0xa0, 0x06, 0x01]);
        assert_eq!(GCltActorBase::decode(&encoded).unwrap(), value);
        let key = GCltLoginKey {
            server_id: 12,
            key_str: "login".to_owned(),
        };
        assert_eq!(GCltLoginKey::decode(&key.encode()).unwrap(), key);
    }

    #[test]
    fn captured_client_handshake_key_matches_wire_vector() {
        use super::messages::{CltGtHandshake, ProtoMessage};
        let payload = [
            0x10, 0xf8, 0x87, 0xaf, 0xc8, 0xf3, 0xb1, 0xc7, 0xfe, 0xc2, 0x01,
        ];
        let decoded = CltGtHandshake::decode(&payload).unwrap();
        assert_eq!(decoded.client_public_key, 14050418913440416760);
        assert_eq!(decoded.encode(), payload);
    }
}
