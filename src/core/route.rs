//! Travel routes used to reach the selected field and walk back to the hive.
//!
//! Adapted from Natro Macro (GPL-3.0):
//! - `paths/gtf-*.ahk`, `paths/gtp-*.ahk` and `paths/wf-*.ahk`, including
//!   their `MoveMethod` and `HiveBees` branches,
//! - `submacros/natro_macro.ahk`: `nm_Reset`, `nm_gotoRamp`, `nm_gotoCannon`,
//!   `nm_walkFrom` and `nm_Walk`.
//!
//! BSS respawns the character directly at its own hive, so a reset trip starts
//! with converting pollen there, then walks forward/right to the cannon ramp
//! and follows the field's Natro path. A walk-back trip follows Natro's
//! `wf-*.ahk` return path instead of respawning. Distances are expressed in
//! tiles (four studs) and scale with the live movement speed.

use crate::core::navigate::MovementKey;
use crate::core::patterns::{PatternKind, PatternOptions, PatternSize};
use crate::core::wayland::TapKey;

const FWD: &[MovementKey] = &[MovementKey::W];
const BACK: &[MovementKey] = &[MovementKey::S];
const LEFT: &[MovementKey] = &[MovementKey::A];
const RIGHT: &[MovementKey] = &[MovementKey::D];
const FWD_LEFT: &[MovementKey] = &[MovementKey::W, MovementKey::A];
const FWD_RIGHT: &[MovementKey] = &[MovementKey::W, MovementKey::D];
const BACK_LEFT: &[MovementKey] = &[MovementKey::S, MovementKey::A];
const BACK_RIGHT: &[MovementKey] = &[MovementKey::S, MovementKey::D];

const TAP_HOLD_MS: u64 = 20;
const CONVERT_KEY_HOLD_MS: u64 = 100;

/// Fields supported by the gather travel routes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum FieldKind {
    Bamboo,
    BlueFlower,
    Cactus,
    Clover,
    Coconut,
    Dandelion,
    MountainTop,
    Mushroom,
    Pepper,
    PineTree,
    Pineapple,
    Pumpkin,
    Rose,
    Spider,
    Strawberry,
    Stump,
    #[default]
    Sunflower,
}

/// Where Natro's `nm_setSprinkler` walks from the field centre before placing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SprinklerLocation {
    #[default]
    Center,
    UpperLeft,
    Upper,
    UpperRight,
    Right,
    LowerRight,
    Lower,
    LowerLeft,
    Left,
}

impl SprinklerLocation {
    pub const ALL: [Self; 9] = [
        Self::Center,
        Self::UpperLeft,
        Self::Upper,
        Self::UpperRight,
        Self::Right,
        Self::LowerRight,
        Self::Lower,
        Self::LowerLeft,
        Self::Left,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Center => "Center",
            Self::UpperLeft => "Upper Left",
            Self::Upper => "Upper",
            Self::UpperRight => "Upper Right",
            Self::Right => "Right",
            Self::LowerRight => "Lower Right",
            Self::Lower => "Lower",
            Self::LowerLeft => "Lower Left",
            Self::Left => "Left",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Center => "Center",
            Self::UpperLeft => "UpperLeft",
            Self::Upper => "Upper",
            Self::UpperRight => "UpperRight",
            Self::Right => "Right",
            Self::LowerRight => "LowerRight",
            Self::Lower => "Lower",
            Self::LowerLeft => "LowerLeft",
            Self::Left => "Left",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let normalized: String = value
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|location| location.as_str().eq_ignore_ascii_case(&normalized))
    }
}

/// Default camera rotation applied after placing the sprinkler.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RotateDirection {
    #[default]
    None,
    Left,
    Right,
}

impl RotateDirection {
    pub const ALL: [Self; 3] = [Self::None, Self::Left, Self::Right];

    pub fn label(self) -> &'static str {
        self.as_str()
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|direction| direction.as_str().eq_ignore_ascii_case(value))
    }
}

/// Per-field route options that can be overridden on the Gather page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldRouteOptions {
    pub sprinkler_location: SprinklerLocation,
    pub sprinkler_distance: u32,
    pub rotate_direction: RotateDirection,
    pub rotate_turns: u8,
}

/// Natro Macro field defaults from `FieldDefault` in `natro_macro.ahk`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldDefaults {
    pub pattern: PatternKind,
    pub pattern_options: PatternOptions,
    pub until_mins: u32,
    pub full_percent: u32,
    pub return_method: ReturnMethod,
    pub sprinkler_location: SprinklerLocation,
    pub sprinkler_distance: u32,
    pub rotate_direction: RotateDirection,
    pub rotate_turns: u8,
    pub drift_comp: bool,
}

impl FieldKind {
    pub const ALL: [Self; 17] = [
        Self::Bamboo,
        Self::BlueFlower,
        Self::Cactus,
        Self::Clover,
        Self::Coconut,
        Self::Dandelion,
        Self::MountainTop,
        Self::Mushroom,
        Self::Pepper,
        Self::PineTree,
        Self::Pineapple,
        Self::Pumpkin,
        Self::Rose,
        Self::Spider,
        Self::Strawberry,
        Self::Stump,
        Self::Sunflower,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Bamboo => "Bamboo",
            Self::BlueFlower => "Blue Flower",
            Self::Cactus => "Cactus",
            Self::Clover => "Clover",
            Self::Coconut => "Coconut",
            Self::Dandelion => "Dandelion",
            Self::MountainTop => "Mountain Top",
            Self::Mushroom => "Mushroom",
            Self::Pepper => "Pepper",
            Self::PineTree => "Pine Tree",
            Self::Pineapple => "Pineapple",
            Self::Pumpkin => "Pumpkin",
            Self::Rose => "Rose",
            Self::Spider => "Spider",
            Self::Strawberry => "Strawberry",
            Self::Stump => "Stump",
            Self::Sunflower => "Sunflower",
        }
    }

    /// Compact identifier used on the command line and in control files.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bamboo => "Bamboo",
            Self::BlueFlower => "BlueFlower",
            Self::Cactus => "Cactus",
            Self::Clover => "Clover",
            Self::Coconut => "Coconut",
            Self::Dandelion => "Dandelion",
            Self::MountainTop => "MountainTop",
            Self::Mushroom => "Mushroom",
            Self::Pepper => "Pepper",
            Self::PineTree => "PineTree",
            Self::Pineapple => "Pineapple",
            Self::Pumpkin => "Pumpkin",
            Self::Rose => "Rose",
            Self::Spider => "Spider",
            Self::Strawberry => "Strawberry",
            Self::Stump => "Stump",
            Self::Sunflower => "Sunflower",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|field| {
            field.as_str().eq_ignore_ascii_case(value) || field.label().eq_ignore_ascii_case(value)
        })
    }

    /// Pattern, size, repetitions, inversions, full-pack threshold, sprinkler
    /// position and camera rotation from Natro's per-field `FieldDefault` table.
    pub fn defaults(self) -> FieldDefaults {
        let (pattern, size, reps, invert_lr) = match self {
            Self::Sunflower => (PatternKind::CornerXSnake, PatternSize::M, 4, true),
            Self::Dandelion => (PatternKind::CornerXSnake, PatternSize::M, 6, true),
            Self::Mushroom => (PatternKind::CornerXSnake, PatternSize::M, 2, true),
            Self::BlueFlower => (PatternKind::CornerXSnake, PatternSize::M, 7, false),
            Self::Clover => (PatternKind::Stationary, PatternSize::S, 1, false),
            Self::Spider => (PatternKind::CornerXSnake, PatternSize::M, 1, true),
            Self::Strawberry => (PatternKind::CornerXSnake, PatternSize::M, 1, true),
            Self::Bamboo => (PatternKind::CornerXSnake, PatternSize::M, 3, true),
            Self::Pineapple => (PatternKind::CornerXSnake, PatternSize::M, 1, true),
            Self::Stump => (PatternKind::Stationary, PatternSize::S, 1, false),
            Self::Cactus => (PatternKind::Stationary, PatternSize::S, 1, false),
            Self::Pumpkin => (PatternKind::CornerXSnake, PatternSize::M, 5, true),
            Self::PineTree => (PatternKind::CornerXSnake, PatternSize::M, 3, false),
            Self::Rose => (PatternKind::CornerXSnake, PatternSize::M, 1, true),
            Self::MountainTop => (PatternKind::CornerXSnake, PatternSize::M, 3, false),
            Self::Coconut => (PatternKind::CornerXSnake, PatternSize::M, 3, true),
            Self::Pepper => (PatternKind::CornerXSnake, PatternSize::M, 5, false),
        };
        let (sprinkler_location, sprinkler_distance, rotate_direction, rotate_turns) = match self {
            Self::Sunflower => (SprinklerLocation::UpperLeft, 8, RotateDirection::None, 1),
            Self::Dandelion => (SprinklerLocation::UpperLeft, 10, RotateDirection::None, 1),
            Self::Mushroom => (SprinklerLocation::UpperLeft, 8, RotateDirection::None, 1),
            Self::BlueFlower => (SprinklerLocation::Center, 1, RotateDirection::Right, 2),
            Self::Clover => (SprinklerLocation::Center, 1, RotateDirection::None, 1),
            Self::Spider => (SprinklerLocation::UpperLeft, 6, RotateDirection::None, 1),
            Self::Strawberry => (SprinklerLocation::UpperRight, 6, RotateDirection::Right, 2),
            Self::Bamboo => (SprinklerLocation::UpperLeft, 4, RotateDirection::Left, 2),
            Self::Pineapple => (SprinklerLocation::UpperLeft, 8, RotateDirection::None, 1),
            Self::Stump => (SprinklerLocation::Center, 1, RotateDirection::None, 1),
            Self::Cactus => (SprinklerLocation::Center, 1, RotateDirection::None, 1),
            Self::Pumpkin => (SprinklerLocation::Right, 8, RotateDirection::Right, 2),
            Self::PineTree => (SprinklerLocation::UpperLeft, 7, RotateDirection::Left, 2),
            Self::Rose => (SprinklerLocation::LowerRight, 10, RotateDirection::Left, 4),
            Self::MountainTop => (SprinklerLocation::LowerLeft, 5, RotateDirection::Left, 4),
            Self::Coconut => (SprinklerLocation::Right, 6, RotateDirection::Right, 2),
            Self::Pepper => (SprinklerLocation::UpperRight, 7, RotateDirection::None, 1),
        };
        FieldDefaults {
            pattern,
            pattern_options: PatternOptions {
                size,
                reps,
                facing_corner: false,
                invert_fb: false,
                invert_lr,
            },
            until_mins: 10,
            full_percent: 95,
            return_method: ReturnMethod::Walk,
            sprinkler_location,
            sprinkler_distance,
            rotate_direction,
            rotate_turns,
            drift_comp: false,
        }
    }

    #[cfg(test)]
    pub fn route_options(self) -> FieldRouteOptions {
        let defaults = self.defaults();
        FieldRouteOptions {
            sprinkler_location: defaults.sprinkler_location,
            sprinkler_distance: defaults.sprinkler_distance,
            rotate_direction: defaults.rotate_direction,
            rotate_turns: defaults.rotate_turns,
        }
    }
}

/// Movement method used by Natro Macro's field and planter paths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoveMethod {
    #[default]
    Cannon,
    Walk,
}

impl MoveMethod {
    pub const ALL: [Self; 2] = [Self::Cannon, Self::Walk];

    pub fn label(self) -> &'static str {
        self.as_str()
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cannon => "Cannon",
            Self::Walk => "Walk",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|method| method.as_str().eq_ignore_ascii_case(value))
    }
}

/// How a full backpack gets back to the hive, matching Natro's `FieldReturnType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReturnMethod {
    #[default]
    Walk,
    Reset,
}

impl ReturnMethod {
    pub const ALL: [Self; 2] = [Self::Walk, Self::Reset];

    pub fn label(self) -> &'static str {
        self.as_str()
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Walk => "Walk",
            Self::Reset => "Reset",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|method| method.as_str().eq_ignore_ascii_case(value))
    }
}

/// Sprinkler item used at the field, matching Natro Macro's sprinkler types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SprinklerKind {
    None,
    Basic,
    Silver,
    Golden,
    Diamond,
    #[default]
    Supreme,
}

impl SprinklerKind {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Basic,
        Self::Silver,
        Self::Golden,
        Self::Diamond,
        Self::Supreme,
    ];

    pub fn label(self) -> &'static str {
        self.as_str()
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Basic => "Basic",
            Self::Silver => "Silver",
            Self::Golden => "Golden",
            Self::Diamond => "Diamond",
            Self::Supreme => "Supreme",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str().eq_ignore_ascii_case(value))
    }
}

