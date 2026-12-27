//! Natro Macro Boost-tab settings and pure state/logic.
//!
//! Mirrors the `[Boost]` and related `[Collect]` sections of
//! `submacros/natro_macro.ahk`: field boosters, Boost Chaser, hotbar slots,
//! Auto Field Boost, Sticker Stack and Sticker Printer. Screen/input work
//! lives in `boost_actions.rs` and `collect_actions.rs`; this module stays
//! pure so persistence, rotation, limits and timer formulas can be tested.

use anyhow::{Result, anyhow};

use super::route::FieldKind;

/// Natro's cyclic field booster values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldBooster {
    #[default]
    None,
    Blue,
    Red,
    Mountain,
}

impl FieldBooster {
    pub const ALL: [Self; 4] = [Self::None, Self::Blue, Self::Red, Self::Mountain];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Blue => "Blue",
            Self::Red => "Red",
            Self::Mountain => "Mountain",
        }
    }

    pub fn label(self) -> &'static str {
        self.as_str()
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|booster| booster.as_str().eq_ignore_ascii_case(value))
    }
}

/// Booster locations that have travel routes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoosterKind {
    Blue,
    Red,
    Mountain,
    Coconut,
}

impl BoosterKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Red => "Red",
            Self::Mountain => "Mountain",
            Self::Coconut => "Coconut",
        }
    }
}

/// Natro's `hotbarwhilelist` plus the legacy `Glitter` condition the runtime
/// still accepts from config files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HotbarCondition {
    #[default]
    Never,
    Always,
    AtHive,
    Gathering,
    Attacking,
    Microconverter,
    Whirligig,
    Enzymes,
    GatherStart,
    Snowflake,
    Glitter,
}

impl HotbarCondition {
    /// Natro's dropdown order (`hotbarwhilelist`).
    pub const ALL: [Self; 10] = [
        Self::Never,
        Self::Always,
        Self::AtHive,
        Self::Gathering,
        Self::Attacking,
        Self::Microconverter,
        Self::Whirligig,
        Self::Enzymes,
        Self::GatherStart,
        Self::Snowflake,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Never => "Never",
            Self::Always => "Always",
            Self::AtHive => "At Hive",
            Self::Gathering => "Gathering",
            Self::Attacking => "Attacking",
            Self::Microconverter => "Microconverter",
            Self::Whirligig => "Whirligig",
            Self::Enzymes => "Enzymes",
            Self::GatherStart => "GatherStart",
            Self::Snowflake => "Snowflake",
            Self::Glitter => "Glitter",
        }
    }

    /// Compact, whitespace-free representation for helper/control tokens.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Never => "Never",
            Self::Always => "Always",
            Self::AtHive => "AtHive",
            Self::Gathering => "Gathering",
            Self::Attacking => "Attacking",
            Self::Microconverter => "Microconverter",
            Self::Whirligig => "Whirligig",
            Self::Enzymes => "Enzymes",
            Self::GatherStart => "GatherStart",
            Self::Snowflake => "Snowflake",
            Self::Glitter => "Glitter",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let normalized: String = value
            .chars()
            .filter(|ch| !ch.is_whitespace() && *ch != '_' && *ch != '-')
            .collect::<String>()
            .to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .chain(std::iter::once(Self::Glitter))
            .find(|condition| condition.as_str().eq_ignore_ascii_case(&normalized))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StickerStackItem {
    #[default]
    Tickets,
    Sticker,
    StickerTickets,
}

impl StickerStackItem {
    pub const ALL: [Self; 3] = [Self::Tickets, Self::Sticker, Self::StickerTickets];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tickets => "Tickets",
            Self::Sticker => "Sticker",
            Self::StickerTickets => "Sticker+Tickets",
        }
    }

    pub fn label(self) -> &'static str {
        self.as_str()
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|item| {
            item.as_str().eq_ignore_ascii_case(value)
                || (matches!(item, Self::StickerTickets)
                    && value.eq_ignore_ascii_case("StickerTickets"))
        })
    }

    pub fn uses_stickers(self) -> bool {
        !matches!(self, Self::Tickets)
    }

    pub fn uses_tickets(self) -> bool {
        !matches!(self, Self::Sticker)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StickerPrinterEgg {
    #[default]
    Basic,
    Silver,
    Gold,
    Diamond,
    Mythic,
}

impl StickerPrinterEgg {
    pub const ALL: [Self; 5] = [
        Self::Basic,
        Self::Silver,
        Self::Gold,
        Self::Diamond,
        Self::Mythic,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Basic => "Basic",
            Self::Silver => "Silver",
            Self::Gold => "Gold",
            Self::Diamond => "Diamond",
            Self::Mythic => "Mythic",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|egg| egg.as_str().eq_ignore_ascii_case(value))
    }

    /// Natro `nm_StickerPrinter` click offset from the screen centre.
    pub fn x_offset(self) -> i64 {
        match self {
            Self::Basic => -95,
            Self::Silver => -40,
            Self::Gold => 15,
            Self::Diamond => 70,
            Self::Mythic => 125,
        }
    }
}

/// Natro `FieldLastBoostedBy` / `FieldNextBoostedBy` values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoostSource {
    #[default]
    None,
    Dice,
    Glitter,
    BBooster,
    RBooster,
    MBooster,
}

impl BoostSource {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Dice,
        Self::Glitter,
        Self::BBooster,
        Self::RBooster,
        Self::MBooster,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Dice => "dice",
            Self::Glitter => "glitter",
            Self::BBooster => "bbooster",
            Self::RBooster => "rbooster",
            Self::MBooster => "mbooster",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|source| source.as_str().eq_ignore_ascii_case(value))
    }

    pub fn is_booster(self) -> bool {
        matches!(self, Self::BBooster | Self::RBooster | Self::MBooster)
    }
}

/// Per-field Boost Chaser checkboxes. Natro allocates one global per field;
/// `MountainTop` is not shown in the dialog and is always enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoosterFieldChecks {
    values: [bool; 17],
}

impl Default for BoosterFieldChecks {
    fn default() -> Self {
        let mut values = [true; 17];
        values[field_index(FieldKind::Coconut)] = false;
        Self { values }
    }
}

impl BoosterFieldChecks {
    pub fn check(&self, field: FieldKind) -> bool {
        self.values[field_index(field)]
    }

    pub fn set(&mut self, field: FieldKind, enabled: bool) {
        self.values[field_index(field)] = enabled;
    }

    fn encode(&self) -> String {
        self.values
            .iter()
            .map(|enabled| if *enabled { '1' } else { '0' })
            .collect()
    }

    fn decode(raw: &str) -> Result<Self> {
        if raw.len() != 17 || !raw.chars().all(|ch| matches!(ch, '0' | '1')) {
            return Err(anyhow!("invalid booster field checks: {raw}"));
        }
        let mut checks = Self {
            values: [false; 17],
        };
        for (index, ch) in raw.chars().enumerate() {
            checks.values[index] = ch == '1';
        }
        Ok(checks)
    }
}

