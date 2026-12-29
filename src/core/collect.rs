//! Natro Macro Collect/Kill tab settings and pure state/timers.
//!
//! Mirrors the `[Collect]` section of `submacros/natro_macro.ahk` and the
//! Collect/Kill UI. Screen/input actions live in `collect_actions.rs`;
//! this module stays pure so persistence, cooldowns and interrupt formulas
//! can be unit-tested.

use anyhow::{Result, anyhow};

const SECONDS_PER_DAY: i64 = 86_400;

/// Natro's `MondoAction` selector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MondoAction {
    #[default]
    Buff,
    Kill,
    Tag,
    Guid,
}

impl MondoAction {
    pub const ALL: [Self; 4] = [Self::Buff, Self::Kill, Self::Tag, Self::Guid];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Buff => "Buff",
            Self::Kill => "Kill",
            Self::Tag => "Tag",
            Self::Guid => "Guid",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|action| action.as_str().eq_ignore_ascii_case(value))
    }
}

/// Natro's `MondoLootDirection` selector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MondoLootDirection {
    Left,
    Right,
    #[default]
    Random,
    Ignore,
}

impl MondoLootDirection {
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Random, Self::Ignore];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Random => "Random",
            Self::Ignore => "Ignore",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|direction| direction.as_str().eq_ignore_ascii_case(value))
    }
}

/// Natro's `AntPassAction` selector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AntPassAction {
    #[default]
    Pass,
    Challenge,
}

impl AntPassAction {
    pub const ALL: [Self; 2] = [Self::Pass, Self::Challenge];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "Pass",
            Self::Challenge => "Challenge",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|action| action.as_str().eq_ignore_ascii_case(value))
    }
}

/// Natro's SnailTime / ChickTime selector (`5`, `10`, `15` or `Kill`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BossTime {
    Mins5,
    Mins10,
    #[default]
    Mins15,
    Kill,
}

impl BossTime {
    pub const ALL: [Self; 4] = [Self::Mins5, Self::Mins10, Self::Mins15, Self::Kill];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mins5 => "5",
            Self::Mins10 => "10",
            Self::Mins15 => "15",
            Self::Kill => "Kill",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Mins5 => "5m",
            Self::Mins10 => "10m",
            Self::Mins15 => "15m",
            Self::Kill => "Kill",
        }
    }

    pub fn minutes(self) -> Option<u64> {
        match self {
            Self::Mins5 => Some(5),
            Self::Mins10 => Some(10),
            Self::Mins15 => Some(15),
            Self::Kill => None,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "5" | "5m" => Some(Self::Mins5),
            "10" | "10m" => Some(Self::Mins10),
            "15" | "15m" => Some(Self::Mins15),
            "kill" => Some(Self::Kill),
            _ => None,
        }
    }

    pub fn cycle(self, right: bool) -> Self {
        let index = Self::ALL.iter().position(|time| *time == self).unwrap_or(2);
        let next = if right {
            (index + 1) % Self::ALL.len()
        } else {
            (index + Self::ALL.len() - 1) % Self::ALL.len()
        };
        Self::ALL[next]
    }
}

/// Natro's Memory Match games and their bitmasks/cooldowns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryMatchGame {
    Normal,
    Mega,
    Extreme,
    Night,
    Winter,
}

impl MemoryMatchGame {
    pub const ALL: [Self; 5] = [
        Self::Normal,
        Self::Mega,
        Self::Extreme,
        Self::Night,
        Self::Winter,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Mega => "Mega",
            Self::Extreme => "Extreme",
            Self::Night => "Night",
            Self::Winter => "Winter",
        }
    }

    pub fn bit(self) -> u8 {
        match self {
            Self::Normal => 1,
            Self::Mega => 2,
            Self::Night => 4,
            Self::Extreme => 8,
            Self::Winter => 16,
        }
    }

    pub fn cooldown(self) -> i64 {
        match self {
            Self::Normal => 7_200,
            Self::Mega => 14_400,
            Self::Extreme => 28_800,
            Self::Night => 28_800,
            Self::Winter => 14_400,
        }
    }
}

/// One row of Natro's `MemoryMatch` item table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryMatchItem {
    pub key: &'static str,
    pub label: &'static str,
    pub games: u8,
}

/// Natro `lib/data/memorymatch.ahk` order and values.
pub const MEMORY_MATCH_ITEMS: [MemoryMatchItem; 37] = [
    MemoryMatchItem {
        key: "Treat",
        label: "Treats",
        games: 31,
    },
    MemoryMatchItem {
        key: "SunflowerSeed",
        label: "Sunflower Seeds",
        games: 11,
    },
    MemoryMatchItem {
        key: "Blueberry",
        label: "Blueberries",
        games: 11,
    },
    MemoryMatchItem {
        key: "Strawberry",
        label: "Strawberries",
        games: 11,
    },
    MemoryMatchItem {
        key: "Pineapple",
        label: "Pineapples",
        games: 11,
    },
    MemoryMatchItem {
        key: "RoyalJelly",
        label: "Royal Jellies",
        games: 11,
    },
    MemoryMatchItem {
        key: "Gumdrop",
        label: "Gumdrops",
        games: 27,
    },
    MemoryMatchItem {
        key: "MoonCharm",
        label: "Moon Charms",
        games: 7,
    },
    MemoryMatchItem {
        key: "Ticket",
        label: "Tickets",
        games: 31,
    },
    MemoryMatchItem {
        key: "JellyBean",
        label: "Jelly Beans",
        games: 27,
    },
    MemoryMatchItem {
        key: "MicroConverter",
        label: "Micro-Converters",
        games: 31,
    },
    MemoryMatchItem {
        key: "FieldDice",
        label: "Field Dice",
        games: 23,
    },
    MemoryMatchItem {
        key: "MagicBean",
        label: "Magic Beans",
        games: 31,
    },
    MemoryMatchItem {
        key: "Oil",
        label: "Oils",
        games: 15,
    },
    MemoryMatchItem {
        key: "Enzyme",
        label: "Enzymes",
        games: 15,
    },
    MemoryMatchItem {
        key: "Glitter",
        label: "Glitter",
        games: 31,
    },
    MemoryMatchItem {
        key: "NightBell",
        label: "Night Bells",
        games: 21,
    },
    MemoryMatchItem {
        key: "Glue",
        label: "Glue",
        games: 22,
    },
    MemoryMatchItem {
        key: "RedExtract",
        label: "Red Extracts",
        games: 10,
    },
    MemoryMatchItem {
        key: "BlueExtract",
        label: "Blue Extracts",
        games: 10,
    },
    MemoryMatchItem {
        key: "Stinger",
        label: "Stingers",
        games: 14,
    },
    MemoryMatchItem {
        key: "Coconut",
        label: "Coconuts",
        games: 10,
    },
    MemoryMatchItem {
        key: "StarJelly",
        label: "Star Jellies",
        games: 30,
    },
    MemoryMatchItem {
        key: "TropicalDrink",
        label: "Tropical Drinks",
        games: 26,
    },
    MemoryMatchItem {
        key: "CyanTrim",
        label: "Cyan Sticker",
        games: 2,
    },
    MemoryMatchItem {
        key: "CloudVial",
        label: "Cloud Vials",
        games: 8,
    },
    MemoryMatchItem {
        key: "SoftWax",
        label: "Soft Wax",
        games: 16,
    },
    MemoryMatchItem {
        key: "HardWax",
        label: "Hard Wax",
        games: 16,
    },
    MemoryMatchItem {
        key: "SwirledWax",
        label: "Swirled Wax",
        games: 16,
    },
    MemoryMatchItem {
        key: "Honeysuckle",
        label: "Honeysuckles",
        games: 16,
    },
    MemoryMatchItem {
        key: "SuperSmoothie",
        label: "Super Smoothies",
        games: 16,
    },
    MemoryMatchItem {
        key: "SmoothDice",
        label: "Smooth Dice",
        games: 16,
    },
    MemoryMatchItem {
        key: "Neonberry",
        label: "Neonberries",
        games: 16,
    },
    MemoryMatchItem {
        key: "Gingerbread",
        label: "Gingerbread Bears",
        games: 16,
    },
    MemoryMatchItem {
        key: "SilverEgg",
        label: "Silver Eggs",
        games: 16,
    },
    MemoryMatchItem {
        key: "GoldEgg",
        label: "Gold Eggs",
        games: 24,
    },
    MemoryMatchItem {
        key: "DiamondEgg",
        label: "Diamond Eggs",
        games: 25,
    },
];

