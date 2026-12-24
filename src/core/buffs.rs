//! Speed-buff detection from the BSS buff bar.
//!
//! The HUD shows active buffs in a 30 px strip near the top-left. The icons
//! and stack digits are matched using the same tiny pixel templates as Natro
//! Macro (`Walk.ahk`). The buff values are fed into Natro's movement-speed
//! formula so walking legs can be timed by distance instead of a fixed hold.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use anyhow::Result;

use super::ocr;

const BUFF_STRIP_TOP: usize = 69;
const BUFF_STRIP_HEIGHT: usize = 30;
const HASTE_COLOR: [u8; 3] = [240, 240, 240];
const MELODY_COLOR: [u8; 3] = [36, 36, 36];
const HASTE_PLUS_COLOR: [u8; 3] = [237, 219, 76];
const DIGIT_COLOR: [u8; 3] = [243, 243, 243];

const OIL_PATTERN: [[u8; 3]; 20] = [
    [254, 198, 80],
    [254, 198, 80],
    [252, 196, 79],
    [214, 167, 69],
    [173, 137, 61],
    [131, 107, 56],
    [115, 95, 53],
    [96, 84, 59],
    [77, 70, 57],
    [74, 68, 57],
    [74, 68, 57],
    [74, 68, 57],
    [87, 77, 58],
    [112, 94, 56],
    [121, 100, 54],
    [158, 126, 59],
    [198, 155, 66],
    [236, 184, 75],
    [254, 198, 80],
    [254, 198, 80],
];

const SMOOTHIE_PATTERN: [[u8; 3]; 24] = [
    [254, 198, 80],
    [250, 195, 79],
    [232, 181, 74],
    [164, 131, 60],
    [121, 99, 55],
    [99, 86, 59],
    [74, 69, 57],
    [74, 68, 57],
    [74, 68, 57],
    [74, 68, 57],
    [74, 68, 57],
    [74, 68, 57],
    [74, 68, 57],
    [74, 68, 57],
    [74, 68, 57],
    [88, 78, 58],
    [111, 94, 56],
    [117, 96, 53],
    [118, 97, 53],
    [141, 114, 57],
    [176, 139, 61],
    [207, 162, 68],
    [244, 190, 77],
    [254, 198, 80],
];

const BEAR_BROWN: [[u8; 3]; 12] = [
    [161, 125, 85],
    [161, 125, 85],
    [208, 188, 164],
    [179, 165, 150],
    [82, 76, 72],
    [48, 46, 45],
    [48, 46, 45],
    [82, 76, 72],
    [179, 165, 150],
    [208, 188, 164],
    [161, 125, 85],
    [161, 125, 85],
];

const BEAR_BLACK: [[u8; 3]; 14] = [
    [101, 108, 115],
    [102, 109, 115],
    [121, 122, 117],
    [208, 185, 130],
    [185, 161, 113],
    [83, 76, 63],
    [48, 46, 45],
    [48, 46, 45],
    [83, 76, 63],
    [185, 161, 113],
    [208, 185, 130],
    [121, 122, 117],
    [102, 109, 115],
    [101, 108, 115],
];

const BEAR_PANDA: [[u8; 3]; 16] = [
    [192, 189, 182],
    [191, 188, 181],
    [207, 205, 197],
    [224, 221, 215],
    [234, 232, 229],
    [189, 187, 185],
    [85, 83, 81],
    [48, 46, 45],
    [48, 46, 45],
    [85, 83, 81],
    [189, 187, 185],
    [234, 232, 229],
    [224, 221, 215],
    [207, 205, 197],
    [191, 188, 181],
    [192, 189, 182],
];

const BEAR_POLAR: [[u8; 3]; 14] = [
    [220, 220, 219],
    [220, 220, 219],
    [216, 217, 217],
    [180, 188, 198],
    [142, 149, 156],
    [73, 73, 74],
    [48, 46, 45],
    [48, 46, 45],
    [73, 73, 74],
    [142, 149, 156],
    [180, 188, 198],
    [216, 217, 217],
    [220, 220, 219],
    [220, 220, 219],
];

const BEAR_GUMMY: [[u8; 3]; 14] = [
    [162, 177, 223],
    [161, 178, 223],
    [156, 180, 219],
    [152, 166, 177],
    [131, 172, 165],
    [69, 200, 158],
    [49, 207, 155],
    [49, 207, 155],
    [69, 200, 158],
    [131, 172, 165],
    [152, 166, 177],
    [156, 180, 219],
    [161, 178, 223],
    [162, 177, 223],
];

