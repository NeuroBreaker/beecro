//! Field coverage patterns adapted from Natro Macro's `patterns/*.ahk`.
//!
//! Natro Macro (https://github.com/NatroTeam/NatroMacro) — GPL-3.0.
//! The original files describe a route as a list of legs: a set of held keys
//! and a distance in tiles (one tile = four studs). That idea is reused here;
//! the AHK implementation itself is not copied. Distances are expressed in
//! tiles and turned into key-hold durations by the input backend.

use std::time::Duration;

use crate::core::navigate::MovementKey;
use crate::core::wayland::TapKey;

const NONE: &[MovementKey] = &[];
const NORTH: &[MovementKey] = &[MovementKey::W];
const SOUTH: &[MovementKey] = &[MovementKey::S];
const EAST: &[MovementKey] = &[MovementKey::D];
const WEST: &[MovementKey] = &[MovementKey::A];
const NORTH_EAST: &[MovementKey] = &[MovementKey::W, MovementKey::D];
const SOUTH_EAST: &[MovementKey] = &[MovementKey::S, MovementKey::D];
const SOUTH_WEST: &[MovementKey] = &[MovementKey::S, MovementKey::A];
const NORTH_WEST: &[MovementKey] = &[MovementKey::W, MovementKey::A];

const AURYN_BASE_TILES: f32 = 175.0 * 9.0 / 2000.0 * 1.1;
const AURYN_LEGS: [(&[MovementKey], f32); 48] = [
    (NORTH, 1.0),
    (NORTH_WEST, 1.4),
    (WEST, 1.0),
    (SOUTH_WEST, 4.2),
    (WEST, 1.0),
    (NORTH_WEST, 1.4),
    (NORTH, 1.0),
    (NORTH_EAST, 1.4),
    (EAST, 1.0),
    (SOUTH_EAST, 4.2),
    (EAST, 1.0),
    (NORTH_EAST, 1.4),
    (NORTH, 2.0),
    (NORTH_WEST, 2.8),
    (WEST, 2.0),
    (SOUTH_WEST, 2.8),
    (SOUTH, 2.0),
    (SOUTH_EAST, 2.8),
    (EAST, 2.0),
    (NORTH_EAST, 2.8),
    (NORTH, 2.0),
    (NORTH_WEST, 2.8),
    (WEST, 2.0),
    (SOUTH_WEST, 2.8),
    (SOUTH, 1.0),
    (SOUTH_EAST, 1.4),
    (EAST, 1.0),
    (NORTH_EAST, 4.2),
    (EAST, 1.0),
    (SOUTH_EAST, 1.4),
    (SOUTH, 1.0),
    (SOUTH_WEST, 1.4),
    (WEST, 1.0),
    (NORTH_WEST, 1.4),
    (WEST, 1.0),
    (SOUTH_WEST, 1.4),
    (SOUTH, 2.0),
    (SOUTH_EAST, 2.8),
    (EAST, 2.0),
    (NORTH_EAST, 2.8),
    (NORTH, 2.0),
    (NORTH_WEST, 2.8),
    (WEST, 2.0),
    (SOUTH_WEST, 2.8),
    (SOUTH, 2.0),
    (SOUTH_EAST, 2.8),
    (EAST, 2.0),
    (NORTH_EAST, 2.8),
];
const ELOL_SPACING: f32 = 274.0 * 9.0 / 2000.0;
const ELOL_DIAGONAL: f32 = 1094.0 * 9.0 / 2000.0;
const FORK_GAP: f32 = 0.75;
const FORK_DIAGONAL: f32 = FORK_GAP * std::f32::consts::SQRT_2;
const FORK_LENGTH: f32 = (40.0 - FORK_GAP * 16.0 - FORK_DIAGONAL * 4.0) / 6.0;

/// One leg of a route: which keys to hold and for how many tiles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub keys: &'static [MovementKey],
    pub tiles: f32,
    pub wait: Option<Duration>,
    /// Natro's `Walk(..., hasteCap)` argument: Haste stacks up to this value
    /// do not multiply speed.
    pub haste_cap: u32,
    /// Camera key taps to perform before the move/wait (`nm_cameraRotation`).
    pub rotation: Option<(TapKey, u8)>,
    /// Zoom-out taps to perform before the wait (`ds` digi stop).
    pub zoom_out_taps: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PatternKind {
    Snake,
    #[default]
    CornerXSnake,
    Lines,
    Squares,
    Diamonds,
    Fork,
    Auryn,
    Slimline,
    SuperCat,
    XSnake,
    ELol,
    Kettle,
    Stationary,
}

impl PatternKind {
    pub const ALL: [Self; 13] = [
        Self::Snake,
        Self::CornerXSnake,
        Self::Lines,
        Self::Squares,
        Self::Diamonds,
        Self::Fork,
        Self::Auryn,
        Self::Slimline,
        Self::SuperCat,
        Self::XSnake,
        Self::ELol,
        Self::Kettle,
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
            Self::Auryn => "Auryn",
            Self::Slimline => "Slimline",
            Self::SuperCat => "SuperCat",
            Self::XSnake => "XSnake",
            Self::ELol => "e_lol",
            Self::Kettle => "Kettle",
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

/// Natro Macro field pattern size (`FieldPatternSize`): XS..XL.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PatternSize {
    XS,
    S,
    #[default]
    M,
    L,
    XL,
}

impl PatternSize {
    pub const ALL: [Self; 5] = [Self::XS, Self::S, Self::M, Self::L, Self::XL];