/// Natro's Commando Chick max health table by level.
pub fn commando_chick_health(level: u32) -> u64 {
    match level {
        3 => 150,
        4 => 2_000,
        5 => 10_000,
        6 => 15_000,
        7 => 25_000,
        8 => 50_000,
        9 => 100_000,
        10 => 150_000,
        11 => 200_000,
        12 => 300_000,
        13 => 400_000,
        14 => 500_000,
        15 => 750_000,
        16 => 1_000_000,
        17 => 2_500_000,
        18 => 5_000_000,
        19 => 7_500_000,
        _ => 10_000_000,
    }
}

/// Per-field Memory Match ignore values (decimal bitmasks).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchIgnores {
    values: [u8; 37],
}

impl Default for MatchIgnores {
    fn default() -> Self {
        Self { values: [0; 37] }
    }
}

impl MatchIgnores {
    pub fn get(&self, index: usize) -> u8 {
        self.values[index.min(36)]
    }

    pub fn set(&mut self, index: usize, value: u8) {
        if index < self.values.len() {
            self.values[index] = value & 31;
        }
    }

    fn encode(&self) -> String {
        self.values
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }

    fn decode(raw: &str) -> Result<Self> {
        let parts: Vec<&str> = raw.split(',').collect();
        if parts.len() != 37 {
            return Err(anyhow!("match_ignores needs 37 values"));
        }
        let mut ignores = Self::default();
        for (index, part) in parts.into_iter().enumerate() {
            ignores.values[index] = part
                .parse::<u8>()
                .map_err(|error| anyhow!("invalid match ignore: {error}"))?
                & 31;
        }
        Ok(ignores)
    }
}

/// Natro Macro `[Collect]` settings and runtime timestamps.
#[derive(Clone, Debug, PartialEq)]
pub struct CollectConfig {
    pub clock_check: bool,
    pub last_clock: i64,

    pub mondo_buff_check: bool,
    pub mondo_action: MondoAction,
    pub mondo_loot_direction: MondoLootDirection,
    pub last_mondo_buff: i64,
    pub mondo_secs: u32,
    /// `PMondoGuid` planter setting (disabled until planter GUID exists).
    pub pmondo_guid: bool,

    pub ant_pass_check: bool,
    pub ant_pass_buy_check: bool,
    pub ant_pass_action: AntPassAction,
    pub last_ant_pass: i64,
    pub ant_pass_num: u32,

    pub robo_pass_check: bool,
    pub last_robo_pass: i64,
    pub robo_pass_num: u32,

    pub honeystorm_check: bool,
    pub last_honeystorm: i64,
    pub honey_ss_check: bool,
    pub last_honey_lb: i64,

    pub honey_dis_check: bool,
    pub last_honey_dis: i64,
    pub treat_dis_check: bool,
    pub last_treat_dis: i64,
    pub blueberry_dis_check: bool,
    pub last_blueberry_dis: i64,
    pub strawberry_dis_check: bool,
    pub last_strawberry_dis: i64,
    pub royal_jelly_dis_check: bool,
    pub last_royal_jelly_dis: i64,
    pub glue_dis_check: bool,
    pub last_glue_dis: i64,

    pub beesmas_active: bool,
    pub beesmas_gather_interrupt_check: bool,
    pub stockings_check: bool,
    pub last_stockings: i64,
    pub wreath_check: bool,
    pub last_wreath: i64,
    pub feast_check: bool,
    pub last_feast: i64,
    pub rbp_delevel_check: bool,
    pub last_rbp_delevel: i64,
    pub gingerbread_check: bool,
    pub last_gingerbread: i64,
    pub snow_machine_check: bool,
    pub last_snow_machine: i64,
    pub candles_check: bool,
    pub last_candles: i64,
    pub samovar_check: bool,
    pub last_samovar: i64,
    pub lid_art_check: bool,
    pub last_lid_art: i64,
    pub gummy_beacon_check: bool,
    pub last_gummy_beacon: i64,

    pub normal_memory_match_check: bool,
    pub last_normal_memory_match: i64,
    pub mega_memory_match_check: bool,
    pub last_mega_memory_match: i64,
    pub extreme_memory_match_check: bool,
    pub last_extreme_memory_match: i64,
    pub night_memory_match_check: bool,
    pub last_night_memory_match: i64,
    pub winter_memory_match_check: bool,
    pub last_winter_memory_match: i64,
    pub memory_match_interrupt_check: bool,
    pub match_ignores: MatchIgnores,