const BEAR_SCIENCE: [[u8; 3]; 14] = [
    [179, 141, 76],
    [180, 142, 76],
    [188, 151, 85],
    [222, 190, 124],
    [185, 161, 113],
    [83, 76, 63],
    [48, 46, 45],
    [48, 46, 45],
    [83, 76, 63],
    [185, 161, 113],
    [222, 190, 124],
    [188, 151, 85],
    [180, 142, 76],
    [179, 141, 76],
];

const BEAR_MOTHER: [[u8; 3]; 16] = [
    [189, 175, 109],
    [189, 175, 109],
    [190, 176, 110],
    [209, 195, 132],
    [230, 217, 158],
    [222, 208, 150],
    [124, 111, 70],
    [67, 55, 27],
    [65, 53, 25],
    [83, 70, 39],
    [175, 160, 110],
    [228, 215, 157],
    [208, 195, 131],
    [190, 176, 110],
    [189, 175, 109],
    [189, 175, 109],
];

const BEAR_PATTERNS: [&[[u8; 3]]; 7] = [
    &BEAR_BROWN,
    &BEAR_BLACK,
    &BEAR_PANDA,
    &BEAR_POLAR,
    &BEAR_GUMMY,
    &BEAR_SCIENCE,
    &BEAR_MOTHER,
];

const DIGIT_TEMPLATES: [&[&str]; 10] = [
    &[
        "..####..", ".#....#.", ".......#", "#......#", "#......#", "#......#", "#......#",
        ".......#", ".#....#.", "..####..",
    ],
    &[
        ".#", "##", ".#", ".#", ".#", ".#", ".#", ".#", ".#", ".#", ".#", ".#",
    ],
    &[
        ".###", "#...", "....", "....", "....", "...#", "..#.", ".#..", "#...", "####", "####",
    ],
    &[
        ".###", "....", "....", "....", "...#", "....", "....", "....", "#...", ".###",
    ],
    &["...#", "....", "..#.", ".#..", "##..", "####"],
    &[
        "####", "####", "#...", "#...", "####", "....", "....", "....", "....", "....", "####",
    ],
    &[
        "...#", "..#.", ".#..", ".#..", ".###", "##..", "#...", ".#..", "..##",
    ],
    &[
        "####", "####", "....", "....", "....", "....", "....", "....", "....", "...#", "...#",
        "...#",
    ],
    &[
        "..##", ".#..", ".#..", ".###", "..##", ".#..", "....", "#...", ".#..", "..##",
    ],
    &[
        "..##", ".#..", "#...", ".#..", "..##", "....", "....", "....", "....", "...#",
    ],
];

const BUFF_POLL_INTERVAL: Duration = Duration::from_millis(200);

/// Speed-affecting buffs visible in the Haste/buff strip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpeedBuffs {
    /// Number of Haste stacks (0 = no Haste, 1..=10).
    pub haste: u32,
    pub coconut_haste: bool,
    pub haste_plus: bool,
    pub oil: bool,
    pub smoothie: bool,
    pub bear: bool,
}

/// Natro Macro movement-speed formula, using the BSS base speed entered in
/// Settings plus the currently active speed buffs.
pub fn effective_speed(base_speed: f64, buffs: &SpeedBuffs) -> f64 {
    effective_speed_with_cap(base_speed, buffs, 0)
}

/// Same formula with Natro's `Walk(n, hasteCap)` limit: only Haste stacks
/// above `haste_cap` multiply speed.
pub fn effective_speed_with_cap(base_speed: f64, buffs: &SpeedBuffs, haste_cap: u32) -> f64 {
    let milli = base_speed * 1000.0;
    let both = (milli % 1265.0).abs() < 0.001
        || (((base_speed + 0.005) * 1000.0).round() % 1265.0).abs() < 0.5;
    let hasty_guard = both || (milli % 1100.0).abs() < 0.001;
    let gifted_hasty = both || (milli % 1150.0).abs() < 0.001;

    let base = if both {
        base_speed / 1.265
    } else if hasty_guard {
        base_speed / 1.1
    } else if gifted_hasty {
        base_speed / 1.15
    } else {
        base_speed
    }
    .round();

    let mut speed =
        base + if buffs.coconut_haste { 10.0 } else { 0.0 } + if buffs.bear { 4.0 } else { 0.0 };
    if hasty_guard {
        speed *= 1.1;
    }
    if gifted_hasty {
        speed *= 1.15;
    }
    speed *= 1.0 + buffs.haste.saturating_sub(haste_cap) as f64 * 0.1;
    if buffs.haste_plus {
        speed *= 2.0;
    }
    if buffs.oil {
        speed *= 1.2;
    }
    if buffs.smoothie {
        speed *= 1.25;
    }
    speed
}