/// One action of the automatic trip from the hive to a field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TravelAction {
    /// Hold `keys` for `tiles` tiles worth of time, then release them.
    Walk {
        keys: &'static [MovementKey],
        tiles: f32,
    },
    /// Wait for `tiles` tiles worth of time while keys are already held.
    Advance { tiles: f32 },
    /// Natro's `nm_Move`: hold `keys` for a fixed time computed from the base
    /// movement speed, ignoring temporary speed buffs.
    Move {
        keys: &'static [MovementKey],
        millis: u64,
    },
    /// Press `keys` and keep them held for the following actions.
    Hold { keys: &'static [MovementKey] },
    /// Release only the listed held keys.
    Release { keys: &'static [MovementKey] },
    /// Press a non-movement key and keep it held for the following actions.
    HoldTap { key: TapKey },
    /// Release a non-movement key held by `HoldTap`.
    ReleaseTap { key: TapKey },
    /// Wait for a fixed duration while Pause/Stop stay responsive.
    Wait { millis: u64 },
    /// Tap `key` `times` times, holding each press for `hold_ms`.
    Tap {
        key: TapKey,
        times: u8,
        hold_ms: u64,
    },
    /// Convert pollen at the player's hive with the interact key.
    ConvertPollen,
    /// Jump forward/right along the ramp until the cannon prompt is visible.
    GoToCannon,
    /// Jump and press the hotbar key while airborne to place a sprinkler.
    JumpSprinkler,
    /// Natro `nm_findHiveSlot`: walk left until the player's hive prompt appears.
    FindHiveSlot,
}

fn walk(keys: &'static [MovementKey], tiles: f32) -> TravelAction {
    TravelAction::Walk { keys, tiles }
}

fn advance(tiles: f32) -> TravelAction {
    TravelAction::Advance { tiles }
}

fn hold(keys: &'static [MovementKey]) -> TravelAction {
    TravelAction::Hold { keys }
}

fn release(keys: &'static [MovementKey]) -> TravelAction {
    TravelAction::Release { keys }
}

fn wait(millis: u64) -> TravelAction {
    TravelAction::Wait { millis }
}

fn tap(key: TapKey) -> TravelAction {
    TravelAction::Tap {
        key,
        times: 1,
        hold_ms: TAP_HOLD_MS,
    }
}

fn tap_hold(key: TapKey, hold_ms: u64) -> TravelAction {
    TravelAction::Tap {
        key,
        times: 1,
        hold_ms,
    }
}

fn taps(key: TapKey, times: u8) -> TravelAction {
    TravelAction::Tap {
        key,
        times,
        hold_ms: TAP_HOLD_MS,
    }
}

fn tap_space(times: u8) -> TravelAction {
    taps(TapKey::Space, times)
}

fn convert_key() -> TravelAction {
    tap_hold(TapKey::E, CONVERT_KEY_HOLD_MS)
}

fn rotate_left(times: u8) -> TravelAction {
    taps(TapKey::Comma, times)
}

fn rotate_right(times: u8) -> TravelAction {
    taps(TapKey::Period, times)
}

/// Higher Roblox sensitivity rotates the camera faster, so the same turn
/// needs a shorter camera-key hold.
pub fn rotation_hold_ms(hold_ms: u64, sensitivity: f64) -> u64 {
    (hold_ms as f64 / sensitivity).round().clamp(1.0, 2_000.0) as u64
}

/// Natro Macro `nm_gotoRamp`: from the hive to the ramp/cannon.
pub fn hive_to_ramp(hive_slot: u32) -> Vec<TravelAction> {
    let slot = hive_slot.clamp(1, 6) as f32;
    vec![walk(FWD, 5.0), walk(RIGHT, 9.2 * slot - 4.0)]
}

/// Field-specific part of the route after reaching the ramp, from Natro
/// Macro's `paths/gtf-*.ahk`. Fields without a Cannon branch always use their
/// walking path in Natro and ignore `move_method`.
pub fn field_route(field: FieldKind, move_method: MoveMethod) -> Vec<TravelAction> {
    match field {
        FieldKind::Bamboo => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 23.5),
                walk(FWD_RIGHT, 31.5),
                walk(RIGHT, 10.0),
                rotate_right(2),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(LEFT),
                wait(1250),
                tap_space(2),
                wait(1000),
                release(LEFT),
                wait(1200),
                tap(TapKey::Space),
                rotate_left(2),
                wait(2000),
            ],
        },
        FieldKind::BlueFlower => match move_method {
            MoveMethod::Walk => vec![walk(BACK_LEFT, 86.875), walk(LEFT, 28.0), rotate_left(2)],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(LEFT),
                wait(675),
                tap_space(2),
                wait(2000),
                release(LEFT),
                wait(1250),
                tap(TapKey::Space),
                rotate_left(2),
                wait(1000),
            ],
        },
        FieldKind::Cactus => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(LEFT, 7.8),
                walk(BACK, 10.0),
                walk(RIGHT, 5.0),
                walk(FWD, 1.5),
                walk(LEFT, 60.0),
                walk(FWD, 49.5),
                rotate_right(4),
                walk(LEFT, 13.5),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                rotate_right(3),
                hold(FWD),
                convert_key(),
                wait(967),
                tap_space(2),
                release(FWD),
                wait(2600),
                tap(TapKey::Space),
                wait(1500),
                rotate_left(3),
            ],
        },
        FieldKind::Clover => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 44.75),
                walk(LEFT, 52.5),
                walk(BACK_RIGHT, 2.8),
                walk(BACK, 7.7),
                walk(LEFT, 20.5),
                walk(FWD, 5.5),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                rotate_left(1),
                hold(FWD),
                convert_key(),
                wait(1100),
                tap_space(2),
                release(FWD),
                wait(3767),
                tap(TapKey::Space),
                rotate_right(1),
                wait(1500),
            ],
        },
        FieldKind::Coconut => vec![
            hold(RIGHT),
            tap_hold(TapKey::Space, 100),
            advance(2.0),
            hold(FWD),
            advance(1.8),
            release(FWD),
            advance(30.0),
            release(RIGHT),
            tap_hold(TapKey::Space, 300),
            walk(RIGHT, 4.0),
            walk(FWD, 5.0),
            walk(RIGHT, 3.0),
            tap_hold(TapKey::Space, 300),
            walk(FWD, 6.0),
            walk(FWD_LEFT, 2.0),
            walk(FWD, 8.0),
            hold(FWD_RIGHT),
            advance(11.0),
            release(RIGHT),
            tap_hold(TapKey::Space, 200),
            wait(1100),
            tap_hold(TapKey::Space, 200),
            advance(18.0),
            release(FWD),
            walk(LEFT, 13.5),
        ],
        FieldKind::Dandelion => vec![walk(BACK_LEFT, 39.0), walk(LEFT, 14.0), rotate_left(2)],
        FieldKind::MountainTop => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(LEFT, 7.8),
                walk(BACK, 10.0),
                walk(RIGHT, 5.0),
                walk(FWD, 1.5),
                walk(LEFT, 60.0),
                walk(RIGHT, 3.75),
                walk(FWD, 85.0),
                walk(RIGHT, 45.0),
                walk(BACK, 50.0),
                walk(RIGHT, 60.0),
                walk(FWD_LEFT, 15.75),
                walk(FWD, 13.5),
                rotate_right(4),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                wait(2800),
                walk(FWD, 6.0),
                walk(RIGHT, 1.0),
            ],
        },
        FieldKind::Mushroom => vec![walk(BACK_LEFT, 36.0), rotate_right(4), walk(FWD, 31.5)],
        FieldKind::Pepper => vec![
            hold(RIGHT),
            tap_hold(TapKey::Space, 100),
            advance(2.0),
            hold(FWD),
            advance(1.8),
            release(FWD),
            advance(30.0),
            release(RIGHT),
            tap_hold(TapKey::Space, 300),
            walk(RIGHT, 4.0),
            walk(FWD, 5.0),
            walk(RIGHT, 3.0),
            tap_hold(TapKey::Space, 300),
            walk(FWD, 6.0),
            walk(FWD_LEFT, 2.0),
            walk(FWD, 8.0),
            hold(FWD_RIGHT),
            advance(11.0),
            release(RIGHT),
            tap_hold(TapKey::Space, 200),
            wait(1100),
            tap_hold(TapKey::Space, 200),
            advance(18.0),
            tap_hold(TapKey::Space, 200),
            advance(20.0),
            hold(RIGHT),
            advance(9.0),
            tap_hold(TapKey::Space, 300),
            advance(1.0),
            release(FWD),
            advance(33.0),
            tap_hold(TapKey::Space, 300),
            advance(4.0),
            release(RIGHT),
            rotate_right(2),
            walk(FWD, 9.0),
            walk(RIGHT, 1.5),
        ],
        FieldKind::PineTree => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(LEFT, 7.8),
                walk(BACK, 10.0),
                walk(RIGHT, 5.0),
                walk(FWD, 1.5),
                walk(LEFT, 60.0),
                walk(RIGHT, 3.75),
                walk(FWD, 38.0),
                walk(FWD_LEFT, 33.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(BACK_RIGHT),
                wait(925),
                tap_space(2),
                wait(4500),
                release(BACK),
                wait(500),
                release(RIGHT),
                tap(TapKey::Space),
                rotate_left(4),
                wait(2000),
            ],
        },
        FieldKind::Pineapple => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 30.0),
                walk(FWD_RIGHT, 20.0),
                rotate_right(2),
                walk(FWD, 43.5),
                walk(RIGHT, 18.0),
                walk(FWD, 6.0),
                rotate_left(2),
                walk(FWD, 65.5),
                walk(RIGHT, 1.5),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(LEFT),
                wait(1850),
                tap_space(2),
                wait(2750),
                release(LEFT),
                hold(BACK),
                wait(1150),
                release(BACK),
                tap(TapKey::Space),
                rotate_right(4),
                wait(2000),
            ],
        },
        FieldKind::Pumpkin => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(LEFT, 7.8),
                walk(BACK, 10.0),
                walk(RIGHT, 5.0),
                walk(FWD, 1.5),
                walk(LEFT, 60.0),
                walk(RIGHT, 3.75),
                walk(FWD, 38.0),
                walk(FWD_RIGHT, 18.0),
                walk(FWD, 10.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(BACK_RIGHT),
                wait(950),
                tap_space(2),
                wait(2700),
                release(RIGHT),
                wait(500),
                release(BACK),
                wait(600),
                tap(TapKey::Space),
                rotate_left(4),
                wait(1500),
            ],
        },
        FieldKind::Rose => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(LEFT, 7.8),
                walk(BACK, 10.0),
                walk(RIGHT, 5.0),
                walk(FWD, 1.5),
                walk(LEFT, 60.0),
                walk(RIGHT, 3.75),
                walk(FWD, 38.0),
                rotate_left(4),
                walk(RIGHT, 14.0),
                walk(FWD_LEFT, 15.0),
                walk(BACK, 1.0),
                wait(200),
                walk(RIGHT, 16.0),
                walk(FWD, 49.0),
                rotate_right(2),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                rotate_right(2),
                hold(FWD),
                convert_key(),
                wait(580),
                tap_space(2),
                release(FWD),
                wait(3050),
                tap(TapKey::Space),
                wait(2000),
            ],
        },
        FieldKind::Spider => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.5),
                walk(FWD_LEFT, 13.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                hold(BACK),
                convert_key(),
                wait(1075),
                tap_space(2),
                release(BACK),
                wait(300),
                tap(TapKey::Space),
                rotate_right(4),
                wait(2000),
            ],
        },
        FieldKind::Strawberry => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(FWD_LEFT, 7.0),
                walk(LEFT, 33.25),
                walk(FWD_LEFT, 6.75),
                rotate_left(2),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(BACK_RIGHT),
                wait(700),
                tap_space(2),
                wait(1700),
                release(RIGHT),
                release(BACK),
                tap(TapKey::Space),
                rotate_right(2),
                wait(2000),
            ],
        },
        FieldKind::Stump => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 30.0),
                walk(FWD_RIGHT, 20.0),
                rotate_right(2),
                walk(FWD, 43.5),
                walk(RIGHT, 18.0),
                walk(FWD, 6.0),
                rotate_left(2),
                walk(FWD, 43.0),
                walk(FWD_RIGHT, 30.0),
                walk(RIGHT, 24.0),
                walk(BACK, 10.0),
                rotate_right(2),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(LEFT),
                wait(1850),
                tap_space(2),
                wait(2750),
                release(LEFT),
                rotate_left(2),
                hold(FWD_LEFT),
                wait(900),
                release(LEFT),
                wait(1650),
                release(FWD),
                tap(TapKey::Space),
                wait(1000),
            ],
        },
        FieldKind::Sunflower => vec![
            walk(BACK, 9.0),
            walk(BACK_RIGHT, 6.75),
            rotate_right(2),
            walk(RIGHT, 29.0),
        ],
    }
}

/// Natro Macro `paths/gtp-*.ahk`: from the ramp to a planter in the field.
pub fn planter_route(
    field: FieldKind,
    move_method: MoveMethod,
    hive_bees: u32,
) -> Vec<TravelAction> {
    match field {
        FieldKind::Bamboo => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 23.5),
                walk(FWD_RIGHT, 31.5),
                walk(RIGHT, 10.0),
                rotate_right(2),
                walk(FWD, 30.0),
                walk(LEFT, 15.0),
                walk(FWD, 3.0),
                walk(RIGHT, 1.0),
                walk(BACK, 3.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                rotate_left(2),
                convert_key(),
                hold(FWD),
                wait(800),
                tap_space(2),
                wait(3000),
                release(FWD),
                hold(LEFT),
                wait(1000),
                tap(TapKey::Space),
                release(LEFT),
                wait(1000),
                walk(LEFT, 25.0),
                walk(FWD, 30.0),
                walk(RIGHT, 1.0),
                walk(BACK, 3.0),
            ],
        },
        FieldKind::BlueFlower => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 88.875),
                walk(LEFT, 27.0),
                wait(50),
                rotate_left(2),
                walk(FWD, 15.0),
                walk(LEFT, 20.0),
                walk(FWD, 20.0),
                walk(BACK, 10.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(LEFT),
                wait(700),
                tap_space(2),
                wait(4450),
                release(LEFT),
                tap(TapKey::Space),
                wait(1000),
                rotate_left(2),
                walk(LEFT, 20.0),
                walk(FWD, 20.0),
                walk(BACK, 10.0),
            ],
        },
        FieldKind::Cactus => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(LEFT, 7.8),
                walk(BACK, 10.0),
                walk(RIGHT, 5.0),
                walk(FWD, 1.5),
                walk(LEFT, 60.0),
                walk(FWD, 49.5),
                walk(RIGHT, 40.0),
                walk(BACK, 5.0),
                walk(LEFT, 3.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(BACK_RIGHT),
                wait(890),
                tap_space(2),
                wait(2500),
                release(RIGHT),
                wait(1100),
                release(BACK),
                tap(TapKey::Space),
                rotate_left(4),
                wait(600),
                walk(FWD_RIGHT, 20.0),
                walk(RIGHT, 15.0),
                walk(BACK, 30.0),
                walk(LEFT, 3.0),
            ],
        },
        FieldKind::Clover => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 44.75),
                walk(LEFT, 52.5),
                walk(BACK_RIGHT, 2.8),
                walk(BACK, 7.7),
                walk(LEFT, 20.5),
                walk(FWD, 6.5),
                walk(FWD_LEFT, 20.0),
                walk(FWD, 3.0),
                walk(LEFT, 3.0),
                walk(RIGHT, 5.0),
                walk(FWD_RIGHT, 10.0),
                walk(BACK, 3.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(FWD_LEFT),
                wait(525),
                tap_space(2),
                wait(1250),
                release(FWD),
                wait(3000),
                release(LEFT),
                tap(TapKey::Space),
                wait(700),
                walk(FWD_LEFT, 20.0),
                walk(FWD, 3.0),
                walk(LEFT, 3.0),
                walk(RIGHT, 5.0),
                walk(FWD_RIGHT, 10.0),
                walk(BACK, 3.0),
            ],
        },
        FieldKind::Coconut => vec![
            hold(RIGHT),
            tap_hold(TapKey::Space, 100),
            advance(2.0),
            hold(FWD),
            advance(1.8),
            release(FWD),
            advance(30.0),
            release(RIGHT),
            tap_hold(TapKey::Space, 300),
            walk(RIGHT, 4.0),
            walk(FWD, 5.0),
            walk(RIGHT, 3.0),
            tap_hold(TapKey::Space, 300),
            walk(FWD, 5.0),
            walk(FWD_LEFT, 2.0),
            walk(FWD, 8.0),
            hold(FWD_RIGHT),
            advance(11.0),
            release(RIGHT),
            tap_hold(TapKey::Space, 200),
            wait(1100),
            tap_hold(TapKey::Space, 200),
            advance(18.0),
            release(FWD),
            walk(LEFT, 7.0),
        ],
        FieldKind::Dandelion => vec![
            rotate_right(1),
            walk(BACK, 39.0),
            rotate_left(3),
            walk(FWD, 51.0),
            walk(RIGHT, 6.0),
            walk(BACK, 9.0),
        ],
        FieldKind::MountainTop => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(LEFT, 7.8),
                walk(BACK, 10.0),
                walk(RIGHT, 5.0),
                walk(FWD, 1.5),
                walk(LEFT, 60.0),
                walk(RIGHT, 3.75),
                walk(FWD, 85.0),
                walk(RIGHT, 45.0),
                walk(BACK, 50.0),
                walk(RIGHT, 60.0),
                walk(LEFT, 5.0),
                walk(FWD, 7.0),
                walk(FWD_LEFT, 9.0),
                walk(FWD, 16.5),
                rotate_right(4),
            ],
            MoveMethod::Cannon => vec![TravelAction::GoToCannon, convert_key(), wait(2750)],
        },
        FieldKind::Mushroom => vec![
            walk(BACK_LEFT, 36.0),
            rotate_right(4),
            walk(FWD, 47.0),
            walk(RIGHT, 23.0),
            walk(BACK_LEFT, 3.0),
        ],
        FieldKind::Pepper => vec![
            hold(RIGHT),
            tap_hold(TapKey::Space, 100),
            advance(2.0),
            hold(FWD),
            advance(1.8),
            release(FWD),
            advance(30.0),
            release(RIGHT),
            tap_hold(TapKey::Space, 300),
            walk(RIGHT, 4.0),
            walk(FWD, 5.0),
            walk(RIGHT, 3.0),
            tap_hold(TapKey::Space, 300),
            walk(FWD, 6.0),
            walk(FWD_LEFT, 2.0),
            walk(FWD, 8.0),
            hold(FWD_RIGHT),
            advance(11.0),
            release(RIGHT),
            tap_hold(TapKey::Space, 200),
            wait(1100),
            tap_hold(TapKey::Space, 200),
            advance(18.0),
            tap_hold(TapKey::Space, 200),
            advance(20.0),
            hold(RIGHT),
            advance(9.0),
            tap_hold(TapKey::Space, 300),
            advance(1.0),
            release(FWD),
            advance(33.0),
            tap_hold(TapKey::Space, 300),
            advance(6.0),
            rotate_right(2),
            hold(FWD),
            advance(30.0),
            release(FWD),
            release(RIGHT),
            walk(FWD, 10.0),
            walk(BACK_LEFT, 10.0),
            walk(BACK, 4.0),
        ],
        FieldKind::PineTree => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(LEFT, 7.8),
                walk(BACK, 10.0),
                walk(RIGHT, 5.0),
                walk(FWD, 1.5),
                walk(LEFT, 60.0),
                walk(FWD, 45.0),
                walk(BACK, 3.0),
                walk(LEFT, 3.0),
                walk(FWD_LEFT, 47.0),
                rotate_left(2),
                walk(RIGHT, 9.0),
                walk(FWD, 9.0),
                walk(LEFT, 3.0),
                walk(BACK, 3.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(BACK_RIGHT),
                wait(925),
                tap_space(2),
                wait(5000),
                release(BACK),
                release(RIGHT),
                tap(TapKey::Space),
                wait(1000),
                rotate_right(3),
                hold(FWD),
                tap_hold(TapKey::Space, 300),
                tap(TapKey::Space),
                wait(2000),
                release(FWD),
                rotate_left(1),
                walk(RIGHT, 15.0),
                walk(FWD, 15.0),
                walk(LEFT, 3.0),
                walk(BACK, 3.0),
            ],
        },
        FieldKind::Pineapple => {
            if move_method == MoveMethod::Cannon && hive_bees >= 25 {
                vec![
                    TravelAction::GoToCannon,
                    convert_key(),
                    wait(500),
                    rotate_right(4),
                    hold(RIGHT),
                    wait(1000),
                    tap(TapKey::Space),
                    wait(500),
                    tap(TapKey::Space),
                    wait(2900),
                    release(RIGHT),
                    hold(FWD_LEFT),
                    wait(1600),
                    tap(TapKey::Space),
                    wait(1000),
                    advance(14.0),
                    release(FWD_LEFT),
                    walk(FWD, 10.0),
                    walk(BACK_RIGHT, 7.0),
                ]
            } else {
                vec![
                    walk(BACK_LEFT, 67.5),
                    rotate_right(4),
                    walk(FWD, 30.0),
                    walk(FWD_RIGHT, 20.0),
                    rotate_right(2),
                    walk(FWD, 43.5),
                    walk(RIGHT, 18.0),
                    walk(FWD, 6.0),
                    rotate_left(2),
                    walk(FWD, 66.0),
                    walk(FWD_LEFT, 19.0),
                    walk(BACK_RIGHT, 7.0),
                ]
            }
        }
        FieldKind::Pumpkin => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(LEFT, 7.8),
                walk(BACK, 10.0),
                walk(RIGHT, 5.0),
                walk(FWD, 1.5),
                walk(LEFT, 60.0),
                walk(RIGHT, 3.75),
                walk(FWD, 45.0),
                walk(FWD_RIGHT, 40.0),
                walk(RIGHT, 10.0),
                walk(LEFT, 3.0),
                walk(BACK, 3.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(BACK_RIGHT),
                wait(890),
                tap_space(2),
                wait(2500),
                release(RIGHT),
                wait(1100),
                release(BACK),
                tap(TapKey::Space),
                rotate_left(4),
                wait(600),
                walk(FWD, 35.0),
                walk(RIGHT, 30.0),
                walk(LEFT, 3.0),
                walk(BACK, 3.0),
            ],
        },
        FieldKind::Rose => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(LEFT, 7.8),
                walk(BACK, 10.0),
                walk(RIGHT, 5.0),
                walk(FWD, 1.5),
                walk(LEFT, 60.0),
                walk(RIGHT, 3.75),
                walk(FWD, 38.0),
                rotate_left(4),
                walk(RIGHT, 14.0),
                walk(FWD_LEFT, 15.0),
                walk(BACK, 1.0),
                wait(200),
                walk(RIGHT, 16.0),
                walk(FWD, 49.0),
                rotate_left(4),
                walk(RIGHT, 10.0),
                walk(FWD_RIGHT, 12.0),
                walk(BACK_LEFT, 7.0),
                rotate_left(2),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(RIGHT),
                wait(550),
                tap_space(2),
                wait(2500),
                release(RIGHT),
                tap(TapKey::Space),
                rotate_left(4),
                wait(1000),
                walk(FWD, 17.0),
                walk(RIGHT, 10.0),
                walk(FWD_RIGHT, 8.0),
                walk(FWD, 8.0),
                walk(BACK_LEFT, 7.0),
                rotate_left(2),
            ],
        },
        FieldKind::Spider => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 37.5),
                walk(FWD_LEFT, 38.0),
                walk(BACK_RIGHT, 9.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(BACK),
                wait(1050),
                tap_space(2),
                wait(300),
                release(BACK),
                tap(TapKey::Space),
                rotate_left(4),
                wait(1500),
                walk(FWD, 20.0),
                walk(FWD_LEFT, 10.0),
                walk(LEFT, 10.0),
                walk(BACK_RIGHT, 9.0),
            ],
        },
        FieldKind::Strawberry => match move_method {
            MoveMethod::Walk => vec![
                walk(BACK_LEFT, 67.5),
                rotate_right(4),
                walk(FWD, 31.0),
                walk(FWD_LEFT, 7.0),
                walk(LEFT, 30.25),
                walk(FWD_LEFT, 35.0),
                walk(BACK_RIGHT, 3.0),
            ],
            MoveMethod::Cannon => vec![
                TravelAction::GoToCannon,
                convert_key(),
                hold(BACK_RIGHT),
                wait(750),
                tap_space(2),
                wait(1000),
                release(RIGHT),
                release(BACK),
                wait(800),
                tap(TapKey::Space),
                rotate_right(2),
                wait(2000),
                walk(FWD_RIGHT, 10.0),
                walk(RIGHT, 15.0),
                walk(FWD, 15.0),
                walk(BACK_LEFT, 3.0),
            ],
        },
        FieldKind::Stump => {
            if move_method == MoveMethod::Cannon && hive_bees >= 25 {
                vec![
                    TravelAction::GoToCannon,
                    convert_key(),
                    hold(LEFT),
                    wait(1800),
                    tap_space(2),
                    wait(2750),
                    release(LEFT),
                    rotate_left(2),
                    hold(FWD_LEFT),
                    wait(900),
                    release(LEFT),
                    wait(1500),
                    release(FWD),
                    tap(TapKey::Space),
                    wait(1000),
                ]
            } else {
                vec![
                    walk(BACK_LEFT, 67.5),
                    rotate_right(4),
                    walk(FWD, 30.0),
                    walk(FWD_RIGHT, 20.0),
                    rotate_right(2),
                    walk(FWD, 43.5),
                    walk(RIGHT, 18.0),
                    walk(FWD, 6.0),
                    rotate_left(2),
                    walk(FWD, 43.0),
                    walk(FWD_RIGHT, 30.0),
                    walk(RIGHT, 50.0),
                    walk(BACK_LEFT, 14.0),
                    walk(LEFT, 10.0),
                    rotate_right(2),
                ]
            }
        }
        FieldKind::Sunflower => vec![
            walk(BACK, 14.0),
            rotate_right(1),
            walk(RIGHT, 25.0),
            walk(FWD, 15.0),
            walk(BACK, 9.0),
            rotate_right(1),
        ],
    }
}