    pub monster_respawn_time: u32,
    pub bugrun_interrupt_check: bool,
    pub bugrun_ladybugs_check: bool,
    pub bugrun_ladybugs_loot: bool,
    pub last_bugrun_ladybugs: i64,
    pub bugrun_rhino_beetles_check: bool,
    pub bugrun_rhino_beetles_loot: bool,
    pub last_bugrun_rhino_beetles: i64,
    pub bugrun_spider_check: bool,
    pub bugrun_spider_loot: bool,
    pub last_bugrun_spider: i64,
    pub bugrun_mantis_check: bool,
    pub bugrun_mantis_loot: bool,
    pub last_bugrun_mantis: i64,
    pub bugrun_scorpions_check: bool,
    pub bugrun_scorpions_loot: bool,
    pub last_bugrun_scorpions: i64,
    pub bugrun_werewolf_check: bool,
    pub bugrun_werewolf_loot: bool,
    pub last_bugrun_werewolf: i64,

    pub tunnel_bear_check: bool,
    pub tunnel_bear_baby_check: bool,
    pub last_tunnel_bear: i64,
    pub king_beetle_check: bool,
    pub king_beetle_baby_check: bool,
    pub king_beetle_amulet_mode: u8,
    pub last_king_beetle: i64,
    pub input_snail_health: f64,
    pub snail_time: BossTime,
    pub shell_amulet_mode: u8,
    pub stump_snail_check: bool,
    pub last_stump_snail: i64,
    pub input_chick_health: f64,
    pub chick_level: u32,
    pub chick_time: BossTime,
    pub commando_check: bool,
    pub last_commando: i64,
    pub coco_crab_check: bool,
    pub last_coco_crab: i64,

    pub stinger_check: bool,
    pub stinger_pepper_check: bool,
    pub stinger_mountain_top_check: bool,
    pub stinger_rose_check: bool,
    pub stinger_cactus_check: bool,
    pub stinger_spider_check: bool,
    pub stinger_clover_check: bool,
    pub stinger_daily_bonus_check: bool,
    pub vb_last_killed: i64,
}

impl Default for CollectConfig {
    fn default() -> Self {
        Self {
            clock_check: true,
            last_clock: 1,
            mondo_buff_check: false,
            mondo_action: MondoAction::Buff,
            mondo_loot_direction: MondoLootDirection::Random,
            last_mondo_buff: 1,
            mondo_secs: 120,
            pmondo_guid: false,
            ant_pass_check: false,
            ant_pass_buy_check: false,
            ant_pass_action: AntPassAction::Pass,
            last_ant_pass: 1,
            ant_pass_num: 2,
            robo_pass_check: false,
            last_robo_pass: 1,
            robo_pass_num: 1,
            honeystorm_check: false,
            last_honeystorm: 1,
            honey_ss_check: false,
            last_honey_lb: 1,
            honey_dis_check: false,
            last_honey_dis: 1,
            treat_dis_check: false,
            last_treat_dis: 1,
            blueberry_dis_check: false,
            last_blueberry_dis: 1,
            strawberry_dis_check: false,
            last_strawberry_dis: 1,
            royal_jelly_dis_check: false,
            last_royal_jelly_dis: 1,
            glue_dis_check: false,
            last_glue_dis: 1,
            beesmas_active: false,
            beesmas_gather_interrupt_check: false,
            stockings_check: false,
            last_stockings: 1,
            wreath_check: false,
            last_wreath: 1,
            feast_check: false,
            last_feast: 1,
            rbp_delevel_check: false,
            last_rbp_delevel: 1,
            gingerbread_check: false,
            last_gingerbread: 1,
            snow_machine_check: false,
            last_snow_machine: 1,
            candles_check: false,
            last_candles: 1,
            samovar_check: false,
            last_samovar: 1,
            lid_art_check: false,
            last_lid_art: 1,
            gummy_beacon_check: false,
            last_gummy_beacon: 1,
            normal_memory_match_check: false,
            last_normal_memory_match: 1,
            mega_memory_match_check: false,
            last_mega_memory_match: 1,
            extreme_memory_match_check: false,
            last_extreme_memory_match: 1,
            night_memory_match_check: false,
            last_night_memory_match: 1,
            winter_memory_match_check: false,
            last_winter_memory_match: 1,
            memory_match_interrupt_check: false,
            match_ignores: MatchIgnores::default(),
            monster_respawn_time: 0,
            bugrun_interrupt_check: false,
            bugrun_ladybugs_check: false,
            bugrun_ladybugs_loot: false,
            last_bugrun_ladybugs: 1,
            bugrun_rhino_beetles_check: false,
            bugrun_rhino_beetles_loot: false,
            last_bugrun_rhino_beetles: 1,
            bugrun_spider_check: false,
            bugrun_spider_loot: false,
            last_bugrun_spider: 1,
            bugrun_mantis_check: false,
            bugrun_mantis_loot: false,
            last_bugrun_mantis: 1,
            bugrun_scorpions_check: false,
            bugrun_scorpions_loot: false,
            last_bugrun_scorpions: 1,
            bugrun_werewolf_check: false,
            bugrun_werewolf_loot: false,
            last_bugrun_werewolf: 1,
            tunnel_bear_check: false,
            tunnel_bear_baby_check: false,
            last_tunnel_bear: 1,
            king_beetle_check: false,
            king_beetle_baby_check: false,
            king_beetle_amulet_mode: 1,
            last_king_beetle: 1,
            input_snail_health: 100.0,
            snail_time: BossTime::Mins15,
            shell_amulet_mode: 1,
            stump_snail_check: false,
            last_stump_snail: 1,
            input_chick_health: 100.0,
            chick_level: 10,
            chick_time: BossTime::Mins15,
            commando_check: false,
            last_commando: 1,
            coco_crab_check: false,
            last_coco_crab: 1,
            stinger_check: false,
            stinger_pepper_check: true,
            stinger_mountain_top_check: true,
            stinger_rose_check: true,
            stinger_cactus_check: true,
            stinger_spider_check: true,
            stinger_clover_check: true,
            stinger_daily_bonus_check: false,
            vb_last_killed: 1,
        }
    }
}