    pub fn label(self) -> &'static str {
        self.as_str()
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::XS => "XS",
            Self::S => "S",
            Self::M => "M",
            Self::L => "L",
            Self::XL => "XL",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|size| size.as_str().eq_ignore_ascii_case(value))
    }

    pub fn factor(self) -> f32 {
        match self {
            Self::XS => 0.25,
            Self::S => 0.5,
            Self::M => 1.0,
            Self::L => 1.5,
            Self::XL => 2.0,
        }
    }
}

/// Parameters passed by Natro Macro to `nm_gather`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatternOptions {
    pub size: PatternSize,
    pub reps: u32,
    pub facing_corner: bool,
    pub invert_fb: bool,
    pub invert_lr: bool,
}

impl Default for PatternOptions {
    fn default() -> Self {
        Self {
            size: PatternSize::M,
            // Natro's fallback FieldPatternReps when no field defaults apply.
            reps: 3,
            facing_corner: false,
            invert_fb: false,
            invert_lr: false,
        }
    }
}

fn invert_keys(
    keys: &'static [MovementKey],
    invert_fb: bool,
    invert_lr: bool,
) -> &'static [MovementKey] {
    if !invert_fb && !invert_lr {
        return keys;
    }
    let mut north = keys.contains(&MovementKey::W);
    let mut south = keys.contains(&MovementKey::S);
    let mut west = keys.contains(&MovementKey::A);
    let mut east = keys.contains(&MovementKey::D);
    if invert_fb {
        std::mem::swap(&mut north, &mut south);
    }
    if invert_lr {
        std::mem::swap(&mut west, &mut east);
    }
    match (north, south, west, east) {
        (true, false, false, false) => NORTH,
        (false, true, false, false) => SOUTH,
        (false, false, true, false) => WEST,
        (false, false, false, true) => EAST,
        (true, false, true, false) => NORTH_WEST,
        (true, false, false, true) => NORTH_EAST,
        (false, true, true, false) => SOUTH_WEST,
        (false, true, false, true) => SOUTH_EAST,
        _ => NONE,
    }
}

/// Endlessly repeats the legs of a Natro-style pattern.
///
/// `reps` plays the role of the `reps` variable in the AHK files: Snake and
/// Lines sweep that many lines per half, while Squares and Diamonds grow by
/// one tile on every repetition.
pub struct PatternIter {
    kind: PatternKind,
    options: PatternOptions,
    rep: u32,
    leg: u32,
    cycle_finished: bool,
    kettle_steps: Vec<Step>,
}

impl PatternIter {
    #[cfg(test)]
    pub fn new(kind: PatternKind, reps: u32) -> Self {
        Self::with_options(
            kind,
            PatternOptions {
                reps,
                ..PatternOptions::default()
            },
        )
    }

    pub fn with_options(kind: PatternKind, options: PatternOptions) -> Self {
        Self {
            kind,
            options: PatternOptions {
                reps: options.reps.max(1),
                ..options
            },
            rep: 0,
            leg: 0,
            cycle_finished: false,
            kettle_steps: if kind == PatternKind::Kettle {
                kettle_steps()
            } else {
                Vec::new()
            },
        }
    }

    /// Returns whether the last yielded leg finished one full Natro pattern
    /// script, resetting the flag.
    pub fn take_cycle_finished(&mut self) -> bool {
        std::mem::replace(&mut self.cycle_finished, false)
    }

    fn reps(&self) -> u32 {
        self.options.reps
    }

    fn size(&self) -> f32 {
        self.options.size.factor()
    }