/// Natro Macro `paths/gtc-blender.ahk` (after the respawn): `nm_gotoRamp`
/// followed by the Walk or Cannon branch to the Blender.
pub fn blender_collect_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 31.0),
            walk(LEFT, 7.8),
            walk(BACK, 10.0),
            walk(RIGHT, 5.0),
            walk(FWD, 1.5),
            walk(LEFT, 60.0),
            walk(RIGHT, 3.75),
            walk(FWD, 38.0),
            rotate_left(4),
            walk(RIGHT, 14.0),
            walk(FWD_LEFT, 15.0),
            walk(BACK, 1.0),
            wait(200),
            walk(RIGHT, 25.0),
            wait(200),
            rotate_right(2),
            wait(200),
            walk(FWD, 15.0),
            walk(FWD_RIGHT, 1.0),
            walk(FWD, 7.0),
            walk(BACK, 3.0),
            walk(LEFT, 26.0),
            walk(FWD_LEFT, 1.0),
            wait(300),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            hold(BACK_RIGHT),
            wait(925),
            tap_space(2),
            wait(2850),
            release(BACK),
            wait(1450),
            tap(TapKey::Space),
            release(RIGHT),
            wait(600),
            walk(FWD_LEFT, 10.0),
            walk(FWD_LEFT, 10.0),
            walk(BACK, 1.0),
            wait(200),
            walk(RIGHT, 25.0),
            wait(200),
            rotate_right(2),
            wait(200),
            walk(FWD, 15.0),
            walk(FWD_RIGHT, 1.0),
            walk(FWD, 7.0),
            walk(BACK, 3.0),
            walk(LEFT, 26.0),
            walk(FWD_LEFT, 1.0),
            wait(300),
        ]),
    }
    actions
}

/// Natro Macro `paths/gtb-blue.ahk`, `gtb-red.ahk` and `gtb-mountain.ahk`
/// (after `nm_gotoRamp`): travel from the hive to a field booster.
pub fn booster_route(
    kind: crate::core::boost::BoosterKind,
    hive_slot: u32,
    move_method: MoveMethod,
) -> Vec<TravelAction> {
    use crate::core::boost::BoosterKind;
    if kind == BoosterKind::Coconut {
        return coconut_dis_route(hive_slot);
    }
    let mut actions = hive_to_ramp(hive_slot);
    match (kind, move_method) {
        (BoosterKind::Blue, MoveMethod::Walk) => actions.extend([
            walk(BACK_LEFT, 88.875),
            walk(LEFT, 27.0),
            wait(50),
            rotate_left(2),
            walk(FWD, 50.0),
        ]),
        (BoosterKind::Blue, MoveMethod::Cannon) => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            hold(LEFT),
            wait(700),
            tap_space(2),
            wait(4450),
            release(LEFT),
            tap(TapKey::Space),
            wait(1000),
            rotate_left(2),
            walk(BACK_LEFT, 4.0),
            walk(FWD_LEFT, 8.0),
            walk(FWD, 6.0),
            walk(BACK, 5.0),
            walk(RIGHT, 8.0),
            walk(FWD, 30.0),
        ]),
        (BoosterKind::Red, MoveMethod::Walk) => actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 31.5),
            walk(LEFT, 9.0),
            walk(BACK, 9.0),
            walk(LEFT, 58.5),
            walk(FWD, 49.5),
            walk(LEFT, 20.25),
            rotate_right(4),
            walk(FWD, 60.75),
            rotate_right(2),
            walk(BACK, 9.0),
            walk(BACK_RIGHT, 15.75),
            walk(LEFT, 29.7),
            walk(FWD, 11.25),
            walk(LEFT, 13.5),
        ]),
        (BoosterKind::Red, MoveMethod::Cannon) => actions.extend([
            TravelAction::GoToCannon,
            TravelAction::HoldTap { key: TapKey::Space },
            hold(RIGHT),
            wait(100),
            TravelAction::ReleaseTap { key: TapKey::Space },
            advance(2.0),
            hold(FWD),
            advance(1.8),
            release(FWD),
            advance(30.0),
            TravelAction::HoldTap { key: TapKey::Space },
            wait(300),
            TravelAction::ReleaseTap { key: TapKey::Space },
            hold(FWD),
            advance(4.0),
            release(FWD),
            advance(3.0),
            release(RIGHT),
            rotate_right(2),
            TravelAction::HoldTap { key: TapKey::Space },
            wait(100),
            TravelAction::ReleaseTap { key: TapKey::Space },
            walk(FWD, 3.0),
            wait(1000),
            TravelAction::HoldTap { key: TapKey::Space },
            hold(RIGHT),
            wait(100),
            TravelAction::ReleaseTap { key: TapKey::Space },
            wait(300),
            tap(TapKey::Space),
            release(RIGHT),
            wait(1000),
            walk(FWD_RIGHT, 8.0),
            walk(FWD, 1.0),
            walk(RIGHT, 6.75),
            wait(1000),
            rotate_right(4),
            wait(100),
            walk(FWD, 9.0),
            walk(FWD_LEFT, 3.0),
            walk(FWD_RIGHT, 5.0),
        ]),
        (BoosterKind::Mountain, MoveMethod::Walk) => actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 31.5),
            walk(LEFT, 9.0),
            walk(BACK, 9.0),
            walk(LEFT, 58.5),
            walk(FWD, 49.5),
            walk(LEFT, 3.375),
            walk(FWD, 36.0),
            walk(RIGHT, 54.0),
            walk(BACK, 54.0),
            walk(RIGHT, 58.5),
            walk(FWD_LEFT, 15.75),
            walk(FWD, 13.5),
            rotate_right(4),
            walk(RIGHT, 27.0),
            walk(BACK, 18.0),
            walk(RIGHT, 27.0),
        ]),
        (BoosterKind::Mountain, MoveMethod::Cannon) => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            wait(3000),
            walk(RIGHT, 40.5),
        ]),
        (BoosterKind::Coconut, _) => unreachable!(),
    }
    match kind {
        BoosterKind::Blue => actions.extend([
            tap_hold(TapKey::Space, 100),
            walk(FWD, 6.0),
            walk(RIGHT, 5.0),
            walk(BACK_RIGHT, 9.0),
            walk(RIGHT, 4.0),
            walk(LEFT, 2.0),
            walk(BACK, 21.0),
            walk(FWD_LEFT, 3.4),
            walk(LEFT, 16.0),
        ]),
        BoosterKind::Red | BoosterKind::Mountain | BoosterKind::Coconut => {}
    }
    actions
}

/// Movement Natro performs after using a field booster: walk 8 tiles away
/// from the booster, with Red's extra leaderboard-avoidance diagonal.
pub fn booster_post_use_route(
    kind: crate::core::boost::BoosterKind,
    base_speed: f64,
) -> Vec<TravelAction> {
    use crate::core::boost::BoosterKind;
    let mut actions = match kind {
        BoosterKind::Mountain => vec![walk(LEFT, 8.0)],
        BoosterKind::Red => vec![walk(BACK, 8.0)],
        BoosterKind::Blue => vec![walk(RIGHT, 8.0)],
        BoosterKind::Coconut => Vec::new(),
    };
    if kind == BoosterKind::Red {
        let scaled = ((18.0 / base_speed.max(0.1)) * 1000.0).round() / 1000.0;
        actions.push(TravelAction::Move {
            keys: FWD_RIGHT,
            millis: (2000.0 * scaled).max(0.0) as u64,
        });
    }
    actions
}

/// Natro Macro `paths/gtc-coconutdis.ahk`.
pub fn coconut_dis_route(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    actions.extend([
        TravelAction::HoldTap { key: TapKey::Space },
        hold(RIGHT),
        wait(100),
        TravelAction::ReleaseTap { key: TapKey::Space },
        advance(2.0),
        hold(FWD),
        advance(1.8),
        release(FWD),
        advance(30.0),
        release(RIGHT),
        TravelAction::HoldTap { key: TapKey::Space },
        wait(300),
        TravelAction::ReleaseTap { key: TapKey::Space },
        walk(RIGHT, 4.0),
        walk(FWD, 5.0),
        walk(RIGHT, 3.0),
        TravelAction::HoldTap { key: TapKey::Space },
        wait(300),
        TravelAction::ReleaseTap { key: TapKey::Space },
        walk(FWD, 6.0),
        walk(FWD_LEFT, 2.0),
        walk(FWD, 8.0),
        hold(FWD_RIGHT),
        advance(11.0),
        TravelAction::HoldTap { key: TapKey::Space },
        release(RIGHT),
        wait(200),
        TravelAction::ReleaseTap { key: TapKey::Space },
        wait(1100),
        TravelAction::HoldTap { key: TapKey::Space },
        wait(200),
        TravelAction::ReleaseTap { key: TapKey::Space },
        walk(FWD, 4.0),
        rotate_left(1),
        walk(FWD, 30.0),
        wait(100),
        rotate_right(1),
        walk(LEFT, 15.7),
        walk(FWD, 8.0),
    ]);
    actions
}

/// Natro Macro `paths/gtc-stickerstack.ahk`.
pub fn sticker_stack_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            hold(RIGHT),
            wait(1200),
            tap_space(2),
            release(RIGHT),
            wait(6000),
            walk(RIGHT, 22.0),
            walk(LEFT, 7.0),
            walk(BACK, 11.0),
            TravelAction::HoldTap { key: TapKey::Space },
            hold(BACK),
            advance(1.5),
            release(BACK),
            TravelAction::ReleaseTap { key: TapKey::Space },
            walk(BACK, 1.5),
            TravelAction::HoldTap { key: TapKey::Space },
            hold(BACK),
            advance(1.5),
            release(BACK),
            TravelAction::ReleaseTap { key: TapKey::Space },
            walk(BACK, 9.0),
            walk(LEFT, 9.0),
            wait(2000),
        ]),
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 31.5),
            walk(LEFT, 9.0),
            walk(BACK, 9.0),
            walk(LEFT, 58.5),
            walk(FWD, 49.5),
            walk(BACK_LEFT, 2.25),
            walk(LEFT, 36.0),
            rotate_left(2),
            hold(FWD),
            TravelAction::HoldTap { key: TapKey::Space },
            wait(300),
            TravelAction::ReleaseTap { key: TapKey::Space },
            wait(500),
            rotate_right(2),
            wait(1000),
            TravelAction::HoldTap { key: TapKey::Space },
            wait(300),
            TravelAction::ReleaseTap { key: TapKey::Space },
            advance(6.0),
            release(FWD),
            walk(RIGHT, 6.0),
            walk(FWD, 7.0),
            walk(LEFT, 6.0),
            walk(RIGHT, 3.0),
            walk(FWD, 32.0),
            walk(BACK, 4.0),
            walk(LEFT, 8.0),
            tap_hold(TapKey::Space, 100),
            walk(LEFT, 4.0),
            wait(500),
            tap_hold(TapKey::Space, 100),
            walk(LEFT, 6.0),
            rotate_right(4),
            walk(FWD, 12.0),
            tap_hold(TapKey::Space, 100),
            walk(FWD_LEFT, 14.0),
            walk(FWD, 3.0),
        ]),
    }
    actions
}

/// Natro Macro `paths/gtc-stickerPrinter.ahk`.
pub fn sticker_printer_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 31.0),
            walk(LEFT, 7.8),
            walk(BACK, 10.0),
            walk(RIGHT, 5.0),
            walk(FWD, 1.5),
            walk(LEFT, 60.0),
            walk(RIGHT, 3.75),
            walk(FWD, 85.0),
            walk(RIGHT, 45.0),
            walk(BACK, 50.0),
            walk(RIGHT, 60.0),
            walk(FWD_LEFT, 15.75),
            walk(FWD, 18.0),
            rotate_right(4),
            walk(LEFT, 31.0),
            walk(BACK, 3.0),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            wait(4000),
            walk(LEFT, 31.0),
            walk(BACK, 3.0),
        ]),
    }
    actions
}

/// Natro Macro `paths/gtc-WindShrine.ahk`: from the hive/ramp to the Wind
/// Shrine donation dialog.
pub fn wind_shrine_route(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    actions.extend([
        hold(RIGHT),
        tap_hold(TapKey::Space, 100),
        advance(2.0),
        hold(FWD),
        advance(1.8),
        release(FWD),
        advance(30.0),
        release(RIGHT),
        tap_hold(TapKey::Space, 300),
        walk(RIGHT, 4.0),
        walk(FWD, 5.0),
        walk(RIGHT, 3.0),
        tap_hold(TapKey::Space, 300),
        walk(FWD, 6.0),
        walk(FWD_LEFT, 2.0),
        walk(FWD, 8.0),
        hold(FWD_RIGHT),
        advance(11.0),
        release(RIGHT),
        tap_hold(TapKey::Space, 200),
        wait(1100),
        tap_hold(TapKey::Space, 200),
        advance(18.0),
        tap_hold(TapKey::Space, 200),
        wait(200),
        walk(FWD_RIGHT, 21.0),
        tap_hold(TapKey::Space, 300),
        walk(FWD, 3.0),
        walk(RIGHT, 19.5),
        tap_hold(TapKey::Space, 300),
        walk(RIGHT, 3.0),
        rotate_right(2),
        wait(200),
        walk(FWD_RIGHT, 13.0),
        walk(RIGHT, 10.0),
        tap_hold(TapKey::LShift, 50),
        tap_hold(TapKey::Space, 2000),
        tap_hold(TapKey::LShift, 20),
        wait(1000),
        TravelAction::HoldTap { key: TapKey::Space },
        wait(120),
        hold(RIGHT),
        wait(130),
        TravelAction::ReleaseTap { key: TapKey::Space },
        release(RIGHT),
        walk(RIGHT, 13.0),
        wait(750),
    ]);
    actions
}

