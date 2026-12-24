//! Travel routes used after a respawn to reach the selected field.
//!
//! Adapted from Natro Macro (GPL-3.0):
//! - `paths/gtf-*.ahk` (Cannon move method, or the walking path when the field
//!   has no Cannon branch),
//! - `submacros/natro_macro.ahk`: `nm_Reset`, `nm_gotoRamp`, `nm_gotoCannon`
//!   and `nm_Walk`.
//!
//! BSS respawns the character directly at its own hive, so the trip starts
//! with converting pollen there, then walks forward/right to the cannon ramp
//! and follows the field's Natro path. Distances are expressed in tiles (four
//! studs) and scale with the live movement speed.

use crate::core::navigate::MovementKey;
use crate::core::patterns::PatternKind;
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    #[default]
    PineTree,
    Pineapple,
    Pumpkin,
    Rose,
    Spider,
    Strawberry,
    Stump,
    Sunflower,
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
}

/// Sprinkler item used at the field, matching Natro Macro's sprinkler types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SprinklerKind {
    #[default]
    None,
    Basic,
    Silver,
    Golden,
    Diamond,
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
    /// Press `keys` and keep them held for the following actions.
    Hold { keys: &'static [MovementKey] },
    /// Release only the listed held keys.
    Release { keys: &'static [MovementKey] },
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

/// Field-specific part of the route after reaching the ramp. Cannon branches
/// are used where Natro's `gtf-*.ahk` has one; the remaining fields use the
/// walking branch.
fn field_route(field: FieldKind) -> Vec<TravelAction> {
    match field {
        FieldKind::Bamboo => vec![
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
        FieldKind::BlueFlower => vec![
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
        FieldKind::Cactus => vec![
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
        FieldKind::Clover => vec![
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
        FieldKind::MountainTop => vec![
            TravelAction::GoToCannon,
            convert_key(),
            wait(2800),
            walk(FWD, 6.0),
            walk(RIGHT, 1.0),
        ],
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
        FieldKind::PineTree => vec![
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
        FieldKind::Pineapple => vec![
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
        FieldKind::Pumpkin => vec![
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
        FieldKind::Rose => vec![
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
        FieldKind::Spider => vec![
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
        FieldKind::Strawberry => vec![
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
        FieldKind::Stump => vec![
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
        FieldKind::Sunflower => vec![
            walk(BACK, 9.0),
            walk(BACK_RIGHT, 6.75),
            rotate_right(2),
            walk(RIGHT, 29.0),
        ],
    }
}

const SPRINKLER_SHIFT_TILES: f32 = 4.5;
const SPRINKLER_DIAGONAL_TILES: f32 = 6.3;
const SPRINKLER_REST_MS: u64 = 500;

fn jump_sprinkler() -> TravelAction {
    TravelAction::JumpSprinkler
}

/// Natro Macro `nm_setSprinkler` from the field centre. Basic and Supreme
/// place one sprinkler with a single hotbar press; Silver/Golden/Diamond do
/// 2/3/4 airborne placements with Natro's relative moves between them.
pub fn sprinkler_route(kind: SprinklerKind) -> Vec<TravelAction> {
    match kind {
        SprinklerKind::None => Vec::new(),
        SprinklerKind::Basic | SprinklerKind::Supreme => {
            vec![tap_hold(TapKey::One, TAP_HOLD_MS)]
        }
        SprinklerKind::Silver | SprinklerKind::Golden | SprinklerKind::Diamond => {
            let mut actions = vec![
                jump_sprinkler(),
                walk(FWD, SPRINKLER_SHIFT_TILES),
                wait(SPRINKLER_REST_MS),
                jump_sprinkler(),
            ];
            match kind {
                SprinklerKind::Silver => actions.push(walk(BACK, SPRINKLER_SHIFT_TILES)),
                SprinklerKind::Golden => {
                    actions.push(walk(LEFT, SPRINKLER_SHIFT_TILES));
                    actions.push(wait(SPRINKLER_REST_MS));
                    actions.push(jump_sprinkler());
                    actions.push(walk(BACK_RIGHT, SPRINKLER_DIAGONAL_TILES));
                }
                SprinklerKind::Diamond => {
                    actions.push(walk(LEFT, SPRINKLER_SHIFT_TILES));
                    actions.push(wait(SPRINKLER_REST_MS));
                    actions.push(jump_sprinkler());
                    actions.push(walk(BACK, SPRINKLER_SHIFT_TILES));
                    actions.push(wait(SPRINKLER_REST_MS));
                    actions.push(jump_sprinkler());
                    actions.push(walk(RIGHT, SPRINKLER_SHIFT_TILES));
                }
                _ => unreachable!(),
            }
            actions
        }
    }
}

/// Complete route after `Esc -> R -> Enter` respawns the character at its
/// hive: convert there, walk to the ramp, follow the selected field path and
/// place the selected sprinklers at the field.
pub fn respawn_to_field(
    field: FieldKind,
    hive_slot: u32,
    sprinkler: SprinklerKind,
) -> Vec<TravelAction> {
    let mut actions = vec![TravelAction::ConvertPollen];
    actions.extend(hive_to_ramp(hive_slot));
    actions.extend(field_route(field));
    actions.extend(sprinkler_route(sprinkler));
    actions
}

/// Walk from the field centre to the CornerXSnake start corner.
///
/// Pine Tree uses Natro Macro's Upper Left sprinkler location at distance 7:
/// forward 2500 * 7 / 10 ms and left 1750 * 7 / 10 ms at 18 studs/s, which is
/// 7.875 and 5.5125 tiles, then Natro's one Left camera turn.
pub fn pattern_start_route(
    pattern: PatternKind,
    field: FieldKind,
    cols: u32,
    rows: u32,
) -> Vec<TravelAction> {
    if pattern != PatternKind::CornerXSnake {
        return Vec::new();
    }
    if field == FieldKind::PineTree {
        return vec![walk(FWD, 7.875), walk(LEFT, 5.5125), rotate_left(1)];
    }
    let west = (cols.max(2) - 1) as f32 / 2.0;
    let south = (rows.max(2) - 1) as f32 / 2.0;
    vec![walk(LEFT, west), walk(BACK, south)]
}

#[cfg(test)]
mod tests {
    use super::{
        FieldKind, SprinklerKind, TravelAction, hive_to_ramp, pattern_start_route,
        respawn_to_field, rotation_hold_ms, sprinkler_route,
    };
    use crate::core::navigate::MovementKey;
    use crate::core::patterns::PatternKind;
    use crate::core::wayland::TapKey;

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
                let route = respawn_to_field(field, slot, SprinklerKind::None);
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
    fn corner_x_snake_walks_to_the_pine_tree_corner() {
        assert!(pattern_start_route(PatternKind::Snake, FieldKind::PineTree, 6, 5).is_empty());
        assert_eq!(
            pattern_start_route(PatternKind::CornerXSnake, FieldKind::PineTree, 6, 5),
            vec![
                TravelAction::Walk {
                    keys: &[MovementKey::W],
                    tiles: 7.875
                },
                TravelAction::Walk {
                    keys: &[MovementKey::A],
                    tiles: 5.5125
                },
                TravelAction::Tap {
                    key: TapKey::Comma,
                    times: 1,
                    hold_ms: 20
                },
            ]
        );
    }

    #[test]
    fn corner_x_snake_other_fields_walk_to_bottom_left() {
        assert_eq!(
            pattern_start_route(PatternKind::CornerXSnake, FieldKind::Sunflower, 6, 5),
            vec![
                TravelAction::Walk {
                    keys: &[MovementKey::A],
                    tiles: 2.5
                },
                TravelAction::Walk {
                    keys: &[MovementKey::S],
                    tiles: 2.0
                },
            ]
        );
    }

    #[test]
    fn field_names_round_trip() {
        for field in FieldKind::ALL {
            assert_eq!(FieldKind::parse(field.as_str()), Some(field));
            assert_eq!(FieldKind::parse(field.label()), Some(field));
        }
        assert_eq!(FieldKind::parse("unknown"), None);
        assert_eq!(FieldKind::default(), FieldKind::PineTree);
    }

    #[test]
    fn sprinkler_routes_match_natro_types() {
        assert!(sprinkler_route(SprinklerKind::None).is_empty());
        for kind in [SprinklerKind::Basic, SprinklerKind::Supreme] {
            assert_eq!(
                sprinkler_route(kind),
                vec![TravelAction::Tap {
                    key: TapKey::One,
                    times: 1,
                    hold_ms: 20
                }]
            );
        }
        for (kind, jumps) in [
            (SprinklerKind::Silver, 2),
            (SprinklerKind::Golden, 3),
            (SprinklerKind::Diamond, 4),
        ] {
            let actions = sprinkler_route(kind);
            assert_eq!(
                actions
                    .iter()
                    .filter(|action| **action == TravelAction::JumpSprinkler)
                    .count(),
                jumps,
                "{kind:?}"
            );
        }
    }

    #[test]
    fn sprinkler_names_round_trip() {
        for kind in SprinklerKind::ALL {
            assert_eq!(SprinklerKind::parse(kind.as_str()), Some(kind));
            assert_eq!(SprinklerKind::parse(kind.label()), Some(kind));
        }
        assert_eq!(SprinklerKind::parse("unknown"), None);
        assert_eq!(SprinklerKind::default(), SprinklerKind::None);
    }
}