impl CollectConfig {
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
        for (key, value) in [
            ("clock_check", self.clock_check),
            ("mondo_buff_check", self.mondo_buff_check),
            ("ant_pass_check", self.ant_pass_check),
            ("ant_pass_buy_check", self.ant_pass_buy_check),
            ("robo_pass_check", self.robo_pass_check),
            ("honeystorm_check", self.honeystorm_check),
            ("honey_ss_check", self.honey_ss_check),
            ("honey_dis_check", self.honey_dis_check),
            ("treat_dis_check", self.treat_dis_check),
            ("blueberry_dis_check", self.blueberry_dis_check),
            ("strawberry_dis_check", self.strawberry_dis_check),
            ("royal_jelly_dis_check", self.royal_jelly_dis_check),
            ("glue_dis_check", self.glue_dis_check),
            ("beesmas_active", self.beesmas_active),
            (
                "beesmas_gather_interrupt_check",
                self.beesmas_gather_interrupt_check,
            ),
            ("stockings_check", self.stockings_check),
            ("wreath_check", self.wreath_check),
            ("feast_check", self.feast_check),
            ("rbp_delevel_check", self.rbp_delevel_check),
            ("gingerbread_check", self.gingerbread_check),
            ("snow_machine_check", self.snow_machine_check),
            ("candles_check", self.candles_check),
            ("samovar_check", self.samovar_check),
            ("lid_art_check", self.lid_art_check),
            ("gummy_beacon_check", self.gummy_beacon_check),
            ("normal_mm_check", self.normal_memory_match_check),
            ("mega_mm_check", self.mega_memory_match_check),
            ("extreme_mm_check", self.extreme_memory_match_check),
            ("night_mm_check", self.night_memory_match_check),
            ("winter_mm_check", self.winter_memory_match_check),
            (
                "memory_match_interrupt_check",
                self.memory_match_interrupt_check,
            ),
            ("bugrun_interrupt_check", self.bugrun_interrupt_check),
            ("bugrun_ladybugs_check", self.bugrun_ladybugs_check),
            ("bugrun_ladybugs_loot", self.bugrun_ladybugs_loot),
            ("bugrun_rhino_check", self.bugrun_rhino_beetles_check),
            ("bugrun_rhino_loot", self.bugrun_rhino_beetles_loot),
            ("bugrun_spider_check", self.bugrun_spider_check),
            ("bugrun_spider_loot", self.bugrun_spider_loot),
            ("bugrun_mantis_check", self.bugrun_mantis_check),
            ("bugrun_mantis_loot", self.bugrun_mantis_loot),
            ("bugrun_scorpions_check", self.bugrun_scorpions_check),
            ("bugrun_scorpions_loot", self.bugrun_scorpions_loot),
            ("bugrun_werewolf_check", self.bugrun_werewolf_check),
            ("bugrun_werewolf_loot", self.bugrun_werewolf_loot),
            ("tunnel_bear_check", self.tunnel_bear_check),
            ("tunnel_bear_baby_check", self.tunnel_bear_baby_check),
            ("king_beetle_check", self.king_beetle_check),
            ("king_beetle_baby_check", self.king_beetle_baby_check),
            ("stump_snail_check", self.stump_snail_check),
            ("commando_check", self.commando_check),
            ("coco_crab_check", self.coco_crab_check),
            ("stinger_check", self.stinger_check),
            ("stinger_pepper_check", self.stinger_pepper_check),
            (
                "stinger_mountain_top_check",
                self.stinger_mountain_top_check,
            ),
            ("stinger_rose_check", self.stinger_rose_check),
            ("stinger_cactus_check", self.stinger_cactus_check),
            ("stinger_spider_check", self.stinger_spider_check),
            ("stinger_clover_check", self.stinger_clover_check),
            ("stinger_daily_bonus_check", self.stinger_daily_bonus_check),
            ("pmondo_guid", self.pmondo_guid),
        ] {
            push(key, Self::encode_bool(value).to_owned());
        }
        push("mondo_action", self.mondo_action.as_str().to_owned());
        push(
            "mondo_loot_direction",
            self.mondo_loot_direction.as_str().to_owned(),
        );
        push("ant_pass_action", self.ant_pass_action.as_str().to_owned());
        push("snail_time", self.snail_time.as_str().to_owned());
        push("chick_time", self.chick_time.as_str().to_owned());
        for (key, value) in [
            ("last_clock", self.last_clock),
            ("last_mondo_buff", self.last_mondo_buff),
            ("last_ant_pass", self.last_ant_pass),
            ("last_robo_pass", self.last_robo_pass),
            ("last_honeystorm", self.last_honeystorm),
            ("last_honey_lb", self.last_honey_lb),
            ("last_honey_dis", self.last_honey_dis),
            ("last_treat_dis", self.last_treat_dis),
            ("last_blueberry_dis", self.last_blueberry_dis),
            ("last_strawberry_dis", self.last_strawberry_dis),
            ("last_royal_jelly_dis", self.last_royal_jelly_dis),
            ("last_glue_dis", self.last_glue_dis),
            ("last_stockings", self.last_stockings),
            ("last_wreath", self.last_wreath),
            ("last_feast", self.last_feast),
            ("last_rbp_delevel", self.last_rbp_delevel),
            ("last_gingerbread", self.last_gingerbread),
            ("last_snow_machine", self.last_snow_machine),
            ("last_candles", self.last_candles),
            ("last_samovar", self.last_samovar),
            ("last_lid_art", self.last_lid_art),
            ("last_gummy_beacon", self.last_gummy_beacon),
            ("last_normal_mm", self.last_normal_memory_match),
            ("last_mega_mm", self.last_mega_memory_match),
            ("last_extreme_mm", self.last_extreme_memory_match),
            ("last_night_mm", self.last_night_memory_match),
            ("last_winter_mm", self.last_winter_memory_match),
            ("last_bugrun_ladybugs", self.last_bugrun_ladybugs),
            ("last_bugrun_rhino", self.last_bugrun_rhino_beetles),
            ("last_bugrun_spider", self.last_bugrun_spider),
            ("last_bugrun_mantis", self.last_bugrun_mantis),
            ("last_bugrun_scorpions", self.last_bugrun_scorpions),
            ("last_bugrun_werewolf", self.last_bugrun_werewolf),
            ("last_tunnel_bear", self.last_tunnel_bear),
            ("last_king_beetle", self.last_king_beetle),
            ("last_stump_snail", self.last_stump_snail),
            ("last_commando", self.last_commando),
            ("last_coco_crab", self.last_coco_crab),
            ("vb_last_killed", self.vb_last_killed),
        ] {
            push(key, value.to_string());
        }
        for (key, value) in [
            ("mondo_secs", self.mondo_secs),
            ("ant_pass_num", self.ant_pass_num),
            ("robo_pass_num", self.robo_pass_num),
            ("monster_respawn_time", self.monster_respawn_time),
            (
                "king_beetle_amulet_mode",
                u32::from(self.king_beetle_amulet_mode),
            ),
            ("shell_amulet_mode", u32::from(self.shell_amulet_mode)),
            ("chick_level", self.chick_level),
        ] {
            push(key, value.to_string());
        }
        push("input_snail_health", self.input_snail_health.to_string());
        push("input_chick_health", self.input_chick_health.to_string());
        push("match_ignores", self.match_ignores.encode());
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
                .ok_or_else(|| anyhow!("invalid collect entry: {entry}"))?;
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
                        return Err(anyhow!("unsupported collect config version: {value}"));
                    }
                }
                "clock_check" => config.clock_check = parse_bool(key)?,
                "mondo_buff_check" => config.mondo_buff_check = parse_bool(key)?,
                "ant_pass_check" => config.ant_pass_check = parse_bool(key)?,
                "ant_pass_buy_check" => config.ant_pass_buy_check = parse_bool(key)?,
                "robo_pass_check" => config.robo_pass_check = parse_bool(key)?,
                "honeystorm_check" => config.honeystorm_check = parse_bool(key)?,
                "honey_ss_check" => config.honey_ss_check = parse_bool(key)?,
                "honey_dis_check" => config.honey_dis_check = parse_bool(key)?,
                "treat_dis_check" => config.treat_dis_check = parse_bool(key)?,
                "blueberry_dis_check" => config.blueberry_dis_check = parse_bool(key)?,
                "strawberry_dis_check" => config.strawberry_dis_check = parse_bool(key)?,
                "royal_jelly_dis_check" => config.royal_jelly_dis_check = parse_bool(key)?,
                "glue_dis_check" => config.glue_dis_check = parse_bool(key)?,
                "beesmas_active" => config.beesmas_active = parse_bool(key)?,
                "beesmas_gather_interrupt_check" => {
                    config.beesmas_gather_interrupt_check = parse_bool(key)?
                }
                "stockings_check" => config.stockings_check = parse_bool(key)?,
                "wreath_check" => config.wreath_check = parse_bool(key)?,
                "feast_check" => config.feast_check = parse_bool(key)?,
                "rbp_delevel_check" => config.rbp_delevel_check = parse_bool(key)?,
                "gingerbread_check" => config.gingerbread_check = parse_bool(key)?,
                "snow_machine_check" => config.snow_machine_check = parse_bool(key)?,
                "candles_check" => config.candles_check = parse_bool(key)?,
                "samovar_check" => config.samovar_check = parse_bool(key)?,
                "lid_art_check" => config.lid_art_check = parse_bool(key)?,
                "gummy_beacon_check" => config.gummy_beacon_check = parse_bool(key)?,
                "normal_mm_check" => config.normal_memory_match_check = parse_bool(key)?,
                "mega_mm_check" => config.mega_memory_match_check = parse_bool(key)?,
                "extreme_mm_check" => config.extreme_memory_match_check = parse_bool(key)?,
                "night_mm_check" => config.night_memory_match_check = parse_bool(key)?,
                "winter_mm_check" => config.winter_memory_match_check = parse_bool(key)?,
                "memory_match_interrupt_check" => {
                    config.memory_match_interrupt_check = parse_bool(key)?
                }
                "bugrun_interrupt_check" => config.bugrun_interrupt_check = parse_bool(key)?,
                "bugrun_ladybugs_check" => config.bugrun_ladybugs_check = parse_bool(key)?,
                "bugrun_ladybugs_loot" => config.bugrun_ladybugs_loot = parse_bool(key)?,
                "bugrun_rhino_check" => config.bugrun_rhino_beetles_check = parse_bool(key)?,
                "bugrun_rhino_loot" => config.bugrun_rhino_beetles_loot = parse_bool(key)?,
                "bugrun_spider_check" => config.bugrun_spider_check = parse_bool(key)?,
                "bugrun_spider_loot" => config.bugrun_spider_loot = parse_bool(key)?,
                "bugrun_mantis_check" => config.bugrun_mantis_check = parse_bool(key)?,
                "bugrun_mantis_loot" => config.bugrun_mantis_loot = parse_bool(key)?,
                "bugrun_scorpions_check" => config.bugrun_scorpions_check = parse_bool(key)?,
                "bugrun_scorpions_loot" => config.bugrun_scorpions_loot = parse_bool(key)?,
                "bugrun_werewolf_check" => config.bugrun_werewolf_check = parse_bool(key)?,
                "bugrun_werewolf_loot" => config.bugrun_werewolf_loot = parse_bool(key)?,
                "tunnel_bear_check" => config.tunnel_bear_check = parse_bool(key)?,
                "tunnel_bear_baby_check" => config.tunnel_bear_baby_check = parse_bool(key)?,
                "king_beetle_check" => config.king_beetle_check = parse_bool(key)?,
                "king_beetle_baby_check" => config.king_beetle_baby_check = parse_bool(key)?,
                "stump_snail_check" => config.stump_snail_check = parse_bool(key)?,
                "commando_check" => config.commando_check = parse_bool(key)?,
                "coco_crab_check" => config.coco_crab_check = parse_bool(key)?,
                "stinger_check" => config.stinger_check = parse_bool(key)?,
                "stinger_pepper_check" => config.stinger_pepper_check = parse_bool(key)?,
                "stinger_mountain_top_check" => {
                    config.stinger_mountain_top_check = parse_bool(key)?
                }
                "stinger_rose_check" => config.stinger_rose_check = parse_bool(key)?,
                "stinger_cactus_check" => config.stinger_cactus_check = parse_bool(key)?,
                "stinger_spider_check" => config.stinger_spider_check = parse_bool(key)?,
                "stinger_clover_check" => config.stinger_clover_check = parse_bool(key)?,
                "stinger_daily_bonus_check" => config.stinger_daily_bonus_check = parse_bool(key)?,
                "pmondo_guid" => config.pmondo_guid = parse_bool(key)?,
                "mondo_action" => {
                    config.mondo_action = MondoAction::parse(value)
                        .ok_or_else(|| anyhow!("unknown mondo action: {value}"))?;
                }
                "mondo_loot_direction" => {
                    config.mondo_loot_direction = MondoLootDirection::parse(value)
                        .ok_or_else(|| anyhow!("unknown mondo loot direction: {value}"))?;
                }
                "ant_pass_action" => {
                    config.ant_pass_action = AntPassAction::parse(value)
                        .ok_or_else(|| anyhow!("unknown ant pass action: {value}"))?;
                }
                "snail_time" => {
                    config.snail_time = BossTime::parse(value)
                        .ok_or_else(|| anyhow!("unknown snail time: {value}"))?;
                }
                "chick_time" => {
                    config.chick_time = BossTime::parse(value)
                        .ok_or_else(|| anyhow!("unknown chick time: {value}"))?;
                }
                "last_clock" => config.last_clock = parse_i64(key)?,
                "last_mondo_buff" => config.last_mondo_buff = parse_i64(key)?,
                "last_ant_pass" => config.last_ant_pass = parse_i64(key)?,
                "last_robo_pass" => config.last_robo_pass = parse_i64(key)?,
                "last_honeystorm" => config.last_honeystorm = parse_i64(key)?,
                "last_honey_lb" => config.last_honey_lb = parse_i64(key)?,
                "last_honey_dis" => config.last_honey_dis = parse_i64(key)?,
                "last_treat_dis" => config.last_treat_dis = parse_i64(key)?,
                "last_blueberry_dis" => config.last_blueberry_dis = parse_i64(key)?,
                "last_strawberry_dis" => config.last_strawberry_dis = parse_i64(key)?,
                "last_royal_jelly_dis" => config.last_royal_jelly_dis = parse_i64(key)?,
                "last_glue_dis" => config.last_glue_dis = parse_i64(key)?,
                "last_stockings" => config.last_stockings = parse_i64(key)?,
                "last_wreath" => config.last_wreath = parse_i64(key)?,
                "last_feast" => config.last_feast = parse_i64(key)?,
                "last_rbp_delevel" => config.last_rbp_delevel = parse_i64(key)?,
                "last_gingerbread" => config.last_gingerbread = parse_i64(key)?,
                "last_snow_machine" => config.last_snow_machine = parse_i64(key)?,
                "last_candles" => config.last_candles = parse_i64(key)?,
                "last_samovar" => config.last_samovar = parse_i64(key)?,
                "last_lid_art" => config.last_lid_art = parse_i64(key)?,
                "last_gummy_beacon" => config.last_gummy_beacon = parse_i64(key)?,
                "last_normal_mm" => config.last_normal_memory_match = parse_i64(key)?,
                "last_mega_mm" => config.last_mega_memory_match = parse_i64(key)?,
                "last_extreme_mm" => config.last_extreme_memory_match = parse_i64(key)?,
                "last_night_mm" => config.last_night_memory_match = parse_i64(key)?,
                "last_winter_mm" => config.last_winter_memory_match = parse_i64(key)?,
                "last_bugrun_ladybugs" => config.last_bugrun_ladybugs = parse_i64(key)?,
                "last_bugrun_rhino" => config.last_bugrun_rhino_beetles = parse_i64(key)?,
                "last_bugrun_spider" => config.last_bugrun_spider = parse_i64(key)?,
                "last_bugrun_mantis" => config.last_bugrun_mantis = parse_i64(key)?,
                "last_bugrun_scorpions" => config.last_bugrun_scorpions = parse_i64(key)?,
                "last_bugrun_werewolf" => config.last_bugrun_werewolf = parse_i64(key)?,
                "last_tunnel_bear" => config.last_tunnel_bear = parse_i64(key)?,
                "last_king_beetle" => config.last_king_beetle = parse_i64(key)?,
                "last_stump_snail" => config.last_stump_snail = parse_i64(key)?,
                "last_commando" => config.last_commando = parse_i64(key)?,
                "last_coco_crab" => config.last_coco_crab = parse_i64(key)?,
                "vb_last_killed" => config.vb_last_killed = parse_i64(key)?,
                "mondo_secs" => config.mondo_secs = parse_u32(key)?.clamp(1, 999),
                "ant_pass_num" => config.ant_pass_num = parse_u32(key)?.min(10),
                "robo_pass_num" => config.robo_pass_num = parse_u32(key)?.min(10),
                "monster_respawn_time" => config.monster_respawn_time = parse_u32(key)?.min(40),
                "king_beetle_amulet_mode" => {
                    config.king_beetle_amulet_mode = if parse_u32(key)? == 1 { 1 } else { 3 };
                }
                "shell_amulet_mode" => {
                    config.shell_amulet_mode = if parse_u32(key)? == 1 { 1 } else { 3 };
                }
                "chick_level" => config.chick_level = parse_u32(key)?.clamp(3, 25),
                "input_snail_health" => {
                    config.input_snail_health = value
                        .parse::<f64>()
                        .map_err(|error| anyhow!("invalid input_snail_health: {error}"))?
                        .clamp(0.0, 100.0);
                }
                "input_chick_health" => {
                    config.input_chick_health = value
                        .parse::<f64>()
                        .map_err(|error| anyhow!("invalid input_chick_health: {error}"))?
                        .clamp(0.0, 100.0);
                }
                "match_ignores" => config.match_ignores = MatchIgnores::decode(value)?,
                other => return Err(anyhow!("unknown collect setting: {other}")),
            }
        }
        Ok(config)
    }

    /// Copy helper-owned timeline/counter fields into a GUI config before save.
    pub fn copy_counters_from(&mut self, other: &Self) {
        self.last_clock = other.last_clock;
        self.last_mondo_buff = other.last_mondo_buff;
        self.last_ant_pass = other.last_ant_pass;
        self.ant_pass_num = other.ant_pass_num;
        self.last_robo_pass = other.last_robo_pass;
        self.robo_pass_num = other.robo_pass_num;
        self.last_honeystorm = other.last_honeystorm;
        self.last_honey_lb = other.last_honey_lb;
        self.last_honey_dis = other.last_honey_dis;
        self.last_treat_dis = other.last_treat_dis;
        self.last_blueberry_dis = other.last_blueberry_dis;
        self.last_strawberry_dis = other.last_strawberry_dis;
        self.last_royal_jelly_dis = other.last_royal_jelly_dis;
        self.last_glue_dis = other.last_glue_dis;
        self.last_stockings = other.last_stockings;
        self.last_wreath = other.last_wreath;
        self.last_feast = other.last_feast;
        self.last_rbp_delevel = other.last_rbp_delevel;
        self.last_gingerbread = other.last_gingerbread;
        self.last_snow_machine = other.last_snow_machine;
        self.last_candles = other.last_candles;
        self.last_samovar = other.last_samovar;
        self.last_lid_art = other.last_lid_art;
        self.last_gummy_beacon = other.last_gummy_beacon;
        self.last_normal_memory_match = other.last_normal_memory_match;
        self.last_mega_memory_match = other.last_mega_memory_match;
        self.last_extreme_memory_match = other.last_extreme_memory_match;
        self.last_night_memory_match = other.last_night_memory_match;
        self.last_winter_memory_match = other.last_winter_memory_match;
        self.last_bugrun_ladybugs = other.last_bugrun_ladybugs;
        self.last_bugrun_rhino_beetles = other.last_bugrun_rhino_beetles;
        self.last_bugrun_spider = other.last_bugrun_spider;
        self.last_bugrun_mantis = other.last_bugrun_mantis;
        self.last_bugrun_scorpions = other.last_bugrun_scorpions;
        self.last_bugrun_werewolf = other.last_bugrun_werewolf;
        self.last_tunnel_bear = other.last_tunnel_bear;
        self.last_king_beetle = other.last_king_beetle;
        self.last_stump_snail = other.last_stump_snail;
        self.last_commando = other.last_commando;
        self.last_coco_crab = other.last_coco_crab;
        self.vb_last_killed = other.vb_last_killed;
    }

    /// Copy helper runtime fields including health estimates written by the
    /// boss time estimation routines.
    pub fn copy_runtime_from(&mut self, other: &Self) {
        self.copy_counters_from(other);
        self.input_snail_health = other.input_snail_health;
        self.input_chick_health = other.input_chick_health;
    }

    pub fn memory_match_due(&self, game: MemoryMatchGame, now: i64) -> bool {
        let (enabled, last) = match game {
            MemoryMatchGame::Normal => (
                self.normal_memory_match_check,
                self.last_normal_memory_match,
            ),
            MemoryMatchGame::Mega => (self.mega_memory_match_check, self.last_mega_memory_match),
            MemoryMatchGame::Extreme => (
                self.extreme_memory_match_check,
                self.last_extreme_memory_match,
            ),
            MemoryMatchGame::Night => (self.night_memory_match_check, self.last_night_memory_match),
            MemoryMatchGame::Winter => (
                self.winter_memory_match_check,
                self.last_winter_memory_match,
            ),
        };
        enabled && now.saturating_sub(last) > game.cooldown()
    }

    pub fn set_memory_match_last(&mut self, game: MemoryMatchGame, now: i64) {
        match game {
            MemoryMatchGame::Normal => self.last_normal_memory_match = now,
            MemoryMatchGame::Mega => self.last_mega_memory_match = now,
            MemoryMatchGame::Extreme => self.last_extreme_memory_match = now,
            MemoryMatchGame::Night => self.last_night_memory_match = now,
            MemoryMatchGame::Winter => self.last_winter_memory_match = now,
        }
    }

    fn respawn_multiplier(&self) -> f64 {
        1.0 - f64::from(self.monster_respawn_time.min(40)) * 0.01
    }

    pub fn bugrun_cooldown(&self, base: i64) -> i64 {
        (base as f64 * self.respawn_multiplier()).floor() as i64
    }

    pub fn boss_cooldown(&self, base: i64) -> i64 {
        (base as f64 * self.respawn_multiplier()).floor() as i64
    }

    pub fn mondo_interrupt(&self, now: i64, gather_boost_interrupt: bool, last_guid: i64) -> bool {
        if !self.mondo_buff_check {
            return false;
        }
        let utc_min = utc_minute(now);
        let elapsed = now.saturating_sub(self.last_mondo_buff) > 960;
        (self.mondo_action == MondoAction::Kill && utc_min < 14 && elapsed)
            || (!gather_boost_interrupt
                && ((self.mondo_action == MondoAction::Buff && utc_min < 14 && elapsed)
                    || (utc_min < 12
                        && now.saturating_sub(last_guid) < 60
                        && self.pmondo_guid
                        && self.mondo_action == MondoAction::Guid)
                    || (utc_min <= 8
                        && elapsed
                        && self.pmondo_guid
                        && self.mondo_action == MondoAction::Tag)))
    }

    pub fn beesmas_interrupt(&self, now: i64) -> bool {
        self.beesmas_active
            && self.beesmas_gather_interrupt_check
            && ((self.stockings_check && now.saturating_sub(self.last_stockings) > 3_600)
                || (self.feast_check && now.saturating_sub(self.last_feast) > 5_400)
                || (self.rbp_delevel_check && now.saturating_sub(self.last_rbp_delevel) > 10_800)
                || (self.gingerbread_check && now.saturating_sub(self.last_gingerbread) > 7_200)
                || (self.snow_machine_check && now.saturating_sub(self.last_snow_machine) > 7_200)
                || (self.candles_check && now.saturating_sub(self.last_candles) > 14_400)
                || (self.samovar_check && now.saturating_sub(self.last_samovar) > 21_600)
                || (self.lid_art_check && now.saturating_sub(self.last_lid_art) > 28_800)
                || (self.gummy_beacon_check && now.saturating_sub(self.last_gummy_beacon) > 28_800)
                || (self.winter_memory_match_check
                    && now.saturating_sub(self.last_winter_memory_match) > 14_400))
    }

    pub fn bugrun_interrupt(&self, now: i64) -> bool {
        if !self.bugrun_interrupt_check {
            return false;
        }
        (self.bugrun_ladybugs_check
            && now.saturating_sub(self.last_bugrun_ladybugs) > self.bugrun_cooldown(330))
            || (self.bugrun_rhino_beetles_check
                && now.saturating_sub(self.last_bugrun_rhino_beetles) > self.bugrun_cooldown(330))
            || (self.bugrun_spider_check
                && now.saturating_sub(self.last_bugrun_spider) > self.bugrun_cooldown(1_830))
            || (self.bugrun_mantis_check
                && now.saturating_sub(self.last_bugrun_mantis) > self.bugrun_cooldown(1_230))
            || (self.bugrun_scorpions_check
                && now.saturating_sub(self.last_bugrun_scorpions) > self.bugrun_cooldown(1_230))
            || (self.bugrun_werewolf_check
                && now.saturating_sub(self.last_bugrun_werewolf) > self.bugrun_cooldown(3_600))
    }

    pub fn memory_match_interrupt(&self, now: i64) -> bool {
        self.memory_match_interrupt_check
            && ((self.normal_memory_match_check
                && now.saturating_sub(self.last_normal_memory_match) > 7_200)
                || (self.mega_memory_match_check
                    && now.saturating_sub(self.last_mega_memory_match) > 14_400)
                || (self.extreme_memory_match_check
                    && now.saturating_sub(self.last_extreme_memory_match) > 28_800)
                || (self.beesmas_active
                    && self.winter_memory_match_check
                    && now.saturating_sub(self.last_winter_memory_match) > 14_400))
    }

    pub fn night_interrupt(&self, check_night: bool, now: i64, vb_start: i64) -> bool {
        check_night
            && ((self.night_memory_match_check
                && now.saturating_sub(self.last_night_memory_match) > 28_800)
                || !(!self.stinger_check
                    || (self.stinger_daily_bonus_check
                        && vb_start.saturating_sub(self.vb_last_killed) < 79_200)))
    }

    pub fn memory_match_ignored(&self, item_index: usize, game: Option<MemoryMatchGame>) -> bool {
        let value = self.match_ignores.get(item_index);
        match game {
            Some(game) => value & game.bit() != 0,
            None => {
                let info = MEMORY_MATCH_ITEMS[item_index.min(36)];
                value == info.games
            }
        }
    }
}