/// Wind Shrine loot sweep from `nm_shrine`'s `gatherloot` movement string.
pub fn wind_shrine_loot_route() -> Vec<TravelAction> {
    let mut actions = vec![
        walk(FWD_RIGHT, 7.0),
        walk(FWD, 10.0),
        walk(FWD_RIGHT, 10.0),
        walk(BACK, 7.0),
        walk(RIGHT, 2.0),
        walk(BACK, 3.75),
        walk(LEFT, 3.0),
    ];
    for _ in 0..4 {
        actions.extend([
            walk(LEFT, 5.0),
            walk(BACK, 1.5),
            walk(RIGHT, 5.0),
            walk(BACK, 1.5),
        ]);
    }
    for _ in 0..2 {
        actions.extend([
            walk(LEFT, 15.0),
            walk(FWD, 1.0),
            walk(RIGHT, 15.0),
            walk(FWD, 1.0),
        ]);
    }
    actions.push(walk(LEFT, 15.0));
    for _ in 0..4 {
        actions.extend([
            walk(FWD, 1.5),
            walk(RIGHT, 5.0),
            walk(FWD, 1.5),
            walk(LEFT, 5.0),
        ]);
    }
    actions
}

/// Natro Macro `nm_gotoRamp` followed by `paths/gtp-*.ahk`.
pub fn hive_to_planter(
    field: FieldKind,
    hive_slot: u32,
    move_method: MoveMethod,
    hive_bees: u32,
) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    actions.extend(planter_route(field, move_method, hive_bees));
    actions
}

fn hive_pad_switch(hive_slot: u32) -> Vec<TravelAction> {
    if hive_slot == 3 {
        vec![walk(BACK, 2.7)]
    } else {
        vec![walk(BACK, 1.5), walk(RIGHT, 35.0), walk(BACK, 2.7)]
    }
}

fn yellow_cannon_to_hive() -> Vec<TravelAction> {
    vec![
        tap_hold(TapKey::Space, 50),
        walk(RIGHT, 4.0),
        wait(1100),
        convert_key(),
        wait(3000),
        walk(FWD, 34.0),
    ]
}

fn long_glider_walk() -> Vec<TravelAction> {
    vec![
        walk(FWD, 12.0),
        walk(RIGHT, 8.0),
        rotate_right(2),
        hold(FWD),
        tap_hold(TapKey::Space, 200),
        release(FWD),
        walk(FWD, 30.0),
        walk(BACK, 3.0),
        rotate_left(2),
        walk(FWD, 30.0),
        walk(BACK, 4.5),
        walk(RIGHT, 40.5),
        walk(FWD, 40.5),
        walk(RIGHT, 34.5),
        walk(FWD, 27.0),
    ]
}

// shortcut: Natro's SetKeyDelay 150 pacing is approximated as 170 ms taps plus 50 ms gaps; re-check in game if turns drift.
fn rotated_hive_tap(key: TapKey, times: u8, hold_ms: u64, gap_ms: u64) -> Vec<TravelAction> {
    let mut actions = Vec::new();
    for _ in 0..times {
        actions.push(tap_hold(key, hold_ms));
        actions.push(wait(gap_ms));
    }
    actions
}

/// Natro Macro `paths/wf-*.ahk`: walk from the field back to the player's
/// hive after gathering. `hive_bees` and `move_method` select the same
/// branches as in Natro; the route ends next to the hive pad.
pub fn walk_from_field(
    field: FieldKind,
    hive_slot: u32,
    hive_bees: u32,
    move_method: MoveMethod,
) -> Vec<TravelAction> {
    match field {
        FieldKind::Bamboo | FieldKind::BlueFlower => {
            let mut actions = if field == FieldKind::Bamboo {
                vec![
                    walk(LEFT, 15.0),
                    walk(FWD, 25.0),
                    walk(RIGHT, 7.0),
                    walk(BACK, 5.0),
                    walk(RIGHT, 15.0),
                    walk(FWD, 3.0),
                    walk(RIGHT, 17.0),
                    walk(LEFT, 8.0),
                    walk(RIGHT, 8.0),
                    walk(FWD, 45.0),
                    walk(RIGHT, 10.0),
                    walk(BACK, 4.0),
                    walk(LEFT, 3.0),
                ]
            } else {
                vec![
                    walk(RIGHT, 18.0),
                    walk(LEFT, 8.0),
                    walk(FWD, 65.0),
                    walk(RIGHT, 10.0),
                    walk(BACK, 4.0),
                    walk(LEFT, 3.0),
                ]
            };
            actions.extend([
                rotate_right(2),
                wait(200),
                tap_hold(TapKey::E, 50),
                wait(1500),
                walk(RIGHT, 5.0),
                walk(LEFT, 2.0),
                walk(BACK_LEFT, 5.0),
                walk(LEFT, 22.0),
                walk(RIGHT, 3.0),
                walk(BACK, 8.0),
                walk(LEFT, 10.0),
                walk(RIGHT, 10.0),
                walk(FWD, 5.0),
                walk(BACK, 4.0),
            ]);
            actions
        }
        FieldKind::Cactus => {
            let mut actions = vec![
                walk(BACK, 8.0),
                walk(BACK_LEFT, 10.0),
                walk(BACK, 14.5),
                walk(LEFT, 28.0),
                walk(FWD, 36.0),
                walk(RIGHT, 3.0),
                walk(FWD, 4.0),
                walk(LEFT, 4.0),
                walk(FWD, 27.0),
                walk(FWD_LEFT, 2.75),
                walk(FWD, 90.0),
            ];
            actions.extend(hive_pad_switch(hive_slot));
            actions
        }
        FieldKind::Clover => {
            let mut actions = vec![
                walk(FWD, 18.0),
                walk(RIGHT, 36.0),
                walk(BACK, 4.5),
                walk(RIGHT, 50.5),
                walk(FWD, 36.0),
            ];
            actions.extend(hive_pad_switch(hive_slot));
            actions
        }
        FieldKind::Coconut => vec![
            walk(RIGHT, 20.25),
            hold(BACK),
            advance(22.5),
            tap_hold(TapKey::Space, 50),
            advance(31.5),
            release(BACK),
            walk(LEFT, 33.75),
            walk(FWD, 13.5),
            walk(BACK, 1.5),
            walk(RIGHT, 10.0),
            walk(BACK, 2.7),
        ],
        FieldKind::Dandelion => vec![
            rotate_right(2),
            walk(FWD, 13.5),
            walk(RIGHT, 42.0),
            walk(FWD, 28.0),
            walk(BACK, 1.5),
            walk(RIGHT, 35.0),
            walk(BACK, 2.7),
        ],
        FieldKind::MountainTop => {
            let mut actions = Vec::new();
            for _ in 0..15 {
                actions.push(walk(BACK, 3.0));
                actions.push(walk(LEFT, 1.0));
            }
            actions.extend([
                walk(FWD_RIGHT, 36.0),
                walk(FWD, 100.0),
                walk(RIGHT, 32.0),
                walk(FWD, 37.0),
            ]);
            actions.extend(hive_pad_switch(hive_slot));
            actions
        }
        FieldKind::Mushroom => {
            let mut actions = vec![
                walk(FWD, 13.5),
                walk(LEFT, 27.0),
                rotate_left(4),
                walk(LEFT, 11.5),
                walk(FWD, 72.0),
            ];
            actions.extend(hive_pad_switch(hive_slot));
            actions
        }
        FieldKind::Pepper => vec![
            walk(RIGHT, 42.0),
            rotate_left(4),
            walk(FWD, 45.0),
            walk(LEFT, 50.0),
            walk(FWD, 49.0),
            rotate_right(2),
            walk(FWD, 13.5),
            walk(BACK, 1.5),
            walk(RIGHT, 10.0),
            walk(BACK, 2.7),
        ],
        FieldKind::Pineapple => {
            let mut actions = vec![
                walk(FWD, 18.0),
                walk(RIGHT, 31.5),
                walk(LEFT, 4.0),
                walk(BACK, 10.0),
                walk(RIGHT, 4.0),
                rotate_left(4),
                walk(FWD, 60.0),
                walk(BACK, 5.5),
                walk(RIGHT, 10.0),
            ];
            if hive_bees < 12 {
                actions.extend(long_glider_walk());
            } else {
                actions.extend(yellow_cannon_to_hive());
            }
            actions.extend(hive_pad_switch(hive_slot));
            actions
        }
        FieldKind::PineTree => {
            if hive_bees < 25 || move_method == MoveMethod::Walk {
                let mut actions = vec![
                    walk(FWD, 31.0),
                    walk(RIGHT, 75.0),
                    rotate_left(4),
                    wait(50),
                    walk(FWD, 20.0),
                    walk(FWD_LEFT, 3.0),
                    walk(FWD, 18.0),
                    walk(FWD_RIGHT, 6.0),
                    walk(RIGHT, 10.0),
                    walk(LEFT, 2.0),
                    hold(FWD),
                    advance(6.0),
                    tap_hold(TapKey::Space, 200),
                    advance(108.0),
                    release(FWD),
                ];
                actions.extend(hive_pad_switch(hive_slot));
                actions
            } else {
                let mut actions = vec![
                    walk(FWD, 30.0),
                    walk(LEFT, 25.0),
                    walk(FWD, 2.0),
                    walk(BACK, 30.0),
                    walk(BACK_RIGHT, 23.0),
                    walk(BACK, 7.0),
                    walk(RIGHT, 5.0),
                    walk(BACK, 12.0),
                    tap_hold(TapKey::Space, 100),
                    walk(BACK, 9.5),
                    walk(RIGHT, 4.0),
                    wait(200),
                    tap(TapKey::LShift),
                ];
                actions.extend(rotated_hive_tap(TapKey::Period, 4, 170, 50));
                actions.push(wait(100));
                actions.push(tap_hold(TapKey::E, 10));
                actions.push(wait(10));
                for _ in 0..2 {
                    actions.push(tap_hold(TapKey::Space, 200));
                    actions.push(wait(200));
                }
                actions.extend([
                    wait(3800),
                    tap_hold(TapKey::Space, 100),
                    wait(500),
                    tap(TapKey::LShift),
                    walk(BACK, 3.3),
                    walk(RIGHT, 3.0),
                    walk(FWD, 1.0),
                    walk(RIGHT, 32.0),
                    walk(FWD, 5.0),
                    walk(BACK, 4.0),
                ]);
                actions
            }
        }
        FieldKind::Pumpkin => {
            let mut actions = vec![
                walk(RIGHT, 9.0),
                rotate_left(4),
                walk(BACK, 9.0),
                hold(BACK),
                hold(LEFT),
                wait(2000),
                tap_hold(TapKey::Space, 200),
                wait(2000),
                release(BACK),
                release(LEFT),
                walk(FWD, 36.0),
                walk(FWD_RIGHT, 4.5),
                walk(FWD_LEFT, 4.5),
                walk(FWD, 27.0),
                walk(FWD_LEFT, 3.0),
                walk(FWD, 85.5),
            ];
            actions.extend(hive_pad_switch(hive_slot));
            actions
        }
        FieldKind::Rose => vec![
            walk(FWD, 12.0),
            walk(LEFT, 20.0),
            walk(RIGHT, 8.0),
            rotate_left(2),
            walk(LEFT, 35.0),
            walk(FWD, 41.0),
            walk(LEFT, 9.0),
            walk(FWD, 28.0),
            walk(LEFT, 8.0),
            walk(FWD_LEFT, 6.0),
            walk(FWD, 6.0),
            walk(BACK, 1.5),
            walk(RIGHT, 35.0),
            walk(BACK, 2.7),
        ],
        FieldKind::Spider => {
            let mut actions = vec![
                walk(FWD, 22.5),
                walk(LEFT, 27.0),
                rotate_left(4),
                walk(FWD, 64.0),
                walk(FWD_RIGHT, 5.5),
                walk(FWD, 36.0),
            ];
            actions.extend(hive_pad_switch(hive_slot));
            actions
        }
        FieldKind::Strawberry => {
            let mut actions = vec![
                rotate_left(2),
                walk(BACK, 12.0),
                walk(BACK_LEFT, 15.0),
                walk(LEFT, 18.0),
                walk(FWD, 15.0),
                walk(LEFT, 6.0),
                walk(FWD, 95.0),
            ];
            actions.extend(hive_pad_switch(hive_slot));
            actions
        }
        FieldKind::Stump => {
            let mut actions = vec![
                walk(RIGHT, 40.5),
                rotate_right(2),
                walk(RIGHT, 22.5),
                walk(BACK, 22.5),
                walk(RIGHT, 13.0),
                walk(FWD, 40.5),
                walk(BACK, 5.5),
                walk(RIGHT, 10.0),
            ];
            if hive_bees < 12 {
                actions.extend(long_glider_walk());
            } else {
                actions.extend(yellow_cannon_to_hive());
            }
            actions.extend(hive_pad_switch(hive_slot));
            actions
        }
        FieldKind::Sunflower => vec![
            rotate_left(2),
            walk(RIGHT, 13.5),
            walk(FWD, 45.0),
            walk(BACK, 2.25),
            walk(FWD_LEFT, 25.0),
            walk(FWD, 13.5),
            walk(BACK, 1.5),
            walk(RIGHT, 10.0),
            walk(BACK, 2.7),
        ],
    }
}

const SPRINKLER_REST_MS: u64 = 500;

fn jump_sprinkler() -> TravelAction {
    TravelAction::JumpSprinkler
}

/// Natro's `MoveSpeedFactor := round(18/MoveSpeedNum, 2)` from
/// `nm_setSprinkler`.
fn move_factor(base_speed: f64) -> f64 {
    (18.0 / base_speed * 100.0).round() / 100.0
}

fn scaled_move(keys: &'static [MovementKey], raw_ms: f64, factor: f64) -> TravelAction {
    TravelAction::Move {
        keys,
        millis: (raw_ms * factor).round() as u64,
    }
}

/// Field dimensions used by Natro's `nm_setSprinkler` (`flen`, `fwid` for
/// `dist = 10`).
fn sprinkler_dimensions(field: FieldKind) -> (f64, f64) {
    match field {
        FieldKind::Sunflower => (1250.0, 2000.0),
        FieldKind::Dandelion => (2500.0, 1000.0),
        FieldKind::Mushroom => (1250.0, 1750.0),
        FieldKind::BlueFlower => (2750.0, 750.0),
        FieldKind::Clover => (2000.0, 1500.0),
        FieldKind::Spider => (2000.0, 2000.0),
        FieldKind::Strawberry => (1500.0, 2000.0),
        FieldKind::Bamboo => (3000.0, 1250.0),
        FieldKind::Pineapple => (1750.0, 3000.0),
        FieldKind::Stump => (1500.0, 1500.0),
        FieldKind::Cactus | FieldKind::Pumpkin => (1500.0, 2500.0),
        FieldKind::PineTree => (2500.0, 1750.0),
        FieldKind::Rose => (2500.0, 1500.0),
        FieldKind::MountainTop => (2250.0, 1500.0),
        FieldKind::Pepper | FieldKind::Coconut => (1500.0, 2250.0),
    }
}

/// Natro Macro `nm_setSprinkler`: from the field centre, walk to the field's
/// configured sprinkler position, place the selected sprinkler type with the
/// same relative moves as Natro, then apply the field's camera rotation.
pub fn sprinkler_route(
    field: FieldKind,
    kind: SprinklerKind,
    base_speed: f64,
    options: FieldRouteOptions,
) -> Vec<TravelAction> {
    if kind == SprinklerKind::None {
        return Vec::new();
    }
    let loc = options.sprinkler_location;
    let upper = matches!(
        loc,
        SprinklerLocation::UpperLeft | SprinklerLocation::Upper | SprinklerLocation::UpperRight
    );
    let lower = matches!(
        loc,
        SprinklerLocation::LowerLeft | SprinklerLocation::Lower | SprinklerLocation::LowerRight
    );
    let left = matches!(
        loc,
        SprinklerLocation::UpperLeft | SprinklerLocation::LowerLeft | SprinklerLocation::Left
    );
    let right = matches!(
        loc,
        SprinklerLocation::UpperRight | SprinklerLocation::LowerRight | SprinklerLocation::Right
    );
    let factor = move_factor(base_speed);
    let (flen, fwid) = sprinkler_dimensions(field);
    let scale = options.sprinkler_distance as f64 / 10.0;
    let flen = flen * scale;
    let fwid = fwid * scale;

    let mut actions = Vec::new();
    if upper {
        actions.push(scaled_move(FWD, flen, factor));
    } else if lower {
        actions.push(scaled_move(BACK, flen, factor));
    }
    if left {
        actions.push(scaled_move(LEFT, fwid, factor));
    } else if right {
        actions.push(scaled_move(RIGHT, fwid, factor));
    }
    if loc == SprinklerLocation::Center {
        actions.push(wait(1000));
    }

    if matches!(kind, SprinklerKind::Basic | SprinklerKind::Supreme) {
        actions.push(tap_hold(TapKey::One, TAP_HOLD_MS));
        return actions;
    }

    actions.push(jump_sprinkler());
    actions.push(scaled_move(if upper { BACK } else { FWD }, 1000.0, factor));
    actions.push(wait(SPRINKLER_REST_MS));
    actions.push(jump_sprinkler());
    if kind == SprinklerKind::Silver {
        actions.push(scaled_move(if upper { FWD } else { BACK }, 1000.0, factor));
        return actions;
    }

    actions.push(scaled_move(if left { RIGHT } else { LEFT }, 1000.0, factor));
    actions.push(wait(SPRINKLER_REST_MS));
    actions.push(jump_sprinkler());
    if kind == SprinklerKind::Golden {
        let diagonal = match (upper, left) {
            (true, true) => FWD_LEFT,
            (true, false) => FWD_RIGHT,
            (false, true) => BACK_LEFT,
            (false, false) => BACK_RIGHT,
        };
        actions.push(scaled_move(diagonal, 1400.0, factor));
        return actions;
    }

    actions.push(scaled_move(if upper { FWD } else { BACK }, 1000.0, factor));
    actions.push(wait(SPRINKLER_REST_MS));
    actions.push(jump_sprinkler());
    actions.push(scaled_move(if left { LEFT } else { RIGHT }, 1000.0, factor));
    actions
}