struct Strip<'a> {
    width: usize,
    height: usize,
    pixels: &'a [u8],
}

impl<'a> Strip<'a> {
    fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let index = (y * self.width + x) * 3;
        [
            self.pixels[index],
            self.pixels[index + 1],
            self.pixels[index + 2],
        ]
    }

    fn matches(&self, x: usize, y: usize, color: [u8; 3], variation: u8) -> bool {
        let pixel = self.pixel(x, y);
        pixel
            .iter()
            .zip(color.iter())
            .all(|(channel, expected)| channel.abs_diff(*expected) <= variation)
    }

    fn solid_row(&self, x: usize, y: usize, color: [u8; 3], length: usize, variation: u8) -> bool {
        x + length <= self.width
            && y < self.height
            && (0..length).all(|offset| self.matches(x + offset, y, color, variation))
    }

    fn row_pattern(&self, x: usize, y: usize, pattern: &[[u8; 3]], variation: u8) -> bool {
        x + pattern.len() <= self.width
            && y < self.height
            && pattern
                .iter()
                .enumerate()
                .all(|(offset, color)| self.matches(x + offset, y, *color, variation))
    }

    fn find_haste_line(&self, start_x: usize, y_min: usize) -> Option<(usize, usize)> {
        if self.width < 10 || y_min >= self.height {
            return None;
        }
        for x in start_x..=self.width - 10 {
            // Natro searches left-to-right, then bottom-to-top within a column.
            for y in (y_min..self.height).rev() {
                if self.solid_row(x, y, HASTE_COLOR, 10, 0) {
                    return Some((x, y));
                }
            }
        }
        None
    }

    fn find_melody(&self, x_start: usize, x_end: usize, y_end: usize) -> bool {
        let width = 3;
        let height = 2;
        if x_end < x_start + width - 1 || self.height < height || y_end < height - 1 {
            return false;
        }
        let max_x = x_end - (width - 1);
        let max_y = y_end.min(self.height - 1) - (height - 1);
        for y in 0..=max_y {
            for x in x_start..=max_x.min(self.width - width) {
                if (0..height)
                    .all(|dy| (0..width).all(|dx| self.matches(x + dx, y + dy, MELODY_COLOR, 12)))
                {
                    return true;
                }
            }
        }
        false
    }

    fn digit_at(&self, digit: usize, x: usize, y: usize) -> bool {
        let rows = DIGIT_TEMPLATES[digit];
        let width = rows[0].len();
        let height = rows.len();
        if x + width > self.width || y + height > self.height {
            return false;
        }
        for (dy, row) in rows.iter().enumerate() {
            for (dx, character) in row.chars().enumerate() {
                if character == '#' && !self.matches(x + dx, y + dy, DIGIT_COLOR, 0) {
                    return false;
                }
            }
        }
        true
    }

    fn find_digit(
        &self,
        digit: usize,
        x_start: usize,
        x_end: usize,
        y_start: usize,
        y_end: usize,
    ) -> bool {
        let rows = DIGIT_TEMPLATES[digit];
        let width = rows[0].len();
        let height = rows.len();
        if x_end < x_start + width - 1 || y_end < y_start + height - 1 {
            return false;
        }
        let max_x = (x_end - (width - 1)).min(self.width.saturating_sub(width));
        let max_y = (y_end - (height - 1)).min(self.height.saturating_sub(height));
        for y in y_start..=max_y {
            for x in x_start..=max_x {
                if self.digit_at(digit, x, y) {
                    return true;
                }
            }
        }
        false
    }

    fn find_row_pattern(&self, pattern: &[[u8; 3]], variation: u8) -> bool {
        let width = pattern.len();
        if self.width < width {
            return false;
        }
        for y in 25..=27.min(self.height - 1) {
            for x in 0..=self.width - width {
                if self.row_pattern(x, y, pattern, variation) {
                    return true;
                }
            }
        }
        false
    }

    fn find_solid_row_pattern(&self, color: [u8; 3], length: usize, variation: u8) -> bool {
        if self.width < length {
            return false;
        }
        for y in 25..=27.min(self.height - 1) {
            for x in 0..=self.width - length {
                if self.solid_row(x, y, color, length, variation) {
                    return true;
                }
            }
        }
        false
    }
}