    fn direction(&self, keys: &'static [MovementKey]) -> &'static [MovementKey] {
        invert_keys(keys, self.options.invert_fb, self.options.invert_lr)
    }

    fn move_step(&self, keys: &'static [MovementKey], tiles: f32) -> Step {
        self.capped_step(keys, tiles, 0)
    }

    fn capped_step(&self, keys: &'static [MovementKey], tiles: f32, haste_cap: u32) -> Step {
        Step {
            keys: self.direction(keys),
            tiles,
            wait: None,
            haste_cap,
            rotation: None,
            zoom_out_taps: 0,
        }
    }

    fn legs(&self) -> u32 {
        match self.kind {
            PatternKind::Stationary => 1,
            PatternKind::CornerXSnake => 24,
            PatternKind::Auryn => 48,
            PatternKind::Slimline => 3,
            PatternKind::Fork => 6 + 4 * self.reps() + u32::from(self.options.facing_corner),
            PatternKind::SuperCat => 8,
            PatternKind::XSnake => 20,
            PatternKind::ELol => 4 + 8 * self.reps(),
            PatternKind::Kettle => self.kettle_steps.len() as u32,
            _ => 4,
        }
    }

    fn cycle_reps(&self) -> u32 {
        match self.kind {
            PatternKind::Snake | PatternKind::Lines | PatternKind::SuperCat => self.reps() * 2,
            PatternKind::Squares
            | PatternKind::Diamonds
            | PatternKind::Auryn
            | PatternKind::XSnake => self.reps(),
            _ => 1,
        }
    }

    fn step(&self) -> Step {
        if self.kind == PatternKind::Kettle {
            return self.kettle_steps[self.leg as usize];
        }
        let size = self.size();
        let reps = self.reps() as f32;
        let sqrt2 = std::f32::consts::SQRT_2;

        match self.kind {
            PatternKind::Snake => {
                // Two `reps` passes: forward then "away from center" back.
                let away = self.rep >= self.reps();
                let inward = if away { SOUTH } else { NORTH };
                match self.leg {
                    0 => self.move_step(WEST, 11.0 * size),
                    1 => self.move_step(inward, 1.0),
                    2 => self.move_step(EAST, 11.0 * size),
                    _ => self.move_step(inward, 1.0),
                }
            }
            PatternKind::CornerXSnake => {
                // Natro's CornerXSnake: 24 fixed legs with two diagonal
                // crossings and two `reps`-sized connectors.
                let long_diagonal = 8.0 * size * sqrt2;
                let short_diagonal = 4.0 * size * sqrt2;
                match self.leg {
                    0 => self.move_step(WEST, 4.0 * size),
                    1 => self.move_step(NORTH, 2.0 * size),
                    2 => self.move_step(EAST, 8.0 * size),
                    3 => self.move_step(NORTH, 2.0 * size),
                    4 => self.move_step(WEST, 8.0 * size),
                    5 => self.move_step(SOUTH_EAST, long_diagonal),
                    6 => self.move_step(WEST, 8.0 * size),
                    7 => self.move_step(NORTH, 2.0 * size),
                    8 => self.move_step(EAST, 8.0 * size),
                    9 => self.move_step(NORTH, 6.7 * size + 10.0),
                    10 => self.move_step(EAST, 6.0 + reps),
                    11 => self.move_step(NORTH_EAST, 3.0),
                    12 => self.move_step(WEST, 2.0 + reps),
                    13 => self.move_step(SOUTH, 5.0),
                    14 => self.move_step(WEST, 8.0 * size),
                    15 => self.move_step(SOUTH, 2.0 * size),
                    16 => self.move_step(EAST, 8.0 * size),
                    17 => self.move_step(SOUTH, 2.0 * size),
                    18 => self.move_step(WEST, 8.0 * size),
                    19 => self.move_step(SOUTH, 2.0 * size),
                    20 => self.move_step(EAST, 8.0 * size),
                    21 => self.move_step(SOUTH, 3.0 * size),
                    22 => self.move_step(WEST, 8.0 * size),
                    _ => self.move_step(NORTH_EAST, short_diagonal),
                }
            }
            PatternKind::Lines => {
                // Two `reps` passes: west then "away from center" back east.
                let away = self.rep >= self.reps();
                let sideways = if away { EAST } else { WEST };
                match self.leg {
                    0 => self.move_step(NORTH, 11.0 * size),
                    1 => self.move_step(sideways, 1.0),
                    2 => self.move_step(SOUTH, 11.0 * size),
                    _ => self.move_step(sideways, 1.0),
                }
            }
            PatternKind::Squares => {
                let grow = 5.0 * size + (self.rep + 1) as f32;
                match self.leg {
                    0 => self.move_step(NORTH, grow),
                    1 => self.move_step(WEST, grow),
                    2 => self.move_step(SOUTH, grow),
                    _ => self.move_step(EAST, grow),
                }
            }
            PatternKind::Diamonds => {
                let grow = 5.0 * size + (self.rep + 1) as f32;
                match self.leg {
                    0 => self.move_step(NORTH_WEST, grow),
                    1 => self.move_step(NORTH_EAST, grow),
                    2 => self.move_step(SOUTH_EAST, grow),
                    _ => self.move_step(SOUTH_WEST, grow),
                }
            }
            PatternKind::Fork => {
                let diagonal = FORK_DIAGONAL * 2.0;
                let mut index = self.leg;
                if self.options.facing_corner {
                    if index == 0 {
                        // Natro uses FwdKey directly here, bypassing invert FB/LR.
                        return Step {
                            keys: NORTH,
                            tiles: 1.5,
                            wait: None,
                            haste_cap: 10,
                            rotation: None,
                            zoom_out_taps: 0,
                        };
                    }
                    index -= 1;
                }
                match index {
                    0 => self.move_step(SOUTH_WEST, diagonal),
                    1 => self.move_step(WEST, ((reps - 1.0) * 4.0 + 2.0) * FORK_GAP),
                    2 => self.move_step(NORTH_WEST, diagonal),
                    body_leg => {
                        let after = body_leg - 3;
                        let body = 4 * self.reps();
                        let length = FORK_LENGTH * size;
                        if after < body {
                            match after % 4 {
                                0 => self.capped_step(NORTH, length, 99),
                                2 => self.capped_step(SOUTH, length, 99),
                                _ => self.move_step(EAST, FORK_GAP * 2.0),
                            }
                        } else {
                            match after - body {
                                0 => self.capped_step(NORTH, length, 99),
                                1 => self.move_step(EAST, FORK_GAP * 2.0),
                                _ => self.capped_step(SOUTH, length, 99),
                            }
                        }
                    }
                }
            }
            PatternKind::Auryn => {
                let (keys, multiplier) = AURYN_LEGS[self.leg as usize];
                let a_index = (self.rep + 1) as f32;
                self.move_step(keys, AURYN_BASE_TILES * size * a_index * multiplier)
            }
            PatternKind::Slimline => match self.leg {
                0 => self.move_step(WEST, 4.0 * size + reps * 0.1 - 0.1),
                1 => self.move_step(EAST, 8.0 * size),
                _ => self.move_step(WEST, 4.0 * size),
            },
            PatternKind::SuperCat => {
                let east = self.rep >= self.reps();
                let side = if east { EAST } else { WEST };
                match self.leg {
                    0 => self.move_step(side, 1.25 * size),
                    1 => self.capped_step(NORTH, 7.0 * size, 10),
                    2 => {
                        let tiles = if east { 1.0 } else { 1.25 } * size;
                        self.move_step(side, tiles)
                    }
                    3 => self.capped_step(SOUTH, 6.66 * size, 10),
                    4 => self.move_step(side, 1.25 * size),
                    5 => self.capped_step(NORTH, 7.0 * size, 10),
                    6 => {
                        let tiles = if east { 1.25 } else { 2.0 } * size;
                        self.move_step(side, tiles)
                    }
                    _ => self.capped_step(SOUTH, 6.5 * size, 10),
                }
            }
            PatternKind::XSnake => {
                let long_diagonal = 8.0 * size * sqrt2;
                let short_diagonal = 4.0 * size * sqrt2;
                match self.leg {
                    0 => self.move_step(WEST, 4.0 * size),
                    1 => self.move_step(NORTH, 2.0 * size),
                    2 => self.move_step(EAST, 8.0 * size),
                    3 => self.move_step(NORTH, 2.0 * size),
                    4 => self.move_step(WEST, 8.0 * size),
                    5 => self.move_step(SOUTH_EAST, long_diagonal),
                    6 => self.move_step(WEST, 8.0 * size),
                    7 => self.move_step(NORTH, 2.0 * size),
                    8 => self.move_step(EAST, 8.0 * size),
                    9 => self.move_step(NORTH, 6.7 * size),
                    10 => self.move_step(WEST, 8.0 * size),
                    11 => self.move_step(SOUTH, 2.0 * size),
                    12 => self.move_step(EAST, 8.0 * size),
                    13 => self.move_step(SOUTH, 2.0 * size),
                    14 => self.move_step(WEST, 8.0 * size),
                    15 => self.move_step(SOUTH, 2.0 * size),
                    16 => self.move_step(EAST, 8.0 * size),
                    17 => self.move_step(SOUTH, 3.0 * size),
                    18 => self.move_step(WEST, 8.0 * size),
                    _ => self.move_step(NORTH_EAST, short_diagonal),
                }
            }
            PatternKind::ELol => {
                let loop1_end = 2 + 4 * self.reps();
                let middle_start = loop1_end;
                let loop2_start = middle_start + 2;
                let diagonal = ELOL_DIAGONAL
                    + if self.options.facing_corner {
                        25.0 * 9.0 / 2000.0
                    } else {
                        0.0
                    };
                let diagonal = diagonal * size;
                let leg = self.leg;
                if leg == 0 {
                    self.move_step(WEST, ELOL_SPACING * (reps * 2.0 + 1.0))
                } else if leg == 1 {
                    self.move_step(SOUTH, 5.0 * size)
                } else if leg < loop1_end {
                    match (leg - 2) % 4 {
                        0 | 2 => self.move_step(EAST, ELOL_SPACING),
                        1 => self.move_step(NORTH, 5.0 * size),
                        _ => self.move_step(SOUTH, diagonal),
                    }
                } else if leg == middle_start {
                    self.move_step(WEST, ELOL_SPACING * (reps * 2.0 + 0.5))
                } else if leg == middle_start + 1 {
                    self.move_step(NORTH, 5.0 * size)
                } else {
                    match (leg - loop2_start) % 4 {
                        0 => self.move_step(EAST, ELOL_SPACING),
                        1 => self.move_step(SOUTH, diagonal),
                        2 => self.move_step(EAST, ELOL_SPACING * 1.5),
                        _ => self.move_step(NORTH, 5.0 * size),
                    }
                }
            }
            PatternKind::Kettle => unreachable!("Kettle steps are precomputed"),
            PatternKind::Stationary => Step {
                keys: NONE,
                tiles: 0.0,
                wait: Some(Duration::from_secs(10)),
                haste_cap: 0,
                rotation: None,
                zoom_out_taps: 0,
            },
        }
    }
}

/// Kettle.ahk by Dully176 with its default `digi := true` settings:
/// `l = 6`, `s = 1.5`, `h = 3`, two loops, and built-in camera rotations.
/// Like the original AHK script it ignores Natro's pattern size, reps and
/// invert options.
fn kettle_steps() -> Vec<Step> {
    const L: f32 = 6.0;
    const S: f32 = 1.5;
    const H: f32 = 3.0;
    const CORNER_FDC: f32 = 0.3;
    const DW_ALIGN: f32 = 1.5;
    const DW_DRIFT: f32 = 2.0;
    const HW_ALIGN: f32 = 1.0;
    const HW_DRIFT: f32 = 4.0;

    let walk = |keys, tiles| Step {
        keys,
        tiles,
        wait: Some(Duration::from_millis(20)),
        haste_cap: 0,
        rotation: None,
        zoom_out_taps: 0,
    };
    let rotate = |key, times| Step {
        keys: NONE,
        tiles: 0.0,
        wait: Some(Duration::from_millis(35)),
        haste_cap: 0,
        rotation: Some((key, times)),
        zoom_out_taps: 0,
    };
    let digi_stop = |millis| Step {
        keys: NONE,
        tiles: 0.0,
        wait: Some(Duration::from_millis(millis)),
        haste_cap: 0,
        rotation: None,
        zoom_out_taps: 5,
    };

    let mut steps = Vec::with_capacity(110);
    steps.push(rotate(TapKey::PageUp, 4));
    for loop_index in 0..2 {
        // Shape one (straight).
        steps.push(walk(WEST, H));
        steps.push(walk(NORTH, S));
        steps.push(walk(EAST, L));
        steps.push(walk(NORTH, S));
        steps.push(walk(WEST, L));
        steps.push(rotate(TapKey::Comma, 1));
        steps.push(walk(SOUTH_WEST, L));
        steps.push(walk(SOUTH_WEST, DW_ALIGN + DW_DRIFT));
        steps.push(walk(NORTH_EAST, DW_ALIGN));
        if loop_index == 0 {
            steps.push(digi_stop(700));
        }
        steps.push(walk(SOUTH_EAST, S));
        steps.push(walk(NORTH_EAST, L));
        steps.push(walk(SOUTH_EAST, S));
        steps.push(walk(SOUTH_WEST, H));
        steps.push(rotate(TapKey::Period, 1));
        steps.push(walk(SOUTH, H));
        steps.push(walk(EAST, S));
        steps.push(walk(NORTH, L));
        steps.push(walk(EAST, S));
        steps.push(walk(EAST, HW_ALIGN + HW_DRIFT));
        steps.push(walk(WEST, HW_ALIGN));
        if loop_index == 1 {
            steps.push(digi_stop(600));
        }
        steps.push(walk(SOUTH, L));
        steps.push(rotate(TapKey::Comma, 2));
        steps.push(walk(NORTH, L));
        steps.push(walk(EAST, S));
        steps.push(walk(SOUTH, L));
        steps.push(walk(EAST, S));
        steps.push(walk(NORTH, H));
        steps.push(rotate(TapKey::Period, 2));

        // Shape two (diagonal).
        steps.push(walk(NORTH_WEST, H));
        if loop_index == 0 {
            steps.push(digi_stop(850));
        }
        steps.push(walk(NORTH_EAST, S));
        steps.push(walk(SOUTH_EAST, L));
        steps.push(walk(NORTH_EAST, S));
        steps.push(walk(NORTH_WEST, L));
        steps.push(rotate(TapKey::Comma, 1));
        steps.push(walk(WEST, L));
        steps.push(walk(SOUTH, S + CORNER_FDC));
        steps.push(walk(EAST, L));
        steps.push(walk(SOUTH, S + CORNER_FDC));
        steps.push(walk(WEST, H));
        steps.push(rotate(TapKey::Period, 1));
        steps.push(walk(SOUTH_WEST, H));
        steps.push(walk(SOUTH_EAST, S));
        steps.push(walk(NORTH_EAST, L));
        steps.push(walk(SOUTH_EAST, S));
        steps.push(walk(SOUTH_WEST, L));
        steps.push(rotate(TapKey::Comma, 2));
        steps.push(walk(NORTH_EAST, L));
        steps.push(walk(SOUTH_EAST, S));
        steps.push(walk(SOUTH_WEST, L));
        steps.push(walk(SOUTH_EAST, S));
        if loop_index == 1 {
            steps.push(digi_stop(700));
        }
        steps.push(walk(NORTH_EAST, H));
        steps.push(rotate(TapKey::Period, 2));
    }
    steps.push(rotate(TapKey::PageDown, 4));
    steps
}

impl Iterator for PatternIter {
    type Item = Step;