fn field_camera_rotation(options: FieldRouteOptions) -> Vec<TravelAction> {
    match options.rotate_direction {
        RotateDirection::None => Vec::new(),
        RotateDirection::Left => vec![rotate_left(options.rotate_turns)],
        RotateDirection::Right => vec![rotate_right(options.rotate_turns)],
    }
}

/// Natro rotates the field camera back before walking to the hive.
fn field_camera_reset(options: FieldRouteOptions) -> Vec<TravelAction> {
    match options.rotate_direction {
        RotateDirection::None => Vec::new(),
        RotateDirection::Left => vec![rotate_right(options.rotate_turns)],
        RotateDirection::Right => vec![rotate_left(options.rotate_turns)],
    }
}

/// Complete route after `Esc -> R -> Enter` respawns the character at its
/// hive: convert there, walk to the ramp, follow the selected field path,
/// place the selected sprinklers and apply the field's camera rotation.
pub fn respawn_to_field(
    field: FieldKind,
    hive_slot: u32,
    sprinkler: SprinklerKind,
    move_method: MoveMethod,
    base_speed: f64,
    options: FieldRouteOptions,
) -> Vec<TravelAction> {
    let mut actions = vec![TravelAction::ConvertPollen];
    actions.extend(hive_to_ramp(hive_slot));
    actions.extend(field_route(field, move_method));
    actions.extend(sprinkler_route(field, sprinkler, base_speed, options));
    actions.extend(field_camera_rotation(options));
    actions
}

/// Full-backpack walk return: undo the field camera rotation, follow the
/// field's Natro `wf` path to the hive, confirm the hive slot, then convert
/// and travel to the next field.
#[allow(clippy::too_many_arguments)]
pub fn walk_return_to_field(
    from_field: FieldKind,
    to_field: FieldKind,
    hive_slot: u32,
    hive_bees: u32,
    sprinkler: SprinklerKind,
    move_method: MoveMethod,
    base_speed: f64,
    from_options: FieldRouteOptions,
    to_options: FieldRouteOptions,
) -> Vec<TravelAction> {
    let mut actions = field_camera_reset(from_options);
    actions.extend(walk_from_field(
        from_field,
        hive_slot,
        hive_bees,
        move_method,
    ));
    actions.push(TravelAction::FindHiveSlot);
    actions.extend(respawn_to_field(
        to_field,
        hive_slot,
        sprinkler,
        move_method,
        base_speed,
        to_options,
    ));
    actions
}

/// Natro Macro `paths/gtc-antpass.ahk` (from the hive, no ramp prefix).
pub fn collect_ant_route() -> Vec<TravelAction> {
    vec![
        walk(FWD, 3.0),
        walk(LEFT, 52.0),
        walk(FWD, 3.0),
        hold(FWD),
        tap_hold(TapKey::Space, 300),
        walk(RIGHT, 5.0),
        tap_hold(TapKey::Space, 300),
        release(FWD),
        wait(500),
        walk(FWD, 2.0),
        walk(RIGHT, 15.0),
        walk(FWD_RIGHT, 6.0),
        walk(FWD, 7.0),
        walk(BACK_LEFT, 5.0),
        walk(FWD, 23.0),
        walk(LEFT, 12.0),
        walk(FWD_LEFT, 8.0),
        walk(FWD, 10.0),
        walk(RIGHT, 5.0),
        walk(FWD_RIGHT, 25.0),
        walk(LEFT, 25.0),
        walk(BACK, 17.0),
    ]
}

/// Natro Macro `paths/gtc-gluedis.ahk`.
pub fn collect_glue_dis_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    match move_method {
        MoveMethod::Walk => vec![
            walk(FWD, 3.0),
            walk(LEFT, 52.0),
            walk(FWD, 3.0),
            hold(FWD),
            tap_hold(TapKey::Space, 300),
            walk(RIGHT, 5.0),
            tap_hold(TapKey::Space, 300),
            release(FWD),
            wait(500),
            walk(FWD, 2.0),
            walk(RIGHT, 15.0),
            walk(FWD_RIGHT, 6.0),
            walk(FWD, 7.0),
            walk(BACK_LEFT, 5.0),
            walk(FWD, 23.0),
            walk(LEFT, 12.0),
            walk(FWD_LEFT, 8.0),
            walk(FWD, 10.0),
            walk(RIGHT, 5.0),
            walk(FWD_RIGHT, 25.0),
            walk(LEFT, 50.0),
            walk(RIGHT, 2.0),
            walk(FWD, 40.0),
            rotate_right(2),
            walk(FWD, 55.0),
            walk(LEFT, 10.0),
            rotate_right(2),
            walk(FWD_RIGHT, 5.79),
            walk(FWD, 50.0),
            tap_hold(TapKey::Space, 300),
            walk(FWD, 6.0),
            tap_hold(TapKey::Space, 100),
            walk(FWD_RIGHT, 4.0),
            rotate_left(4),
            wait(1500),
        ],
        MoveMethod::Cannon => {
            let mut actions = gtc_cannon_prefix(hive_slot);
            actions.extend([
                tap_hold(TapKey::E, 100),
                hold(FWD),
                wait(1170),
                tap_space(2),
                release(FWD),
                wait(6750),
                walk(FWD, 18.0),
                walk(LEFT, 8.5),
                walk(FWD_LEFT, 3.0),
                wait(1500),
            ]);
            actions
        }
    }
}

/// Everything before the cannon/ramp split when a gtc path has standard move-method branches.
fn gtc_cannon_prefix(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    actions.push(TravelAction::GoToCannon);
    actions
}

/// Natro Macro `paths/gtc-clock.ahk`.
pub fn collect_clock_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 44.75),
            walk(LEFT, 28.0),
            walk(BACK, 10.0),
            walk(LEFT, 6.0),
            walk(BACK_LEFT, 12.0),
            wait(500),
            walk(RIGHT, 1.5),
            walk(FWD, 12.2),
            walk(LEFT, 14.0),
            walk(BACK_RIGHT, 1.5),
            walk(BACK, 15.0),
            walk(LEFT, 7.5),
            wait(500),
            walk(RIGHT, 1.75),
            walk(FWD, 4.0),
            walk(LEFT, 22.5),
            rotate_left(2),
            walk(FWD, 40.0),
            walk(BACK, 1.0),
            walk(RIGHT, 20.0),
            walk(FWD, 5.0),
            walk(LEFT, 16.0),
            walk(FWD, 15.0),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            hold(FWD_LEFT),
            wait(1500),
            tap_space(2),
            wait(8000),
            release(FWD_LEFT),
            walk(BACK, 15.0),
            walk(RIGHT, 3.5),
            walk(BACK_RIGHT, 2.0),
            walk(BACK, 1.0),
        ]),
    }
    actions
}

/// Natro Macro `paths/gtc-robopass.ahk`.
pub fn collect_robopass_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 31.5),
            walk(LEFT, 9.0),
            walk(BACK, 9.0),
            walk(LEFT, 58.5),
            walk(FWD, 49.5),
            walk(LEFT, 3.375),
            walk(FWD, 36.0),
            walk(RIGHT, 54.0),
            walk(BACK, 54.0),
            walk(RIGHT, 58.5),
            walk(LEFT, 3.0),
            walk(FWD, 57.0),
            walk(LEFT, 16.0),
            walk(FWD, 3.0),
            walk(LEFT, 8.0),
            walk(RIGHT, 2.0),
            walk(FWD, 13.0),
            rotate_left(2),
            walk(FWD, 1.5),
            tap_hold(TapKey::Space, 100),
            walk(FWD, 8.5),
            walk(LEFT, 3.0),
            walk(FWD, 20.0),
            wait(500),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            hold(BACK_LEFT),
            wait(1400),
            tap_space(2),
            wait(1100),
            release(LEFT),
            wait(650),
            release(BACK),
            tap(TapKey::Space),
            rotate_right(4),
            wait(1500),
            walk(FWD_RIGHT, 4.0),
            walk(FWD, 23.0),
            walk(LEFT, 9.0),
            walk(FWD, 3.0),
            walk(LEFT, 8.0),
            walk(RIGHT, 2.0),
            walk(FWD, 13.0),
            rotate_left(2),
            walk(FWD, 1.5),
            tap_hold(TapKey::Space, 100),
            walk(FWD, 8.5),
            walk(LEFT, 3.0),
            walk(FWD, 20.0),
            wait(500),
        ]),
    }
    actions
}

pub fn collect_honey_dis_route(hive_slot: u32) -> Vec<TravelAction> {
    let slot = hive_slot.clamp(1, 6) as f32;
    vec![
        walk(FWD, 1.0),
        walk(LEFT, 9.2 * (7.0 - slot) + 10.0),
        walk(BACK_RIGHT, 2.0),
        walk(BACK, 2.0),
    ]
}

pub fn collect_treat_dis_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 30.0),
            walk(FWD_RIGHT, 20.0),
            rotate_right(2),
            walk(FWD, 43.5),
            walk(RIGHT, 16.0),
            hold(FWD),
            wait(200),
            tap_hold(TapKey::Space, 100),
            wait(800),
            release(FWD),
            rotate_left(2),
            walk(FWD, 29.25),
            walk(FWD_LEFT, 17.0),
            walk(FWD, 3.0),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            hold(LEFT),
            wait(1810),
            tap_space(2),
            wait(1925),
            release(LEFT),
            tap(TapKey::Space),
            rotate_right(4),
            wait(1500),
        ]),
    }
    actions
}

pub fn collect_blueberry_dis_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 88.875),
            walk(LEFT, 27.0),
            wait(50),
            rotate_left(2),
            wait(50),
            walk(FWD, 30.0),
            walk(FWD_RIGHT, 11.5),
            walk(RIGHT, 2.0),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            hold(LEFT),
            wait(700),
            tap_space(2),
            wait(4450),
            release(LEFT),
            tap(TapKey::Space),
            wait(1000),
            rotate_left(2),
            walk(LEFT, 10.0),
            walk(RIGHT, 8.0),
            walk(FWD, 10.0),
            rotate_right(1),
            wait(100),
            walk(FWD, 1.6),
            hold(FWD),
            tap_hold(TapKey::Space, 300),
            advance(0.0),
            tap(TapKey::Space),
            wait(1300),
            release(FWD),
        ]),
    }
    actions
}

pub fn collect_strawberry_dis_route(hive_slot: u32, hive_bees: u32) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    if hive_bees > 25 {
        actions.extend([
            hold(RIGHT),
            tap_hold(TapKey::Space, 100),
            advance(2.0),
            hold(FWD),
            advance(1.8),
            release(FWD),
            advance(30.0),
            release(RIGHT),
            tap_hold(TapKey::Space, 300),
            walk(RIGHT, 6.0),
            wait(500),
            rotate_right(2),
            tap_hold(TapKey::Space, 100),
            walk(FWD, 3.0),
            wait(1000),
            hold(RIGHT),
            tap_hold(TapKey::Space, 100),
            wait(300),
            tap(TapKey::Space),
            release(RIGHT),
            wait(1000),
            walk(BACK_RIGHT, 7.5),
        ]);
    } else {
        actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 31.5),
            walk(LEFT, 9.0),
            walk(BACK, 9.0),
            walk(LEFT, 58.5),
            walk(FWD, 49.5),
            walk(LEFT, 20.25),
            rotate_right(4),
            walk(FWD, 60.75),
            rotate_right(2),
            walk(BACK, 9.0),
            walk(BACK_RIGHT, 15.75),
            walk(LEFT, 30.0),
            walk(FWD, 36.0),
            walk(LEFT, 28.0),
            walk(RIGHT, 5.0),
            walk(BACK, 3.5),
            walk(LEFT, 23.5),
            walk(BACK, 3.0),
            walk(RIGHT, 10.0),
            walk(LEFT, 3.0),
            walk(BACK, 8.0),
        ]);
    }
    actions
}

pub fn collect_royal_jelly_dis_route(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    actions.extend([
        TravelAction::GoToCannon,
        tap_hold(TapKey::E, 100),
        hold(LEFT),
        wait(750),
        tap_space(2),
        wait(2250),
        hold(FWD),
        wait(1000),
        release(LEFT),
        wait(1000),
        release(FWD),
        wait(2000),
        walk(FWD, 13.0),
    ]);
    actions
}

/// Natro Macro `paths/gtc-honeylb.ahk`.
pub fn collect_honeylb_route(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    actions.extend([
        walk(BACK_LEFT, 13.0),
        walk(BACK, 10.0),
        rotate_right(3),
        wait(2000),
    ]);
    actions
}

/// Natro Macro `paths/gtc-honeystorm.ahk`.
pub fn collect_honeystorm_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 44.75),
            walk(LEFT, 52.5),
            walk(BACK_RIGHT, 2.8),
            walk(BACK, 6.7),
            walk(LEFT, 40.5),
            walk(BACK, 5.0),
            rotate_right(2),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            hold(FWD_LEFT),
            wait(1180),
            tap_space(2),
            wait(5000),
            release(FWD_LEFT),
            tap(TapKey::Space),
            wait(1500),
            walk(FWD_LEFT, 10.0),
            walk(BACK, 10.0),
            walk(BACK_RIGHT, 7.0),
            walk(BACK, 9.0),
            rotate_right(2),
        ]),
    }
    actions.extend([wait(250)]);
    actions
}

/// Natro Macro `paths/gtc-wreath.ahk`.
pub fn collect_wreath_route(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    actions.extend([
        hold(RIGHT),
        tap_hold(TapKey::Space, 100),
        advance(2.0),
        hold(FWD),
        advance(1.8),
        release(FWD),
        walk(RIGHT, 19.0),
        walk(BACK_LEFT, 2.5),
        release(RIGHT),
    ]);
    actions
}

pub fn wreath_loot_route() -> Vec<TravelAction> {
    let mut actions = vec![walk(BACK, 1.0), walk(BACK_LEFT, 4.5), walk(LEFT, 1.0)];
    for _ in 0..3 {
        actions.extend([
            walk(FWD, 6.0),
            walk(RIGHT, 1.25),
            walk(BACK, 6.0),
            walk(RIGHT, 1.25),
        ]);
    }
    actions.push(walk(FWD, 6.0));
    actions
}

pub fn wreath_return_route() -> Vec<TravelAction> {
    vec![
        walk(BACK, 4.0),
        walk(FWD_RIGHT, 12.0),
        walk(LEFT, 24.0),
        walk(BACK_LEFT, 6.0),
    ]
}

/// Natro Macro `paths/gtc-stockings.ahk` (`from_clock` skips reset/ramp).
pub fn collect_stockings_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 47.25),
            walk(LEFT, 40.5),
            walk(BACK, 8.5),
            walk(LEFT, 43.0),
            walk(FWD, 13.0),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            hold(FWD_LEFT),
            wait(1180),
            tap_space(2),
            wait(4950),
            release(FWD_LEFT),
            tap(TapKey::Space),
            wait(1500),
        ]),
    }
    actions
}

/// Movement from Wealth Clock to Stockings when `nm_Stockings(1)` is chained.
pub fn clock_to_stockings_route() -> Vec<TravelAction> {
    let mut actions = vec![wait(500), hold(FWD)];
    actions.push(advance(6.5));
    actions.push(tap_hold(TapKey::Space, 100));
    actions.push(advance(6.5));
    actions.push(release(FWD));
    actions.extend([walk(RIGHT, 24.5), walk(FWD, 3.0)]);
    actions
}

/// Natro Macro Stockings loot/return movement.
pub fn stockings_loot_route() -> Vec<TravelAction> {
    vec![
        walk(FWD, 8.0),
        walk(BACK, 2.5),
        walk(RIGHT, 3.0),
        tap_hold(TapKey::Space, 500),
        walk(RIGHT, 3.0),
        wait(600),
        walk(LEFT, 9.0),
        tap_hold(TapKey::Space, 500),
        walk(LEFT, 3.0),
        wait(600),
        walk(RIGHT, 6.0),
    ]
}

