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
    CornerXSnake,
    Lines,
    Squares,
    Diamonds,
    Fork,
    Stationary,
}

impl PatternKind {
    pub const ALL: [Self; 7] = [
        Self::Snake,
        Self::CornerXSnake,
        Self::Lines,
        Self::Squares,
        Self::Diamonds,
        Self::Fork,
        Self::Stationary,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Snake => "Snake",
            Self::CornerXSnake => "CornerXSnake",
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
        match self.kind {
            PatternKind::Stationary => 1,
            PatternKind::CornerXSnake => 24,
            _ => 4,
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
            PatternKind::CornerXSnake => {
                // Natro's CornerXSnake: 24 fixed legs starting from a field
                // corner, with two diagonal crossings and two `reps`-sized
                // connectors.
                let diagonal = 8.0 * std::f32::consts::SQRT_2;
                let short_diagonal = 4.0 * std::f32::consts::SQRT_2;
                let reps = self.reps as f32;
                match self.leg {
                    0 => Step {
                        keys: WEST,
                        tiles: 4.0,
                    },
                    1 => Step {
                        keys: NORTH,
                        tiles: 2.0,
                    },
                    2 => Step {
                        keys: EAST,
                        tiles: 8.0,
                    },
                    3 => Step {
                        keys: NORTH,
                        tiles: 2.0,
                    },
                    4 => Step {
                        keys: WEST,
                        tiles: 8.0,
                    },
                    5 => Step {
                        keys: SOUTH_EAST,
                        tiles: diagonal,
                    },
                    6 => Step {
                        keys: WEST,
                        tiles: 8.0,
                    },
                    7 => Step {
                        keys: NORTH,
                        tiles: 2.0,
                    },
                    8 => Step {
                        keys: EAST,
                        tiles: 8.0,
                    },
                    9 => Step {
                        keys: NORTH,
                        tiles: 16.7,
                    },
                    10 => Step {
                        keys: EAST,
                        tiles: 6.0 + reps,
                    },
                    11 => Step {
                        keys: NORTH_EAST,
                        tiles: 3.0,
                    },
                    12 => Step {
                        keys: WEST,
                        tiles: 2.0 + reps,
                    },
                    13 => Step {
                        keys: SOUTH,
                        tiles: 5.0,
                    },
                    14 => Step {
                        keys: WEST,
                        tiles: 8.0,
                    },
                    15 => Step {
                        keys: SOUTH,
                        tiles: 2.0,
                    },
                    16 => Step {
                        keys: EAST,
                        tiles: 8.0,
                    },
                    17 => Step {
                        keys: SOUTH,
                        tiles: 2.0,
                    },
                    18 => Step {
                        keys: WEST,
                        tiles: 8.0,
                    },
                    19 => Step {
                        keys: SOUTH,
                        tiles: 2.0,
                    },
                    20 => Step {
                        keys: EAST,
                        tiles: 8.0,
                    },
                    21 => Step {
                        keys: SOUTH,
                        tiles: 3.0,
                    },
                    22 => Step {
                        keys: WEST,
                        tiles: 8.0,
                    },
                    _ => Step {
                        keys: NORTH_EAST,
                        tiles: short_diagonal,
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

    /// Bottom-left corner, the starting point of CornerXSnake.
    pub fn at_bottom_left(cols: u32, rows: u32) -> Self {
        let mut runner = Self::new(cols, rows);
        runner.x = 0.0;
        runner.y = runner.rows;
        runner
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
        // Step::tiles / walk_tiles measure travelled distance, so a diagonal
        // covers tiles/sqrt(2) on each axis.
        if dx != 0.0 && dy != 0.0 {
            dx *= std::f32::consts::FRAC_1_SQRT_2;
            dy *= std::f32::consts::FRAC_1_SQRT_2;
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
    use super::{PathRunner, PatternIter, PatternKind, SOUTH_EAST, Step};
    use crate::core::navigate::MovementKey;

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
    fn corner_x_snake_starts_from_bottom_left_and_has_24_legs() {
        let mut path = PatternIter::new(PatternKind::CornerXSnake, 6);
        let legs: Vec<_> = (0..24).map(|_| path.next().unwrap()).collect();
        assert_eq!(legs[0].keys, &[MovementKey::A]);
        assert_eq!(legs[0].tiles, 4.0);
        assert_eq!(legs[5].keys, SOUTH_EAST);
        assert!((legs[5].tiles - 8.0 * std::f32::consts::SQRT_2).abs() < 1e-4);
        assert_eq!(legs[10].tiles, 12.0);
        assert_eq!(path.next().unwrap().keys, legs[0].keys);

        let mut runner = PathRunner::at_bottom_left(6, 5);
        assert_eq!((runner.x, runner.y), (0.0, 4.0));
        for _ in 0..500 {
            let planned = runner.plan(path.next().unwrap());
            assert!((0.0..=runner.cols).contains(&runner.x));
            assert!((0.0..=runner.rows).contains(&runner.y));
            assert!(planned.tiles >= 0.0 && planned.tiles.is_finite());
        }
    }

    #[test]
    fn diagonal_steps_move_equally_on_both_axes() {
        let mut runner = PathRunner::new(100, 100);
        let planned = runner.plan(Step {
            keys: SOUTH_EAST,
            tiles: 2.0,
        });
        assert_eq!(planned.tiles, 2.0);
        let start = (49.5, 49.5);
        assert!((runner.x - start.0 - std::f32::consts::SQRT_2).abs() < 1e-4);
        assert!((runner.y - start.1 - std::f32::consts::SQRT_2).abs() < 1e-4);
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