    fn next(&mut self) -> Option<Self::Item> {
        let step = self.step();
        self.leg += 1;
        if self.leg >= self.legs() {
            self.leg = 0;
            self.rep = (self.rep + 1) % self.cycle_reps();
            if self.rep == 0 {
                self.cycle_finished = true;
            }
        }
        Some(step)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        EAST, NORTH, NORTH_EAST, NORTH_WEST, PatternIter, PatternKind, PatternOptions, PatternSize,
        SOUTH, SOUTH_EAST, SOUTH_WEST, WEST,
    };
    use crate::core::navigate::MovementKey;
    use crate::core::wayland::TapKey;

    #[test]
    fn every_pattern_has_valid_steps() {
        for kind in PatternKind::ALL {
            let mut path = PatternIter::new(kind, 6);
            for _ in 0..5_000 {
                let step = path.next().unwrap();
                assert!(step.tiles >= 0.0 && step.tiles.is_finite());
                match kind {
                    PatternKind::Stationary => assert!(step.wait.is_some()),
                    PatternKind::Kettle => assert!(
                        !step.keys.is_empty() || step.rotation.is_some() || step.zoom_out_taps > 0
                    ),
                    _ => {
                        assert!(step.wait.is_none());
                        assert!(!step.keys.is_empty());
                    }
                }
            }
        }
    }

