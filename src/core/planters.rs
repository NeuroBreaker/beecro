//! Natro Macro planter data, settings and timer state.
//!
//! The tables and formulas mirror `submacros/natro_macro.ahk` (Planter tab,
//! `ba_planter`, `ba_SavePlacedPlanter`, `mp_Planter` and the planter timer
//! panel). Runtime input/screen work lives in `gather.rs`; this module stays
//! pure so the selection, estimate and persistence logic can be unit-tested.

use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf};

use anyhow::{Context, Result, anyhow};

use super::route::FieldKind;

/// Natro's sentinel for an empty timer slot (`2147483647`).
pub const NO_PLANTER_TIME: i64 = 2_147_483_647;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlanterMode {
    #[default]
    Off,
    Manual,
    Automatic,
}

impl PlanterMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Manual, Self::Automatic];

    pub fn as_u8(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Manual => 1,
            Self::Automatic => 2,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "0" | "off" | "disabled" | "none" => Some(Self::Off),
            "1" | "manual" => Some(Self::Manual),
            "2" | "auto" | "automatic" => Some(Self::Automatic),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Manual => "Manual",
            Self::Automatic => "Automatic",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlanterKind {
    Plastic,
    Candy,
    BlueClay,
    RedClay,
    Tacky,
    Pesticide,
    HeatTreated,
    Hydroponic,
    Petal,
    PlanterOfPlenty,
    Paper,
    Ticket,
}

impl PlanterKind {
    /// Natro `planternames` order.
    pub const ALL: [Self; 12] = [
        Self::Plastic,
        Self::Candy,
        Self::BlueClay,
        Self::RedClay,
        Self::Tacky,
        Self::Pesticide,
        Self::HeatTreated,
        Self::Hydroponic,
        Self::Petal,
        Self::PlanterOfPlenty,
        Self::Paper,
        Self::Ticket,
    ];

    /// Compact/Natro state name, also used as the inventory image name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plastic => "PlasticPlanter",
            Self::Candy => "CandyPlanter",
            Self::BlueClay => "BlueClayPlanter",
            Self::RedClay => "RedClayPlanter",
            Self::Tacky => "TackyPlanter",
            Self::Pesticide => "PesticidePlanter",
            Self::HeatTreated => "HeatTreatedPlanter",
            Self::Hydroponic => "HydroponicPlanter",
            Self::Petal => "PetalPlanter",
            Self::PlanterOfPlenty => "PlanterOfPlenty",
            Self::Paper => "PaperPlanter",
            Self::Ticket => "TicketPlanter",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Plastic => "Plastic",
            Self::Candy => "Candy",
            Self::BlueClay => "Blue Clay",
            Self::RedClay => "Red Clay",
            Self::Tacky => "Tacky",
            Self::Pesticide => "Pesticide",
            Self::HeatTreated => "Heat-Treated",
            Self::Hydroponic => "Hydroponic",
            Self::Petal => "Petal",
            Self::PlanterOfPlenty => "Planter of Plenty",
            Self::Paper => "Paper",
            Self::Ticket => "Ticket",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let compact = value.replace([' ', '-'], "");
        Self::ALL.into_iter().find(|kind| {
            let name = kind.as_str().to_ascii_lowercase();
            let label = kind.label().replace([' ', '-'], "").to_ascii_lowercase();
            compact.eq_ignore_ascii_case(&name)
                || compact.eq_ignore_ascii_case(&label)
                || format!("{compact}Planter").eq_ignore_ascii_case(&name)
        })
    }

    pub fn image_name(self) -> &'static str {
        match self {
            Self::PlanterOfPlenty => "PlanterOfPlenty.png",
            Self::Plastic => "PlasticPlanter.png",
            Self::Candy => "CandyPlanter.png",
            Self::BlueClay => "BlueClayPlanter.png",
            Self::RedClay => "RedClayPlanter.png",
            Self::Tacky => "TackyPlanter.png",
            Self::Pesticide => "PesticidePlanter.png",
            Self::HeatTreated => "HeatTreatedPlanter.png",
            Self::Hydroponic => "HydroponicPlanter.png",
            Self::Petal => "PetalPlanter.png",
            Self::Paper => "PaperPlanter.png",
            Self::Ticket => "TicketPlanter.png",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Nectar {
    Comforting,
    Refreshing,
    Satisfying,
    Motivating,
    Invigorating,
}

impl Nectar {
    /// Natro `nectarnames` order.
    pub const ALL: [Self; 5] = [
        Self::Comforting,
        Self::Refreshing,
        Self::Satisfying,
        Self::Motivating,
        Self::Invigorating,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Comforting => "Comforting",
            Self::Refreshing => "Refreshing",
            Self::Satisfying => "Satisfying",
            Self::Motivating => "Motivating",
            Self::Invigorating => "Invigorating",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|nectar| nectar.as_str().eq_ignore_ascii_case(value))
    }

    /// Natro `*Fields` lists, in their original order.
    pub fn fields(self) -> &'static [FieldKind] {
        match self {
            Self::Comforting => &[FieldKind::Dandelion, FieldKind::Bamboo, FieldKind::PineTree],
            Self::Refreshing => &[
                FieldKind::Coconut,
                FieldKind::Strawberry,
                FieldKind::BlueFlower,
            ],
            Self::Satisfying => &[
                FieldKind::Pineapple,
                FieldKind::Sunflower,
                FieldKind::Pumpkin,
            ],
            Self::Motivating => &[
                FieldKind::Stump,
                FieldKind::Spider,
                FieldKind::Mushroom,
                FieldKind::Rose,
            ],
            Self::Invigorating => &[
                FieldKind::Pepper,
                FieldKind::MountainTop,
                FieldKind::Clover,
                FieldKind::Cactus,
            ],
        }
    }

    pub fn for_field(field: FieldKind) -> Self {
        Self::ALL
            .into_iter()
            .find(|nectar| nectar.fields().contains(&field))
            .expect("every field produces a nectar")
    }

    /// RGB color used by Natro `ba_GetNectarPercent`.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Comforting => [0x7e, 0x9e, 0xb3],
            Self::Motivating => [0x93, 0x7d, 0xb3],
            Self::Satisfying => [0xb3, 0x98, 0xa7],
            Self::Refreshing => [0x78, 0xb3, 0x75],
            Self::Invigorating => [0xb3, 0x59, 0x51],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanterStats {
    /// Nectar bonus multiplier (`planter[2]`).
    pub nectar_bonus: f64,
    /// Growth speed multiplier (`planter[3]`).
    pub speed_bonus: f64,
    /// Hours to finish growth (`planter[4]`).
    pub hours: f64,
}

const fn stats(nectar_bonus: f64, speed_bonus: f64, hours: f64) -> PlanterStats {
    PlanterStats {
        nectar_bonus,
        speed_bonus,
        hours,
    }
}

type PlanterRow = (PlanterKind, PlanterStats);

macro_rules! table {
    ($($planter:ident => ($nb:expr, $sb:expr, $hours:expr)),* $(,)?) => {{
        static TABLE: [PlanterRow; 12] = [$( (PlanterKind::$planter, stats($nb, $sb, $hours)) ),*];
        &TABLE
    }};
}

/// Per-field planter table from Natro Macro, ordered best to worst.
pub fn planter_table(field: FieldKind) -> &'static [PlanterRow] {
    match field {
        FieldKind::Bamboo => table![
            Hydroponic => (1.4, 1.375, 8.73),
            Petal => (1.5, 1.125, 12.45),
            Pesticide => (1.0, 1.6, 6.25),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            BlueClay => (1.2, 1.1875, 5.06),
            Tacky => (1.25, 1.0, 8.0),
            Plastic => (1.0, 1.0, 2.0),
            Candy => (1.0, 1.0, 4.0),
            RedClay => (1.0, 1.0, 6.0),
            HeatTreated => (1.0, 1.0, 12.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::BlueFlower => table![
            Hydroponic => (1.4, 1.345, 8.93),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            Tacky => (1.0, 1.5, 5.34),
            BlueClay => (1.2, 1.1725, 5.12),
            Petal => (1.0, 1.155, 12.13),
            Plastic => (1.0, 1.0, 2.0),
            Candy => (1.0, 1.0, 4.0),
            RedClay => (1.0, 1.0, 6.0),
            Pesticide => (1.0, 1.0, 10.0),
            HeatTreated => (1.0, 1.0, 12.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Cactus => table![
            HeatTreated => (1.4, 1.215, 9.88),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            RedClay => (1.2, 1.1075, 5.42),
            Hydroponic => (1.0, 1.25, 9.6),
            BlueClay => (1.0, 1.125, 5.34),
            Petal => (1.0, 1.035, 13.53),
            Plastic => (1.0, 1.0, 2.0),
            Candy => (1.0, 1.0, 4.0),
            Tacky => (1.0, 1.0, 8.0),
            Pesticide => (1.0, 1.0, 10.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Clover => table![
            HeatTreated => (1.4, 1.17, 10.26),
            Tacky => (1.0, 1.5, 5.34),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            RedClay => (1.2, 1.085, 5.53),
            Hydroponic => (1.0, 1.17, 10.57),
            Petal => (1.0, 1.16, 12.07),
            BlueClay => (1.0, 1.085, 5.53),
            Plastic => (1.0, 1.0, 2.0),
            Candy => (1.0, 1.0, 4.0),
            Pesticide => (1.0, 1.0, 10.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Coconut => table![
            PlanterOfPlenty => (1.5, 1.5, 10.67),
            Candy => (1.0, 1.5, 2.67),
            Petal => (1.0, 1.447, 9.68),
            Hydroponic => (1.4, 1.023, 11.74),
            BlueClay => (1.2, 1.0115, 5.94),
            HeatTreated => (1.0, 1.03, 11.66),
            RedClay => (1.0, 1.015, 5.92),
            Plastic => (1.0, 1.0, 2.0),
            Tacky => (1.0, 1.0, 8.0),
            Pesticide => (1.0, 1.0, 10.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Dandelion => table![
            Petal => (1.5, 1.4235, 9.84),
            Tacky => (1.25, 1.5, 5.33),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            Hydroponic => (1.4, 1.0485, 11.45),
            BlueClay => (1.2, 1.02425, 5.86),
            HeatTreated => (1.0, 1.028, 11.68),
            RedClay => (1.0, 1.014, 5.92),
            Plastic => (1.0, 1.0, 2.0),
            Candy => (1.0, 1.0, 4.0),
            Pesticide => (1.0, 1.0, 10.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::MountainTop => table![
            PlanterOfPlenty => (1.5, 1.5, 10.67),
            HeatTreated => (1.4, 1.25, 9.6),
            RedClay => (1.2, 1.125, 5.34),
            Hydroponic => (1.0, 1.25, 9.6),
            BlueClay => (1.0, 1.125, 5.34),
            Plastic => (1.0, 1.0, 2.0),
            Candy => (1.0, 1.0, 4.0),
            Tacky => (1.0, 1.0, 8.0),
            Pesticide => (1.0, 1.0, 10.0),
            Petal => (1.0, 1.0, 14.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Mushroom => table![
            HeatTreated => (1.4, 1.3425, 8.94),
            Tacky => (1.0, 1.5, 5.34),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            Pesticide => (1.3, 1.0, 10.0),
            Candy => (1.2, 1.0, 4.0),
            RedClay => (1.0, 1.17125, 5.12),
            Petal => (1.0, 1.1575, 12.1),
            Plastic => (1.0, 1.0, 2.0),
            BlueClay => (1.0, 1.0, 6.0),
            Hydroponic => (1.0, 1.0, 12.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Pepper => table![
            PlanterOfPlenty => (1.5, 1.5, 10.67),
            HeatTreated => (1.4, 1.46, 8.22),
            RedClay => (1.2, 1.23, 4.88),
            Petal => (1.0, 1.04, 13.47),
            Plastic => (1.0, 1.0, 2.0),
            Candy => (1.0, 1.0, 4.0),
            BlueClay => (1.0, 1.0, 6.0),
            Tacky => (1.0, 1.0, 8.0),
            Pesticide => (1.0, 1.0, 10.0),
            Hydroponic => (1.0, 1.0, 12.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::PineTree => table![
            Hydroponic => (1.4, 1.42, 8.46),
            Petal => (1.5, 1.08, 12.97),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            BlueClay => (1.2, 1.21, 4.96),
            Tacky => (1.25, 1.0, 8.0),
            Plastic => (1.0, 1.0, 2.0),
            Candy => (1.0, 1.0, 4.0),
            RedClay => (1.0, 1.0, 6.0),
            Pesticide => (1.0, 1.0, 10.0),
            HeatTreated => (1.0, 1.0, 12.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Pineapple => table![
            Petal => (1.5, 1.445, 9.69),
            Candy => (1.0, 1.5, 2.67),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            Pesticide => (1.3, 1.0, 10.0),
            Tacky => (1.25, 1.0, 8.0),
            RedClay => (1.2, 1.015, 5.92),
            HeatTreated => (1.0, 1.03, 11.66),
            Hydroponic => (1.0, 1.025, 11.71),
            BlueClay => (1.0, 1.0125, 5.93),
            Plastic => (1.0, 1.0, 2.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Pumpkin => table![
            Petal => (1.5, 1.285, 10.9),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            Pesticide => (1.3, 1.0, 10.0),
            RedClay => (1.2, 1.055, 5.69),
            Tacky => (1.25, 1.0, 8.0),
            HeatTreated => (1.0, 1.11, 10.82),
            Hydroponic => (1.0, 1.105, 10.86),
            BlueClay => (1.0, 1.0525, 5.71),
            Plastic => (1.0, 1.0, 2.0),
            Candy => (1.0, 1.0, 4.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Rose => table![
            HeatTreated => (1.4, 1.41, 8.52),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            Pesticide => (1.3, 1.0, 10.0),
            RedClay => (1.0, 1.205, 4.98),
            Candy => (1.2, 1.0, 4.0),
            Petal => (1.0, 1.09, 12.85),
            Plastic => (1.0, 1.0, 2.0),
            BlueClay => (1.0, 1.0, 6.0),
            Tacky => (1.0, 1.0, 8.0),
            Hydroponic => (1.0, 1.0, 12.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Spider => table![
            Pesticide => (1.3, 1.6, 6.25),
            Petal => (1.0, 1.5, 9.33),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            HeatTreated => (1.4, 1.0, 12.0),
            Candy => (1.2, 1.0, 4.0),
            Plastic => (1.0, 1.0, 2.0),
            BlueClay => (1.0, 1.0, 6.0),
            RedClay => (1.0, 1.0, 6.0),
            Tacky => (1.0, 1.0, 8.0),
            Hydroponic => (1.0, 1.0, 12.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Strawberry => table![
            Pesticide => (1.0, 1.6, 6.25),
            Candy => (1.0, 1.5, 2.67),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            Hydroponic => (1.4, 1.0, 12.0),
            HeatTreated => (1.0, 1.345, 8.93),
            BlueClay => (1.2, 1.0, 6.0),
            RedClay => (1.0, 1.1725, 5.12),
            Petal => (1.0, 1.155, 12.13),
            Plastic => (1.0, 1.0, 2.0),
            Tacky => (1.0, 1.0, 8.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Stump => table![
            PlanterOfPlenty => (1.5, 1.5, 10.67),
            HeatTreated => (1.4, 1.03, 11.65),
            Hydroponic => (1.0, 1.375, 8.73),
            Pesticide => (1.3, 1.0, 10.0),
            Candy => (1.2, 1.0, 4.0),
            BlueClay => (1.0, 1.1875, 5.06),
            Petal => (1.0, 1.095, 12.79),
            RedClay => (1.0, 1.015, 5.92),
            Plastic => (1.0, 1.0, 2.0),
            Tacky => (1.0, 1.0, 8.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
        FieldKind::Sunflower => table![
            Petal => (1.5, 1.3415, 10.44),
            Tacky => (1.25, 1.5, 5.34),
            PlanterOfPlenty => (1.5, 1.0, 16.0),
            Pesticide => (1.3, 1.0, 10.0),
            RedClay => (1.2, 1.04175, 5.76),
            HeatTreated => (1.0, 1.0835, 11.08),
            Hydroponic => (1.0, 1.075, 11.17),
            BlueClay => (1.0, 1.0375, 5.79),
            Plastic => (1.0, 1.0, 2.0),
            Candy => (1.0, 1.0, 4.0),
            Paper => (0.75, 1.0, 1.0),
            Ticket => (2.0, 1.0, 2.0),
        ],
    }
}

pub fn planter_stats(field: FieldKind, planter: PlanterKind) -> Option<PlanterStats> {
    planter_table(field)
        .iter()
        .find(|(kind, _)| *kind == planter)
        .map(|(_, stats)| *stats)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutoFull {
    #[default]
    Timed,
    Full,
}

impl AutoFull {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Timed => "Timed",
            Self::Full => "Full",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "" | "timed" => Some(Self::Timed),
            "full" => Some(Self::Full),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManualHarvestInterval {
    M30,
    H1,
    H2,
    H3,
    H4,
    H5,
    H6,
}

impl ManualHarvestInterval {
    pub const ALL: [Self; 7] = [
        Self::M30,
        Self::H1,
        Self::H2,
        Self::H3,
        Self::H4,
        Self::H5,
        Self::H6,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::M30 => "30 mins",
            Self::H1 => "1 hour",
            Self::H2 => "2 hours",
            Self::H3 => "3 hours",
            Self::H4 => "4 hours",
            Self::H5 => "5 hours",
            Self::H6 => "6 hours",
        }
    }

    pub fn hours(self) -> f64 {
        match self {
            Self::M30 => 0.5,
            Self::H1 => 1.0,
            Self::H2 => 2.0,
            Self::H3 => 3.0,
            Self::H4 => 4.0,
            Self::H5 => 5.0,
            Self::H6 => 6.0,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|interval| interval.as_str().eq_ignore_ascii_case(value))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManualCycle {
    pub planter: Option<PlanterKind>,
    pub field: Option<FieldKind>,
    pub glitter: bool,
    pub auto_full: AutoFull,
}

impl Default for ManualCycle {
    fn default() -> Self {
        Self {
            planter: None,
            field: None,
            glitter: false,
            auto_full: AutoFull::Timed,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ManualPlantersConfig {
    pub puff_mode_all: bool,
    pub gather_all: bool,
    pub puff_mode: [bool; 3],
    pub gather: [bool; 3],
    pub convert_full_bag: bool,
    pub gather_loot: bool,
    pub harvest_interval: ManualHarvestInterval,
    pub cycles: [[ManualCycle; 9]; 3],
}

impl Default for ManualPlantersConfig {
    fn default() -> Self {
        Self {
            puff_mode_all: false,
            gather_all: false,
            puff_mode: [false; 3],
            gather: [false; 3],
            convert_full_bag: false,
            gather_loot: true,
            harvest_interval: ManualHarvestInterval::H2,
            cycles: [[ManualCycle::default(); 9]; 3],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimerGuiConfig {
    pub transparency: u8,
    pub x: i32,
    pub y: i32,
    pub open: bool,
}

impl Default for TimerGuiConfig {
    fn default() -> Self {
        Self {
            transparency: 0,
            x: 150,
            y: 150,
            open: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanterConfig {
    pub mode: PlanterMode,
    pub max_allowed_planters: u32,
    pub priorities: [Option<Nectar>; 5],
    pub min_percent: [u32; 5],
    pub enabled_planters: [bool; 12],
    pub enabled_fields: [bool; 17],
    pub harvest_interval_hours: u32,
    pub automatic_harvest_interval: bool,
    pub harvest_full_grown: bool,
    pub goto_planter_field: bool,
    pub gather_field_sipping: bool,
    pub convert_full_bag_harvest: bool,
    pub gather_planter_loot: bool,
    pub manual: ManualPlantersConfig,
    pub timer: TimerGuiConfig,
}

impl Default for PlanterConfig {
    fn default() -> Self {
        let mut enabled_planters = [false; 12];
        for kind in [
            PlanterKind::Plastic,
            PlanterKind::Candy,
            PlanterKind::BlueClay,
            PlanterKind::RedClay,
            PlanterKind::Tacky,
            PlanterKind::Pesticide,
        ] {
            enabled_planters[planter_index(kind)] = true;
        }
        let mut enabled_fields = [false; 17];
        for field in [
            FieldKind::BlueFlower,
            FieldKind::Cactus,
            FieldKind::Clover,
            FieldKind::Dandelion,
            FieldKind::Pepper,
            FieldKind::PineTree,
            FieldKind::Pineapple,
            FieldKind::Rose,
            FieldKind::Spider,
            FieldKind::Strawberry,
            FieldKind::Sunflower,
        ] {
            enabled_fields[field_index(field)] = true;
        }
        Self {
            mode: PlanterMode::Off,
            max_allowed_planters: 3,
            priorities: [
                Some(Nectar::Comforting),
                Some(Nectar::Motivating),
                Some(Nectar::Satisfying),
                Some(Nectar::Refreshing),
                Some(Nectar::Invigorating),
            ],
            min_percent: [70, 80, 80, 80, 40],
            enabled_planters,
            enabled_fields,
            harvest_interval_hours: 2,
            automatic_harvest_interval: false,
            harvest_full_grown: false,
            goto_planter_field: false,
            gather_field_sipping: false,
            convert_full_bag_harvest: false,
            gather_planter_loot: true,
            manual: ManualPlantersConfig::default(),
            timer: TimerGuiConfig::default(),
        }
    }
}

pub fn planter_index(kind: PlanterKind) -> usize {
    PlanterKind::ALL
        .iter()
        .position(|candidate| *candidate == kind)
        .expect("planter is in ALL")
}

pub fn field_index(field: FieldKind) -> usize {
    FieldKind::ALL
        .iter()
        .position(|candidate| *candidate == field)
        .expect("field is in ALL")
}

impl PlanterConfig {
    pub fn min_percent_for(&self, nectar: Nectar) -> u32 {
        let mut min = 0;
        for (slot, priority) in self.priorities.iter().enumerate() {
            if *priority == Some(nectar) && min <= self.min_percent[slot] {
                min = self.min_percent[slot];
            }
        }
        min
    }

    pub fn enabled_planter_count(&self) -> usize {
        self.enabled_planters
            .iter()
            .filter(|enabled| **enabled)
            .count()
    }

    pub fn max_planters(&self) -> usize {
        (self.max_allowed_planters as usize).min(self.enabled_planter_count())
    }

    pub fn field_enabled(&self, field: FieldKind) -> bool {
        self.enabled_fields[field_index(field)]
    }

    pub fn planter_enabled(&self, planter: PlanterKind) -> bool {
        self.enabled_planters[planter_index(planter)]
    }

    /// Natro `ba_getNextPlanter`: first enabled planter in the field's table
    /// that is not already placed or marked missing.
    pub fn next_planter(
        &self,
        field: FieldKind,
        used: &[Option<PlanterKind>; 3],
        lost: &[PlanterKind],
    ) -> Option<PlanterKind> {
        planter_table(field)
            .iter()
            .map(|(kind, _)| *kind)
            .find(|kind| {
                self.planter_enabled(*kind) && !used.contains(&Some(*kind)) && !lost.contains(kind)
            })
    }

    /// Natro `ba_getLastField`: `(previous, next)` available field pair for a
    /// nectar, cycling through enabled fields that are not occupied.
    pub fn next_field_for_nectar(
        &self,
        nectar: Nectar,
        last: Option<FieldKind>,
        occupied: &[Option<FieldKind>; 3],
    ) -> (Option<FieldKind>, Option<FieldKind>) {
        let available: Vec<FieldKind> = nectar
            .fields()
            .iter()
            .copied()
            .filter(|field| self.field_enabled(*field) && !occupied.contains(&Some(*field)))
            .collect();
        let Some(first) = available.first().copied() else {
            return (last, None);
        };
        if let Some(last) = last
            && let Some(index) = available.iter().position(|field| *field == last)
        {
            let next = available[(index + 1) % available.len()];
            return (Some(last), Some(next));
        }
        let next = available.get(1).copied().unwrap_or(first);
        (Some(first), Some(next))
    }

    pub fn encode(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        parts.push(self.mode.as_u8().to_string());
        parts.push(self.max_allowed_planters.to_string());
        for priority in self.priorities {
            parts.push(
                priority
                    .map(|nectar| nectar.as_str().to_owned())
                    .unwrap_or_else(|| "None".to_owned()),
            );
        }
        parts.extend(self.min_percent.iter().map(u32::to_string));
        parts.push(
            self.enabled_planters
                .iter()
                .map(|enabled| if *enabled { '1' } else { '0' })
                .collect(),
        );
        parts.push(
            self.enabled_fields
                .iter()
                .map(|enabled| if *enabled { '1' } else { '0' })
                .collect(),
        );
        parts.push(self.harvest_interval_hours.to_string());
        for flag in [
            self.automatic_harvest_interval,
            self.harvest_full_grown,
            self.goto_planter_field,
            self.gather_field_sipping,
            self.convert_full_bag_harvest,
            self.gather_planter_loot,
            self.manual.puff_mode_all,
            self.manual.gather_all,
            self.manual.convert_full_bag,
            self.manual.gather_loot,
        ] {
            parts.push(if flag { "1" } else { "0" }.to_owned());
        }
        for flag in self
            .manual
            .puff_mode
            .iter()
            .chain(self.manual.gather.iter())
        {
            parts.push(if *flag { "1" } else { "0" }.to_owned());
        }
        parts.push(self.manual.harvest_interval.as_str().replace(' ', ""));
        for slot in &self.manual.cycles {
            for cycle in slot {
                parts.push(
                    cycle
                        .planter
                        .map(|planter| planter.as_str().to_owned())
                        .unwrap_or_else(|| "None".to_owned()),
                );
                parts.push(
                    cycle
                        .field
                        .map(|field| field.as_str().to_owned())
                        .unwrap_or_else(|| "None".to_owned()),
                );
                parts.push(if cycle.glitter { "1" } else { "0" }.to_owned());
                parts.push(cycle.auto_full.as_str().to_owned());
            }
        }
        parts.push(self.timer.transparency.to_string());
        parts.push(self.timer.x.to_string());
        parts.push(self.timer.y.to_string());
        parts.push(if self.timer.open { "1" } else { "0" }.to_owned());
        parts.join(",")
    }

    pub fn decode(raw: &str) -> Result<Self> {
        let parts: Vec<&str> = raw.split(',').collect();
        let mut index = 0;
        let mut next = || -> Result<&str> {
            let value = parts
                .get(index)
                .copied()
                .ok_or_else(|| anyhow!("planter settings are truncated"))?;
            index += 1;
            Ok(value)
        };
        let parse_bool = |raw: &str| -> Result<bool> {
            match raw {
                "0" => Ok(false),
                "1" => Ok(true),
                _ => Err(anyhow!("invalid planter flag: {raw}")),
            }
        };
        let parse_u32 = |raw: &str, name: &str| -> Result<u32> {
            raw.parse::<u32>()
                .map_err(|error| anyhow!("invalid planter {name}: {error}"))
        };
        let parse_planter = |raw: &str| -> Result<Option<PlanterKind>> {
            if raw.eq_ignore_ascii_case("none") {
                Ok(None)
            } else {
                PlanterKind::parse(raw)
                    .map(Some)
                    .ok_or_else(|| anyhow!("unknown planter: {raw}"))
            }
        };
        let parse_field = |raw: &str| -> Result<Option<FieldKind>> {
            if raw.eq_ignore_ascii_case("none") {
                Ok(None)
            } else {
                FieldKind::parse(raw)
                    .map(Some)
                    .ok_or_else(|| anyhow!("unknown field: {raw}"))
            }
        };

        let mode = PlanterMode::parse(next()?)
            .ok_or_else(|| anyhow!("unknown planter mode: {}", parts[0]))?;
        let max_allowed_planters = parse_u32(next()?, "max planters")?.min(3);
        let mut priorities = [None; 5];
        for priority in &mut priorities {
            let raw = next()?;
            *priority = if raw.eq_ignore_ascii_case("none") {
                None
            } else {
                Some(Nectar::parse(raw).ok_or_else(|| anyhow!("unknown nectar priority: {raw}"))?)
            };
        }
        let mut min_percent = [0u32; 5];
        for percent in &mut min_percent {
            *percent = parse_u32(next()?, "min percent")?.min(100);
        }
        let planter_bits = next()?;
        let field_bits = next()?;
        if planter_bits.len() != 12 || !planter_bits.bytes().all(|b| b == b'0' || b == b'1') {
            return Err(anyhow!("invalid enabled planter mask"));
        }
        if field_bits.len() != 17 || !field_bits.bytes().all(|b| b == b'0' || b == b'1') {
            return Err(anyhow!("invalid enabled field mask"));
        }
        let mut enabled_planters = [false; 12];
        for (slot, bit) in enabled_planters.iter_mut().zip(planter_bits.bytes()) {
            *slot = bit == b'1';
        }
        let mut enabled_fields = [false; 17];
        for (slot, bit) in enabled_fields.iter_mut().zip(field_bits.bytes()) {
            *slot = bit == b'1';
        }
        let harvest_interval_hours = parse_u32(next()?, "harvest interval")?.max(1);
        let mut flags = [false; 10];
        for flag in &mut flags {
            *flag = parse_bool(next()?)?;
        }
        let mut manual = ManualPlantersConfig {
            puff_mode_all: flags[6],
            gather_all: flags[7],
            convert_full_bag: flags[8],
            gather_loot: flags[9],
            ..ManualPlantersConfig::default()
        };
        for flag in &mut manual.puff_mode {
            *flag = parse_bool(next()?)?;
        }
        for flag in &mut manual.gather {
            *flag = parse_bool(next()?)?;
        }
        let interval_raw = next()?.replace(' ', "");
        manual.harvest_interval = ManualHarvestInterval::ALL
            .into_iter()
            .find(|interval| {
                interval
                    .as_str()
                    .replace(' ', "")
                    .eq_ignore_ascii_case(&interval_raw)
            })
            .ok_or_else(|| anyhow!("unknown manual harvest interval: {interval_raw}"))?;
        for slot in &mut manual.cycles {
            for cycle in slot {
                cycle.planter = parse_planter(next()?)?;
                cycle.field = parse_field(next()?)?;
                cycle.glitter = parse_bool(next()?)?;
                let raw = next()?;
                cycle.auto_full =
                    AutoFull::parse(raw).ok_or_else(|| anyhow!("unknown auto-full mode: {raw}"))?;
            }
        }
        let transparency = parse_u32(next()?, "timer transparency")?.min(70) as u8;
        let x = next()?
            .parse::<i32>()
            .map_err(|error| anyhow!("invalid timer X: {error}"))?;
        let y = next()?
            .parse::<i32>()
            .map_err(|error| anyhow!("invalid timer Y: {error}"))?;
        let open = parse_bool(next()?)?;
        if index != parts.len() {
            return Err(anyhow!("unexpected trailing planter settings"));
        }

        Ok(Self {
            mode,
            max_allowed_planters,
            priorities,
            min_percent,
            enabled_planters,
            enabled_fields,
            harvest_interval_hours,
            automatic_harvest_interval: flags[0],
            harvest_full_grown: flags[1],
            goto_planter_field: flags[2],
            gather_field_sipping: flags[3],
            convert_full_bag_harvest: flags[4],
            gather_planter_loot: flags[5],
            manual,
            timer: TimerGuiConfig {
                transparency,
                x,
                y,
                open,
            },
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanterSlotState {
    pub name: Option<PlanterKind>,
    pub field: Option<FieldKind>,
    pub nectar: Option<Nectar>,
    pub harvest_time: i64,
    pub est_percent: f64,
    pub glitter: i64,
    pub glitter_c: u32,
    pub harvest_full: Option<AutoFull>,
    pub harvest_now: bool,
    pub hold: bool,
    pub smoking: bool,
}

impl Default for PlanterSlotState {
    fn default() -> Self {
        Self {
            name: None,
            field: None,
            nectar: None,
            harvest_time: NO_PLANTER_TIME,
            est_percent: 0.0,
            glitter: 0,
            glitter_c: 0,
            harvest_full: None,
            harvest_now: false,
            hold: false,
            smoking: false,
        }
    }
}

impl PlanterSlotState {
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.field.is_none()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanterState {
    pub slots: [PlanterSlotState; 3],
    pub last_fields: [Option<FieldKind>; 5],
    pub last_planter_gather_slot: u32,
    pub last_glitter: i64,
    pub manual_cycle: [u8; 3],
}

impl Default for PlanterState {
    fn default() -> Self {
        Self {
            slots: Default::default(),
            last_fields: [None; 5],
            last_planter_gather_slot: 3,
            last_glitter: 0,
            manual_cycle: [1; 3],
        }
    }
}

impl PlanterState {
    pub fn occupied_fields(&self) -> [Option<FieldKind>; 3] {
        [
            self.slots[0].field,
            self.slots[1].field,
            self.slots[2].field,
        ]
    }

    pub fn used_planters(&self) -> [Option<PlanterKind>; 3] {
        [self.slots[0].name, self.slots[1].name, self.slots[2].name]
    }

    pub fn estimated_percent(&self, nectar: Nectar) -> f64 {
        self.slots
            .iter()
            .filter(|slot| slot.nectar == Some(nectar))
            .map(|slot| slot.est_percent)
            .sum()
    }

    pub fn empty_slots(&self) -> Vec<usize> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| slot.is_empty().then_some(index))
            .collect()
    }

    pub fn last_field(&self, nectar: Nectar) -> Option<FieldKind> {
        self.last_fields[nectar_slot(nectar)]
    }

    pub fn set_last_field(&mut self, nectar: Nectar, field: FieldKind) {
        self.last_fields[nectar_slot(nectar)] = Some(field);
    }

    pub fn encode(&self) -> String {
        let mut lines = Vec::new();
        lines.push("v1".to_owned());
        for (slot_index, slot) in self.slots.iter().enumerate() {
            let fields = [
                slot.name
                    .map(|name| name.as_str().to_owned())
                    .unwrap_or_else(|| "None".to_owned()),
                slot.field
                    .map(|field| field.as_str().to_owned())
                    .unwrap_or_else(|| "None".to_owned()),
                slot.nectar
                    .map(|nectar| nectar.as_str().to_owned())
                    .unwrap_or_else(|| "None".to_owned()),
                slot.harvest_time.to_string(),
                format!("{:.1}", slot.est_percent),
                slot.glitter.to_string(),
                slot.glitter_c.to_string(),
                slot.harvest_full
                    .map(|full| full.as_str().to_owned())
                    .unwrap_or_default(),
                bool_bit(slot.harvest_now).to_owned(),
                bool_bit(slot.hold).to_owned(),
                bool_bit(slot.smoking).to_owned(),
                self.manual_cycle[slot_index].to_string(),
            ];
            lines.push(format!("slot{}={}", slot_index + 1, fields.join("|")));
        }
        for nectar in Nectar::ALL {
            let field = self
                .last_field(nectar)
                .map(|field| field.as_str())
                .unwrap_or("None");
            lines.push(format!("last_{}={field}", nectar.as_str().to_lowercase()));
        }
        lines.push(format!(
            "last_planter_gather_slot={}",
            self.last_planter_gather_slot
        ));
        lines.push(format!("last_glitter={}", self.last_glitter));
        lines.join("\n") + "\n"
    }

    pub fn decode(raw: &str) -> Option<Self> {
        let mut state = Self::default();
        let mut version = false;
        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line == "v1" {
                version = true;
                continue;
            }
            let (key, value) = line.split_once('=')?;
            if key.starts_with("slot") {
                let index = key.strip_prefix("slot")?.parse::<usize>().ok()?;
                if !(1..=3).contains(&index) {
                    return None;
                }
                let fields: Vec<&str> = value.split('|').collect();
                if fields.len() != 12 {
                    return None;
                }
                let parse_planter = |raw: &str| -> Option<Option<PlanterKind>> {
                    if raw.eq_ignore_ascii_case("none") {
                        Some(None)
                    } else {
                        PlanterKind::parse(raw).map(Some)
                    }
                };
                let parse_field = |raw: &str| -> Option<Option<FieldKind>> {
                    if raw.eq_ignore_ascii_case("none") {
                        Some(None)
                    } else {
                        FieldKind::parse(raw).map(Some)
                    }
                };
                let parse_nectar = |raw: &str| -> Option<Option<Nectar>> {
                    if raw.eq_ignore_ascii_case("none") {
                        Some(None)
                    } else {
                        Nectar::parse(raw).map(Some)
                    }
                };
                let parse_bit = |raw: &str| -> Option<bool> {
                    match raw {
                        "0" => Some(false),
                        "1" => Some(true),
                        _ => None,
                    }
                };
                let slot = PlanterSlotState {
                    name: parse_planter(fields[0])?,
                    field: parse_field(fields[1])?,
                    nectar: parse_nectar(fields[2])?,
                    harvest_time: fields[3].parse().ok()?,
                    est_percent: fields[4].parse().ok()?,
                    glitter: fields[5].parse().ok()?,
                    glitter_c: fields[6].parse().ok()?,
                    harvest_full: if fields[7].is_empty() {
                        None
                    } else {
                        Some(AutoFull::parse(fields[7])?)
                    },
                    harvest_now: parse_bit(fields[8])?,
                    hold: parse_bit(fields[9])?,
                    smoking: parse_bit(fields[10])?,
                };
                let cycle = fields[11].parse::<u8>().ok()?.clamp(1, 9);
                state.slots[index - 1] = slot;
                state.manual_cycle[index - 1] = cycle;
            } else if let Some(nectar_name) = key.strip_prefix("last_") {
                if nectar_name == "planter_gather_slot" {
                    state.last_planter_gather_slot = value
                        .parse::<u32>()
                        .ok()
                        .filter(|slot| (1..=3).contains(slot))?;
                } else if nectar_name == "glitter" {
                    state.last_glitter = value.parse().ok()?;
                } else if let Some(nectar) = Nectar::ALL
                    .into_iter()
                    .find(|nectar| nectar.as_str().eq_ignore_ascii_case(nectar_name))
                {
                    if value.eq_ignore_ascii_case("none") {
                        state.last_fields[nectar_slot(nectar)] = None;
                    } else {
                        state.last_fields[nectar_slot(nectar)] = Some(FieldKind::parse(value)?);
                    }
                }
            }
        }
        if !version {
            // Accept files without the header only if at least one key parsed.
            if state == Self::default() && raw.trim().is_empty() {
                return Some(state);
            }
        }
        Some(state)
    }

    pub fn load(account: u32) -> Self {
        let Ok(path) = planter_state_path(account) else {
            return Self::default();
        };
        fs::read_to_string(path)
            .ok()
            .and_then(|text| Self::decode(&text))
            .unwrap_or_default()
    }

    pub fn save(&self, account: u32) -> Result<()> {
        let path = planter_state_path(account)?;
        let parent = path.parent().context("planter state path has no parent")?;
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(parent)
            .with_context(|| format!("could not create {}", parent.display()))?;
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, self.encode())
            .with_context(|| format!("could not write {}", temporary.display()))?;
        fs::rename(&temporary, &path)
            .with_context(|| format!("could not replace {}", path.display()))?;
        Ok(())
    }
}

fn nectar_slot(nectar: Nectar) -> usize {
    Nectar::ALL
        .iter()
        .position(|candidate| *candidate == nectar)
        .expect("nectar is in ALL")
}

fn bool_bit(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

pub fn planter_state_path(account: u32) -> Result<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| anyhow!("neither XDG_CONFIG_HOME nor HOME is set"))?;
    Ok(base
        .join("beecro")
        .join(format!("planters-{account}.state")))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HarvestEstimate {
    pub harvest_time: i64,
    pub harvest_interval_secs: i64,
    pub est_percent: f64,
}

/// Natro `ba_SavePlacedPlanter` harvest-time and estimate formula.
pub fn calculate_harvest(
    config: &PlanterConfig,
    state: &PlanterState,
    field: FieldKind,
    planter: PlanterKind,
    nectar: Nectar,
    current_nectar_percent: f64,
    now: i64,
) -> Option<HarvestEstimate> {
    let stats = planter_stats(field, planter)?;
    let estimated = state.estimated_percent(nectar) + current_nectar_percent;
    let min_percent = estimated.max(config.min_percent_for(nectar) as f64);
    let time_to_cap =
        (((100.0 - estimated).max(0.0) / stats.nectar_bonus) * 0.24 / stats.speed_bonus).max(0.25);
    let auto_interval = if stats.nectar_bonus * stats.speed_bonus < 1.2 {
        time_to_cap.min(0.5)
    } else if min_percent > estimated && estimated <= 90.0 {
        if estimated > 0.0 {
            let bonus_time = (100.0 / estimated) * stats.nectar_bonus * stats.speed_bonus;
            (((min_percent - estimated + bonus_time) / stats.nectar_bonus) * 0.24)
                / stats.speed_bonus
        } else {
            stats.hours
        }
    } else {
        time_to_cap
    };

    let (interval_secs, harvest_time) = if config.automatic_harvest_interval {
        let product = stats.nectar_bonus * stats.speed_bonus;
        let value = stats
            .hours
            .min(auto_interval + auto_interval / product)
            .min(time_to_cap + time_to_cap / product);
        let secs = (value * 3600.0).floor() as i64;
        (secs, now + secs)
    } else if config.harvest_full_grown {
        let secs = (stats.hours * 3600.0).floor() as i64;
        (secs, now + secs)
    } else {
        let base = (stats.hours.min(config.harvest_interval_hours as f64) * 3600.0).floor() as i64;
        let mut smallest = now + base;
        for slot in &state.slots {
            if slot.harvest_time > now && slot.harvest_time < smallest {
                smallest = slot.harvest_time;
            }
        }
        (base, now + base.min(smallest - now).max(0))
    };
    let est_percent = ((interval_secs as f64 * stats.nectar_bonus) / 864.0 * 10.0).round() / 10.0;
    Some(HarvestEstimate {
        harvest_time,
        harvest_interval_secs: interval_secs,
        est_percent,
    })
}

pub fn manual_max_cycle(config: &ManualPlantersConfig, slot: usize) -> usize {
    let mut max = 9;
    for (index, cycle) in config.cycles[slot].iter().enumerate() {
        if cycle.field.is_none() {
            max = index.max(1);
            break;
        }
    }
    max
}

fn minutes_to_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if seconds > 360_000 {
        return "No Planter".to_owned();
    }
    if seconds <= 0 {
        return "Ready".to_owned();
    }
    let mut text = String::new();
    if hours > 0 {
        text.push_str(&format!("{hours}h"));
    }
    if hours > 0 || minutes > 0 {
        text.push_str(&format!("{minutes}m"));
    }
    text.push_str(&format!("{secs}s"));
    text
}

/// Text shown by the timer panel for one planter slot.
pub fn timer_label(slot: &PlanterSlotState, now: i64, manual_mode: bool) -> String {
    if slot.name.is_none() || slot.field.is_none() {
        return "No Planter".to_owned();
    }
    let remaining = slot.harvest_time.saturating_sub(now);
    if remaining > 360_000 {
        return "No Planter".to_owned();
    }
    if remaining > 0 {
        return minutes_to_duration(remaining);
    }
    if manual_mode && slot.smoking {
        "Smoking".to_owned()
    } else if manual_mode && slot.hold {
        "Holding".to_owned()
    } else {
        "Ready".to_owned()
    }
}

/// Apply a timer-panel edit (Ready / -1HR / +1HR).
pub fn adjust_planter_timer(slot: &mut PlanterSlotState, action: TimerAction, now: i64) {
    if slot.name.is_none() || slot.field.is_none() {
        return;
    }
    match action {
        TimerAction::Ready => slot.harvest_time = now - 1,
        TimerAction::SubHour => {
            slot.harvest_time = (slot.harvest_time - 3600).max(now);
            slot.est_percent = ((slot.harvest_time - now).max(0) / 864).min(100) as f64;
        }
        TimerAction::AddHour => {
            slot.harvest_time = slot.harvest_time.max(now) + 3600;
            slot.est_percent = ((slot.harvest_time - now).max(0) / 864).min(100) as f64;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerAction {
    Ready,
    SubHour,
    AddHour,
}

/// Natro `ba_addPlanterData`: manual "Add" in the timer panel.
pub fn add_timer_planter(
    state: &mut PlanterState,
    slot_index: usize,
    field: FieldKind,
    planter: PlanterKind,
    interval_secs: i64,
    now: i64,
) -> bool {
    if slot_index >= 3
        || state
            .slots
            .iter()
            .any(|slot| slot.field == Some(field) || slot.name == Some(planter))
    {
        return false;
    }
    let nectar = Nectar::for_field(field);
    let slot = &mut state.slots[slot_index];
    slot.name = Some(planter);
    slot.field = Some(field);
    slot.nectar = Some(nectar);
    slot.harvest_full = None;
    slot.harvest_time = now + interval_secs.max(0);
    slot.est_percent = ((interval_secs.max(0) / 864).min(100)) as f64;
    slot.glitter = 0;
    slot.glitter_c = 0;
    slot.hold = false;
    slot.harvest_now = false;
    slot.smoking = false;
    true
}

#[cfg(test)]
mod tests {
    use super::{
        AutoFull, ManualHarvestInterval, NO_PLANTER_TIME, Nectar, PlanterConfig, PlanterKind,
        PlanterMode, PlanterState, TimerAction, add_timer_planter, adjust_planter_timer,
        calculate_harvest, manual_max_cycle, planter_stats, planter_table, timer_label,
    };
    use crate::core::route::FieldKind;

    #[test]
    fn defaults_match_natro_planter_tab() {
        let config = PlanterConfig::default();
        assert_eq!(config.mode, PlanterMode::Off);
        assert_eq!(config.max_allowed_planters, 3);
        assert_eq!(
            config.priorities,
            [
                Some(Nectar::Comforting),
                Some(Nectar::Motivating),
                Some(Nectar::Satisfying),
                Some(Nectar::Refreshing),
                Some(Nectar::Invigorating),
            ]
        );
        assert_eq!(config.min_percent, [70, 80, 80, 80, 40]);
        assert_eq!(config.harvest_interval_hours, 2);
        assert!(!config.automatic_harvest_interval);
        assert!(!config.harvest_full_grown);
        assert!(!config.goto_planter_field);
        assert!(!config.gather_field_sipping);
        assert!(!config.convert_full_bag_harvest);
        assert!(config.gather_planter_loot);
        assert_eq!(config.manual.harvest_interval, ManualHarvestInterval::H2);
        assert!(config.manual.gather_loot);
        for planter in PlanterKind::ALL {
            assert_eq!(
                config.planter_enabled(planter),
                matches!(
                    planter,
                    PlanterKind::Plastic
                        | PlanterKind::Candy
                        | PlanterKind::BlueClay
                        | PlanterKind::RedClay
                        | PlanterKind::Tacky
                        | PlanterKind::Pesticide
                )
            );
        }
        assert_eq!(config.enabled_planter_count(), 6);
        assert!(config.field_enabled(FieldKind::Sunflower));
        assert!(!config.field_enabled(FieldKind::Bamboo));
        assert_eq!(planter_table(FieldKind::Sunflower).len(), 12);
        assert_eq!(
            planter_stats(FieldKind::Sunflower, PlanterKind::Petal),
            Some(super::PlanterStats {
                nectar_bonus: 1.5,
                speed_bonus: 1.3415,
                hours: 10.44
            })
        );
    }

    #[test]
    fn planter_and_field_selection_follow_natro_order() {
        let mut config = PlanterConfig::default();
        let state = PlanterState::default();
        assert_eq!(
            config.next_planter(FieldKind::Sunflower, &state.used_planters(), &[]),
            Some(PlanterKind::Tacky)
        );
        assert_eq!(
            config.next_planter(
                FieldKind::Sunflower,
                &[Some(PlanterKind::Tacky), None, None],
                &[]
            ),
            Some(PlanterKind::Pesticide)
        );
        assert_eq!(
            config.next_planter(
                FieldKind::Sunflower,
                &[Some(PlanterKind::Tacky), Some(PlanterKind::Pesticide), None],
                &[PlanterKind::Candy]
            ),
            Some(PlanterKind::RedClay)
        );

        let (last, next) =
            config.next_field_for_nectar(Nectar::Comforting, None, &[None, None, None]);
        assert_eq!(last, Some(FieldKind::Dandelion));
        assert_eq!(next, Some(FieldKind::PineTree));
        config.enabled_fields[super::field_index(FieldKind::Bamboo)] = true;
        let (last, next) = config.next_field_for_nectar(
            Nectar::Comforting,
            Some(FieldKind::PineTree),
            &[None, None, None],
        );
        assert_eq!(last, Some(FieldKind::PineTree));
        assert_eq!(next, Some(FieldKind::Dandelion));
        let (_, next) = config.next_field_for_nectar(
            Nectar::Comforting,
            Some(FieldKind::Dandelion),
            &[Some(FieldKind::Dandelion), Some(FieldKind::PineTree), None],
        );
        assert_eq!(next, Some(FieldKind::Bamboo));
    }

    #[test]
    fn settings_encoding_round_trips_every_field() {
        let mut config = PlanterConfig {
            mode: PlanterMode::Manual,
            ..PlanterConfig::default()
        };
        config.priorities[1] = None;
        config.min_percent[4] = 55;
        config.enabled_fields[super::field_index(FieldKind::Mushroom)] = true;
        config.manual.cycles[0][0] = super::ManualCycle {
            planter: Some(PlanterKind::PlanterOfPlenty),
            field: Some(FieldKind::Mushroom),
            glitter: true,
            auto_full: AutoFull::Full,
        };
        config.manual.cycles[2][8].field = Some(FieldKind::Cactus);
        config.manual.harvest_interval = ManualHarvestInterval::M30;
        config.timer.transparency = 35;
        config.timer.x = 400;
        config.timer.y = 500;
        config.timer.open = true;
        let encoded = config.encode();
        assert_eq!(PlanterConfig::decode(&encoded).unwrap(), config);
        assert!(PlanterConfig::decode("2").is_err());
        assert!(PlanterConfig::decode(&format!("{encoded},extra")).is_err());
    }

    #[test]
    fn state_encoding_round_trips() {
        let mut state = PlanterState {
            manual_cycle: [3, 9, 1],
            last_glitter: 1234,
            last_planter_gather_slot: 2,
            ..PlanterState::default()
        };
        state.set_last_field(Nectar::Comforting, FieldKind::Bamboo);
        state.slots[0] = super::PlanterSlotState {
            name: Some(PlanterKind::Petal),
            field: Some(FieldKind::Sunflower),
            nectar: Some(Nectar::Satisfying),
            harvest_time: 1_900_000_000,
            est_percent: 12.5,
            glitter: 0,
            glitter_c: 1,
            harvest_full: Some(AutoFull::Full),
            harvest_now: true,
            hold: false,
            smoking: false,
        };
        let encoded = state.encode();
        assert!(
            encoded.contains(
                "slot1=PetalPlanter|Sunflower|Satisfying|1900000000|12.5|0|1|Full|1|0|0|3"
            )
        );
        assert_eq!(PlanterState::decode(&encoded), Some(state));
    }

    #[test]
    fn harvest_estimate_matches_natro_formulas() {
        let config = PlanterConfig::default();
        let state = PlanterState::default();
        let now = 10_000;
        let estimate = calculate_harvest(
            &config,
            &state,
            FieldKind::Sunflower,
            PlanterKind::Tacky,
            Nectar::Satisfying,
            0.0,
            now,
        )
        .unwrap();
        assert_eq!(estimate.harvest_interval_secs, 7200);
        assert_eq!(estimate.harvest_time, now + 7200);
        assert_eq!(estimate.est_percent, 10.4);

        let mut full_config = config.clone();
        full_config.harvest_full_grown = true;
        let estimate = calculate_harvest(
            &full_config,
            &state,
            FieldKind::Sunflower,
            PlanterKind::Tacky,
            Nectar::Satisfying,
            0.0,
            now,
        )
        .unwrap();
        assert_eq!(estimate.harvest_interval_secs, (5.34_f64 * 3600.0) as i64);

        let mut full_state = state.clone();
        full_state.slots[1].harvest_time = now + 3000;
        let estimate = calculate_harvest(
            &config,
            &full_state,
            FieldKind::Sunflower,
            PlanterKind::Tacky,
            Nectar::Satisfying,
            0.0,
            now,
        )
        .unwrap();
        assert_eq!(estimate.harvest_time, now + 3000);
        assert_eq!(estimate.harvest_interval_secs, 7200);
        assert_eq!(estimate.est_percent, 10.4);
    }

    #[test]
    fn manual_cycles_and_timer_actions() {
        let mut config = PlanterConfig::default();
        assert_eq!(manual_max_cycle(&config.manual, 0), 1);
        config.manual.cycles[0][0].field = Some(FieldKind::Sunflower);
        config.manual.cycles[0][1].field = Some(FieldKind::Cactus);
        assert_eq!(manual_max_cycle(&config.manual, 0), 2);

        let mut state = PlanterState::default();
        let now = 50_000;
        assert!(add_timer_planter(
            &mut state,
            0,
            FieldKind::Sunflower,
            PlanterKind::Petal,
            3600,
            now
        ));
        assert!(!add_timer_planter(
            &mut state,
            1,
            FieldKind::Sunflower,
            PlanterKind::Plastic,
            3600,
            now
        ));
        assert_eq!(timer_label(&state.slots[0], now, false), "1h0m0s");
        adjust_planter_timer(&mut state.slots[0], TimerAction::AddHour, now);
        assert_eq!(state.slots[0].harvest_time, now + 7200);
        assert_eq!(state.slots[0].est_percent, 8.0);
        adjust_planter_timer(&mut state.slots[0], TimerAction::SubHour, now);
        assert_eq!(state.slots[0].harvest_time, now + 3600);
        adjust_planter_timer(&mut state.slots[0], TimerAction::Ready, now);
        assert_eq!(timer_label(&state.slots[0], now, false), "Ready");
        state.slots[0].harvest_time = NO_PLANTER_TIME;
        assert_eq!(timer_label(&state.slots[0], now, false), "No Planter");
    }
}
