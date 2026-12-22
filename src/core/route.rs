//! Travel route used after a full-backpack respawn.
//!
//! Adapted from Natro Macro (GPL-3.0):
//! - `paths/gtf-pinetree.ahk` (walk variant, the default "Walk" move method),
//! - `submacros/natro_macro.ahk`: `nm_gotoRamp`, `nm_Reset`, `nm_spawnMoveTo`
//!   and the `slotMove` table.
//!
//! Natro Macro navigates with camera-relative directions and distances in
//! tiles (four studs). Beecro's helper uses the same tile distances with the
//! configured milliseconds-per-tile value, so the route scales with the
//! user's movement calibration. A rotation is a sequence of taps of the
//! right-rotate key (four taps is half a turn).

use crate::core::navigate::MovementKey;

const FWD: &[MovementKey] = &[MovementKey::W];
const BACK: &[MovementKey] = &[MovementKey::S];
const LEFT: &[MovementKey] = &[MovementKey::A];
const RIGHT: &[MovementKey] = &[MovementKey::D];
const FWD_RIGHT: &[MovementKey] = &[MovementKey::W, MovementKey::D];
const FWD_LEFT: &[MovementKey] = &[MovementKey::W, MovementKey::A];
const BACK_LEFT: &[MovementKey] = &[MovementKey::S, MovementKey::A];

/// One action of the automatic trip from spawn to Pine Tree Field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TravelAction {
    /// Hold `keys` for `tiles` tiles worth of time.
    Walk {
        keys: &'static [MovementKey],
        tiles: f32,
    },
    /// Tap the camera rotate-right key `taps` times.
    RotateRight(u32),
    /// Convert pollen at the player's hive with the interact key.
    ConvertPollen,
}

fn walk(keys: &'static [MovementKey], tiles: f32) -> TravelAction {
    TravelAction::Walk { keys, tiles }
}

/// Natro Macro `slotMove`: from the spawn point to the player's hive slot.
pub fn spawn_to_hive(hive_slot: u32) -> Vec<TravelAction> {
    match hive_slot.clamp(1, 6) {
        1 => vec![walk(RIGHT, 4.0), walk(FWD_RIGHT, 20.0)],
        2 => vec![walk(FWD_RIGHT, 13.0), walk(FWD, 6.0)],
        3 => vec![walk(FWD, 20.0), walk(BACK, 4.0)],
        4 => vec![walk(FWD_LEFT, 13.0), walk(FWD, 6.0)],
        5 => vec![walk(LEFT, 4.0), walk(FWD_LEFT, 20.0)],
        _ => vec![walk(FWD_LEFT, 12.0), walk(LEFT, 13.0), walk(FWD_LEFT, 10.0)],
    }
}

/// Natro Macro `nm_gotoRamp`: from the hive slot to the ramp.
pub fn hive_to_ramp(hive_slot: u32) -> Vec<TravelAction> {
    let slot = hive_slot.clamp(1, 6) as f32;
    vec![walk(FWD, 5.0), walk(RIGHT, 9.2 * slot - 4.0)]
}

/// Walk route from the ramp to Pine Tree Field (`gtf-pinetree.ahk`).
pub fn ramp_to_pine_tree() -> Vec<TravelAction> {
    vec![
        walk(BACK_LEFT, 67.5),
        TravelAction::RotateRight(4),
        walk(FWD, 31.0),
        walk(LEFT, 7.8),
        walk(BACK, 10.0),
        walk(RIGHT, 5.0),
        walk(FWD, 1.5),
        walk(LEFT, 60.0),
        walk(RIGHT, 3.75),
        walk(FWD, 38.0),
        walk(FWD_LEFT, 33.0),
    ]
}

