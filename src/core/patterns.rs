//! Field coverage patterns adapted from Natro Macro's `patterns/*.ahk`.
//!
//! Natro Macro (https://github.com/NatroTeam/NatroMacro) — GPL-3.0.
//! The original files describe a route as a list of legs: a set of held keys
//! and a distance in tiles (one tile = four studs). That idea is reused here;
//! the AHK implementation itself is not copied. Distances are expressed in
//! tiles and turned into key-hold durations by the input backend.

use crate::core::navigate::MovementKey;

const NONE: &[MovementKey] = &[];
const NORTH: &[MovementKey] = &[MovementKey::W];
const SOUTH: &[MovementKey] = &[MovementKey::S];
const EAST: &[MovementKey] = &[MovementKey::D];
const WEST: &[MovementKey] = &[MovementKey::A];
const NORTH_EAST: &[MovementKey] = &[MovementKey::W, MovementKey::D];
const SOUTH_EAST: &[MovementKey] = &[MovementKey::S, MovementKey::D];
const SOUTH_WEST: &[MovementKey] = &[MovementKey::S, MovementKey::A];
const NORTH_WEST: &[MovementKey] = &[MovementKey::W, MovementKey::A];

/// One leg of a route: which keys to hold and for how many tiles.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub keys: &'static [MovementKey],
    pub tiles: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PatternKind {
    #[default]
    Snake,
    Lines,
    Squares,
    Diamonds,
    Fork,
    Stationary,
}

impl PatternKind {
    pub const ALL: [Self; 6] = [
        Self::Snake,
        Self::Lines,
        Self::Squares,
        Self::Diamonds,
        Self::Fork,
        Self::Stationary,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Snake => "Snake",
            Self::Lines => "Lines",
            Self::Squares => "Squares",
            Self::Diamonds => "Diamonds",
            Self::Fork => "Fork",
            Self::Stationary => "Stationary",
        }
    }

    pub fn as_str(self) -> &'static str {
        self.label()
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str().eq_ignore_ascii_case(value))
    }
}

/// Endlessly repeats the legs of a Natro-style pattern.
///
/// `reps` plays the role of the `reps` variable in the AHK files: Snake and
/// Lines sweep that many lines per half, while Squares and Diamonds grow by
/// one tile on every repetition.
pub struct PatternIter {
    kind: PatternKind,
    reps: u32,
    rep: u32,
    leg: u8,
}

impl PatternIter {
    pub fn new(kind: PatternKind, reps: u32) -> Self {
        Self {
            kind,
            reps: reps.max(1),
            rep: 0,
            leg: 0,
        }
    }

    fn legs(&self) -> u8 {
        if self.kind == PatternKind::Stationary {
            1
        } else {
            4
        }
    }

    fn step(&self) -> Step {
        let grow = 5.0 + (self.rep + 1) as f32;
        let long = 11.0;

        match self.kind {
            PatternKind::Snake => {
                // Natro's Snake: long sideways lines, one tile forward/back
                // between them. Odd repetitions mirror the route around the
                // centre ("away from center" half of the AHK file).
                let mirror = self.rep % 2 == 1;
                let sideways = if mirror { WEST } else { EAST };
                let inward = if mirror { NORTH } else { SOUTH };
                match self.leg {
                    0 => Step {
                        keys: sideways,
                        tiles: long,
                    },
                    1 => Step {
                        keys: inward,
                        tiles: 1.0,
                    },
                    2 => Step {
                        keys: if mirror { EAST } else { WEST },
                        tiles: long,
                    },
                    _ => Step {
                        keys: inward,
                        tiles: 1.0,
                    },
                }
            }
            PatternKind::Lines => {
                // The same comb rotated by 90 degrees.
                let mirror = self.rep % 2 == 1;
                let along = if mirror { SOUTH } else { NORTH };
                let sideways = if mirror { WEST } else { EAST };
                match self.leg {
                    0 => Step {
                        keys: along,
                        tiles: long,
                    },
                    1 => Step {
                        keys: sideways,
                        tiles: 1.0,
                    },
                    2 => Step {
                        keys: if mirror { NORTH } else { SOUTH },
                        tiles: long,
                    },
                    _ => Step {
                        keys: sideways,
                        tiles: 1.0,
                    },
                }
            }
            PatternKind::Squares => match self.leg {
                0 => Step {
                    keys: NORTH,
                    tiles: grow,
                },
                1 => Step {
                    keys: EAST,
                    tiles: grow,
                },
                2 => Step {
                    keys: SOUTH,
                    tiles: grow,
                },
                _ => Step {
                    keys: WEST,
                    tiles: grow,
                },
            },
            PatternKind::Diamonds => match self.leg {
                0 => Step {
                    keys: NORTH_EAST,
                    tiles: grow,
                },
                1 => Step {
                    keys: SOUTH_EAST,
                    tiles: grow,
                },
                2 => Step {
                    keys: SOUTH_WEST,
                    tiles: grow,
                },
                _ => Step {
                    keys: NORTH_WEST,
                    tiles: grow,
                },
            },
            PatternKind::Fork => {
                // Natro's Fork: tight parallel forward/back lines.
                let mirror = self.rep % 2 == 1;
                let along = if mirror { SOUTH } else { NORTH };
                let back = if mirror { NORTH } else { SOUTH };
                match self.leg {
                    0 => Step {
                        keys: along,
                        tiles: 8.0,
                    },
                    1 => Step {
                        keys: EAST,
                        tiles: 1.0,
                    },
                    2 => Step {
                        keys: back,
                        tiles: 8.0,
                    },
                    _ => Step {
                        keys: EAST,
                        tiles: 1.0,
                    },
                }
            }
            PatternKind::Stationary => Step {
                keys: NONE,
                tiles: 1.0,
            },
        }
    }
}