/// Current UTC minute of the hour (0..=59).
pub fn utc_minute(now: i64) -> i64 {
    (now.rem_euclid(SECONDS_PER_DAY) % 3_600) / 60
}

/// Current UTC hour (0..=23).
pub fn utc_hour(now: i64) -> i64 {
    now.rem_euclid(SECONDS_PER_DAY) / 3_600
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_natro_collect_section() {
        let cfg = CollectConfig::default();
        assert!(cfg.clock_check);
        assert_eq!(cfg.last_clock, 1);
        assert!(!cfg.mondo_buff_check);
        assert_eq!(cfg.mondo_action, MondoAction::Buff);
        assert_eq!(cfg.mondo_loot_direction, MondoLootDirection::Random);
        assert_eq!(cfg.mondo_secs, 120);
        assert_eq!(cfg.ant_pass_action, AntPassAction::Pass);
        assert_eq!(cfg.ant_pass_num, 2);
        assert_eq!(cfg.robo_pass_num, 1);
        assert_eq!(cfg.monster_respawn_time, 0);
        assert_eq!(cfg.input_snail_health, 100.0);
        assert_eq!(cfg.snail_time, BossTime::Mins15);
        assert_eq!(cfg.input_chick_health, 100.0);
        assert_eq!(cfg.chick_level, 10);
        assert_eq!(cfg.chick_time, BossTime::Mins15);
        assert_eq!(cfg.king_beetle_amulet_mode, 1);
        assert_eq!(cfg.shell_amulet_mode, 1);
        assert!(cfg.stinger_pepper_check);
        assert!(!cfg.stinger_check);
    }

    #[test]
    fn collect_round_trips_and_preserves_runtime_merge() {
        let mut original = CollectConfig::default();
        original.clock_check = false;
        original.mondo_buff_check = true;
        original.mondo_action = MondoAction::Kill;
        original.mondo_loot_direction = MondoLootDirection::Left;
        original.mondo_secs = 90;
        original.ant_pass_check = true;
        original.ant_pass_buy_check = true;
        original.ant_pass_action = AntPassAction::Challenge;
        original.ant_pass_num = 7;
        original.last_ant_pass = 1234;
        original.robo_pass_check = true;
        original.robo_pass_num = 4;
        original.beesmas_active = true;
        original.stockings_check = true;
        original.normal_memory_match_check = true;
        original.match_ignores.set(0, 31);
        original.match_ignores.set(36, 25);
        original.monster_respawn_time = 27;
        original.bugrun_interrupt_check = true;
        original.bugrun_spider_check = true;
        original.bugrun_spider_loot = true;
        original.tunnel_bear_check = true;
        original.tunnel_bear_baby_check = true;
        original.king_beetle_amulet_mode = 3;
        original.snail_time = BossTime::Kill;
        original.chick_level = 19;
        original.chick_time = BossTime::Mins5;
        original.input_snail_health = 42.5;
        original.input_chick_health = 12.25;
        original.stinger_check = true;
        original.stinger_daily_bonus_check = true;
        original.vb_last_killed = 1_700_000_000;
        let encoded = original.encode();
        assert_eq!(CollectConfig::decode(&encoded).unwrap(), original);

        let mut runtime = CollectConfig::default();
        runtime.clock_check = true;
        runtime.last_clock = 999;
        runtime.ant_pass_num = 10;
        runtime.input_snail_health = 55.0;
        original.copy_counters_from(&runtime);
        assert_eq!(original.last_clock, 999);
        assert_eq!(original.ant_pass_num, 10);
        assert_eq!(original.input_snail_health, 42.5);
        original.copy_runtime_from(&runtime);
        assert_eq!(original.input_snail_health, 55.0);
        assert!(!original.clock_check);
        assert!(CollectConfig::decode("v=1;clock_check=maybe").is_err());
        assert!(CollectConfig::decode("v=2").is_err());
    }

    #[test]
    fn timers_and_interrupts_match_natro_formulas() {
        let mut cfg = CollectConfig::default();
        let now = 1_700_000_000;
        assert_eq!(utc_minute(now), (now.rem_euclid(86_400) % 3_600) / 60);
        assert_eq!(utc_hour(now), now.rem_euclid(86_400) / 3_600);
        cfg.mondo_buff_check = true;
        cfg.mondo_action = MondoAction::Buff;
        cfg.last_mondo_buff = now - 961;
        let utc = utc_minute(now);
        assert_eq!(cfg.mondo_interrupt(now, false, 1), utc < 14);
        assert!(!cfg.mondo_interrupt(now, true, 1));
        cfg.mondo_action = MondoAction::Kill;
        assert_eq!(cfg.mondo_interrupt(now, true, 1), utc < 14);

        cfg.monster_respawn_time = 20;
        assert_eq!(cfg.bugrun_cooldown(330), 264);
        assert_eq!(cfg.boss_cooldown(86_400), 69_120);

        cfg.stinger_check = true;
        cfg.stinger_daily_bonus_check = true;
        cfg.vb_last_killed = now - 79_100;
        assert!(!cfg.night_interrupt(true, now, now));
        cfg.vb_last_killed = now - 79_300;
        assert!(cfg.night_interrupt(true, now, now));

        assert_eq!(BossTime::Mins5.cycle(true), BossTime::Mins10);
        assert_eq!(BossTime::Kill.cycle(true), BossTime::Mins5);
        assert_eq!(MemoryMatchGame::Extreme.cooldown(), 28_800);
        assert_eq!(commando_chick_health(10), 150_000);
    }
}