    #[test]
    fn corner_x_snake_has_24_legs() {
        let mut path = PatternIter::new(PatternKind::CornerXSnake, 6);
        let legs: Vec<_> = (0..24).map(|_| path.next().unwrap()).collect();
        assert_eq!(legs[0].keys, &[MovementKey::A]);
        assert_eq!(legs[0].tiles, 4.0);
        assert_eq!(legs[5].keys, SOUTH_EAST);
        assert!((legs[5].tiles - 8.0 * std::f32::consts::SQRT_2).abs() < 1e-4);
        assert_eq!(legs[10].tiles, 12.0);
        assert_eq!(path.next().unwrap().keys, legs[0].keys);
    }

    fn assert_legs(kind: PatternKind, reps: u32, expected: &[(&[MovementKey], f32)]) {
        let mut path = PatternIter::new(kind, reps);
        for (i, &(keys, tiles)) in expected.iter().enumerate() {
            let step = path.next().unwrap();
            assert_eq!(step.keys, keys, "{kind:?} leg {i}");
            assert!(
                (step.tiles - tiles).abs() < 1e-4,
                "{kind:?} leg {i}: {} != {tiles}",
                step.tiles
            );
        }
        let (keys, tiles) = expected[0];
        let next = path.next().unwrap();
        assert_eq!(next.keys, keys, "{kind:?} should wrap");
        assert!((next.tiles - tiles).abs() < 1e-4, "{kind:?} should wrap");
    }