impl Iterator for PatternIter {
    type Item = Step;

    fn next(&mut self) -> Option<Self::Item> {
        let step = self.step();
        self.leg += 1;
        if self.leg >= self.legs() {
            self.leg = 0;
            self.rep = (self.rep + 1) % self.reps;
        }
        Some(step)
    }
}

/// A planned leg, already clipped to the field.
#[derive(Clone, Debug)]
pub struct PlannedStep {
    pub keys: Vec<MovementKey>,
    pub tiles: f32,
}

/// Keeps the generated path inside `cols x rows` tiles.
///
/// The character starts in the middle. If a leg would cross the edge, its
/// keys are mirrored and the leg is walked in the opposite direction instead
/// — so even endlessly growing patterns never leave the field.
pub struct PathRunner {
    x: f32,
    y: f32,
    cols: f32,
    rows: f32,
}

impl PathRunner {
    pub fn new(cols: u32, rows: u32) -> Self {
        Self {
            x: (cols.max(2) - 1) as f32 / 2.0,
            y: (rows.max(2) - 1) as f32 / 2.0,
            cols: cols.max(2) as f32 - 1.0,
            rows: rows.max(2) as f32 - 1.0,
        }
    }

    fn delta(keys: &[MovementKey]) -> (f32, f32) {
        let mut dx = 0.0;
        let mut dy = 0.0;
        for key in keys {
            match key {
                MovementKey::W => dy -= 1.0,
                MovementKey::S => dy += 1.0,
                MovementKey::A => dx -= 1.0,
                MovementKey::D => dx += 1.0,
            }
        }
        (dx, dy)
    }

    fn free_space(position: f32, delta: f32, limit: f32) -> f32 {
        if delta > 0.0 {
            (limit - position) / delta
        } else if delta < 0.0 {
            position / -delta
        } else {
            f32::INFINITY
        }
    }

    pub fn plan(&mut self, step: Step) -> PlannedStep {
        if step.keys.is_empty() {
            return PlannedStep {
                keys: Vec::new(),
                tiles: step.tiles,
            };
        }

        let mut keys = step.keys.to_vec();
        let mut delta = Self::delta(&keys);
        let mut available = Self::free_space(self.x, delta.0, self.cols)
            .min(Self::free_space(self.y, delta.1, self.rows));

        // At the edge: turn the leg around rather than stepping outside.
        if available < 0.05 {
            for key in &mut keys {
                *key = match key {
                    MovementKey::W => MovementKey::S,
                    MovementKey::S => MovementKey::W,
                    MovementKey::A => MovementKey::D,
                    MovementKey::D => MovementKey::A,
                };
            }
            delta = Self::delta(&keys);
            available = Self::free_space(self.x, delta.0, self.cols)
                .min(Self::free_space(self.y, delta.1, self.rows));
        }

        let tiles = step.tiles.min(available.max(0.0));
        self.x = (self.x + delta.0 * tiles).clamp(0.0, self.cols);
        self.y = (self.y + delta.1 * tiles).clamp(0.0, self.rows);

        PlannedStep { keys, tiles }
    }
}

#[cfg(test)]
mod tests {
    use super::{PathRunner, PatternIter, PatternKind};

    #[test]
    fn every_pattern_stays_inside_the_field() {
        for kind in PatternKind::ALL {
            let mut path = PatternIter::new(kind, 6);
            let mut runner = PathRunner::new(6, 5);
            for _ in 0..5_000 {
                let planned = runner.plan(path.next().unwrap());
                assert!(planned.tiles >= 0.0 && planned.tiles.is_finite());
                assert!((0.0..=runner.cols).contains(&runner.x));
                assert!((0.0..=runner.rows).contains(&runner.y));
            }
        }
    }

    #[test]
    fn diamonds_use_two_keys_at_once() {
        let mut path = PatternIter::new(PatternKind::Diamonds, 6);
        for _ in 0..8 {
            let step = path.next().unwrap();
            assert_eq!(step.keys.len(), 2);
        }
    }

    #[test]
    fn stationary_never_moves() {
        let mut path = PatternIter::new(PatternKind::Stationary, 6);
        let mut runner = PathRunner::new(4, 3);
        for _ in 0..100 {
            let planned = runner.plan(path.next().unwrap());
            assert!(planned.keys.is_empty());
            assert_eq!(runner.x, runner.cols / 2.0);
            assert_eq!(runner.y, runner.rows / 2.0);
        }
    }

    #[test]
    fn path_repeats_and_names_round_trip() {
        for kind in PatternKind::ALL {
            assert_eq!(PatternKind::parse(kind.as_str()), Some(kind));
            let mut path = PatternIter::new(kind, 2);
            for _ in 0..20 {
                assert!(path.next().is_some());
            }
        }
        assert_eq!(PatternKind::parse("unknown"), None);
    }
}