/// Natro Macro `paths/gtc-feast.ahk`.
pub fn collect_feast_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 31.5),
            walk(LEFT, 9.0),
            walk(BACK, 9.0),
            walk(LEFT, 58.5),
            walk(FWD, 49.5),
            walk(LEFT, 3.375),
            walk(FWD, 36.0),
            walk(RIGHT, 60.0),
            walk(BACK, 60.0),
            walk(LEFT, 9.0),
            walk(FWD_RIGHT, 3.5),
            walk(FWD, 8.5),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            rotate_left(4),
            wait(100),
            tap_hold(TapKey::E, 100),
            hold(FWD),
            wait(760),
            tap_space(2),
            wait(2100),
            hold(LEFT),
            wait(100),
            tap(TapKey::Space),
            release(FWD),
            release(LEFT),
            walk(LEFT, 10.0),
            walk(FWD, 6.0),
            walk(RIGHT, 2.2),
            walk(FWD, 2.0),
        ]),
    }
    actions.extend([tap_hold(TapKey::Space, 100), walk(FWD, 5.0), wait(1000)]);
    actions
}

pub fn feast_loot_route() -> Vec<TravelAction> {
    let mut actions = vec![walk(FWD_RIGHT, 3.0), walk(RIGHT, 1.0)];
    for _ in 0..2 {
        actions.extend([
            walk(BACK, 5.0),
            walk(LEFT, 1.5),
            walk(FWD, 5.0),
            walk(LEFT, 1.5),
        ]);
    }
    actions.push(walk(BACK, 5.0));
    actions
}

pub fn collect_gingerbread_route(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    actions.extend([
        rotate_right(2),
        walk(RIGHT, 4.7),
        tap_hold(TapKey::Space, 100),
        walk(FWD, 1.5),
        wait(600),
        walk(FWD, 6.0),
        rotate_right(2),
        walk(FWD, 25.0),
        walk(FWD_RIGHT, 3.0),
        walk(FWD, 15.0),
        walk(FWD_RIGHT, 2.0),
        walk(FWD, 12.5),
    ]);
    actions
}

pub fn collect_snow_machine_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    match move_method {
        MoveMethod::Walk => {
            let mut actions = Vec::new();
            match hive_slot {
                3 => {
                    actions.extend([walk(BACK_LEFT, 36.0), walk(LEFT, 22.0)]);
                }
                4 => {
                    actions.extend([walk(LEFT, 9.0), walk(BACK, 23.0), walk(LEFT, 30.0)]);
                }
                5 => {
                    actions.extend([walk(BACK, 23.0), walk(LEFT, 30.0)]);
                }
                6 => {
                    actions.extend([walk(RIGHT, 8.0), walk(BACK, 23.0), walk(LEFT, 30.0)]);
                }
                _ => {
                    actions.extend(hive_to_ramp(hive_slot));
                    actions.extend([walk(BACK_LEFT, 41.0), walk(LEFT, 48.0)]);
                }
            }
            actions.extend([
                walk(FWD, 10.0),
                walk(RIGHT, 1.0),
                walk(BACK, 6.0),
                wait(800),
                hold(LEFT),
                tap_hold(TapKey::Space, 250),
                advance(17.0),
                release(LEFT),
                wait(800),
                hold(LEFT),
                tap_hold(TapKey::Space, 250),
                advance(40.0),
                release(LEFT),
                walk(FWD, 8.0),
                wait(250),
                hold(LEFT),
                tap_hold(TapKey::Space, 150),
                advance(15.0),
                release(LEFT),
                walk(BACK, 16.5),
                rotate_left(4),
                hold(FWD),
                wait(150),
                tap_hold(TapKey::Space, 300),
                wait(300),
                tap_hold(TapKey::Space, 500),
                wait(500),
                advance(9.0),
                release(FWD),
                rotate_left(2),
                walk(FWD, 3.0),
            ]);
            actions
        }
        MoveMethod::Cannon => {
            let mut actions = hive_to_ramp(hive_slot);
            actions.extend([
                TravelAction::GoToCannon,
                rotate_left(2),
                tap_hold(TapKey::E, 100),
                hold(FWD),
                wait(1250),
                tap_space(2),
                wait(2200),
                hold(RIGHT),
                wait(2650),
                tap(TapKey::Space),
                release(FWD),
                release(RIGHT),
                rotate_left(4),
                wait(1500),
            ]);
            actions
        }
    }
}

pub fn collect_candles_route(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    actions.extend([
        hold(RIGHT),
        tap_hold(TapKey::Space, 100),
        advance(2.0),
        hold(FWD),
        advance(1.8),
        release(FWD),
        advance(30.0),
        tap_hold(TapKey::Space, 300),
        hold(FWD),
        advance(4.0),
        release(FWD),
        advance(3.0),
        release(RIGHT),
        rotate_right(2),
        wait(200),
        tap_hold(TapKey::Space, 100),
        walk(FWD, 3.0),
        wait(1000),
        hold(RIGHT),
        tap_hold(TapKey::Space, 100),
        wait(300),
        tap(TapKey::Space),
        release(RIGHT),
        wait(1000),
        walk(RIGHT, 4.0),
        walk(FWD, 14.0),
        walk(RIGHT, 8.0),
        walk(LEFT, 5.0),
    ]);
    actions
}

pub fn candles_loot_route() -> Vec<TravelAction> {
    vec![walk(FWD, 4.0), walk(RIGHT, 6.0), walk(LEFT, 10.0)]
}

pub fn collect_samovar_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 45.0),
            rotate_right(2),
            walk(FWD, 58.5),
            walk(RIGHT, 18.0),
            hold(FWD),
            tap_hold(TapKey::Space, 300),
            advance(0.8),
            release(FWD),
            rotate_left(2),
            walk(FWD, 63.0),
            rotate_right(2),
            walk(FWD, 45.0),
            rotate_left(2),
            walk(FWD, 27.0),
            tap_hold(TapKey::Space, 100),
            walk(FWD, 3.0),
            walk(FWD_RIGHT, 10.0),
            walk(FWD_LEFT, 8.0),
            tap_hold(TapKey::Space, 100),
            walk(FWD_LEFT, 3.5),
            rotate_right(1),
            walk(FWD, 3.0),
            tap_hold(TapKey::Space, 100),
            walk(FWD, 6.0),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            rotate_left(2),
            tap_hold(TapKey::E, 100),
            hold(FWD),
            wait(2000),
            tap_space(2),
            wait(2800),
            hold(LEFT),
            wait(900),
            release(LEFT),
            wait(1000),
            release(FWD),
            wait(650),
            tap(TapKey::Space),
            wait(1000),
            rotate_left(2),
            walk(FWD, 36.0),
            tap_hold(TapKey::Space, 100),
            walk(FWD, 3.0),
            walk(FWD_RIGHT, 10.0),
            walk(FWD_LEFT, 8.0),
            tap_hold(TapKey::Space, 100),
            walk(FWD_LEFT, 3.5),
            rotate_right(1),
            walk(FWD, 3.0),
            tap_hold(TapKey::Space, 100),
            walk(FWD, 6.0),
        ]),
    }
    actions
}

pub fn samovar_loot_route() -> Vec<TravelAction> {
    let mut actions = vec![walk(FWD_RIGHT, 4.0), walk(RIGHT, 1.0)];
    for _ in 0..3 {
        actions.extend([
            walk(BACK, 6.0),
            walk(LEFT, 1.25),
            walk(FWD, 6.0),
            walk(LEFT, 1.25),
        ]);
    }
    actions.push(walk(BACK, 6.0));
    actions
}

pub fn collect_lid_art_route(hive_slot: u32, move_method: MoveMethod) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 31.5),
            walk(LEFT, 9.0),
            walk(BACK, 9.0),
            walk(LEFT, 58.5),
            walk(FWD, 49.5),
            walk(LEFT, 3.375),
            walk(FWD, 36.0),
            walk(RIGHT, 54.0),
            walk(BACK, 54.0),
            walk(RIGHT, 58.5),
            walk(LEFT, 3.0),
            walk(FWD, 57.0),
            walk(LEFT, 16.0),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            hold(BACK_LEFT),
            wait(1400),
            tap_space(2),
            wait(1100),
            release(LEFT),
            wait(650),
            release(BACK),
            tap(TapKey::Space),
            rotate_right(4),
            wait(1500),
            walk(FWD_RIGHT, 4.0),
            walk(FWD, 23.0),
            walk(LEFT, 9.0),
        ]),
    }
    actions.extend([
        walk(FWD, 3.0),
        walk(LEFT, 8.0),
        walk(RIGHT, 3.6),
        walk(FWD, 41.0),
        tap_hold(TapKey::Space, 100),
        walk(FWD, 21.0),
        tap_hold(TapKey::Space, 100),
        walk(FWD, 3.0),
        wait(1000),
    ]);
    actions
}

pub fn lid_art_loot_route() -> Vec<TravelAction> {
    let mut actions = vec![walk(FWD_RIGHT, 3.0)];
    for _ in 0..2 {
        actions.extend([
            walk(BACK, 4.5),
            walk(LEFT, 1.25),
            walk(FWD, 4.5),
            walk(LEFT, 1.25),
        ]);
    }
    actions.push(walk(BACK, 4.5));
    actions
}

pub fn collect_gummy_beacon_route(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = gtc_cannon_prefix(hive_slot);
    actions.extend([
        tap_hold(TapKey::E, 100),
        hold(FWD_LEFT),
        wait(1070),
        tap_space(2),
        wait(2200),
        release(LEFT),
        wait(2200),
        tap(TapKey::Space),
        release(FWD),
        wait(1200),
    ]);
    actions
}

pub fn collect_rbp_delevel_route(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = gtc_cannon_prefix(hive_slot);
    actions.extend([
        tap_hold(TapKey::E, 100),
        hold(RIGHT),
        wait(530),
        tap_space(2),
        release(RIGHT),
        wait(3500),
        tap(TapKey::Space),
        wait(1200),
        walk(FWD_RIGHT, 20.0),
        walk(BACK, 8.5),
        tap_hold(TapKey::Space, 200),
        hold(RIGHT),
        wait(250),
        release(RIGHT),
        wait(1000),
    ]);
    actions
}