fn detect_in_ppm(ppm: &ocr::Ppm<'_>) -> SpeedBuffs {
    if ppm.height <= BUFF_STRIP_TOP || ppm.width < 30 {
        return SpeedBuffs::default();
    }
    let strip_height = BUFF_STRIP_HEIGHT.min(ppm.height - BUFF_STRIP_TOP);
    let strip_start = BUFF_STRIP_TOP * ppm.width * 3;
    let strip_end = (BUFF_STRIP_TOP + strip_height) * ppm.width * 3;
    let strip = Strip {
        width: ppm.width,
        height: strip_height,
        pixels: &ppm.pixels[strip_start..strip_end],
    };

    let mut haste_count = 0;
    let mut cursor = 0;
    let mut first_haste = None;
    for _ in 0..3 {
        let Some((x, y)) = strip.find_haste_line(cursor, 14) else {
            break;
        };
        let melody_width = (2 * y).saturating_sub(24).max(16);
        let melody = strip.find_melody(x + 2, x + melody_width, y);
        if !melody {
            haste_count += 1;
            if haste_count == 1 {
                first_haste = Some((x, y));
            }
        }
        cursor = x + (2 * y).saturating_sub(14).max(1);
        if cursor >= strip.width {
            break;
        }
    }

    let coconut_haste = haste_count == 2;
    let mut haste = 0;
    if let Some((x1, y1)) = first_haste {
        for digit in (1..=9).rev() {
            let x_start = (x1 + 2 * y1).saturating_sub(44);
            let x_end = (x1 + 2 * y1).saturating_sub(14).min(strip.width - 1);
            let y_start = y1.saturating_sub(18);
            let y_end = y1.saturating_sub(1);
            if strip.find_digit(digit, x_start, x_end, y_start, y_end) {
                haste = if digit == 1 { 10 } else { digit as u32 };
                break;
            }
            if digit == 1 {
                haste = 1;
            }
        }
    }

    SpeedBuffs {
        haste,
        coconut_haste,
        haste_plus: strip.find_solid_row_pattern(HASTE_PLUS_COLOR, 20, 0),
        oil: strip.find_row_pattern(&OIL_PATTERN, 4),
        smoothie: strip.find_row_pattern(&SMOOTHIE_PATTERN, 4),
        bear: BEAR_PATTERNS
            .iter()
            .any(|pattern| strip.find_row_pattern(pattern, 8)),
    }
}

/// Detect speed buffs on the current game screen.
pub fn detect(display: &str) -> Result<SpeedBuffs> {
    let screenshot = ocr::capture_screen(display)?;
    let ppm = ocr::parse_ppm(&screenshot)?;
    Ok(detect_in_ppm(&ppm))
}

fn pack_buffs(buffs: &SpeedBuffs) -> u64 {
    u64::from(buffs.haste)
        | u64::from(buffs.coconut_haste) << 8
        | u64::from(buffs.haste_plus) << 9
        | u64::from(buffs.oil) << 10
        | u64::from(buffs.smoothie) << 11
        | u64::from(buffs.bear) << 12
}

fn unpack_buffs(bits: u64) -> SpeedBuffs {
    SpeedBuffs {
        haste: (bits & 0xff) as u32,
        coconut_haste: bits & 1 << 8 != 0,
        haste_plus: bits & 1 << 9 != 0,
        oil: bits & 1 << 10 != 0,
        smoothie: bits & 1 << 11 != 0,
        bear: bits & 1 << 12 != 0,
    }
}

/// Background speed sampler shared by all movement legs.
pub struct SpeedMonitor {
    base_milli: Arc<AtomicU64>,
    effective_milli: Arc<AtomicU64>,
    buffs_bits: Arc<AtomicU64>,
    active: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

impl SpeedMonitor {
    pub fn spawn(display: String, base_speed: f64) -> Self {
        let base_milli = Arc::new(AtomicU64::new((base_speed * 1000.0).round() as u64));
        let effective_milli = Arc::new(AtomicU64::new((base_speed * 1000.0).round() as u64));
        let buffs_bits = Arc::new(AtomicU64::new(0));
        let active = Arc::new(AtomicBool::new(true));
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_base = Arc::clone(&base_milli);
        let worker_effective = Arc::clone(&effective_milli);
        let worker_buffs = Arc::clone(&buffs_bits);
        let worker_active = Arc::clone(&active);
        let worker_cancel = Arc::clone(&cancel);

        thread::spawn(move || {
            while !worker_cancel.load(Ordering::Relaxed) {
                if !worker_active.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(20));
                    continue;
                }
                if let Ok(buffs) = detect(&display) {
                    let base = worker_base.load(Ordering::Relaxed) as f64 / 1000.0;
                    let effective = effective_speed(base, &buffs);
                    worker_buffs.store(pack_buffs(&buffs), Ordering::Relaxed);
                    worker_effective.store((effective * 1000.0).round() as u64, Ordering::Relaxed);
                }
                thread::sleep(BUFF_POLL_INTERVAL);
            }
        });