pub fn field_index(field: FieldKind) -> usize {
    FieldKind::ALL
        .iter()
        .position(|candidate| *candidate == field)
        .expect("field is in FieldKind::ALL")
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoostConfig {
    pub field_booster: [FieldBooster; 3],
    pub field_booster_mins: u32,
    pub boost_chaser_check: bool,
    pub booster_checks: BoosterFieldChecks,

    pub hotbar_while: [HotbarCondition; 6],
    pub hotbar_time: [u32; 6],
    pub hotbar_max: [u32; 6],
    pub last_hotkey: [i64; 6],
    pub last_whirligig: i64,
    pub last_enzymes: i64,
    pub last_glitter: i64,
    pub last_micro_converter: i64,
    pub last_guid: i64,

    pub auto_field_boost_active: bool,
    pub auto_field_boost_refresh: f64,
    pub afb_dice_enable: bool,
    pub afb_glitter_enable: bool,
    pub afb_field_enable: bool,
    pub afb_dice_hotbar: Option<u8>,
    pub afb_glitter_hotbar: Option<u8>,
    pub afb_dice_limit_enable: bool,
    pub afb_glitter_limit_enable: bool,
    pub afb_hours_limit_enable: bool,
    pub afb_dice_limit: u32,
    pub afb_glitter_limit: u32,
    pub afb_hours_limit: f64,
    pub field_last_boosted: i64,
    pub field_last_boosted_by: BoostSource,
    pub field_next_boosted_by: BoostSource,
    pub field_boost_stacks: u32,
    pub afb_dice_used: u32,
    pub afb_glitter_used: u32,

    pub last_blue_boost: i64,
    pub last_red_boost: i64,
    pub last_mountain_boost: i64,
    pub last_coconut_dis: i64,
    pub coconut_dis_check: bool,

    pub sticker_stack_check: bool,
    pub last_sticker_stack: i64,
    pub sticker_stack_item: StickerStackItem,
    /// 0 = Detect, 1 = custom timer.
    pub sticker_stack_mode: u8,
    pub sticker_stack_timer: u32,
    pub sticker_stack_hive: bool,
    pub sticker_stack_cub: bool,
    pub sticker_stack_voucher: bool,

    pub sticker_printer_check: bool,
    pub last_sticker_printer: i64,
    pub sticker_printer_egg: StickerPrinterEgg,
}

impl Default for BoostConfig {
    fn default() -> Self {
        Self {
            field_booster: [FieldBooster::None; 3],
            field_booster_mins: 15,
            boost_chaser_check: false,
            booster_checks: BoosterFieldChecks::default(),
            hotbar_while: [HotbarCondition::Never; 6],
            hotbar_time: [900; 6],
            hotbar_max: [0; 6],
            last_hotkey: [1; 6],
            last_whirligig: 1,
            last_enzymes: 1,
            last_glitter: 1,
            last_micro_converter: 1,
            last_guid: 1,
            auto_field_boost_active: false,
            auto_field_boost_refresh: 12.5,
            afb_dice_enable: false,
            afb_glitter_enable: false,
            afb_field_enable: false,
            afb_dice_hotbar: None,
            afb_glitter_hotbar: None,
            afb_dice_limit_enable: true,
            afb_glitter_limit_enable: true,
            afb_hours_limit_enable: false,
            afb_dice_limit: 1,
            afb_glitter_limit: 1,
            afb_hours_limit: 0.01,
            field_last_boosted: 1,
            field_last_boosted_by: BoostSource::None,
            field_next_boosted_by: BoostSource::None,
            field_boost_stacks: 0,
            afb_dice_used: 0,
            afb_glitter_used: 0,
            last_blue_boost: 1,
            last_red_boost: 1,
            last_mountain_boost: 1,
            last_coconut_dis: 1,
            coconut_dis_check: false,
            sticker_stack_check: false,
            last_sticker_stack: 1,
            sticker_stack_item: StickerStackItem::Tickets,
            sticker_stack_mode: 0,
            sticker_stack_timer: 900,
            sticker_stack_hive: false,
            sticker_stack_cub: false,
            sticker_stack_voucher: false,
            sticker_printer_check: false,
            last_sticker_printer: 1,
            sticker_printer_egg: StickerPrinterEgg::Basic,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoostColor {
    Wind,
    Booster,
    Other,
}

/// Natro's `nm_fieldBoostCheck` colour test on the pixel below a boost icon.
pub fn boost_color(rgb: [u8; 3]) -> BoostColor {
    let [r, g, b] = rgb;
    if (0xa6..=0xcf).contains(&r) && (0xb2..=0xdb).contains(&g) && (0xb8..=0xe1).contains(&b) {
        BoostColor::Wind
    } else if (0xb8..=0xe1).contains(&r) && (0xa4..=0xcd).contains(&g) && (0x3a..=0x63).contains(&b)
    {
        BoostColor::Booster
    } else {
        BoostColor::Other
    }
}

/// Field -> field booster kind and stack count from Natro's `FieldBooster` map.
pub fn field_booster_info(field: FieldKind) -> (FieldBooster, u32) {
    match field {
        FieldKind::BlueFlower => (FieldBooster::Blue, 3),
        FieldKind::PineTree | FieldKind::Bamboo | FieldKind::Stump => (FieldBooster::Blue, 1),
        FieldKind::Mushroom => (FieldBooster::Red, 3),
        FieldKind::Rose | FieldKind::Strawberry | FieldKind::Pepper => (FieldBooster::Red, 1),
        FieldKind::Sunflower | FieldKind::Dandelion => (FieldBooster::Mountain, 3),
        FieldKind::Spider | FieldKind::Clover | FieldKind::Pineapple => (FieldBooster::Mountain, 2),
        FieldKind::Pumpkin | FieldKind::Cactus => (FieldBooster::Mountain, 1),
        FieldKind::MountainTop | FieldKind::Coconut => (FieldBooster::None, 0),
    }
}

pub fn booster_kind(booster: FieldBooster) -> Option<BoosterKind> {
    match booster {
        FieldBooster::Blue => Some(BoosterKind::Blue),
        FieldBooster::Red => Some(BoosterKind::Red),
        FieldBooster::Mountain => Some(BoosterKind::Mountain),
        FieldBooster::None => None,
    }
}

pub fn booster_source(kind: BoosterKind) -> BoostSource {
    match kind {
        BoosterKind::Blue => BoostSource::BBooster,
        BoosterKind::Red => BoostSource::RBooster,
        BoosterKind::Mountain => BoostSource::MBooster,
        BoosterKind::Coconut => BoostSource::None,
    }
}

/// Natro's slider right/left rotation for `FieldBooster1..3`.
pub fn cycle_field_booster(slots: &mut [FieldBooster; 3], index: usize, right: bool) -> bool {
    let index = index.min(2);
    let mut options = Vec::new();
    for value in FieldBooster::ALL {
        if value != FieldBooster::None && slots[..index].contains(&value) {
            continue;
        }
        options.push(value);
    }
    if options.is_empty() {
        return false;
    }
    let length = options.len();
    let one_based = options
        .iter()
        .position(|value| *value == slots[index])
        .map(|index| index + 1)
        .unwrap_or(length);
    let next = if right {
        one_based % length
    } else {
        (length + one_based - 2) % length
    };
    let old = slots[index];
    slots[index] = options[next];
    normalize_field_boosters(slots);
    slots[index] != old || index > 0
}

/// Duplicates in later slots collapse to `None`, then every slot after the
/// first `None` is cleared, matching the cleanup loop in `nm_FieldBooster`.
pub fn normalize_field_boosters(slots: &mut [FieldBooster; 3]) {
    for index in 0..3 {
        if slots[..index].contains(&slots[index]) {
            slots[index] = FieldBooster::None;
            continue;
        }
    }
    for index in 0..3 {
        if slots[index] == FieldBooster::None {
            for later in slots.iter_mut().skip(index + 1) {
                *later = FieldBooster::None;
            }
            break;
        }
    }
}

/// Whether the `<`/`>` buttons for each row are enabled in Natro.
pub fn field_booster_enabled(slots: &[FieldBooster; 3]) -> [bool; 3] {
    let mut enabled = [false; 3];
    enabled[0] = true;
    for index in 1..3 {
        enabled[index] = slots[index - 1] != FieldBooster::None && enabled[index - 1];
    }
    enabled
}

/// Parse sticker-stack timer digits detected to the right of `)`.
///
/// Natro accepts four digits ending in `0` and reads them as `MMSS`.
pub fn parse_sticker_stack_digits(pairs: &[(usize, u8)]) -> Option<u32> {
    let mut sorted: Vec<(usize, u8)> = pairs.to_vec();
    sorted.sort_by_key(|(x, _)| *x);
    sorted.dedup_by_key(|(x, _)| *x);
    if sorted.len() != 4 || *sorted.last().map(|(_, digit)| digit)? != 0 {
        return None;
    }
    let digits: String = sorted
        .iter()
        .map(|(_, digit)| char::from(b'0' + digit))
        .collect();
    let minutes: u32 = digits[..2].parse().ok()?;
    let seconds: u32 = digits[2..].parse().ok()?;
    Some(minutes * 60 + seconds)
}

pub fn booster_timestamp(cfg: &BoostConfig, kind: BoosterKind) -> i64 {
    match kind {
        BoosterKind::Blue => cfg.last_blue_boost,
        BoosterKind::Red => cfg.last_red_boost,
        BoosterKind::Mountain => cfg.last_mountain_boost,
        BoosterKind::Coconut => cfg.last_coconut_dis,
    }
}

pub fn set_booster_timestamp(cfg: &mut BoostConfig, kind: BoosterKind, value: i64) {
    match kind {
        BoosterKind::Blue => cfg.last_blue_boost = value,
        BoosterKind::Red => cfg.last_red_boost = value,
        BoosterKind::Mountain => cfg.last_mountain_boost = value,
        BoosterKind::Coconut => cfg.last_coconut_dis = value,
    }
}

pub fn booster_cooldown(cfg: &BoostConfig, kind: BoosterKind, now: i64) -> bool {
    match kind {
        BoosterKind::Coconut => now.saturating_sub(cfg.last_coconut_dis) > 14_400,
        _ => now.saturating_sub(booster_timestamp(cfg, kind)) > 2_700,
    }
}

/// Natro's `LastBoosterCheck()` closure from `nm_toAnyBooster`.
pub fn last_booster_check(cfg: &BoostConfig, now: i64) -> bool {
    let coconut = if cfg.boost_chaser_check
        && cfg.booster_checks.check(FieldKind::Coconut)
        && cfg.coconut_dis_check
    {
        cfg.last_coconut_dis
    } else {
        1
    };
    let latest = cfg
        .last_blue_boost
        .max(cfg.last_red_boost)
        .max(cfg.last_mountain_boost)
        .max(coconut);
    now.saturating_sub(latest) > i64::from(cfg.field_booster_mins) * 60
}

/// Natro's `nm_toAnyBooster` selection: coconut first, then unique configured
/// Blue/Red/Mountain boosters rotating past `last_booster`.
pub fn next_booster(
    cfg: &BoostConfig,
    now: i64,
    last_booster: &mut Option<BoosterKind>,
) -> Option<BoosterKind> {
    if cfg.boost_chaser_check
        && cfg.booster_checks.check(FieldKind::Coconut)
        && cfg.coconut_dis_check
        && booster_cooldown(cfg, BoosterKind::Coconut, now)
        && last_booster_check(cfg, now)
    {
        return Some(BoosterKind::Coconut);
    }

    let mut eligible: Vec<(BoosterKind, bool)> = Vec::new();
    for slot in cfg.field_booster {
        if slot == FieldBooster::None {
            break;
        }
        let Some(kind) = booster_kind(slot) else {
            continue;
        };
        if eligible.iter().any(|(existing, _)| *existing == kind) {
            continue;
        }
        let available = booster_cooldown(cfg, kind, now) && last_booster_check(cfg, now);
        eligible.push((kind, available));
    }
    if !eligible.iter().any(|(_, available)| *available) {
        return None;
    }

    let next = if let Some(last) = *last_booster
        && let Some(index) = eligible.iter().position(|(kind, _)| *kind == last)
    {
        let mut selected = None;
        for step in 1..=eligible.len() {
            let candidate = (index + step) % eligible.len();
            if eligible[candidate].1 {
                selected = Some(eligible[candidate].0);
                break;
            }
        }
        selected
    } else {
        eligible
            .iter()
            .find(|(_, available)| *available)
            .map(|(kind, _)| *kind)
    }?;
    *last_booster = Some(next);
    Some(next)
}

/// Runtime flags for the Auto Field Boost state machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AfbFlags {
    pub rolling_dice: bool,
    pub use_glitter: bool,
    pub use_booster: bool,
}

/// Natro `nm_autoFieldBoost(fieldName)`.
pub fn auto_field_boost_step(
    cfg: &mut BoostConfig,
    now: i64,
    server_start: i64,
    field: FieldKind,
    flags: &mut AfbFlags,
) {
    if !cfg.auto_field_boost_active {
        return;
    }
    if cfg.afb_hours_limit_enable
        && (now.saturating_sub(server_start) as f64) > cfg.afb_hours_limit * 3600.0
    {
        cfg.auto_field_boost_active = false;
        return;
    }
    let elapsed = now - cfg.field_last_boosted;
    if flags.rolling_dice || !(elapsed as f64 > cfg.auto_field_boost_refresh * 60.0 || elapsed < 0)
    {
        return;
    }
    if elapsed >= 15 * 60 {
        cfg.field_boost_stacks = 0;
        cfg.field_last_boosted_by = BoostSource::None;
    }
    if cfg.afb_field_enable {
        let (booster, _) = field_booster_info(field);
        if let Some(kind) = booster_kind(booster) {
            let booster_timer = booster_timestamp(cfg, kind);
            if now.saturating_sub(booster_timer) > 2_700 {
                flags.use_booster = true;
            }
        }
    }
    if cfg.afb_dice_enable
        && !flags.rolling_dice
        && (cfg.field_last_boosted_by == BoostSource::None
            || cfg.field_last_boosted_by == BoostSource::Glitter
            || cfg.field_last_boosted_by.is_booster()
            || (cfg.field_last_boosted_by == BoostSource::Dice && !cfg.afb_glitter_enable))
    {
        flags.rolling_dice = true;
    }
    if cfg.afb_glitter_enable
        && !flags.rolling_dice
        && (cfg.field_last_boosted_by == BoostSource::None
            || cfg.field_last_boosted_by == BoostSource::Dice
            || cfg.field_last_boosted_by.is_booster())
    {
        flags.use_glitter = true;
    }
}

/// Natro `nm_fieldBoostBooster` result handling.
pub fn field_boost_booster_result(
    cfg: &mut BoostConfig,
    field: FieldKind,
    boosted: bool,
    now: i64,
) {
    let (booster, stacks) = field_booster_info(field);
    let booster_name = booster_kind(booster)
        .map(booster_source)
        .unwrap_or(BoostSource::None);
    if boosted {
        cfg.field_last_boosted = now;
        cfg.field_last_boosted_by = booster_name;
        cfg.field_boost_stacks = cfg.field_boost_stacks.saturating_add(stacks);
        if cfg.field_boost_stacks > 4 {
            return;
        }
    }
    if cfg.afb_dice_enable
        && (cfg.field_last_boosted_by.is_booster()
            || cfg.field_last_boosted_by == BoostSource::Glitter
            || (cfg.field_last_boosted_by == BoostSource::Dice && !cfg.afb_glitter_enable))
    {
        cfg.field_next_boosted_by = BoostSource::Dice;
    } else if cfg.afb_glitter_enable
        && (cfg.field_last_boosted_by == BoostSource::Dice
            || cfg.field_last_boosted_by.is_booster()
            || !cfg.afb_dice_enable)
    {
        cfg.field_next_boosted_by = BoostSource::Glitter;
    } else if cfg.afb_field_enable && !cfg.afb_dice_enable && !cfg.afb_glitter_enable {
        cfg.field_next_boosted_by = booster_name;
    }
}

/// Natro `nm_fieldBoostDice` when the field is not boosted yet.
pub fn field_boost_dice_not_boosted(cfg: &mut BoostConfig, flags: &mut AfbFlags) {
    cfg.afb_dice_used = cfg.afb_dice_used.saturating_add(1);
    if cfg.afb_dice_limit_enable && cfg.afb_dice_used >= cfg.afb_dice_limit {
        flags.rolling_dice = false;
        cfg.afb_dice_enable = false;
    }
    if !cfg.afb_glitter_enable && !cfg.afb_dice_enable {
        cfg.auto_field_boost_active = false;
    }
}

/// Natro `nm_fieldBoostDice` when the field is boosted by the rolled dice.
pub fn field_boost_dice_boosted(
    cfg: &mut BoostConfig,
    field: FieldKind,
    now: i64,
    flags: &mut AfbFlags,
) {
    flags.rolling_dice = false;
    if cfg.field_last_boosted_by != BoostSource::Dice || cfg.field_boost_stacks == 0 {
        cfg.field_boost_stacks = cfg.field_boost_stacks.saturating_add(1);
        cfg.field_last_boosted_by = BoostSource::Dice;
    }
    cfg.field_last_boosted = now;
    let (booster, _) = field_booster_info(field);
    let booster_name = booster_kind(booster)
        .map(booster_source)
        .unwrap_or(BoostSource::None);
    let boost_timer = booster_kind(booster)
        .map(|kind| booster_timestamp(cfg, kind))
        .unwrap_or(1);
    let elapsed = now.saturating_sub(boost_timer);
    if cfg.afb_field_enable && (elapsed as f64) > (3600.0 - cfg.auto_field_boost_refresh * 60.0) {
        cfg.field_next_boosted_by = booster_name;
    } else if cfg.afb_glitter_enable {
        cfg.field_next_boosted_by = BoostSource::Glitter;
    } else if !cfg.afb_glitter_enable {
        cfg.field_next_boosted_by = BoostSource::Dice;
    }
}

/// Natro `nm_fieldBoostGlitter` when the field became boosted by Glitter.
pub fn field_boost_glitter_boosted(
    cfg: &mut BoostConfig,
    field: FieldKind,
    now: i64,
    flags: &mut AfbFlags,
) {
    cfg.afb_glitter_used = cfg.afb_glitter_used.saturating_add(1);
    if cfg.afb_glitter_limit_enable && cfg.afb_glitter_used >= cfg.afb_glitter_limit {
        cfg.afb_glitter_enable = false;
    }
    if !cfg.afb_glitter_enable && !cfg.afb_dice_enable {
        cfg.auto_field_boost_active = false;
    }
    flags.use_glitter = false;
    cfg.field_last_boosted = now;
    cfg.field_last_boosted_by = BoostSource::Glitter;
    cfg.field_boost_stacks = cfg.field_boost_stacks.saturating_add(1);
    let (booster, _) = field_booster_info(field);
    let booster_name = booster_kind(booster)
        .map(booster_source)
        .unwrap_or(BoostSource::None);
    let boost_timer = booster_kind(booster)
        .map(|kind| booster_timestamp(cfg, kind))
        .unwrap_or(1);
    let elapsed = now.saturating_sub(boost_timer);
    if cfg.afb_field_enable && (elapsed as f64) > (3600.0 - cfg.auto_field_boost_refresh * 60.0) {
        cfg.field_next_boosted_by = booster_name;
    } else if cfg.afb_dice_enable {
        cfg.field_next_boosted_by = BoostSource::Dice;
    } else if !cfg.afb_dice_enable {
        cfg.field_next_boosted_by = BoostSource::Glitter;
    }
}

impl BoostConfig {
    /// Copy runtime timestamps/counters that a running helper updates in the
    /// shared settings file, without replacing user-edited options/toggles.
    pub fn copy_counters_from(&mut self, other: &Self) {
        self.last_hotkey = other.last_hotkey;
        self.last_whirligig = other.last_whirligig;
        self.last_enzymes = other.last_enzymes;
        self.last_glitter = other.last_glitter;
        self.last_micro_converter = other.last_micro_converter;
        self.last_guid = other.last_guid;
        self.field_last_boosted = other.field_last_boosted;
        self.field_last_boosted_by = other.field_last_boosted_by;
        self.field_next_boosted_by = other.field_next_boosted_by;
        self.field_boost_stacks = other.field_boost_stacks;
        self.afb_dice_used = other.afb_dice_used;
        self.afb_glitter_used = other.afb_glitter_used;
        self.last_blue_boost = other.last_blue_boost;
        self.last_red_boost = other.last_red_boost;
        self.last_mountain_boost = other.last_mountain_boost;
        self.last_coconut_dis = other.last_coconut_dis;
        self.last_sticker_stack = other.last_sticker_stack;
        self.last_sticker_printer = other.last_sticker_printer;
        if self.sticker_stack_mode == 0 {
            self.sticker_stack_timer = other.sticker_stack_timer;
        }
    }

    /// Copy all runtime fields, including runtime-disabled toggles, from a
    /// running helper's config into the settings file.
    pub fn copy_runtime_from(&mut self, other: &Self) {
        self.copy_counters_from(other);
        self.auto_field_boost_active = other.auto_field_boost_active;
        self.afb_dice_enable = other.afb_dice_enable;
        self.afb_glitter_enable = other.afb_glitter_enable;
        self.sticker_stack_check = other.sticker_stack_check;
        self.sticker_printer_check = other.sticker_printer_check;
    }

    fn encode_bool(value: bool) -> &'static str {
        if value { "1" } else { "0" }
    }

    fn decode_bool(value: &str) -> Option<bool> {
        match value {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        }
    }

    pub fn encode(&self) -> String {
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut push = |key: &str, value: String| fields.push((key.to_owned(), value));
        push("v", "1".to_owned());
        push(
            "field_booster",
            self.field_booster
                .iter()
                .map(|value| value.as_str().to_owned())
                .collect::<Vec<_>>()
                .join(","),
        );
        push("field_booster_mins", self.field_booster_mins.to_string());
        push(
            "boost_chaser",
            Self::encode_bool(self.boost_chaser_check).to_owned(),
        );
        push("booster_checks", self.booster_checks.encode());
        push(
            "hotbar_while",
            self.hotbar_while
                .iter()
                .map(|value| value.as_str().to_owned())
                .collect::<Vec<_>>()
                .join(","),
        );
        push(
            "hotbar_time",
            self.hotbar_time
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
        push(
            "hotbar_max",
            self.hotbar_max
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
        push(
            "last_hotkey",
            self.last_hotkey
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
        for (key, value) in [
            ("last_whirligig", self.last_whirligig),
            ("last_enzymes", self.last_enzymes),
            ("last_glitter", self.last_glitter),
            ("last_micro_converter", self.last_micro_converter),
            ("last_guid", self.last_guid),
            ("last_blue_boost", self.last_blue_boost),
            ("last_red_boost", self.last_red_boost),
            ("last_mountain_boost", self.last_mountain_boost),
            ("last_coconut_dis", self.last_coconut_dis),
            ("field_last_boosted", self.field_last_boosted),
            ("last_sticker_stack", self.last_sticker_stack),
            ("last_sticker_printer", self.last_sticker_printer),
        ] {
            push(key, value.to_string());
        }
        push(
            "auto_field_boost",
            Self::encode_bool(self.auto_field_boost_active).to_owned(),
        );
        push("afb_refresh", self.auto_field_boost_refresh.to_string());
        for (key, value) in [
            ("afb_dice_enable", self.afb_dice_enable),
            ("afb_glitter_enable", self.afb_glitter_enable),
            ("afb_field_enable", self.afb_field_enable),
            ("afb_dice_limit_enable", self.afb_dice_limit_enable),
            ("afb_glitter_limit_enable", self.afb_glitter_limit_enable),
            ("afb_hours_limit_enable", self.afb_hours_limit_enable),
            ("coconut_dis_check", self.coconut_dis_check),
            ("sticker_stack_check", self.sticker_stack_check),
            ("sticker_skin_hive", self.sticker_stack_hive),
            ("sticker_skin_cub", self.sticker_stack_cub),
            ("sticker_skin_voucher", self.sticker_stack_voucher),
            ("sticker_printer_check", self.sticker_printer_check),
        ] {
            push(key, Self::encode_bool(value).to_owned());
        }
        push(
            "afb_dice_hotbar",
            self.afb_dice_hotbar
                .map(|slot| slot.to_string())
                .unwrap_or_else(|| "None".to_owned()),
        );
        push(
            "afb_glitter_hotbar",
            self.afb_glitter_hotbar
                .map(|slot| slot.to_string())
                .unwrap_or_else(|| "None".to_owned()),
        );
        push("afb_dice_limit", self.afb_dice_limit.to_string());
        push("afb_glitter_limit", self.afb_glitter_limit.to_string());
        push("afb_hours_limit", self.afb_hours_limit.to_string());
        push("afb_dice_used", self.afb_dice_used.to_string());
        push("afb_glitter_used", self.afb_glitter_used.to_string());
        push(
            "field_last_boosted_by",
            self.field_last_boosted_by.as_str().to_owned(),
        );
        push(
            "field_next_boosted_by",
            self.field_next_boosted_by.as_str().to_owned(),
        );
        push("field_boost_stacks", self.field_boost_stacks.to_string());
        push(
            "sticker_stack_item",
            self.sticker_stack_item.as_str().to_owned(),
        );
        push("sticker_stack_mode", self.sticker_stack_mode.to_string());
        push("sticker_stack_timer", self.sticker_stack_timer.to_string());
        push(
            "sticker_printer_egg",
            self.sticker_printer_egg.as_str().to_owned(),
        );
        fields
            .into_iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    pub fn decode(raw: &str) -> Result<Self> {
        if raw.trim().is_empty() {
            return Ok(Self::default());
        }
        let mut config = Self::default();
        for entry in raw.split(';') {
            if entry.trim().is_empty() {
                continue;
            }
            let (key, value) = entry
                .split_once('=')
                .ok_or_else(|| anyhow!("invalid boost entry: {entry}"))?;
            let key = key.trim();
            let value = value.trim();
            let parse_u32 = |name: &str| -> Result<u32> {
                value
                    .parse::<u32>()
                    .map_err(|error| anyhow!("invalid {name}: {error}"))
            };
            let parse_i64 = |name: &str| -> Result<i64> {
                value
                    .parse::<i64>()
                    .map_err(|error| anyhow!("invalid {name}: {error}"))
            };
            let parse_bool = |name: &str| -> Result<bool> {
                Self::decode_bool(value).ok_or_else(|| anyhow!("invalid {name} switch: {value}"))
            };
            match key {
                "v" => {
                    if value != "1" {
                        return Err(anyhow!("unsupported boost config version: {value}"));
                    }
                }
                "field_booster" => {
                    let parts: Vec<&str> = value.split(',').collect();
                    if parts.len() != 3 {
                        return Err(anyhow!("field_booster needs 3 values"));
                    }
                    for (slot, part) in config.field_booster.iter_mut().zip(parts) {
                        *slot = FieldBooster::parse(part)
                            .ok_or_else(|| anyhow!("unknown field booster: {part}"))?;
                    }
                }
                "field_booster_mins" => {
                    config.field_booster_mins = parse_u32(key)?.min(60);
                }
                "boost_chaser" => config.boost_chaser_check = parse_bool(key)?,
                "booster_checks" => config.booster_checks = BoosterFieldChecks::decode(value)?,
                "hotbar_while" => {
                    let parts: Vec<&str> = value.split(',').collect();
                    if parts.len() != 6 {
                        return Err(anyhow!("hotbar_while needs 6 values"));
                    }
                    for (slot, part) in config.hotbar_while.iter_mut().zip(parts) {
                        *slot = HotbarCondition::parse(part)
                            .ok_or_else(|| anyhow!("unknown hotbar condition: {part}"))?;
                    }
                }
                "hotbar_time" => {
                    let parts: Vec<&str> = value.split(',').collect();
                    if parts.len() != 6 {
                        return Err(anyhow!("hotbar_time needs 6 values"));
                    }
                    for (slot, part) in config.hotbar_time.iter_mut().zip(parts) {
                        *slot = part
                            .parse::<u32>()
                            .map_err(|error| anyhow!("invalid hotbar_time: {error}"))?
                            .clamp(1, 99_999);
                    }
                }
                "hotbar_max" => {
                    let parts: Vec<&str> = value.split(',').collect();
                    if parts.len() != 6 {
                        return Err(anyhow!("hotbar_max needs 6 values"));
                    }
                    for (slot, part) in config.hotbar_max.iter_mut().zip(parts) {
                        *slot = part
                            .parse::<u32>()
                            .map_err(|error| anyhow!("invalid hotbar_max: {error}"))?
                            .min(100);
                    }
                }
                "last_hotkey" => {
                    let parts: Vec<&str> = value.split(',').collect();
                    if parts.len() != 6 {
                        return Err(anyhow!("last_hotkey needs 6 values"));
                    }
                    for (slot, part) in config.last_hotkey.iter_mut().zip(parts) {
                        *slot = part
                            .parse::<i64>()
                            .map_err(|error| anyhow!("invalid last_hotkey: {error}"))?;
                    }
                }
                "last_whirligig" => config.last_whirligig = parse_i64(key)?,
                "last_enzymes" => config.last_enzymes = parse_i64(key)?,
                "last_glitter" => config.last_glitter = parse_i64(key)?,
                "last_micro_converter" => config.last_micro_converter = parse_i64(key)?,
                "last_guid" => config.last_guid = parse_i64(key)?,
                "last_blue_boost" => config.last_blue_boost = parse_i64(key)?,
                "last_red_boost" => config.last_red_boost = parse_i64(key)?,
                "last_mountain_boost" => config.last_mountain_boost = parse_i64(key)?,
                "last_coconut_dis" => config.last_coconut_dis = parse_i64(key)?,
                "field_last_boosted" => config.field_last_boosted = parse_i64(key)?,
                "last_sticker_stack" => config.last_sticker_stack = parse_i64(key)?,
                "last_sticker_printer" => config.last_sticker_printer = parse_i64(key)?,
                "auto_field_boost" => config.auto_field_boost_active = parse_bool(key)?,
                "afb_refresh" => {
                    config.auto_field_boost_refresh = value
                        .parse::<f64>()
                        .map_err(|error| anyhow!("invalid afb_refresh: {error}"))?;
                }
                "afb_dice_enable" => config.afb_dice_enable = parse_bool(key)?,
                "afb_glitter_enable" => config.afb_glitter_enable = parse_bool(key)?,
                "afb_field_enable" => config.afb_field_enable = parse_bool(key)?,
                "afb_dice_hotbar" => {
                    config.afb_dice_hotbar = parse_hotbar_option(value)?;
                }
                "afb_glitter_hotbar" => {
                    config.afb_glitter_hotbar = parse_hotbar_option(value)?;
                }
                "afb_dice_limit_enable" => config.afb_dice_limit_enable = parse_bool(key)?,
                "afb_glitter_limit_enable" => {
                    config.afb_glitter_limit_enable = parse_bool(key)?;
                }
                "afb_hours_limit_enable" => config.afb_hours_limit_enable = parse_bool(key)?,
                "afb_dice_limit" => config.afb_dice_limit = parse_u32(key)?.min(999_999),
                "afb_glitter_limit" => config.afb_glitter_limit = parse_u32(key)?.min(999_999),
                "afb_hours_limit" => {
                    config.afb_hours_limit = value
                        .parse::<f64>()
                        .map_err(|error| anyhow!("invalid afb_hours_limit: {error}"))?;
                }
                "afb_dice_used" => config.afb_dice_used = parse_u32(key)?,
                "afb_glitter_used" => config.afb_glitter_used = parse_u32(key)?,
                "field_last_boosted_by" => {
                    config.field_last_boosted_by = BoostSource::parse(value)
                        .ok_or_else(|| anyhow!("unknown boost source: {value}"))?;
                }
                "field_next_boosted_by" => {
                    config.field_next_boosted_by = BoostSource::parse(value)
                        .ok_or_else(|| anyhow!("unknown boost source: {value}"))?;
                }
                "field_boost_stacks" => config.field_boost_stacks = parse_u32(key)?,
                "coconut_dis_check" => config.coconut_dis_check = parse_bool(key)?,
                "sticker_stack_check" => config.sticker_stack_check = parse_bool(key)?,
                "sticker_skin_hive" => config.sticker_stack_hive = parse_bool(key)?,
                "sticker_skin_cub" => config.sticker_stack_cub = parse_bool(key)?,
                "sticker_skin_voucher" => config.sticker_stack_voucher = parse_bool(key)?,
                "sticker_printer_check" => config.sticker_printer_check = parse_bool(key)?,
                "sticker_stack_item" => {
                    config.sticker_stack_item = StickerStackItem::parse(value)
                        .ok_or_else(|| anyhow!("unknown sticker stack item: {value}"))?;
                }
                "sticker_stack_mode" => {
                    config.sticker_stack_mode = match value {
                        "0" => 0,
                        "1" => 1,
                        _ => return Err(anyhow!("invalid sticker_stack_mode: {value}")),
                    };
                }
                "sticker_stack_timer" => {
                    config.sticker_stack_timer = parse_u32(key)?.clamp(900, 86_400);
                }
                "sticker_printer_egg" => {
                    config.sticker_printer_egg = StickerPrinterEgg::parse(value)
                        .ok_or_else(|| anyhow!("unknown sticker printer egg: {value}"))?;
                }
                _ => {}
            }
        }
        Ok(config)
    }
}

fn parse_hotbar_option(value: &str) -> Result<Option<u8>> {
    if value.eq_ignore_ascii_case("none") || value.is_empty() {
        return Ok(None);
    }
    let slot = value
        .parse::<u8>()
        .map_err(|error| anyhow!("invalid AFB hotbar slot: {error}"))?;
    if !(2..=7).contains(&slot) {
        return Err(anyhow!("AFB hotbar slot must be None or 2-7: {slot}"));
    }
    Ok(Some(slot))
}

pub fn hotbar_slot_key(slot: u8) -> Option<super::wayland::TapKey> {
    use super::wayland::TapKey;
    Some(match slot {
        2 => TapKey::Two,
        3 => TapKey::Three,
        4 => TapKey::Four,
        5 => TapKey::Five,
        6 => TapKey::Six,
        7 => TapKey::Seven,
        _ => return None,
    })
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::{
        AfbFlags, BoostColor, BoostConfig, BoostSource, BoosterFieldChecks, FieldBooster,
        HotbarCondition, StickerPrinterEgg, StickerStackItem, auto_field_boost_step, boost_color,
        cycle_field_booster, field_boost_dice_boosted, field_boost_dice_not_boosted,
        field_boost_glitter_boosted, field_booster_enabled, field_booster_info, next_booster,
        normalize_field_boosters, parse_sticker_stack_digits,
    };
    use crate::core::route::FieldKind;

    #[test]
    fn defaults_match_natro_boost_section() {
        let config = BoostConfig::default();
        assert_eq!(config.field_booster, [FieldBooster::None; 3]);
        assert_eq!(config.field_booster_mins, 15);
        assert!(!config.boost_chaser_check);
        assert_eq!(config.hotbar_while, [HotbarCondition::Never; 6]);
        assert_eq!(config.hotbar_time, [900; 6]);
        assert_eq!(config.hotbar_max, [0; 6]);
        assert_eq!(config.last_hotkey, [1; 6]);
        assert_eq!(config.auto_field_boost_refresh, 12.5);
        assert!(!config.auto_field_boost_active);
        assert!(!config.afb_dice_enable);
        assert!(!config.afb_glitter_enable);
        assert!(!config.afb_field_enable);
        assert_eq!(config.afb_dice_hotbar, None);
        assert!(config.afb_dice_limit_enable);
        assert!(config.afb_glitter_limit_enable);
        assert!(!config.afb_hours_limit_enable);
        assert_eq!(config.afb_dice_limit, 1);
        assert_eq!(config.afb_glitter_limit, 1);
        assert_eq!(config.afb_hours_limit, 0.01);
        assert_eq!(config.field_last_boosted, 1);
        assert_eq!(config.field_last_boosted_by, BoostSource::None);
        assert_eq!(config.field_boost_stacks, 0);
        assert_eq!(config.sticker_stack_item, StickerStackItem::Tickets);
        assert_eq!(config.sticker_stack_mode, 0);
        assert_eq!(config.sticker_stack_timer, 900);
        assert!(!config.sticker_stack_hive);
        assert!(!config.sticker_stack_cub);
        assert!(!config.sticker_stack_voucher);
        assert_eq!(config.sticker_printer_egg, StickerPrinterEgg::Basic);
        assert!(!config.sticker_printer_check);
        assert_eq!(config.last_sticker_printer, 1);
        assert!(!config.coconut_dis_check);
        let checks = BoosterFieldChecks::default();
        assert!(!checks.check(FieldKind::Coconut));
        for field in FieldKind::ALL {
            if field != FieldKind::Coconut {
                assert!(checks.check(field));
            }
        }
    }

    #[test]
    fn boost_config_round_trips() {
        let mut config = BoostConfig::default();
        config.field_booster = [
            FieldBooster::Red,
            FieldBooster::Blue,
            FieldBooster::Mountain,
        ];
        config.field_booster_mins = 30;
        config.boost_chaser_check = true;
        config.booster_checks.set(FieldKind::Coconut, true);
        config.booster_checks.set(FieldKind::Rose, false);
        config.hotbar_while = [
            HotbarCondition::Always,
            HotbarCondition::AtHive,
            HotbarCondition::Gathering,
            HotbarCondition::Attacking,
            HotbarCondition::Microconverter,
            HotbarCondition::Whirligig,
        ];
        config.hotbar_time = [1, 2, 3, 4, 5, 99_999];
        config.hotbar_max = [10, 20, 30, 40, 50, 100];
        config.last_hotkey = [100, 200, 300, 400, 500, 600];
        config.last_whirligig = 700;
        config.last_enzymes = 701;
        config.last_glitter = 702;
        config.last_micro_converter = 703;
        config.last_guid = 704;
        config.last_blue_boost = 705;
        config.last_red_boost = 706;
        config.last_mountain_boost = 707;
        config.last_coconut_dis = 708;
        config.auto_field_boost_active = true;
        config.auto_field_boost_refresh = 8.5;
        config.afb_dice_enable = true;
        config.afb_glitter_enable = true;
        config.afb_field_enable = true;
        config.afb_dice_hotbar = Some(2);
        config.afb_glitter_hotbar = Some(7);
        config.afb_dice_limit_enable = false;
        config.afb_glitter_limit_enable = false;
        config.afb_hours_limit_enable = true;
        config.afb_dice_limit = 12;
        config.afb_glitter_limit = 13;
        config.afb_hours_limit = 2.5;
        config.field_last_boosted = 800;
        config.field_last_boosted_by = BoostSource::Dice;
        config.field_next_boosted_by = BoostSource::Glitter;
        config.field_boost_stacks = 3;
        config.afb_dice_used = 4;
        config.afb_glitter_used = 5;
        config.coconut_dis_check = true;
        config.sticker_stack_check = true;
        config.last_sticker_stack = 900;
        config.sticker_stack_item = StickerStackItem::StickerTickets;
        config.sticker_stack_mode = 1;
        config.sticker_stack_timer = 3600;
        config.sticker_stack_hive = true;
        config.sticker_stack_cub = true;
        config.sticker_stack_voucher = true;
        config.sticker_printer_check = true;
        config.last_sticker_printer = 901;
        config.sticker_printer_egg = StickerPrinterEgg::Mythic;

        let encoded = config.encode();
        assert!(!encoded.chars().any(char::is_whitespace));
        assert_eq!(BoostConfig::decode(&encoded).unwrap(), config);
        assert_eq!(BoostConfig::decode("").unwrap(), BoostConfig::default());
        assert!(BoostConfig::decode("field_booster=Blue,Bad,None").is_err());
        assert!(BoostConfig::decode("afb_dice_hotbar=8").is_err());
        assert!(BoostConfig::decode("sticker_stack_item=Nope").is_err());
        assert!(BoostConfig::decode("v=2").is_err());
    }

    #[test]
    fn field_boosters_cycle_uniquely_and_disable_after_none() {
        let mut slots = [FieldBooster::None; 3];
        assert_eq!(field_booster_enabled(&slots), [true, false, false]);
        assert!(cycle_field_booster(&mut slots, 0, true));
        assert_eq!(slots[0], FieldBooster::Blue);
        assert_eq!(field_booster_enabled(&slots), [true, true, false]);
        cycle_field_booster(&mut slots, 0, true);
        assert_eq!(slots[0], FieldBooster::Red);
        cycle_field_booster(&mut slots, 0, true);
        assert_eq!(slots[0], FieldBooster::Mountain);
        cycle_field_booster(&mut slots, 0, true);
        assert_eq!(slots[0], FieldBooster::None);
        cycle_field_booster(&mut slots, 0, true);
        assert_eq!(slots[0], FieldBooster::Blue);
        // Slot 2 cannot select Blue again, but can return to None.
        cycle_field_booster(&mut slots, 1, true);
        assert_eq!(slots[1], FieldBooster::Red);
        cycle_field_booster(&mut slots, 1, true);
        assert_eq!(slots[1], FieldBooster::Mountain);
        cycle_field_booster(&mut slots, 1, true);
        assert_eq!(slots[1], FieldBooster::None);
        cycle_field_booster(&mut slots, 1, true);
        assert_eq!(slots[1], FieldBooster::Red);
        // Slot 1 back to None clears later slots and disables them.
        slots[2] = FieldBooster::Mountain;
        cycle_field_booster(&mut slots, 0, false);
        assert_eq!(slots, [FieldBooster::None; 3]);
        assert_eq!(field_booster_enabled(&slots), [true, false, false]);

        let mut duplicate = [FieldBooster::Red, FieldBooster::Red, FieldBooster::Blue];
        normalize_field_boosters(&mut duplicate);
        assert_eq!(
            duplicate,
            [FieldBooster::Red, FieldBooster::None, FieldBooster::None]
        );
    }

    #[test]
    fn field_booster_mapping_matches_natro() {
        assert_eq!(
            field_booster_info(FieldKind::PineTree),
            (FieldBooster::Blue, 1)
        );
        assert_eq!(
            field_booster_info(FieldKind::Bamboo),
            (FieldBooster::Blue, 1)
        );
        assert_eq!(
            field_booster_info(FieldKind::BlueFlower),
            (FieldBooster::Blue, 3)
        );
        assert_eq!(
            field_booster_info(FieldKind::Stump),
            (FieldBooster::Blue, 1)
        );
        assert_eq!(field_booster_info(FieldKind::Rose), (FieldBooster::Red, 1));
        assert_eq!(
            field_booster_info(FieldKind::Strawberry),
            (FieldBooster::Red, 1)
        );
        assert_eq!(
            field_booster_info(FieldKind::Mushroom),
            (FieldBooster::Red, 3)
        );
        assert_eq!(
            field_booster_info(FieldKind::Pepper),
            (FieldBooster::Red, 1)
        );
        assert_eq!(
            field_booster_info(FieldKind::Sunflower),
            (FieldBooster::Mountain, 3)
        );
        assert_eq!(
            field_booster_info(FieldKind::Dandelion),
            (FieldBooster::Mountain, 3)
        );
        assert_eq!(
            field_booster_info(FieldKind::Spider),
            (FieldBooster::Mountain, 2)
        );
        assert_eq!(
            field_booster_info(FieldKind::Clover),
            (FieldBooster::Mountain, 2)
        );
        assert_eq!(
            field_booster_info(FieldKind::Pineapple),
            (FieldBooster::Mountain, 2)
        );
        assert_eq!(
            field_booster_info(FieldKind::Pumpkin),
            (FieldBooster::Mountain, 1)
        );
        assert_eq!(
            field_booster_info(FieldKind::Cactus),
            (FieldBooster::Mountain, 1)
        );
        assert_eq!(
            field_booster_info(FieldKind::MountainTop),
            (FieldBooster::None, 0)
        );
        assert_eq!(
            field_booster_info(FieldKind::Coconut),
            (FieldBooster::None, 0)
        );
    }

    #[test]
    fn boost_color_ranges_match_natro() {
        assert_eq!(boost_color([0xa6, 0xb2, 0xb8]), BoostColor::Wind);
        assert_eq!(boost_color([0xcf, 0xdb, 0xe1]), BoostColor::Wind);
        assert_eq!(boost_color([0xb8, 0xa4, 0x3a]), BoostColor::Booster);
        assert_eq!(boost_color([0xe1, 0xcd, 0x63]), BoostColor::Booster);
        assert_eq!(boost_color([0, 0, 0]), BoostColor::Other);
        assert_eq!(boost_color([0xe1, 0xa4, 0x00]), BoostColor::Other);
    }

    #[test]
    fn sticker_digit_parsing_matches_natro_formula() {
        assert_eq!(
            parse_sticker_stack_digits(&[(30, 1), (10, 0), (20, 5), (40, 0)]),
            Some(5 * 60 + 10)
        );
        assert_eq!(
            parse_sticker_stack_digits(&[(10, 1), (20, 5), (30, 0), (40, 0)]),
            Some(15 * 60)
        );
        assert_eq!(
            parse_sticker_stack_digits(&[(1, 2), (2, 9), (3, 5), (4, 0)]),
            Some(29 * 60 + 50)
        );
        assert_eq!(
            parse_sticker_stack_digits(&[(1, 1), (2, 5), (3, 0), (4, 0)]),
            Some(15 * 60)
        );
        assert_eq!(parse_sticker_stack_digits(&[(1, 1), (2, 5), (3, 0)]), None);
        assert_eq!(
            parse_sticker_stack_digits(&[(1, 1), (2, 5), (3, 0), (4, 5)]),
            None
        );
        // Duplicate x is deduplicated by sorted key.
        assert_eq!(
            parse_sticker_stack_digits(&[(1, 1), (1, 2), (2, 5), (3, 0), (4, 0)]),
            Some(15 * 60)
        );
    }

    #[test]
    fn afb_unlimited_start_selects_dice_then_rotates_items() {
        let mut config = BoostConfig::default();
        config.auto_field_boost_active = true;
        config.afb_dice_enable = true;
        config.afb_glitter_enable = true;
        config.afb_field_enable = true;
        config.field_last_boosted = 10_000;
        let mut flags = AfbFlags::default();
        // Before refresh interval: no action.
        auto_field_boost_step(&mut config, 10_100, 1, FieldKind::PineTree, &mut flags);
        assert_eq!(flags, AfbFlags::default());
        // After refresh interval: free booster is due first, so dice starts rolling
        // and glitter is not requested because rolling blocks it.
        auto_field_boost_step(
            &mut config,
            10_000 + 13 * 60,
            1,
            FieldKind::PineTree,
            &mut flags,
        );
        assert!(flags.use_booster);
        assert!(flags.rolling_dice);
        assert!(!flags.use_glitter);

        config.field_last_boosted_by = BoostSource::Dice;
        flags = AfbFlags::default();
        auto_field_boost_step(
            &mut config,
            10_000 + 13 * 60,
            1,
            FieldKind::PineTree,
            &mut flags,
        );
        assert!(!flags.rolling_dice);
        assert!(flags.use_glitter);
    }

    #[test]
    fn afb_booster_dice_limits_and_stacks_match_natro() {
        let mut config = BoostConfig::default();
        config.auto_field_boost_active = true;
        config.afb_field_enable = true;
        config.afb_dice_enable = true;
        config.afb_glitter_enable = true;
        config.afb_glitter_limit_enable = true;
        config.afb_glitter_limit = 1;
        config.last_blue_boost = 1;
        let mut flags = AfbFlags::default();

        // Dice not boosted increments counter and stays rolling until limit.
        config.afb_dice_limit_enable = true;
        config.afb_dice_limit = 2;
        flags.rolling_dice = true;
        field_boost_dice_not_boosted(&mut config, &mut flags);
        assert_eq!(config.afb_dice_used, 1);
        assert!(flags.rolling_dice);
        assert!(config.afb_dice_enable);
        flags.rolling_dice = true;
        field_boost_dice_not_boosted(&mut config, &mut flags);
        assert_eq!(config.afb_dice_used, 2);
        assert!(!flags.rolling_dice);
        assert!(!config.afb_dice_enable);
        // Glitter still enabled, so AFB stays active.
        assert!(config.afb_glitter_enable);
        assert!(config.auto_field_boost_active);

        // Dice boosted: stacks increment once for new source, next is glitter.
        config.afb_dice_enable = true;
        config.field_last_boosted_by = BoostSource::None;
        config.field_boost_stacks = 0;
        flags.rolling_dice = true;
        field_boost_dice_boosted(&mut config, FieldKind::PineTree, 2_000, &mut flags);
        assert!(!flags.rolling_dice);
        assert_eq!(config.field_last_boosted, 2_000);
        assert_eq!(config.field_last_boosted_by, BoostSource::Dice);
        assert_eq!(config.field_boost_stacks, 1);
        assert_eq!(config.field_next_boosted_by, BoostSource::Glitter);

        // Glitter boosted increments used, hits limit and disables glitter.
        // Dice is enabled, so AFB remains active.
        config.afb_dice_enable = true;
        flags.use_glitter = true;
        field_boost_glitter_boosted(&mut config, FieldKind::PineTree, 2_100, &mut flags);
        assert_eq!(config.afb_glitter_used, 1);
        assert!(!config.afb_glitter_enable);
        assert!(!flags.use_glitter);
        assert_eq!(config.field_last_boosted_by, BoostSource::Glitter);
        assert_eq!(config.field_boost_stacks, 2);
        assert_eq!(config.field_next_boosted_by, BoostSource::Dice);

        // Hours limit turns AFB off.
        config.auto_field_boost_active = true;
        config.afb_hours_limit_enable = true;
        config.afb_hours_limit = 0.5;
        let mut flags = AfbFlags::default();
        auto_field_boost_step(&mut config, 2_000, 1, FieldKind::PineTree, &mut flags);
        assert!(!config.auto_field_boost_active);
    }

    #[test]
    fn booster_chaser_rotation_respects_cooldowns_and_separation() {
        let mut config = BoostConfig::default();
        config.boost_chaser_check = true;
        config.field_booster_mins = 15;
        config.field_booster = [
            FieldBooster::Blue,
            FieldBooster::Red,
            FieldBooster::Mountain,
        ];
        config.booster_checks.set(FieldKind::Coconut, true);
        config.coconut_dis_check = true;
        config.last_blue_boost = 1;
        config.last_red_boost = 1;
        config.last_mountain_boost = 1;
        config.last_coconut_dis = 1;
        let mut last = None;
        let now = 20_000;
        // Coconut is prioritized first.
        assert_eq!(
            next_booster(&config, now, &mut last),
            Some(super::BoosterKind::Coconut)
        );
        config.last_coconut_dis = now;
        config.booster_checks.set(FieldKind::Coconut, false);
        // LastBoosterCheck uses max timestamp and field_booster_mins; advance past it.
        let now = now + 15 * 60 + 1;
        // Next is Blue (slot order / Red Blue Mountain ordering).
        assert_eq!(
            next_booster(&config, now, &mut last),
            Some(super::BoosterKind::Blue)
        );
        config.last_blue_boost = now;
        // Separation window prevents another booster immediately.
        assert_eq!(next_booster(&config, now + 60, &mut last), None);
        // For a fresh last booster rotation, once red is used, next is Blue.
        last = Some(super::BoosterKind::Blue);
        config.last_blue_boost = 1;
        config.last_red_boost = 1;
        config.last_mountain_boost = 1;
        let now = now + 2_700 + 1;
        assert_eq!(
            next_booster(&config, now, &mut last),
            Some(super::BoosterKind::Red)
        );
        // After LastBooster=Red, next available unique is Blue once separation clears.
        config.last_red_boost = 1;
        config.last_blue_boost = 1;
        config.last_mountain_boost = 1;
        last = Some(super::BoosterKind::Red);
        assert_eq!(
            next_booster(&config, now, &mut last),
            Some(super::BoosterKind::Mountain)
        );
    }

    #[test]
    fn sticker_helpers_cover_parse_and_skins() {
        assert_eq!(
            StickerStackItem::parse("Sticker+Tickets"),
            Some(StickerStackItem::StickerTickets)
        );
        assert_eq!(
            StickerStackItem::parse("stickertickets"),
            Some(StickerStackItem::StickerTickets)
        );
        assert_eq!(
            StickerPrinterEgg::parse("diamond"),
            Some(StickerPrinterEgg::Diamond)
        );
        assert!(HotbarCondition::parse("At Hive") == Some(HotbarCondition::AtHive));
        assert!(HotbarCondition::parse("GatherStart") == Some(HotbarCondition::GatherStart));
    }
}