/// Complete route after `Esc -> R -> Enter` respawns the character at spawn:
/// walk to the configured hive slot, then to the ramp and on to Pine Tree
/// Field.
pub fn respawn_to_pine_tree(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = spawn_to_hive(hive_slot);
    // Mirrors Natro Macro's reset flow: walk to the hive slot, convert the
    // full backpack there, then start the route from the hive to the ramp.
    actions.push(TravelAction::ConvertPollen);
    actions.extend(hive_to_ramp(hive_slot));
    actions.extend(ramp_to_pine_tree());
    actions
}

#[cfg(test)]
mod tests {
    use super::{TravelAction, hive_to_ramp, ramp_to_pine_tree, spawn_to_hive};
    use crate::core::navigate::MovementKey;

    #[test]
    fn spawn_moves_cover_all_six_slots() {
        for slot in 1..=6 {
            let actions = spawn_to_hive(slot);
            assert!(!actions.is_empty());
            for action in actions {
                match action {
                    TravelAction::Walk { keys, tiles } => {
                        assert!(!keys.is_empty());
                        assert!(tiles > 0.0 && tiles.is_finite());
                    }
                    TravelAction::RotateRight(_) | TravelAction::ConvertPollen => {
                        panic!("slot move must only walk")
                    }
                }
            }
        }
        assert_eq!(
            spawn_to_hive(6),
            vec![
                TravelAction::Walk {
                    keys: &[MovementKey::W, MovementKey::A],
                    tiles: 12.0
                },
                TravelAction::Walk {
                    keys: &[MovementKey::A],
                    tiles: 13.0
                },
                TravelAction::Walk {
                    keys: &[MovementKey::W, MovementKey::A],
                    tiles: 10.0
                },
            ]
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
    fn pine_tree_route_matches_natro_walk_path() {
        let route = ramp_to_pine_tree();
        let walks: Vec<(usize, f32)> = route
            .iter()
            .enumerate()
            .filter_map(|(index, action)| match action {
                TravelAction::Walk { tiles, .. } => Some((index, *tiles)),
                TravelAction::RotateRight(_) | TravelAction::ConvertPollen => None,
            })
            .collect();
        assert_eq!(walks.len(), 10);
        assert_eq!(
            route,
            vec![
                TravelAction::Walk {
                    keys: &[MovementKey::S, MovementKey::A],
                    tiles: 67.5
                },
                TravelAction::RotateRight(4),
                TravelAction::Walk {
                    keys: &[MovementKey::W],
                    tiles: 31.0
                },
                TravelAction::Walk {
                    keys: &[MovementKey::A],
                    tiles: 7.8
                },
                TravelAction::Walk {
                    keys: &[MovementKey::S],
                    tiles: 10.0
                },
                TravelAction::Walk {
                    keys: &[MovementKey::D],
                    tiles: 5.0
                },
                TravelAction::Walk {
                    keys: &[MovementKey::W],
                    tiles: 1.5
                },
                TravelAction::Walk {
                    keys: &[MovementKey::A],
                    tiles: 60.0
                },
                TravelAction::Walk {
                    keys: &[MovementKey::D],
                    tiles: 3.75
                },
                TravelAction::Walk {
                    keys: &[MovementKey::W],
                    tiles: 38.0
                },
                TravelAction::Walk {
                    keys: &[MovementKey::W, MovementKey::A],
                    tiles: 33.0
                },
            ]
        );
    }

    #[test]
    fn complete_route_has_no_empty_or_nonpositive_steps() {
        for slot in 1..=6 {
            let route = super::respawn_to_pine_tree(slot);
            assert!(route.len() >= 15);
            let convert_at = route
                .iter()
                .position(|action| *action == TravelAction::ConvertPollen)
                .expect("route converts pollen at the hive");
            assert_eq!(convert_at, super::spawn_to_hive(slot).len());
            assert_eq!(
                route
                    .iter()
                    .filter(|action| **action == TravelAction::ConvertPollen)
                    .count(),
                1
            );
            for action in route {
                if let TravelAction::Walk { keys, tiles } = action {
                    assert!(!keys.is_empty());
                    assert!(tiles > 0.0 && tiles.is_finite());
                }
            }
        }
    }
}