/// Natro Macro `paths/gtc-<game>.ahk`.
pub fn collect_memory_match_route(
    game: crate::core::collect::MemoryMatchGame,
    hive_slot: u32,
    move_method: MoveMethod,
) -> Vec<TravelAction> {
    use crate::core::collect::MemoryMatchGame as G;
    match game {
        G::Normal => {
            let mut actions = hive_to_ramp(hive_slot);
            match move_method {
                MoveMethod::Walk => actions.extend([
                    walk(BACK_LEFT, 69.0),
                    rotate_right(4),
                    walk(FWD, 30.0),
                    walk(FWD_RIGHT, 20.0),
                    rotate_right(2),
                    walk(FWD, 43.5),
                    walk(RIGHT, 16.0),
                    hold(FWD),
                    wait(200),
                    tap_hold(TapKey::Space, 100),
                    wait(800),
                    release(FWD),
                    rotate_left(2),
                    walk(FWD, 29.25),
                    walk(FWD_LEFT, 15.0),
                    walk(LEFT, 8.0),
                    walk(FWD_LEFT, 15.0),
                    walk(RIGHT, 3.5),
                    walk(BACK, 11.0),
                    rotate_left(2),
                ]),
                MoveMethod::Cannon => actions.extend([
                    TravelAction::GoToCannon,
                    tap_hold(TapKey::E, 100),
                    wait(2500),
                    walk(FWD, 30.0),
                    walk(BACK, 2.0),
                    walk(LEFT, 22.0),
                    walk(RIGHT, 12.0),
                    walk(LEFT, 3.0),
                    walk(FWD, 5.0),
                    rotate_right(2),
                ]),
            }
            actions.push(wait(1000));
            actions
        }
        G::Mega => {
            let mut actions = hive_to_ramp(hive_slot);
            match move_method {
                MoveMethod::Walk => actions.extend([
                    walk(BACK_LEFT, 67.5),
                    rotate_right(4),
                    walk(FWD, 31.0),
                    walk(LEFT, 7.8),
                    walk(BACK, 10.0),
                    walk(RIGHT, 5.0),
                    walk(FWD, 1.5),
                    walk(LEFT, 60.0),
                    walk(RIGHT, 3.75),
                    walk(FWD, 38.0),
                    rotate_left(4),
                    walk(RIGHT, 14.0),
                    walk(FWD_LEFT, 15.0),
                ]),
                MoveMethod::Cannon => actions.extend([
                    TravelAction::GoToCannon,
                    tap_hold(TapKey::E, 100),
                    hold(BACK_RIGHT),
                    wait(925),
                    tap_space(2),
                    wait(2850),
                    release(BACK),
                    wait(1450),
                    tap(TapKey::Space),
                    release(RIGHT),
                    wait(600),
                    walk(FWD_LEFT, 10.0),
                    walk(FWD_LEFT, 10.0),
                ]),
            }
            actions.extend([
                walk(BACK, 1.0),
                wait(200),
                walk(RIGHT, 25.0),
                wait(200),
                rotate_right(2),
                wait(200),
                walk(FWD, 15.0),
                walk(FWD_RIGHT, 1.0),
                walk(FWD, 7.0),
                walk(BACK, 4.0),
                walk(LEFT, 3.0),
                wait(1000),
            ]);
            actions
        }
        G::Extreme => {
            let mut actions = hive_to_ramp(hive_slot);
            actions.extend([
                hold(RIGHT),
                wait(100),
                tap_hold(TapKey::Space, 100),
                advance(2.0),
                hold(FWD),
                advance(1.8),
                release(FWD),
                advance(30.0),
                tap_hold(TapKey::Space, 300),
                walk(RIGHT, 4.0),
                walk(FWD, 5.0),
                walk(RIGHT, 3.0),
                tap_hold(TapKey::Space, 300),
                walk(FWD, 6.0),
                walk(FWD_LEFT, 2.0),
                walk(FWD, 8.0),
                hold(FWD_RIGHT),
                advance(11.0),
                release(RIGHT),
                tap_hold(TapKey::Space, 200),
                wait(1100),
                tap_hold(TapKey::Space, 200),
                advance(18.0),
                tap_hold(TapKey::Space, 200),
                advance(26.0),
                release(FWD),
                hold(RIGHT),
                tap_hold(TapKey::Space, 200),
                advance(15.0),
                release(RIGHT),
                walk(FWD, 2.0),
                wait(1000),
            ]);
            actions
        }
        G::Winter => {
            let mut actions = hive_to_ramp(hive_slot);
            match move_method {
                MoveMethod::Walk => actions.extend([
                    walk(BACK_LEFT, 67.5),
                    rotate_right(4),
                    walk(FWD, 31.5),
                    walk(LEFT, 9.0),
                    walk(BACK, 9.0),
                    walk(LEFT, 58.5),
                    walk(FWD, 49.5),
                    walk(BACK_LEFT, 2.25),
                    walk(LEFT, 36.0),
                    rotate_left(2),
                    hold(FWD),
                    tap_hold(TapKey::Space, 300),
                    wait(500),
                    rotate_right(2),
                    wait(1000),
                    tap_hold(TapKey::Space, 300),
                    advance(6.0),
                    release(FWD),
                    walk(RIGHT, 6.0),
                    walk(FWD, 42.0),
                    hold(LEFT),
                    advance(7.0),
                    tap_hold(TapKey::Space, 100),
                    advance(7.0),
                    tap_hold(TapKey::Space, 100),
                    advance(10.0),
                    release(LEFT),
                    walk(RIGHT, 3.75),
                    walk(BACK, 6.0),
                ]),
                MoveMethod::Cannon => actions.extend([
                    TravelAction::GoToCannon,
                    tap_hold(TapKey::E, 100),
                    hold(BACK_RIGHT),
                    wait(1150),
                    tap_space(2),
                    wait(4050),
                    release(BACK),
                    wait(1000),
                    release(RIGHT),
                    wait(2200),
                    rotate_right(4),
                    walk(LEFT, 14.0),
                    walk(FWD_LEFT, 4.0),
                    tap_hold(TapKey::Space, 500),
                    hold(LEFT),
                    advance(8.5),
                    release(LEFT),
                ]),
            }
            actions
        }
        G::Night => {
            let mut actions = hive_to_ramp(hive_slot);
            match move_method {
                MoveMethod::Walk => actions.extend([
                    walk(BACK_LEFT, 67.5),
                    rotate_right(4),
                    walk(FWD, 31.5),
                    walk(LEFT, 9.0),
                    walk(BACK, 9.0),
                    walk(LEFT, 58.5),
                    walk(FWD, 49.5),
                    walk(LEFT, 3.375),
                    walk(FWD, 36.0),
                    walk(RIGHT, 54.0),
                    walk(BACK, 54.0),
                    walk(RIGHT, 58.5),
                    walk(LEFT, 3.0),
                    walk(FWD, 57.0),
                    walk(LEFT, 16.0),
                ]),
                MoveMethod::Cannon => actions.extend([
                    TravelAction::GoToCannon,
                    tap_hold(TapKey::E, 100),
                    hold(BACK_LEFT),
                    wait(1400),
                    tap_space(2),
                    wait(1100),
                    release(LEFT),
                    wait(650),
                    release(BACK),
                    tap(TapKey::Space),
                    rotate_right(4),
                    wait(1500),
                    walk(FWD_RIGHT, 4.0),
                    walk(FWD, 23.0),
                    walk(LEFT, 9.0),
                ]),
            }
            actions.extend([
                walk(FWD, 3.0),
                walk(LEFT, 8.0),
                walk(RIGHT, 3.6),
                walk(FWD, 41.0),
                tap_hold(TapKey::Space, 100),
                walk(FWD, 8.8),
                rotate_right(2),
                walk(FWD, 25.6),
            ]);
            let jump = |actions: &mut Vec<TravelAction>,
                        moves: &[(&'static [MovementKey], f32)]| {
                actions.push(tap_hold(TapKey::Space, 100));
                for (keys, tiles) in moves {
                    actions.push(walk(keys, *tiles));
                }
            };
            jump(&mut actions, &[(FWD, 5.0)]);
            actions.push(rotate_right(1));
            actions.push(walk(FWD, 2.0));
            jump(&mut actions, &[(FWD, 5.0)]);
            actions.push(rotate_right(1));
            actions.extend([walk(FWD_LEFT, 1.5), walk(FWD, 2.0)]);
            jump(&mut actions, &[(FWD, 2.5), (FWD_LEFT, 2.5)]);
            actions.push(walk(FWD, 2.0));
            jump(&mut actions, &[(FWD, 5.0)]);
            actions.push(walk(FWD, 2.0));
            jump(&mut actions, &[(FWD_RIGHT, 2.0), (FWD, 3.0)]);
            actions.push(rotate_right(1));
            actions.push(walk(FWD, 2.0));
            jump(&mut actions, &[(FWD_LEFT, 2.5), (FWD, 2.0)]);
            actions.push(walk(FWD, 2.0));
            jump(&mut actions, &[(FWD, 5.0)]);
            actions.push(walk(FWD, 2.0));
            jump(&mut actions, &[(FWD, 4.0)]);
            actions.push(rotate_right(1));
            actions.push(walk(FWD, 2.0));
            jump(&mut actions, &[(FWD, 8.0)]);
            actions.extend([
                walk(FWD, 4.0),
                walk(FWD_LEFT, 8.0),
                walk(RIGHT, 7.0),
                rotate_left(2),
                walk(BACK_RIGHT, 3.0),
                walk(RIGHT, 10.0),
                walk(FWD_RIGHT, 6.0),
            ]);
            jump(&mut actions, &[(FWD_RIGHT, 3.0), (RIGHT, 1.0)]);
            actions.push(wait(500));
            actions
        }
    }
}

/// Natro Macro `nm_loot(length, reps, direction, tokenlink)` movement.
pub fn loot_route(length: f32, reps: u32, direction: &'static [MovementKey]) -> Vec<TravelAction> {
    let mut actions = Vec::new();
    for _ in 0..reps {
        actions.extend([
            walk(FWD, length),
            walk(direction, 1.5),
            walk(BACK, length),
            walk(direction, 1.5),
        ]);
    }
    actions
}

/// Natro Macro Honeystorm long sweep.
pub fn honeystorm_loot_route() -> Vec<TravelAction> {
    let mut actions = vec![walk(FWD, 11.0)];
    for _ in 0..2 {
        for _ in 0..3 {
            actions.extend([
                walk(LEFT, 20.0),
                walk(FWD, 3.0),
                walk(RIGHT, 20.0),
                walk(FWD, 3.0),
            ]);
        }
        actions.push(walk(FWD, 1.5));
        for _ in 0..3 {
            actions.extend([
                walk(LEFT, 20.0),
                walk(BACK, 3.0),
                walk(RIGHT, 20.0),
                walk(BACK, 3.0),
            ]);
        }
    }
    actions
}

/// Lead-in from Snow Machine to Honeystorm (`nm_Honeystorm(1)` first attempt).
pub fn snow_machine_to_honeystorm_route() -> Vec<TravelAction> {
    vec![
        walk(LEFT, 18.0),
        walk(RIGHT, 7.0),
        walk(FWD, 11.0),
        walk(LEFT, 2.0),
        wait(1000),
    ]
}

/// Natro Macro Commando tunnel route after reset/ramp. The Natro script has
/// two speed-dependent `nm_Walk` variants; `slow` is true when MoveSpeedNum<34.
pub fn commando_route(move_method: MoveMethod, slow: bool) -> Vec<TravelAction> {
    let mut actions = Vec::new();
    match move_method {
        MoveMethod::Walk => actions.extend([
            walk(BACK_LEFT, 44.75),
            walk(LEFT, 42.5),
            walk(BACK, 8.5),
            walk(LEFT, 22.5),
            rotate_left(2),
            walk(FWD, 27.0),
            walk(FWD_LEFT, 12.0),
            walk(FWD, 11.0),
        ]),
        MoveMethod::Cannon => actions.extend([
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            wait(400),
            hold(FWD_LEFT),
            wait(1050),
            tap_space(2),
            wait(5850),
            release(FWD),
            wait(750),
            tap(TapKey::Space),
            rotate_left(2),
            wait(1500),
            release(LEFT),
            walk(BACK, 4.0),
            walk(LEFT, 4.5),
        ]),
    }
    actions.extend([
        walk(LEFT, 10.0),
        wait(50),
        walk(RIGHT, 6.0),
        wait(50),
        walk(LEFT, 2.0),
        wait(50),
        walk(FWD, 7.0),
        wait(750),
        tap_hold(TapKey::Space, 50),
        walk(FWD, if slow { 5.5 } else { 4.5 }),
        wait(750),
    ]);
    for _ in 0..3 {
        actions.push(tap_hold(TapKey::Space, 50));
        actions.push(walk(FWD, if slow { 6.0 } else { 5.0 }));
        actions.push(wait(750));
    }
    actions.extend([
        walk(FWD, 1.0),
        tap_hold(TapKey::Space, 50),
        walk(FWD, 6.0),
        wait(750),
        walk(FWD, 5.0),
        wait(50),
        walk(BACK, 9.0),
        wait(4000),
        tap_hold(TapKey::Space, 50),
        walk(BACK, 0.5),
        wait(1500),
    ]);
    actions
}

/// Natro Macro Commando re-search movement (`nm_Walk(5 Fwd, 9 Back...)`).
pub fn commando_repeat_route() -> Vec<TravelAction> {
    vec![
        walk(FWD, 5.0),
        wait(50),
        walk(BACK, 9.0),
        wait(4000),
        tap_hold(TapKey::Space, 50),
        walk(BACK, 0.5),
        wait(1500),
    ]
}

/// Natro Macro Tunnel Bear route. Caller has already run `nm_Reset` + `hive_to_ramp`.
pub fn tunnel_bear_route(move_method: MoveMethod) -> Vec<TravelAction> {
    match move_method {
        MoveMethod::Walk => vec![
            walk(BACK_LEFT, 67.5),
            rotate_right(4),
            walk(FWD, 23.5),
            walk(FWD_RIGHT, 31.5),
            walk(RIGHT, 10.0),
            rotate_right(2),
            walk(FWD, 28.0),
            walk(LEFT, 13.0),
            walk(RIGHT, 25.0),
            hold(FWD),
            tap_hold(TapKey::Space, 100),
            advance(12.0),
            release(FWD),
            rotate_left(2),
            walk(FWD, 35.0),
            walk(RIGHT, 25.0),
            walk(FWD, 12.0),
            walk(RIGHT, 3.5),
            rotate_right(4),
            walk(FWD, 37.0),
            walk(FWD_LEFT, 10.0),
            walk(BACK, 5.0),
            walk(RIGHT, 15.0),
            walk(BACK, 10.0),
            wait(3000),
            rotate_right(4),
            taps(TapKey::Comma, 3),
        ],
        MoveMethod::Cannon => vec![
            TravelAction::GoToCannon,
            tap_hold(TapKey::E, 100),
            wait(1000),
            hold(LEFT),
            wait(100),
            tap_space(2),
            wait(900),
            release(LEFT),
            wait(6000),
            walk(FWD_LEFT, 10.0),
            walk(BACK, 5.0),
            walk(RIGHT, 15.0),
            walk(BACK, 10.0),
            wait(3000),
            rotate_right(4),
            taps(TapKey::Comma, 3),
        ],
    }
}

/// Normal field path wrapper used by Kill (gather route from hive with reset).
pub fn kill_goto_field_route(
    field: FieldKind,
    hive_slot: u32,
    move_method: MoveMethod,
) -> Vec<TravelAction> {
    let mut actions = hive_to_ramp(hive_slot);
    actions.extend(field_route(field, move_method));
    actions
}

#[cfg(test)]
mod tests {
    use super::{
        FieldKind, FieldRouteOptions, MoveMethod, ReturnMethod, RotateDirection, SprinklerKind,
        SprinklerLocation, TravelAction, blender_collect_route, field_camera_reset,
        field_camera_rotation, field_route, hive_to_planter, hive_to_ramp, planter_route,
        respawn_to_field, rotation_hold_ms, sprinkler_route, walk_from_field, walk_return_to_field,
        wind_shrine_loot_route, wind_shrine_route,
    };
    use crate::core::navigate::MovementKey;
    use crate::core::patterns::{PatternKind, PatternSize};
    use crate::core::wayland::TapKey;

    #[test]
    fn new_collect_and_memory_match_routes_are_populated() {
        use super::*;
        use crate::core::collect::MemoryMatchGame;
        for method in MoveMethod::ALL {
            assert!(!collect_clock_route(3, method).is_empty());
            assert!(!collect_robopass_route(3, method).is_empty());
            assert!(!collect_treat_dis_route(3, method).is_empty());
            assert!(!collect_blueberry_dis_route(3, method).is_empty());
            assert!(!collect_feast_route(3, method).is_empty());
            assert!(!collect_samovar_route(3, method).is_empty());
            assert!(!collect_lid_art_route(3, method).is_empty());
            assert!(!collect_honeystorm_route(3, method).is_empty());
            assert!(!commando_route(method, true).is_empty());
            assert!(!commando_repeat_route().is_empty());
            assert!(!tunnel_bear_route(method).is_empty());
            assert!(!collect_snow_machine_route(3, method).is_empty());
        }
        for game in MemoryMatchGame::ALL {
            for method in MoveMethod::ALL {
                assert!(
                    !collect_memory_match_route(game, 3, method).is_empty(),
                    "{game:?} {method:?}"
                );
            }
        }
        assert!(!collect_ant_route().is_empty());
        assert!(!collect_glue_dis_route(3, MoveMethod::Walk).is_empty());
        assert!(!collect_glue_dis_route(3, MoveMethod::Cannon).is_empty());
        assert!(!collect_strawberry_dis_route(3, 50).is_empty());
        assert_ne!(
            collect_memory_match_route(MemoryMatchGame::Mega, 3, MoveMethod::Walk),
            collect_memory_match_route(MemoryMatchGame::Mega, 3, MoveMethod::Cannon)
        );
    }

    #[test]
    fn collect_routes_match_natro_path_shape() {
        for move_method in MoveMethod::ALL {
            let route = blender_collect_route(3, move_method);
            assert_eq!(&route[..2], &hive_to_ramp(3)[..]);
            assert_eq!(
                route
                    .iter()
                    .filter(|action| **action == TravelAction::GoToCannon)
                    .count(),
                usize::from(move_method == MoveMethod::Cannon)
            );
            assert_eq!(route.last(), Some(&TravelAction::Wait { millis: 300 }));
        }
        let walk = blender_collect_route(2, MoveMethod::Walk);
        assert_eq!(
            walk[2],
            TravelAction::Walk {
                keys: &[MovementKey::S, MovementKey::A],
                tiles: 67.5
            }
        );
        let cannon = blender_collect_route(2, MoveMethod::Cannon);
        assert!(cannon.contains(&TravelAction::Hold {
            keys: &[MovementKey::S, MovementKey::D]
        }));
        let shrine = wind_shrine_route(4);
        assert_eq!(&shrine[..2], &hive_to_ramp(4)[..]);
        assert!(shrine.contains(&TravelAction::HoldTap { key: TapKey::Space }));
        assert!(shrine.contains(&TravelAction::ReleaseTap { key: TapKey::Space }));
        assert_eq!(shrine.last(), Some(&TravelAction::Wait { millis: 750 }));
        assert_eq!(wind_shrine_loot_route().len(), 48);
        assert_eq!(
            wind_shrine_loot_route()[0],
            TravelAction::Walk {
                keys: &[MovementKey::W, MovementKey::D],
                tiles: 7.0
            }
        );
    }

    #[test]
    fn ramp_distance_depends_on_hive_slot() {
        for slot in 1..=6 {
            let actions = hive_to_ramp(slot);
            assert_eq!(actions.len(), 2);
            assert_eq!(
                actions[0],
                TravelAction::Walk {
                    keys: &[MovementKey::W],
                    tiles: 5.0
                }
            );
            assert_eq!(
                actions[1],
                TravelAction::Walk {
                    keys: &[MovementKey::D],
                    tiles: 9.2 * slot as f32 - 4.0
                }
            );
        }
    }

    #[test]
    fn complete_route_starts_at_hive_and_reaches_every_field() {
        for field in FieldKind::ALL {
            for slot in 1..=6 {
                let route = respawn_to_field(
                    field,
                    slot,
                    SprinklerKind::None,
                    MoveMethod::Cannon,
                    28.0,
                    field.route_options(),
                );
                assert_eq!(route[0], TravelAction::ConvertPollen);
                assert_eq!(route[1], hive_to_ramp(slot)[0]);
                assert_eq!(route[2], hive_to_ramp(slot)[1]);
                assert!(route.len() > 3, "{field:?} has no field actions");
            }
        }
    }

    #[test]
    fn rotation_hold_scales_with_roblox_sensitivity() {
        assert_eq!(rotation_hold_ms(20, 1.0), 20);
        assert_eq!(rotation_hold_ms(20, 2.0), 10);
        assert_eq!(rotation_hold_ms(20, 0.5), 40);
        assert_eq!(rotation_hold_ms(20, 0.01), 2_000);
        assert_eq!(rotation_hold_ms(20, 100.0), 1);
    }

    #[test]
    fn move_method_names_round_trip() {
        for method in MoveMethod::ALL {
            assert_eq!(MoveMethod::parse(method.as_str()), Some(method));
        }
        assert_eq!(MoveMethod::parse("unknown"), None);
        assert_eq!(MoveMethod::default(), MoveMethod::Cannon);
    }

    #[test]
    fn return_method_names_round_trip() {
        for method in ReturnMethod::ALL {
            assert_eq!(ReturnMethod::parse(method.as_str()), Some(method));
        }
        assert_eq!(ReturnMethod::parse("unknown"), None);
        assert_eq!(ReturnMethod::default(), ReturnMethod::Walk);
    }

    #[test]
    fn every_field_has_both_gtf_branches_and_gtp_routes() {
        for field in FieldKind::ALL {
            for method in MoveMethod::ALL {
                assert!(!field_route(field, method).is_empty(), "{field:?} gtf");
                assert!(
                    !planter_route(field, method, 50).is_empty(),
                    "{field:?} gtp"
                );
                assert!(
                    !walk_from_field(field, 6, 50, method).is_empty(),
                    "{field:?} wf"
                );
            }
        }
        for field in [
            FieldKind::Bamboo,
            FieldKind::BlueFlower,
            FieldKind::Cactus,
            FieldKind::Clover,
            FieldKind::MountainTop,
            FieldKind::PineTree,
            FieldKind::Pineapple,
            FieldKind::Pumpkin,
            FieldKind::Rose,
            FieldKind::Spider,
            FieldKind::Strawberry,
            FieldKind::Stump,
        ] {
            assert_ne!(
                field_route(field, MoveMethod::Cannon),
                field_route(field, MoveMethod::Walk),
                "{field:?} should have distinct Cannon and Walk branches"
            );
        }
        for field in [
            FieldKind::Coconut,
            FieldKind::Dandelion,
            FieldKind::Mushroom,
            FieldKind::Pepper,
            FieldKind::Sunflower,
        ] {
            assert_eq!(
                field_route(field, MoveMethod::Cannon),
                field_route(field, MoveMethod::Walk),
                "{field:?} only has a walking route"
            );
        }
    }

    #[test]
    fn planter_routes_use_ramp_and_hive_bee_branches() {
        let route = hive_to_planter(FieldKind::Pineapple, 4, MoveMethod::Cannon, 25);
        assert_eq!(&route[..2], hive_to_ramp(4).as_slice());
        assert!(route.contains(&TravelAction::GoToCannon));

        for field in [FieldKind::Pineapple, FieldKind::Stump] {
            assert!(
                planter_route(field, MoveMethod::Cannon, 24)
                    .iter()
                    .all(|action| *action != TravelAction::GoToCannon)
            );
            assert!(
                planter_route(field, MoveMethod::Cannon, 25).contains(&TravelAction::GoToCannon)
            );
            assert!(
                planter_route(field, MoveMethod::Walk, 50)
                    .iter()
                    .all(|action| *action != TravelAction::GoToCannon)
            );
        }
        assert!(
            planter_route(FieldKind::PineTree, MoveMethod::Cannon, 1)
                .contains(&TravelAction::GoToCannon)
        );
        assert!(
            planter_route(FieldKind::PineTree, MoveMethod::Walk, 50)
                .iter()
                .all(|action| *action != TravelAction::GoToCannon)
        );
        assert!(
            planter_route(FieldKind::MountainTop, MoveMethod::Cannon, 50)
                .contains(&TravelAction::GoToCannon)
        );
        assert!(
            planter_route(FieldKind::Rose, MoveMethod::Walk, 50)
                .iter()
                .all(|action| *action != TravelAction::GoToCannon)
        );
    }

    #[test]
    fn walk_from_field_matches_portal_and_hive_slot_endings() {
        for field in [FieldKind::Bamboo, FieldKind::BlueFlower] {
            let route = walk_from_field(field, 6, 50, MoveMethod::Cannon);
            assert!(route.contains(&TravelAction::Tap {
                key: TapKey::E,
                times: 1,
                hold_ms: 50,
            }));
        }

        let slot3 = walk_from_field(FieldKind::Cactus, 3, 50, MoveMethod::Cannon);
        assert_eq!(
            slot3.last(),
            Some(&TravelAction::Walk {
                keys: &[MovementKey::S],
                tiles: 2.7,
            })
        );
        let other = walk_from_field(FieldKind::Cactus, 6, 50, MoveMethod::Cannon);
        assert!(other.windows(3).any(|window| {
            window
                == [
                    TravelAction::Walk {
                        keys: &[MovementKey::S],
                        tiles: 1.5,
                    },
                    TravelAction::Walk {
                        keys: &[MovementKey::D],
                        tiles: 35.0,
                    },
                    TravelAction::Walk {
                        keys: &[MovementKey::S],
                        tiles: 2.7,
                    },
                ]
        }));
    }

    fn camera_turns(actions: &[TravelAction]) -> i32 {
        actions
            .iter()
            .map(|action| match *action {
                TravelAction::Tap {
                    key: TapKey::Comma,
                    times,
                    ..
                } => i32::from(times),
                TravelAction::Tap {
                    key: TapKey::Period,
                    times,
                    ..
                } => -i32::from(times),
                _ => 0,
            })
            .sum()
    }

    #[test]
    fn walk_return_undoes_field_rotation_then_walks_and_converts() {
        let route = walk_return_to_field(
            FieldKind::PineTree,
            FieldKind::PineTree,
            6,
            50,
            SprinklerKind::None,
            MoveMethod::Cannon,
            28.0,
            FieldKind::PineTree.route_options(),
            FieldKind::PineTree.route_options(),
        );
        assert_eq!(
            route[0],
            TravelAction::Tap {
                key: TapKey::Period,
                times: 2,
                hold_ms: 20,
            }
        );
        let walk = walk_from_field(FieldKind::PineTree, 6, 50, MoveMethod::Cannon);
        assert_eq!(&route[1..1 + walk.len()], walk.as_slice());
        assert_eq!(route[1 + walk.len()], TravelAction::FindHiveSlot);
        assert_eq!(route[2 + walk.len()], TravelAction::ConvertPollen);

        let sunflower = walk_return_to_field(
            FieldKind::Sunflower,
            FieldKind::Sunflower,
            6,
            50,
            SprinklerKind::None,
            MoveMethod::Cannon,
            28.0,
            FieldKind::Sunflower.route_options(),
            FieldKind::Sunflower.route_options(),
        );
        let walk = walk_from_field(FieldKind::Sunflower, 6, 50, MoveMethod::Cannon);
        assert_eq!(&sunflower[..walk.len()], walk.as_slice());
        assert_eq!(sunflower[walk.len()], TravelAction::FindHiveSlot);
        assert_eq!(sunflower[1 + walk.len()], TravelAction::ConvertPollen);
    }

    #[test]
    fn walk_return_keeps_natro_camera_direction() {
        for field in FieldKind::ALL {
            for move_method in MoveMethod::ALL {
                for hive_bees in [11, 50] {
                    let field_turns = camera_turns(&field_route(field, move_method));
                    let walk_turns =
                        camera_turns(&walk_from_field(field, 6, hive_bees, move_method));
                    assert_eq!(
                        (field_turns + walk_turns).rem_euclid(8),
                        0,
                        "{field:?} {move_method:?} bees={hive_bees} gtf+wf leaves a rotated camera"
                    );
                    let reset_turns = camera_turns(&field_camera_reset(field.route_options()));
                    let rotate_turns = camera_turns(&field_camera_rotation(field.route_options()));
                    assert_eq!(
                        (reset_turns + rotate_turns).rem_euclid(8),
                        0,
                        "{field:?} field rotation is not undone"
                    );
                }
            }
        }
    }

    #[test]
    fn walk_from_field_uses_natro_hive_bee_and_move_method_branches() {
        let pine_walk = walk_from_field(FieldKind::PineTree, 6, 50, MoveMethod::Walk);
        let pine_cannon = walk_from_field(FieldKind::PineTree, 6, 50, MoveMethod::Cannon);
        let pine_low = walk_from_field(FieldKind::PineTree, 6, 24, MoveMethod::Cannon);
        assert_eq!(pine_walk, pine_low);
        assert_ne!(pine_walk, pine_cannon);
        assert!(pine_cannon.contains(&TravelAction::Tap {
            key: TapKey::LShift,
            times: 1,
            hold_ms: 20,
        }));
        assert!(pine_cannon.contains(&TravelAction::Tap {
            key: TapKey::Period,
            times: 1,
            hold_ms: 170,
        }));

        for field in [FieldKind::Pineapple, FieldKind::Stump] {
            let low = walk_from_field(field, 6, 11, MoveMethod::Cannon);
            let high = walk_from_field(field, 6, 12, MoveMethod::Cannon);
            assert_ne!(low, high);
            assert!(
                low.iter()
                    .all(|action| !matches!(action, TravelAction::Tap { key: TapKey::E, .. }))
            );
            assert!(
                high.iter()
                    .any(|action| matches!(action, TravelAction::Tap { key: TapKey::E, .. }))
            );
        }
    }

    #[test]
    fn field_names_round_trip() {
        for field in FieldKind::ALL {
            assert_eq!(FieldKind::parse(field.as_str()), Some(field));
            assert_eq!(FieldKind::parse(field.label()), Some(field));
        }
        assert_eq!(FieldKind::parse("unknown"), None);
        assert_eq!(FieldKind::default(), FieldKind::Sunflower);
    }

    #[test]
    fn field_defaults_match_natro() {
        let expected = [
            (
                FieldKind::Sunflower,
                PatternKind::CornerXSnake,
                PatternSize::M,
                4,
                true,
                SprinklerLocation::UpperLeft,
                8,
                RotateDirection::None,
                1,
            ),
            (
                FieldKind::Dandelion,
                PatternKind::CornerXSnake,
                PatternSize::M,
                6,
                true,
                SprinklerLocation::UpperLeft,
                10,
                RotateDirection::None,
                1,
            ),
            (
                FieldKind::Mushroom,
                PatternKind::CornerXSnake,
                PatternSize::M,
                2,
                true,
                SprinklerLocation::UpperLeft,
                8,
                RotateDirection::None,
                1,
            ),
            (
                FieldKind::BlueFlower,
                PatternKind::CornerXSnake,
                PatternSize::M,
                7,
                false,
                SprinklerLocation::Center,
                1,
                RotateDirection::Right,
                2,
            ),
            (
                FieldKind::Clover,
                PatternKind::Stationary,
                PatternSize::S,
                1,
                false,
                SprinklerLocation::Center,
                1,
                RotateDirection::None,
                1,
            ),
            (
                FieldKind::Spider,
                PatternKind::CornerXSnake,
                PatternSize::M,
                1,
                true,
                SprinklerLocation::UpperLeft,
                6,
                RotateDirection::None,
                1,
            ),
            (
                FieldKind::Strawberry,
                PatternKind::CornerXSnake,
                PatternSize::M,
                1,
                true,
                SprinklerLocation::UpperRight,
                6,
                RotateDirection::Right,
                2,
            ),
            (
                FieldKind::Bamboo,
                PatternKind::CornerXSnake,
                PatternSize::M,
                3,
                true,
                SprinklerLocation::UpperLeft,
                4,
                RotateDirection::Left,
                2,
            ),
            (
                FieldKind::Pineapple,
                PatternKind::CornerXSnake,
                PatternSize::M,
                1,
                true,
                SprinklerLocation::UpperLeft,
                8,
                RotateDirection::None,
                1,
            ),
            (
                FieldKind::Stump,
                PatternKind::Stationary,
                PatternSize::S,
                1,
                false,
                SprinklerLocation::Center,
                1,
                RotateDirection::None,
                1,
            ),
            (
                FieldKind::Cactus,
                PatternKind::Stationary,
                PatternSize::S,
                1,
                false,
                SprinklerLocation::Center,
                1,
                RotateDirection::None,
                1,
            ),
            (
                FieldKind::Pumpkin,
                PatternKind::CornerXSnake,
                PatternSize::M,
                5,
                true,
                SprinklerLocation::Right,
                8,
                RotateDirection::Right,
                2,
            ),
            (
                FieldKind::PineTree,
                PatternKind::CornerXSnake,
                PatternSize::M,
                3,
                false,
                SprinklerLocation::UpperLeft,
                7,
                RotateDirection::Left,
                2,
            ),
            (
                FieldKind::Rose,
                PatternKind::CornerXSnake,
                PatternSize::M,
                1,
                true,
                SprinklerLocation::LowerRight,
                10,
                RotateDirection::Left,
                4,
            ),
            (
                FieldKind::MountainTop,
                PatternKind::CornerXSnake,
                PatternSize::M,
                3,
                false,
                SprinklerLocation::LowerLeft,
                5,
                RotateDirection::Left,
                4,
            ),
            (
                FieldKind::Coconut,
                PatternKind::CornerXSnake,
                PatternSize::M,
                3,
                true,
                SprinklerLocation::Right,
                6,
                RotateDirection::Right,
                2,
            ),
            (
                FieldKind::Pepper,
                PatternKind::CornerXSnake,
                PatternSize::M,
                5,
                false,
                SprinklerLocation::UpperRight,
                7,
                RotateDirection::None,
                1,
            ),
        ];
        for (
            field,
            pattern,
            size,
            reps,
            invert_lr,
            sprinkler_location,
            sprinkler_distance,
            rotate_direction,
            rotate_turns,
        ) in expected
        {
            let defaults = field.defaults();
            assert_eq!(defaults.pattern, pattern, "{field:?}");
            assert_eq!(defaults.pattern_options.size, size, "{field:?}");
            assert_eq!(defaults.pattern_options.reps, reps, "{field:?}");
            assert!(!defaults.pattern_options.facing_corner, "{field:?}");
            assert!(!defaults.pattern_options.invert_fb, "{field:?}");
            assert_eq!(defaults.pattern_options.invert_lr, invert_lr, "{field:?}");
            assert_eq!(defaults.full_percent, 95, "{field:?}");
            assert_eq!(defaults.sprinkler_location, sprinkler_location, "{field:?}");
            assert_eq!(defaults.sprinkler_distance, sprinkler_distance, "{field:?}");
            assert_eq!(defaults.rotate_direction, rotate_direction, "{field:?}");
            assert_eq!(defaults.rotate_turns, rotate_turns, "{field:?}");
        }
    }

    #[test]
    fn sprinkler_routes_match_natro_types() {
        assert!(
            sprinkler_route(
                FieldKind::Sunflower,
                SprinklerKind::None,
                28.0,
                FieldKind::Sunflower.route_options(),
            )
            .is_empty()
        );
        for kind in [SprinklerKind::Basic, SprinklerKind::Supreme] {
            assert_eq!(
                sprinkler_route(
                    FieldKind::Clover,
                    kind,
                    28.0,
                    FieldKind::Clover.route_options(),
                ),
                vec![
                    TravelAction::Wait { millis: 1000 },
                    TravelAction::Tap {
                        key: TapKey::One,
                        times: 1,
                        hold_ms: 20,
                    },
                ]
            );
        }
        assert_eq!(
            sprinkler_route(
                FieldKind::Sunflower,
                SprinklerKind::Supreme,
                28.0,
                FieldKind::Sunflower.route_options(),
            ),
            vec![
                TravelAction::Move {
                    keys: &[MovementKey::W],
                    millis: 640,
                },
                TravelAction::Move {
                    keys: &[MovementKey::A],
                    millis: 1024,
                },
                TravelAction::Tap {
                    key: TapKey::One,
                    times: 1,
                    hold_ms: 20,
                },
            ]
        );
        for (kind, jumps) in [
            (SprinklerKind::Silver, 2),
            (SprinklerKind::Golden, 3),
            (SprinklerKind::Diamond, 4),
        ] {
            let actions = sprinkler_route(
                FieldKind::Clover,
                kind,
                28.0,
                FieldKind::Clover.route_options(),
            );
            assert_eq!(
                actions
                    .iter()
                    .filter(|action| **action == TravelAction::JumpSprinkler)
                    .count(),
                jumps,
                "{kind:?}"
            );
        }
        let blue_flower = respawn_to_field(
            FieldKind::BlueFlower,
            6,
            SprinklerKind::Supreme,
            MoveMethod::Cannon,
            28.0,
            FieldKind::BlueFlower.route_options(),
        );
        assert_eq!(
            blue_flower.last(),
            Some(&TravelAction::Tap {
                key: TapKey::Period,
                times: 2,
                hold_ms: 20,
            })
        );
    }

    #[test]
    fn sprinkler_names_round_trip() {
        for kind in SprinklerKind::ALL {
            assert_eq!(SprinklerKind::parse(kind.as_str()), Some(kind));
            assert_eq!(SprinklerKind::parse(kind.label()), Some(kind));
        }
        assert_eq!(SprinklerKind::parse("unknown"), None);
        assert_eq!(SprinklerKind::default(), SprinklerKind::Supreme);
    }

    #[test]
    fn sprinkler_locations_and_rotation_overrides_round_trip() {
        for location in SprinklerLocation::ALL {
            assert_eq!(SprinklerLocation::parse(location.as_str()), Some(location));
            assert_eq!(SprinklerLocation::parse(location.label()), Some(location));
        }
        assert_eq!(
            SprinklerLocation::parse("upper left"),
            Some(SprinklerLocation::UpperLeft)
        );
        for direction in RotateDirection::ALL {
            assert_eq!(RotateDirection::parse(direction.as_str()), Some(direction));
        }

        let options = FieldRouteOptions {
            sprinkler_location: SprinklerLocation::Upper,
            sprinkler_distance: 10,
            rotate_direction: RotateDirection::Left,
            rotate_turns: 4,
        };
        let sprinkler =
            sprinkler_route(FieldKind::Sunflower, SprinklerKind::Supreme, 28.0, options);
        assert!(sprinkler.iter().any(|action| matches!(
            action,
            TravelAction::Move { keys, .. } if *keys == [MovementKey::W]
        )));
        let route = respawn_to_field(
            FieldKind::Sunflower,
            6,
            SprinklerKind::Supreme,
            MoveMethod::Cannon,
            28.0,
            options,
        );
        assert_eq!(
            route.last(),
            Some(&TravelAction::Tap {
                key: TapKey::Comma,
                times: 4,
                hold_ms: 20,
            })
        );

        let lower = sprinkler_route(
            FieldKind::Sunflower,
            SprinklerKind::Supreme,
            28.0,
            FieldRouteOptions {
                sprinkler_location: SprinklerLocation::Left,
                ..options
            },
        );
        assert!(lower.iter().any(|action| matches!(
            action,
            TravelAction::Move { keys, .. } if *keys == [MovementKey::A]
        )));
    }

    #[test]
    fn boost_and_sticker_routes_match_natro_path_shape() {
        use super::{
            booster_post_use_route, booster_route, coconut_dis_route, sticker_printer_route,
            sticker_stack_route,
        };
        use crate::core::boost::BoosterKind;
        for kind in [BoosterKind::Blue, BoosterKind::Red, BoosterKind::Mountain] {
            for move_method in MoveMethod::ALL {
                let route = booster_route(kind, 3, move_method);
                assert_eq!(&route[..2], &hive_to_ramp(3)[..]);
                assert_eq!(
                    route
                        .iter()
                        .filter(|action| **action == TravelAction::GoToCannon)
                        .count(),
                    usize::from(move_method == MoveMethod::Cannon)
                );
            }
            let post = booster_post_use_route(kind, 28.0);
            assert!(!post.is_empty());
        }
        assert!(
            booster_post_use_route(BoosterKind::Red, 28.0)
                .iter()
                .any(|action| { matches!(action, TravelAction::Move { .. }) })
        );
        assert!(
            booster_post_use_route(BoosterKind::Blue, 28.0)
                .iter()
                .any(|action| {
                    matches!(action, TravelAction::Walk { keys, .. } if *keys == [MovementKey::D])
                })
        );
        assert!(
            booster_post_use_route(BoosterKind::Mountain, 28.0)
                .iter()
                .any(|action| {
                    matches!(action, TravelAction::Walk { keys, .. } if *keys == [MovementKey::A])
                })
        );
        let coconut = coconut_dis_route(3);
        assert_eq!(&coconut[..2], &hive_to_ramp(3)[..]);
        for move_method in MoveMethod::ALL {
            let stack = sticker_stack_route(3, move_method);
            assert_eq!(&stack[..2], &hive_to_ramp(3)[..]);
            assert_eq!(
                stack
                    .iter()
                    .filter(|action| **action == TravelAction::GoToCannon)
                    .count(),
                usize::from(move_method == MoveMethod::Cannon)
            );
            let printer = sticker_printer_route(3, move_method);
            assert_eq!(&printer[..2], &hive_to_ramp(3)[..]);
            assert_eq!(
                printer
                    .iter()
                    .filter(|action| **action == TravelAction::GoToCannon)
                    .count(),
                usize::from(move_method == MoveMethod::Cannon)
            );
        }
    }
}