    #[test]
    fn snake_and_lines_match_natro_source_legs() {
        let mut expected = Vec::new();
        for pass in 0..2 {
            let inward = if pass == 0 { NORTH } else { SOUTH };
            for _ in 0..2 {
                expected.extend([(WEST, 11.0), (inward, 1.0), (EAST, 11.0), (inward, 1.0)]);
            }
        }
        assert_legs(PatternKind::Snake, 2, &expected);

        let mut expected = Vec::new();
        for pass in 0..2 {
            let sideways = if pass == 0 { WEST } else { EAST };
            for _ in 0..2 {
                expected.extend([
                    (NORTH, 11.0),
                    (sideways, 1.0),
                    (SOUTH, 11.0),
                    (sideways, 1.0),
                ]);
            }
        }
        assert_legs(PatternKind::Lines, 2, &expected);
    }

    #[test]
    fn squares_diamonds_and_fork_match_natro_source_legs() {
        for kind in [PatternKind::Squares, PatternKind::Diamonds] {
            let directions: Vec<_> = if kind == PatternKind::Squares {
                vec![NORTH, WEST, SOUTH, EAST]
            } else {
                vec![NORTH_WEST, NORTH_EAST, SOUTH_EAST, SOUTH_WEST]
            };
            let mut expected = Vec::new();
            for grow in [6.0, 7.0] {
                for &keys in &directions {
                    expected.push((keys, grow));
                }
            }
            assert_legs(kind, 2, &expected);
        }

        let diag = 0.75 * std::f32::consts::SQRT_2 * 2.0;
        let length = (40.0 - 0.75 * 16.0 - 0.75 * std::f32::consts::SQRT_2 * 4.0) / 6.0;
        let expected = [
            (SOUTH_WEST, diag),
            (WEST, 4.5),
            (NORTH_WEST, diag),
            (NORTH, length),
            (EAST, 1.5),
            (SOUTH, length),
            (EAST, 1.5),
            (NORTH, length),
            (EAST, 1.5),
            (SOUTH, length),
            (EAST, 1.5),
            (NORTH, length),
            (EAST, 1.5),
            (SOUTH, length),
        ];
        assert_legs(PatternKind::Fork, 2, &expected);
    }

    #[test]
    fn corner_slimline_and_x_snake_match_natro_source_legs() {
        let diagonal = 8.0 * std::f32::consts::SQRT_2;
        let short_diagonal = 4.0 * std::f32::consts::SQRT_2;
        assert_legs(
            PatternKind::CornerXSnake,
            6,
            &[
                (WEST, 4.0),
                (NORTH, 2.0),
                (EAST, 8.0),
                (NORTH, 2.0),
                (WEST, 8.0),
                (SOUTH_EAST, diagonal),
                (WEST, 8.0),
                (NORTH, 2.0),
                (EAST, 8.0),
                (NORTH, 16.7),
                (EAST, 12.0),
                (NORTH_EAST, 3.0),
                (WEST, 8.0),
                (SOUTH, 5.0),
                (WEST, 8.0),
                (SOUTH, 2.0),
                (EAST, 8.0),
                (SOUTH, 2.0),
                (WEST, 8.0),
                (SOUTH, 2.0),
                (EAST, 8.0),
                (SOUTH, 3.0),
                (WEST, 8.0),
                (NORTH_EAST, short_diagonal),
            ],
        );
        assert_legs(
            PatternKind::Slimline,
            2,
            &[(WEST, 4.1), (EAST, 8.0), (WEST, 4.0)],
        );

        let xsnake = [
            (WEST, 4.0),
            (NORTH, 2.0),
            (EAST, 8.0),
            (NORTH, 2.0),
            (WEST, 8.0),
            (SOUTH_EAST, diagonal),
            (WEST, 8.0),
            (NORTH, 2.0),
            (EAST, 8.0),
            (NORTH, 6.7),
            (WEST, 8.0),
            (SOUTH, 2.0),
            (EAST, 8.0),
            (SOUTH, 2.0),
            (WEST, 8.0),
            (SOUTH, 2.0),
            (EAST, 8.0),
            (SOUTH, 3.0),
            (WEST, 8.0),
            (NORTH_EAST, short_diagonal),
        ];
        let expected: Vec<_> = xsnake.into_iter().cycle().take(40).collect();
        assert_legs(PatternKind::XSnake, 2, &expected);
    }

    #[test]
    fn auryn_and_supercat_match_natro_source_legs() {
        let base = 175.0 * 9.0 / 2000.0 * 1.1;
        let multipliers = [
            (NORTH, 1.0),
            (NORTH_WEST, 1.4),
            (WEST, 1.0),
            (SOUTH_WEST, 4.2),
            (WEST, 1.0),
            (NORTH_WEST, 1.4),
            (NORTH, 1.0),
            (NORTH_EAST, 1.4),
            (EAST, 1.0),
            (SOUTH_EAST, 4.2),
            (EAST, 1.0),
            (NORTH_EAST, 1.4),
            (NORTH, 2.0),
            (NORTH_WEST, 2.8),
            (WEST, 2.0),
            (SOUTH_WEST, 2.8),
            (SOUTH, 2.0),
            (SOUTH_EAST, 2.8),
            (EAST, 2.0),
            (NORTH_EAST, 2.8),
            (NORTH, 2.0),
            (NORTH_WEST, 2.8),
            (WEST, 2.0),
            (SOUTH_WEST, 2.8),
            (SOUTH, 1.0),
            (SOUTH_EAST, 1.4),
            (EAST, 1.0),
            (NORTH_EAST, 4.2),
            (EAST, 1.0),
            (SOUTH_EAST, 1.4),
            (SOUTH, 1.0),
            (SOUTH_WEST, 1.4),
            (WEST, 1.0),
            (NORTH_WEST, 1.4),
            (WEST, 1.0),
            (SOUTH_WEST, 1.4),
            (SOUTH, 2.0),
            (SOUTH_EAST, 2.8),
            (EAST, 2.0),
            (NORTH_EAST, 2.8),
            (NORTH, 2.0),
            (NORTH_WEST, 2.8),
            (WEST, 2.0),
            (SOUTH_WEST, 2.8),
            (SOUTH, 2.0),
            (SOUTH_EAST, 2.8),
            (EAST, 2.0),
            (NORTH_EAST, 2.8),
        ];
        let mut expected = Vec::new();
        for a_index in [1.0, 2.0] {
            for (keys, multiplier) in multipliers {
                expected.push((keys, base * a_index * multiplier));
            }
        }
        assert_legs(PatternKind::Auryn, 2, &expected);

        let mut expected = Vec::new();
        for west in [true, false] {
            let side = if west { WEST } else { EAST };
            for _ in 0..2 {
                expected.extend([
                    (side, 1.25),
                    (NORTH, 7.0),
                    (side, if west { 1.25 } else { 1.0 }),
                    (SOUTH, 6.66),
                    (side, 1.25),
                    (NORTH, 7.0),
                    (side, if west { 2.0 } else { 1.25 }),
                    (SOUTH, 6.5),
                ]);
            }
        }
        assert_legs(PatternKind::SuperCat, 2, &expected);
    }