        Self {
            base_milli,
            effective_milli,
            buffs_bits,
            active,
            cancel,
        }
    }

    pub fn configure(&mut self, base_speed: f64) {
        let milli = (base_speed * 1000.0).round() as u64;
        if self.base_milli.load(Ordering::Relaxed) != milli {
            self.base_milli.store(milli, Ordering::Relaxed);
            self.effective_milli.store(milli, Ordering::Relaxed);
        }
    }

    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Relaxed);
    }

    pub fn speed(&self) -> f64 {
        self.effective_milli.load(Ordering::Relaxed) as f64 / 1000.0
    }

    pub fn speed_with_cap(&self, haste_cap: u32) -> f64 {
        if haste_cap == 0 {
            return self.speed();
        }
        let base = self.base_milli.load(Ordering::Relaxed) as f64 / 1000.0;
        let buffs = unpack_buffs(self.buffs_bits.load(Ordering::Relaxed));
        effective_speed_with_cap(base, &buffs, haste_cap)
    }
}

impl Drop for SpeedMonitor {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DIGIT_COLOR, DIGIT_TEMPLATES, SpeedBuffs, detect_in_ppm, effective_speed,
        effective_speed_with_cap, ocr,
    };

    fn assert_close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-4, "{actual} != {expected}");
    }

    #[test]
    fn speed_formula_applies_natro_buffs() {
        let none = SpeedBuffs::default();
        assert_close(effective_speed(32.2, &none), 32.2);
        assert_close(effective_speed(28.0, &none), 28.0);

        let haste = SpeedBuffs {
            haste: 4,
            ..SpeedBuffs::default()
        };
        assert_close(effective_speed(32.2, &haste), 32.2 * 1.4);
        assert_close(effective_speed(28.0, &haste), 28.0 * 1.4);

        let everything = SpeedBuffs {
            haste: 10,
            coconut_haste: true,
            haste_plus: true,
            oil: true,
            smoothie: true,
            bear: true,
        };
        // (28 + 10 + 4) * 1.1 (hasty guard? 42 has no guard) wait base 42 is raw.
        let expected = (28.0 + 10.0 + 4.0) * (1.0 + 1.0) * 2.0 * 1.2 * 1.25;
        assert_close(effective_speed(28.0, &everything), expected);
    }

    #[test]
    fn haste_cap_only_multiplies_stacks_above_the_cap() {
        let haste = SpeedBuffs {
            haste: 10,
            ..SpeedBuffs::default()
        };
        assert_close(effective_speed_with_cap(28.0, &haste, 10), 28.0);
        assert_close(effective_speed_with_cap(28.0, &haste, 99), 28.0);
        assert_close(effective_speed_with_cap(28.0, &haste, 9), 28.0 * 1.1);
        assert_close(
            effective_speed_with_cap(28.0, &haste, 0),
            effective_speed(28.0, &haste),
        );
    }

    #[test]
    fn reads_haste_stack_digits() {
        let width = 1920;
        let height = 120;
        let mut image = format!("P6\n{width} {height}\n255\n").into_bytes();
        image.extend(std::iter::repeat_n(0_u8, width * height * 3));
        let data_start = image.len() - width * height * 3;

        // Haste line at strip y=26 -> screen y=69+26=95, x=646.
        let line_x = 646;
        let line_y = 69 + 26;
        let white = super::HASTE_COLOR;
        for dx in 0..10 {
            let pixel = data_start + (line_y * width + line_x + dx) * 3;
            image[pixel..pixel + 3].copy_from_slice(&white);
        }
        // Put the stack digit '4' inside Natro's digit search window:
        // x 654..684, y 77..94.
        let digit = 4;
        let x0 = 654;
        let y0 = 80;
        for (dy, row) in DIGIT_TEMPLATES[digit].iter().enumerate() {
            for (dx, character) in row.chars().enumerate() {
                if character == '#' {
                    let pixel = data_start + ((y0 + dy) * width + x0 + dx) * 3;
                    image[pixel..pixel + 3].copy_from_slice(&DIGIT_COLOR);
                }
            }
        }

        let ppm = ocr::parse_ppm(&image).unwrap();
        let buffs = detect_in_ppm(&ppm);
        assert_eq!(buffs.haste, 4);
    }
}
