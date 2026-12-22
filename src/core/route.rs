//! Travel route used after a respawn to reach Pine Tree Field.
//!
//! Adapted from Natro Macro (GPL-3.0):
//! - `paths/gtf-pinetree.ahk` (Cannon move method),
//! - `submacros/natro_macro.ahk`: `nm_Reset`, `nm_gotoRamp` and `nm_gotoCannon`.
//!
//! BSS respawns the character directly at its own hive, so the trip starts
//! with converting pollen there, then walks forward/right to the cannon ramp,
//! approaches the cannon and launches towards Pine Tree Field. Distances are
//! expressed in tiles (four studs) and scale with the configured
//! milliseconds-per-tile hold.

use crate::core::navigate::MovementKey;

const FWD: &[MovementKey] = &[MovementKey::W];
const RIGHT: &[MovementKey] = &[MovementKey::D];

/// One action of the automatic trip from the hive to Pine Tree Field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TravelAction {
    /// Hold `keys` for `tiles` tiles worth of time.
    Walk {
        keys: &'static [MovementKey],
        tiles: f32,
    },
    /// Convert pollen at the player's hive with the interact key.
    ConvertPollen,
    /// Jump forward/right along the ramp until the cannon prompt is visible.
    GoToCannon,
    /// Enter the cannon, aim and launch to Pine Tree Field.
    LaunchToPineTree,
}

fn walk(keys: &'static [MovementKey], tiles: f32) -> TravelAction {
    TravelAction::Walk { keys, tiles }
}

/// Natro Macro `nm_gotoRamp`: from the hive to the ramp/cannon.
pub fn hive_to_ramp(hive_slot: u32) -> Vec<TravelAction> {
    let slot = hive_slot.clamp(1, 6) as f32;
    vec![walk(FWD, 5.0), walk(RIGHT, 9.2 * slot - 4.0)]
}

/// Complete route after `Esc -> R -> Enter` respawns the character at its
/// hive: convert there, walk to the cannon and launch to Pine Tree Field.
pub fn respawn_to_pine_tree(hive_slot: u32) -> Vec<TravelAction> {
    let mut actions = vec![TravelAction::ConvertPollen];
    actions.extend(hive_to_ramp(hive_slot));
    actions.push(TravelAction::GoToCannon);
    actions.push(TravelAction::LaunchToPineTree);
    actions
}

#[cfg(test)]
mod tests {
    use super::{TravelAction, hive_to_ramp, respawn_to_pine_tree};
    use crate::core::navigate::MovementKey;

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
    fn complete_route_starts_at_hive_and_uses_cannon() {
        for slot in 1..=6 {
            let route = respawn_to_pine_tree(slot);
            assert_eq!(
                route,
                vec![
                    TravelAction::ConvertPollen,
                    TravelAction::Walk {
                        keys: &[MovementKey::W],
                        tiles: 5.0
                    },
                    TravelAction::Walk {
                        keys: &[MovementKey::D],
                        tiles: 9.2 * slot as f32 - 4.0
                    },
                    TravelAction::GoToCannon,
                    TravelAction::LaunchToPineTree,
                ]
            );
        }
    }
}