    #[test]
    fn e_lol_matches_natro_source_legs() {
        let spacing = 274.0 * 9.0 / 2000.0;
        let diagonal = 1094.0 * 9.0 / 2000.0;
        let mut expected = vec![(WEST, spacing * 5.0), (SOUTH, 5.0)];
        for _ in 0..2 {
            expected.extend([
                (EAST, spacing),
                (NORTH, 5.0),
                (EAST, spacing),
                (SOUTH, diagonal),
            ]);
        }
        expected.extend([(WEST, spacing * 4.5), (NORTH, 5.0)]);
        for _ in 0..2 {
            expected.extend([
                (EAST, spacing),
                (SOUTH, diagonal),
                (EAST, spacing * 1.5),
                (NORTH, 5.0),
            ]);
        }
        assert_legs(PatternKind::ELol, 2, &expected);
    }

    #[test]
    fn stationary_sleeps_ten_seconds() {
        let mut path = PatternIter::new(PatternKind::Stationary, 6);
        for _ in 0..10 {
            let step = path.next().unwrap();
            assert!(step.keys.is_empty());
            assert_eq!(step.tiles, 0.0);
            assert_eq!(step.wait, Some(Duration::from_secs(10)));
        }
    }

    #[test]
    fn pattern_size_reps_and_facing_corner_match_natro_formulas() {
        let mut snake = PatternIter::with_options(
            PatternKind::Snake,
            PatternOptions {
                size: PatternSize::XS,
                reps: 3,
                ..PatternOptions::default()
            },
        );
        assert_eq!(snake.next().unwrap().tiles, 11.0 * 0.25);

        let mut corner = PatternIter::with_options(
            PatternKind::CornerXSnake,
            PatternOptions {
                size: PatternSize::S,
                reps: 4,
                ..PatternOptions::default()
            },
        );
        let legs: Vec<_> = (0..24).map(|_| corner.next().unwrap()).collect();
        assert!((legs[9].tiles - (6.7 * 0.5 + 10.0)).abs() < 1e-4);
        assert_eq!(legs[10].tiles, 10.0);
        assert!((legs[23].tiles - 4.0 * 0.5 * std::f32::consts::SQRT_2).abs() < 1e-4);

        let mut squares = PatternIter::with_options(
            PatternKind::Squares,
            PatternOptions {
                size: PatternSize::L,
                reps: 3,
                ..PatternOptions::default()
            },
        );
        for grow in [8.5, 9.5, 10.5] {
            for _ in 0..4 {
                assert_eq!(squares.next().unwrap().tiles, grow);
            }
        }

        let mut fork = PatternIter::with_options(
            PatternKind::Fork,
            PatternOptions {
                facing_corner: true,
                ..PatternOptions::default()
            },
        );
        let first = fork.next().unwrap();
        assert_eq!(first.keys, NORTH);
        assert_eq!(first.tiles, 1.5);
        assert_eq!(first.haste_cap, 10);
        assert_eq!(fork.next().unwrap().keys, SOUTH_WEST);

        let mut elol = PatternIter::with_options(
            PatternKind::ELol,
            PatternOptions {
                facing_corner: true,
                ..PatternOptions::default()
            },
        );
        let legs: Vec<_> = (0..4 + 8 * 6).map(|_| elol.next().unwrap()).collect();
        let expected = (1094.0 + 25.0) * 9.0 / 2000.0;
        assert!((legs[5].tiles - expected).abs() < 1e-4);
    }

    #[test]
    fn invert_options_flip_natro_direction_keys() {
        let options = PatternOptions {
            invert_fb: true,
            invert_lr: true,
            ..PatternOptions::default()
        };
        let mut snake = PatternIter::with_options(PatternKind::Snake, options);
        assert_eq!(snake.next().unwrap().keys, EAST);
        assert_eq!(snake.next().unwrap().keys, SOUTH);

        let mut fork = PatternIter::with_options(
            PatternKind::Fork,
            PatternOptions {
                facing_corner: true,
                ..options
            },
        );
        assert_eq!(fork.next().unwrap().keys, NORTH);
        assert_eq!(fork.next().unwrap().keys, NORTH_EAST);
    }

    #[test]
    fn fork_and_supercat_use_natro_haste_caps() {
        let mut fork = PatternIter::new(PatternKind::Fork, 2);
        let steps: Vec<_> = (0..6 + 4 * 2).map(|_| fork.next().unwrap()).collect();
        for (index, step) in steps.iter().enumerate() {
            let expected = match index {
                3 | 5 | 7 | 9 | 11 | 13 => 99,
                4 | 6 | 8 | 10 | 12 => 0,
                0..=2 => 0,
                _ => unreachable!(),
            };
            assert_eq!(step.haste_cap, expected, "Fork leg {index}");
        }

        let mut supercat = PatternIter::new(PatternKind::SuperCat, 2);
        for index in 0..32 {
            let step = supercat.next().unwrap();
            let expected = if index % 2 == 0 { 0 } else { 10 };
            assert_eq!(step.haste_cap, expected, "SuperCat leg {index}");
        }
    }

    #[test]
    fn pattern_cycle_boundaries_match_natro_scripts() {
        let reps = 3;
        for kind in PatternKind::ALL {
            let cycle_legs = match kind {
                PatternKind::Snake | PatternKind::Lines => 8 * reps,
                PatternKind::CornerXSnake => 24,
                PatternKind::Squares | PatternKind::Diamonds => 4 * reps,
                PatternKind::Fork => 6 + 4 * reps,
                PatternKind::Auryn => 48 * reps,
                PatternKind::Slimline => 3,
                PatternKind::SuperCat => 16 * reps,
                PatternKind::XSnake => 20 * reps,
                PatternKind::ELol => 4 + 8 * reps,
                PatternKind::Kettle => 110,
                PatternKind::Stationary => 1,
            };
            let mut path = PatternIter::new(kind, reps);
            for leg in 0..cycle_legs {
                path.next().unwrap();
                assert_eq!(
                    path.take_cycle_finished(),
                    leg == cycle_legs - 1,
                    "{kind:?} leg {leg}"
                );
            }
            if cycle_legs > 1 {
                path.next().unwrap();
                assert!(!path.take_cycle_finished(), "{kind:?} started a new cycle");
            }
        }
    }

    #[test]
    fn kettle_matches_user_pattern_with_camera_and_digi_stops() {
        let mut path = PatternIter::new(PatternKind::Kettle, 1);
        let steps: Vec<_> = (0..110).map(|_| path.next().unwrap()).collect();

        // Start/end pitch rotations and the four camera-relative turns.
        assert_eq!(steps[0].rotation, Some((TapKey::PageUp, 4)));
        assert_eq!(steps[0].wait, Some(Duration::from_millis(35)));
        assert_eq!(steps[109].rotation, Some((TapKey::PageDown, 4)));
        let rotations: Vec<_> = steps.iter().filter_map(|step| step.rotation).collect();
        assert_eq!(
            rotations,
            vec![
                (TapKey::PageUp, 4),
                (TapKey::Comma, 1),
                (TapKey::Period, 1),
                (TapKey::Comma, 2),
                (TapKey::Period, 2),
                (TapKey::Comma, 1),
                (TapKey::Period, 1),
                (TapKey::Comma, 2),
                (TapKey::Period, 2),
                (TapKey::Comma, 1),
                (TapKey::Period, 1),
                (TapKey::Comma, 2),
                (TapKey::Period, 2),
                (TapKey::Comma, 1),
                (TapKey::Period, 1),
                (TapKey::Comma, 2),
                (TapKey::Period, 2),
                (TapKey::PageDown, 4),
            ]
        );

        // First five movement legs of shape one, followed by the first corner.
        let first: Vec<_> = steps[1..6]
            .iter()
            .map(|step| (step.keys, step.tiles))
            .collect();
        assert_eq!(
            first,
            vec![
                (WEST, 3.0),
                (NORTH, 1.5),
                (EAST, 6.0),
                (NORTH, 1.5),
                (WEST, 6.0),
            ]
        );
        assert_eq!(steps[6].rotation, Some((TapKey::Comma, 1)));
        for index in [1, 2, 3, 4, 5, 7, 8, 9] {
            assert_eq!(steps[index].wait, Some(Duration::from_millis(20)));
        }
        assert_eq!(steps[6].wait, Some(Duration::from_millis(35)));

        // Conditional corner alignments and diagonal FDC offsets.
        assert_eq!((steps[8].keys, steps[8].tiles), (SOUTH_WEST, 3.5));
        assert_eq!((steps[9].keys, steps[9].tiles), (NORTH_EAST, 1.5));
        let diagonal: Vec<_> = steps
            .iter()
            .filter(|step| step.keys == SOUTH && (step.tiles - 1.8).abs() < 1e-4)
            .collect();
        assert_eq!(diagonal.len(), 4);

        // Digi stops: 700/850 in the first loop, 600/700 in the second.
        let digi: Vec<_> = steps
            .iter()
            .filter(|step| step.zoom_out_taps == 5)
            .map(|step| step.wait.unwrap().as_millis() as u64)
            .collect();
        assert_eq!(digi, vec![700, 850, 600, 700]);

        // The cycle wraps back to the initial pitch-up rotation.
        let next = path.next().unwrap();
        assert_eq!(next.rotation, Some((TapKey::PageUp, 4)));
    }

    #[test]
    fn names_and_sizes_round_trip() {
        for kind in PatternKind::ALL {
            assert_eq!(PatternKind::parse(kind.as_str()), Some(kind));
            let mut path = PatternIter::new(kind, 2);
            for _ in 0..20 {
                assert!(path.next().is_some());
            }
        }
        assert_eq!(PatternKind::parse("unknown"), None);
        for size in PatternSize::ALL {
            assert_eq!(PatternSize::parse(size.as_str()), Some(size));
        }
        assert_eq!(PatternSize::parse("XXL"), None);
    }
}
