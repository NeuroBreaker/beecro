//! Runtime execution of Natro Macro's Blender (`nm_Blender`) and Wind Shrine
//! (`nm_shrine`) collection flows.
//!
//! Coordinates, image searches, clicks and timings mirror `submacros/
//! natro_macro.ahk`; pure timer/rotation state lives in `blender_shrine.rs`
//! and the travel/loot paths live in `route.rs`.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::Result;

use super::{
    blender_shrine::BlenderShrineState,
    boost::parse_sticker_stack_digits,
    buffs::SpeedMonitor,
    collect::{
        AntPassAction, CollectConfig, MEMORY_MATCH_ITEMS, MemoryMatchGame, MondoAction,
        MondoLootDirection, utc_hour, utc_minute,
    },
    config::GatherConfig,
    gather::{
        OcrMonitor, RESPAWN_KEY_GAP, RESPAWN_KEY_HOLD, RESPAWN_WAIT, execute_actions,
        wait_interrupted, zoom_out_camera,
    },
    navigate::MovementKey,
    ocr::{self, Ppm, SearchRegion},
    route::{self, FieldKind, MoveMethod, TravelAction},
    wayland::{InputBackend, TapKey},
};
use crate::{log_info, log_warn};

/// Natro's default `KeyDelay` setting (ms), added to the Shrine dialog wait.
const KEY_DELAY_MS: u64 = 20;

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn interrupted(stop: &AtomicBool, idle: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed)
}

struct VbField {
    name: &'static str,
    enabled: bool,
    bees: u32,
    reps: u32,
    lrdist: f32,
    fbdist: f32,
    init_right: f32,
    init_fwd: f32,
    field: FieldKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VbResult {
    None,
    Found,
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VbOutcome {
    None,
    Found,
    Dead,
    Retry,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DispenserKind {
    Honey,
    Treat,
    Blueberry,
    Strawberry,
    Coconut,
    Glue,
    RoyalJelly,
}

fn region(x: i64, y: i64, width: usize, height: usize) -> SearchRegion {
    SearchRegion {
        x: x.max(0) as usize,
        y: y.max(0) as usize,
        width,
        height,
    }
}

const ACT_FWD: &[MovementKey] = &[MovementKey::W];
const ACT_BACK: &[MovementKey] = &[MovementKey::S];
const ACT_LEFT: &[MovementKey] = &[MovementKey::A];
const ACT_RIGHT: &[MovementKey] = &[MovementKey::D];
const ACT_FWD_LEFT: &[MovementKey] = &[MovementKey::W, MovementKey::A];
const ACT_FWD_RIGHT: &[MovementKey] = &[MovementKey::W, MovementKey::D];
const ACT_BACK_LEFT: &[MovementKey] = &[MovementKey::S, MovementKey::A];
const ACT_BACK_RIGHT: &[MovementKey] = &[MovementKey::S, MovementKey::D];

fn act_walk(keys: &'static [MovementKey], tiles: f32) -> TravelAction {
    TravelAction::Walk { keys, tiles }
}

fn act_move(keys: &'static [MovementKey], millis: u64) -> TravelAction {
    TravelAction::Move { keys, millis }
}

fn act_wait(millis: u64) -> TravelAction {
    TravelAction::Wait { millis }
}

fn act_tap(key: TapKey, times: u8, hold_ms: u64) -> TravelAction {
    TravelAction::Tap {
        key,
        times,
        hold_ms,
    }
}

fn scaled_move_ms(base_speed: f64, raw_ms: f64) -> u64 {
    let factor = ((18.0 / base_speed.max(0.1)) * 100.0).round() / 100.0;
    (raw_ms * factor).max(0.0) as u64
}

fn health_detection_in_ppm(ppm: &Ppm<'_>, right_half: bool) -> Vec<f64> {
    const HEALTH: [u8; 3] = [0x1f, 0xe7, 0x44];
    const DAMAGE: [u8; 3] = [0x6b, 0x13, 0x1a];
    let matches = |rgb: &[u8], expected: [u8; 3]| -> bool {
        rgb[0].abs_diff(expected[0]) <= 5
            && rgb[1].abs_diff(expected[1]) <= 5
            && rgb[2].abs_diff(expected[2]) <= 5
    };
    let width = ppm.width;
    let height = ppm.height;
    if width == 0 || height < 4 {
        return Vec::new();
    }
    let mut pixels = ppm.pixels.to_vec();
    let mut bars = Vec::new();
    let start_x = if right_half { width / 2 } else { 0 };
    for _ in 0..=100 {
        let mut found = None;
        'scan: for y in 0..=height - 4 {
            for x in start_x..width {
                let p0 = (y * width + x) * 3;
                let rgb0 = &pixels[p0..p0 + 3];
                let health = matches(rgb0, HEALTH);
                let damage = matches(rgb0, DAMAGE);
                if !health && !damage {
                    continue;
                }
                let expected = if health { HEALTH } else { DAMAGE };
                let vertical_ok = (1..4).all(|dy| {
                    let offset = ((y + dy) * width + x) * 3;
                    matches(&pixels[offset..offset + 3], expected)
                });
                if vertical_ok {
                    found = Some((x, y));
                    break 'scan;
                }
            }
        }
        let Some((x, y)) = found else {
            break;
        };
        let mut x1 = x;
        let mut x2 = None;
        let mut stop_x = width;
        for i in x..width {
            let offset = (y * width + i) * 3;
            let rgb = &pixels[offset..offset + 3];
            if matches(rgb, HEALTH) {
                x1 = i + 1;
            } else if matches(rgb, DAMAGE) {
                x2 = Some(i);
            } else {
                stop_x = i;
                break;
            }
        }
        let mut y1 = y;
        for j in y..height {
            let offset = (j * width + x) * 3;
            let rgb = &pixels[offset..offset + 3];
            if matches(rgb, HEALTH) || matches(rgb, DAMAGE) {
                y1 = j + 1;
            } else {
                break;
            }
        }
        let percent = if x1 > x {
            match x2 {
                Some(end) if end > x => {
                    (((x1 - x) as f64 / (end - x) as f64) * 10000.0).round() / 100.0
                }
                _ => 100.0,
            }
        } else {
            0.0
        };
        bars.push(percent);
        let fill_width = stop_x.saturating_sub(x).max(1);
        let fill_height = y1.saturating_sub(y).max(1);
        for fy in y..(y + fill_height).min(height) {
            for fx in x..(x + fill_width).min(width) {
                let offset = (fy * width + fx) * 3;
                pixels[offset..offset + 3].fill(0);
            }
        }
    }
    bars
}

struct TileShot {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

fn crop_tile_shot(ppm: &Ppm<'_>, x: i64, y: i64, width: usize, height: usize) -> TileShot {
    let mut pixels = Vec::with_capacity(width * height);
    for dy in 0..height {
        for dx in 0..width {
            let px = (x + dx as i64).clamp(0, ppm.width.saturating_sub(1) as i64) as usize;
            let py = (y + dy as i64).clamp(0, ppm.height.saturating_sub(1) as i64) as usize;
            let offset = (py * ppm.width + px) * 3;
            pixels.extend_from_slice(&ppm.pixels[offset..offset + 3]);
        }
    }
    TileShot {
        width,
        height,
        pixels,
    }
}

fn tile_shots_match(a: &TileShot, b: &TileShot) -> bool {
    if a.width != b.width || a.height != b.height {
        return false;
    }
    a.pixels
        .chunks_exact(3)
        .zip(b.pixels.chunks_exact(3))
        .all(|(left, right)| {
            left[0].abs_diff(right[0]) <= 10
                && left[1].abs_diff(right[1]) <= 10
                && left[2].abs_diff(right[2]) <= 10
        })
}

pub(crate) struct CollectTick {
    /// The helper left the field (or spent time resetting/traveling), so the
    /// gather loop must respawn/travel back to the field.
    pub changed: bool,
    pub interrupted: bool,
}

/// Runtime-only state that Natro keeps in script statics/background.
#[derive(Default)]
pub(crate) struct CollectRuntime {
    pub check_night: bool,
    night_confidence: i32,
    last_night_detected: i64,
    pub mondo_guid_complete: bool,
    pub initial_snail_health: Option<f64>,
    pub initial_chick_health: Option<f64>,
}

pub(crate) fn update_night_detection(
    display: &str,
    config: &CollectConfig,
    runtime: &mut CollectRuntime,
) -> Result<bool> {
    if !config.stinger_check && !config.night_memory_match_check {
        return Ok(false);
    }
    let now = now_unix();
    let day_names = [
        "day_ground.png",
        "day_dande.png",
        "day_stump.png",
        "day_pa.png",
        "day_clovb.png",
        "day_beesmas.png",
        "day_ant.png",
    ];
    let screenshot = ocr::capture_screen(display)?;
    let ppm = ocr::parse_ppm(&screenshot)?;
    let area = SearchRegion {
        x: 0,
        y: ppm.height / 2,
        width: ppm.width,
        height: ppm.height / 2,
    };
    let mut day_found = false;
    for name in day_names {
        if ocr::find_template_in_ppm(&ppm, name, area, 4, 1)?.is_some() {
            day_found = true;
            break;
        }
    }
    let night_found = ocr::find_template_in_ppm(&ppm, "night_grass.png", area, 4, 1)?.is_some()
        || ocr::find_template_in_ppm(&ppm, "night_snow.png", area, 4, 1)?.is_some();
    if !day_found {
        if night_found && runtime.night_confidence < 6 {
            runtime.night_confidence += 1;
        } else if runtime.night_confidence > 1 {
            runtime.night_confidence -= 2;
        }
    }
    let night = runtime.night_confidence >= 6
        || (runtime.last_night_detected > 0
            && now.saturating_sub(runtime.last_night_detected) < 300);
    let mut just_detected = false;
    if night {
        runtime.night_confidence = 0;
        if runtime.last_night_detected == 0 || now.saturating_sub(runtime.last_night_detected) > 300
        {
            runtime.last_night_detected = now;
            just_detected = true;
        }
        runtime.check_night = true;
    }
    Ok(just_detected)
}

struct CollectActions<'a> {
    input: &'a mut InputBackend,
    ocr: &'a mut OcrMonitor,
    ocr_armed: &'a mut bool,
    config: &'a mut GatherConfig,
    speed: &'a SpeedMonitor,
    stop: &'a AtomicBool,
    idle: &'a AtomicBool,
    state: &'a mut BlenderShrineState,
    runtime: &'a mut CollectRuntime,
}

impl<'a> CollectActions<'a> {
    fn interrupted(&self) -> bool {
        interrupted(self.stop, self.idle)
    }

    fn wait_ms(&self, millis: u64) -> bool {
        let stop = self.stop;
        let idle = self.idle;
        wait_interrupted(Duration::from_millis(millis), &|| interrupted(stop, idle))
    }

    fn save_state(&self) {
        if let Err(error) = self.state.save(self.config.account) {
            log_warn!(
                self.config.account,
                "could not save Blender/Wind Shrine state: {error:#}"
            );
        }
    }

    fn save_config(&self) {
        if let Err(error) = self.config.save_settings_runtime(self.config.account) {
            log_warn!(
                self.config.account,
                "could not save boost settings: {error:#}"
            );
        }
    }

    fn with_screen<T>(&self, f: impl FnOnce(&Ppm<'_>, usize, usize) -> Result<T>) -> Result<T> {
        let bytes = ocr::capture_screen(&self.config.display)?;
        let ppm = ocr::parse_ppm(&bytes)?;
        let width = ppm.width;
        let height = ppm.height;
        f(&ppm, width, height)
    }

    fn screen_dims(&self) -> Result<(u32, u32)> {
        self.with_screen(|_, width, height| Ok((width as u32, height as u32)))
    }

    fn find_template(
        &self,
        name: &str,
        area: SearchRegion,
        tolerance: u8,
        direction: u8,
    ) -> Result<Option<(usize, usize)>> {
        self.with_screen(|ppm, _, _| {
            ocr::find_template_in_ppm(ppm, name, area, tolerance, direction)
        })
    }

    fn pointer_xy(&self, x: i64, y: i64, width: u32, height: u32) -> (u32, u32) {
        let max_x = width.saturating_sub(1) as i64;
        let max_y = height.saturating_sub(1) as i64;
        (x.clamp(0, max_x) as u32, y.clamp(0, max_y) as u32)
    }

    fn move_pointer_at(&mut self, x: i64, y: i64, width: u32, height: u32) -> Result<()> {
        let (px, py) = self.pointer_xy(x, y, width, height);
        self.input.move_pointer(px, py, width, height)
    }

    fn click_pointer_at(&mut self, x: i64, y: i64, width: u32, height: u32) -> Result<()> {
        let (px, py) = self.pointer_xy(x, y, width, height);
        self.input.click_pointer(px, py, width, height)
    }

    /// `MouseMove ...; Sleep delay; Click`.
    fn move_then_click(
        &mut self,
        x: i64,
        y: i64,
        width: u32,
        height: u32,
        delay_ms: u64,
    ) -> Result<bool> {
        let (px, py) = self.pointer_xy(x, y, width, height);
        self.input.move_pointer(px, py, width, height)?;
        if self.wait_ms(delay_ms) {
            return Ok(false);
        }
        self.input.click_pointer(px, py, width, height)?;
        Ok(true)
    }

    fn press_e(&mut self) -> Result<bool> {
        let stop = self.stop;
        let idle = self.idle;
        self.input
            .tap_key(TapKey::E, Duration::from_millis(100), || {
                interrupted(stop, idle)
            })
    }

    fn e_button_visible(&self) -> Result<bool> {
        self.with_screen(|ppm, width, height| {
            let area = SearchRegion {
                x: 0,
                y: 0,
                width,
                height: height / 2,
            };
            Ok(ocr::find_template_in_ppm(ppm, "e_button.png", area, 30, 1)?.is_some())
        })
    }

    /// Natro's `nm_Reset()` respawn wait, zoom-out and hive conversion.
    fn reset_to_hive(&mut self) -> Result<bool> {
        let stop = self.stop;
        let idle = self.idle;
        let is_interrupted = || interrupted(stop, idle);
        self.input.release_all()?;
        for (key, after) in [
            (TapKey::Escape, RESPAWN_KEY_GAP),
            (TapKey::R, RESPAWN_KEY_GAP),
            (TapKey::Enter, RESPAWN_WAIT),
        ] {
            if !self.input.tap_key(key, RESPAWN_KEY_HOLD, is_interrupted)? {
                return Ok(false);
            }
            if wait_interrupted(after, &is_interrupted) {
                return Ok(false);
            }
        }
        zoom_out_camera(self.input, 5, &is_interrupted)
    }

    fn travel(&mut self, mut actions: Vec<TravelAction>, convert: bool) -> Result<bool> {
        if convert {
            actions.insert(0, TravelAction::ConvertPollen);
        }
        let stop = self.stop;
        let idle = self.idle;
        let is_interrupted = || interrupted(stop, idle);
        execute_actions(
            self.input,
            self.ocr,
            self.ocr_armed,
            self.config,
            self.speed,
            actions,
            None,
            &is_interrupted,
        )
    }

    fn run_blender(&mut self) -> Result<bool> {
        let (width, height) = self.screen_dims()?;
        let cx = width as i64 / 2;
        let mid_y = (height as f64 * 0.48).floor() as i64;
        let search_x = cx - 275;
        let search_y = mid_y - 220;
        let blender_region = region(search_x, search_y, 550, 400);
        let item_region = region(search_x, search_y, 170, 245);
        let no_items_region = region(search_x, search_y, 553, 400);

        'attempts: for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            let actions =
                route::blender_collect_route(self.config.hive_slot, self.config.move_method);
            if !self.travel(actions, true)? || self.interrupted() {
                return Ok(false);
            }
            if !self.e_button_visible()? {
                continue;
            }
            if !self.press_e()? || self.wait_ms(500) {
                return Ok(false);
            }

            let (has_cancel, has_end_red, has_end_green) = self.with_screen(|ppm, _, _| {
                let cancel =
                    ocr::find_template_in_ppm(ppm, "CancelCraft.png", blender_region, 2, 7)?
                        .is_some();
                let end_red =
                    ocr::find_template_in_ppm(ppm, "EndCraftR.png", blender_region, 3, 6)?
                        .is_some();
                let end_green = !end_red
                    && ocr::find_template_in_ppm(ppm, "EndCraftG.png", blender_region, 4, 6)?
                        .is_some();
                Ok((cancel, end_red, end_green))
            })?;

            if has_cancel && !self.move_then_click(cx + 230, mid_y + 130, width, height, 150)? {
                return Ok(false);
            }

            if has_end_red {
                if !self.state.blender_end {
                    log_info!(self.config.account, "Blender is already in use");
                    if !self.move_then_click(cx - 250, mid_y - 200, width, height, 150)? {
                        return Ok(false);
                    }
                    break 'attempts;
                }
                self.state.blender_end = false;
                self.save_state();
                if !self.move_then_click(cx - 120, mid_y + 120, width, height, 150)? {
                    return Ok(false);
                }
            } else if has_end_green
                && !self.move_then_click(cx - 120, mid_y + 120, width, height, 150)?
            {
                return Ok(false);
            }

            if self.wait_ms(800) {
                return Ok(false);
            }

            let Some(item) = self.state.blender[self.state.blender_rot].item else {
                break;
            };
            let item_image = item.image_name();
            for scan_index in 1..=60 {
                if self.interrupted() {
                    return Ok(false);
                }
                if self
                    .find_template(&item_image, item_region, 2, 4)?
                    .is_some()
                {
                    if self.wait_ms(200) {
                        return Ok(false);
                    }
                    if self
                        .find_template("NoItems.png", no_items_region, 2, 1)?
                        .is_some()
                    {
                        let still_checking = self.state.blender_collection_no_items();
                        self.save_state();
                        if !still_checking {
                            break 'attempts;
                        }
                        break;
                    }
                    if !self.move_then_click(cx, mid_y + 130, width, height, 150)? {
                        return Ok(false);
                    }
                    if self.wait_ms(150) {
                        return Ok(false);
                    }
                    self.move_pointer_at(cx - 60, mid_y + 140, width, height)?;
                    if self.wait_ms(150) {
                        return Ok(false);
                    }
                    let amount = self.state.blender[self.state.blender_rot].amount;
                    for _ in 1..amount {
                        self.click_pointer_at(cx - 60, mid_y + 140, width, height)?;
                        if self.wait_ms(30) {
                            return Ok(false);
                        }
                    }
                    if self.wait_ms(200) {
                        return Ok(false);
                    }

                    self.state.blender_collection_success(now_unix());
                    self.save_state();
                    log_info!(self.config.account, "Collected Blender");
                    if !self.move_then_click(cx + 70, mid_y + 130, width, height, 150)? {
                        return Ok(false);
                    }
                    if self.wait_ms(100)
                        || !self.move_then_click(cx - 250, mid_y - 200, width, height, 150)?
                    {
                        return Ok(false);
                    }
                    break 'attempts;
                }

                if self.wait_ms(50) {
                    return Ok(false);
                }
                if !self.move_then_click(cx + 230, mid_y + 110, width, height, 150)? {
                    return Ok(false);
                }
                if self.wait_ms(100) {
                    return Ok(false);
                }
                if scan_index == 60 {
                    if attempt == 2 {
                        log_warn!(self.config.account, "Failed to collect Blender");
                        if !self.move_then_click(cx - 250, mid_y - 200, width, height, 150)? {
                            return Ok(false);
                        }
                        self.state.blender_collection_failed(now_unix());
                        self.save_state();
                    }
                    break;
                }
            }
        }

        self.save_state();
        Ok(true)
    }

    fn run_shrine(&mut self) -> Result<bool> {
        let (width, height) = self.screen_dims()?;
        let width_i = width as i64;
        let height_i = height as i64;
        let cx = width_i / 2;
        let dialog_y = (height as f64 * 0.74).floor() as i64 - 5;
        let list_x = (width as f64 * 0.515).floor() as i64;
        let list_y = (height as f64 * 0.535).floor() as i64;
        let donation_region = region(list_x - 250, list_y - 100, 500, 300);
        let close_y = (2 * height_i) / 3;
        let close_region = region(cx - 50, close_y, 100, (height_i / 3).max(0) as usize);

        'attempts: for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            let actions = route::wind_shrine_route(self.config.hive_slot);
            if !self.travel(actions, true)? || self.interrupted() {
                return Ok(false);
            }
            if !self.e_button_visible()? {
                continue;
            }
            if !self.press_e()? || self.wait_ms(2000 + KEY_DELAY_MS) {
                return Ok(false);
            }
            if !self.move_then_click(cx, dialog_y, width, height, 150)? || self.wait_ms(300) {
                return Ok(false);
            }

            for scan_index in 1..=60 {
                if self.wait_ms(150) || self.interrupted() {
                    return Ok(false);
                }
                let Some(donation) = self.state.shrine[self.state.shrine_rot].item else {
                    break;
                };
                let donation_image = donation.image_name();
                if self
                    .find_template(donation_image, donation_region, 2, 4)?
                    .is_some()
                {
                    if self.wait_ms(200) {
                        return Ok(false);
                    }
                    self.move_pointer_at(list_x + 157, list_y + 40, width, height)?;
                    if self.wait_ms(150) {
                        return Ok(false);
                    }
                    let amount = self.state.shrine[self.state.shrine_rot].amount;
                    for _ in 1..amount {
                        self.click_pointer_at(list_x + 157, list_y + 40, width, height)?;
                        if self.wait_ms(35) {
                            return Ok(false);
                        }
                    }
                    if self.wait_ms(300)
                        || !self.move_then_click(list_x - 72, list_y + 116, width, height, 150)?
                        || self.wait_ms(2000)
                    {
                        return Ok(false);
                    }
                    for _ in 0..500 {
                        if self.interrupted() {
                            return Ok(false);
                        }
                        let Some((_, found_y)) =
                            self.find_template("dialog.png", close_region, 10, 3)?
                        else {
                            break;
                        };
                        if !self.move_then_click(
                            cx,
                            close_y + found_y as i64 - 15,
                            width,
                            height,
                            0,
                        )? {
                            return Ok(false);
                        }
                        if self.wait_ms(150) {
                            return Ok(false);
                        }
                    }
                    if self.wait_ms(500) {
                        return Ok(false);
                    }
                    let loot = route::wind_shrine_loot_route();
                    if !self.travel(loot, false)? || self.interrupted() {
                        return Ok(false);
                    }
                    log_info!(self.config.account, "Collected Wind Shrine");
                    self.state.shrine_collection_success();
                    self.save_state();
                    break 'attempts;
                }

                if !self.move_then_click(list_x + 157, list_y - 45, width, height, 150)? {
                    return Ok(false);
                }
                if scan_index == 60 {
                    if attempt == 2 {
                        log_warn!(self.config.account, "Failed to collect Wind Shrine");
                    }
                    break;
                }
                if self.wait_ms(100) {
                    return Ok(false);
                }
            }
        }

        self.state.last_shrine = now_unix();
        self.save_state();
        Ok(true)
    }

    fn run_sticker_printer(&mut self) -> Result<bool> {
        let (width, height) = self.screen_dims()?;
        let width_i = width as i64;
        let height_i = height as i64;
        let cx = width_i / 2;
        let mid_y = (height as f64 * 0.4).floor() as i64;
        let printer_region = region(cx + 150, mid_y + 160, 100, 60);
        let yes_region = region(cx - 250, height_i / 2 - 52, 500, 150);

        'attempts: for _attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            let actions =
                route::sticker_printer_route(self.config.hive_slot, self.config.move_method);
            if !self.travel(actions, true)? || self.interrupted() {
                return Ok(false);
            }
            if !self.e_button_visible()? {
                continue;
            }
            if !self.press_e()? || self.wait_ms(500) {
                return Ok(false);
            }
            if self
                .find_template("stickerprinterCD.png", printer_region, 10, 1)?
                .is_some()
            {
                log_info!(self.config.account, "Sticker Printer on Cooldown");
                if self.wait_ms(500) {
                    return Ok(false);
                }
                let _ = self.press_e()?;
                break 'attempts;
            }
            let egg = self.config.boost.sticker_printer_egg;
            if !self.move_then_click(cx + egg.x_offset(), mid_y - 20, width, height, 200)? {
                return Ok(false);
            }
            if self.wait_ms(200) {
                return Ok(false);
            }
            if self
                .find_template("stickerprinterConfirm.png", printer_region, 10, 1)?
                .is_none()
            {
                log_warn!(
                    self.config.account,
                    "No Eggs left in inventory!\nSticker Printer has been disabled."
                );
                self.config.boost.sticker_printer_check = false;
                self.save_config();
                if self.wait_ms(500) {
                    return Ok(false);
                }
                let _ = self.press_e()?;
                break 'attempts;
            }
            if !self.move_then_click(cx + 225, mid_y + 195, width, height, 200)? {
                return Ok(false);
            }
            let mut clicked_yes = 0;
            for iteration in 1..=16 {
                if self.wait_ms(250) || self.interrupted() {
                    return Ok(false);
                }
                if let Some((x, y)) = self.find_template("yes.png", yes_region, 2, 2)? {
                    if !self.move_then_click(x as i64 - 50, y as i64, width, height, 150)? {
                        return Ok(false);
                    }
                    if self.wait_ms(100) {
                        return Ok(false);
                    }
                    clicked_yes += 1;
                } else if clicked_yes > 0 {
                    break;
                }
                if iteration == 16 {
                    break;
                }
            }
            if self.wait_ms(8000) {
                return Ok(false);
            }
            log_info!(
                self.config.account,
                "Collected Sticker Printer ({} Egg)",
                egg.as_str()
            );
            break 'attempts;
        }
        if self.config.boost.sticker_printer_check {
            self.config.boost.last_sticker_printer = now_unix();
            self.save_config();
        }
        Ok(true)
    }

    fn run_sticker_stack(&mut self) -> Result<bool> {
        let (width, height) = self.screen_dims()?;
        let width_i = width as i64;
        let height_i = height as i64;
        let cx = width_i / 2;
        let mid_y = (height as f64 * 0.4).floor() as i64;
        let base_x = cx - 275;
        let stack_region = region(base_x, mid_y, 550, 220);
        let yes_region = region(cx - 250, height_i / 2 - 52, 500, 150);

        'attempts: for _attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            let actions =
                route::sticker_stack_route(self.config.hive_slot, self.config.move_method);
            if !self.travel(actions, true)? || self.interrupted() {
                return Ok(false);
            }
            if !self.e_button_visible()? {
                continue;
            }
            if !self.press_e()? || self.wait_ms(500) {
                return Ok(false);
            }

            let item = self.config.boost.sticker_stack_item;
            let hive_enabled = self.config.boost.sticker_stack_hive;
            let cub_enabled = self.config.boost.sticker_stack_cub;
            let voucher_enabled = self.config.boost.sticker_stack_voucher;
            let detect_mode = self.config.boost.sticker_stack_mode == 0;
            let (detected_time, sticker) = self.with_screen(|ppm, _, _| {
                let close_area = SearchRegion {
                    x: stack_region.x + 275,
                    y: stack_region.y,
                    width: 275,
                    height: 45,
                };
                let mut detected_time = None;
                if let Some((close_x, _)) = ocr::find_template_in_ppm(
                    ppm,
                    "stickerstackdigit_close.png",
                    close_area,
                    20,
                    1,
                )? {
                    let digit_area = SearchRegion {
                        x: close_x,
                        y: stack_region.y,
                        width: (stack_region.x + stack_region.width).saturating_sub(close_x),
                        height: 45,
                    };
                    let mut digits: std::collections::BTreeMap<usize, u8> =
                        std::collections::BTreeMap::new();
                    for digit in (0..=9_u8).rev() {
                        let name = format!("stickerstackdigit{digit}.png");
                        for (x, _) in ocr::find_all_templates_in_ppm(ppm, &name, digit_area, 20)? {
                            digits.insert(x, digit);
                        }
                    }
                    let pairs: Vec<(usize, u8)> = digits.into_iter().collect();
                    detected_time = parse_sticker_stack_digits(&pairs);
                }

                let sticker_area = SearchRegion {
                    x: stack_region.x,
                    y: stack_region.y,
                    width: 275,
                    height: 220,
                };
                let mut sticker: Option<(&'static str, usize, usize)> = None;
                if item.uses_stickers() {
                    if let Some((x, y)) =
                        ocr::find_template_in_ppm(ppm, "stickernormal.png", sticker_area, 25, 1)?
                    {
                        sticker = Some(("Sticker", x, y));
                    } else if let Some((x, y)) =
                        ocr::find_template_in_ppm(ppm, "stickernormalalt.png", sticker_area, 25, 1)?
                    {
                        sticker = Some(("Sticker", x, y));
                    } else if hive_enabled
                        && let Some((x, y)) =
                            ocr::find_template_in_ppm(ppm, "stickerhive.png", sticker_area, 25, 1)?
                    {
                        sticker = Some(("Hive Skin", x, y));
                    } else if cub_enabled
                        && let Some((x, y)) =
                            ocr::find_template_in_ppm(ppm, "stickercub.png", sticker_area, 25, 1)?
                    {
                        sticker = Some(("Cub Skin", x, y));
                    } else if voucher_enabled
                        && let Some((x, y)) = ocr::find_template_in_ppm(
                            ppm,
                            "stickervoucher.png",
                            sticker_area,
                            25,
                            1,
                        )?
                    {
                        sticker = Some(("Voucher", x, y));
                    }
                }
                Ok((detected_time, sticker))
            })?;

            if let Some(time) = detected_time {
                log_info!(
                    self.config.account,
                    "Stack Boost Time: {}",
                    crate::core::blender_shrine::timer_duration(i64::from(time))
                );
                if detect_mode {
                    self.config.boost.sticker_stack_timer = time;
                }
            } else {
                log_warn!(self.config.account, "Unable to detect Stack Boost time!");
            }

            let stack_label;
            if let Some((label, pos_x, pos_y)) = sticker {
                stack_label = label.to_owned();
                log_info!(self.config.account, "Stacking {label}");
                if detect_mode {
                    self.config.boost.sticker_stack_timer = self
                        .config
                        .boost
                        .sticker_stack_timer
                        .saturating_add(10)
                        .min(86_400);
                }
                if !self.move_then_click(
                    pos_x as i64 + 26,
                    pos_y as i64 - 10,
                    width,
                    height,
                    100,
                )? {
                    return Ok(false);
                }
            } else if item.uses_tickets() {
                stack_label = "Tickets".to_owned();
                log_info!(self.config.account, "Stacking Tickets");
                if !self.move_then_click(cx + 105, mid_y - 78, width, height, 100)? {
                    return Ok(false);
                }
            } else {
                log_warn!(
                    self.config.account,
                    "No Stickers left to stack!\nSticker Stack has been disabled."
                );
                self.config.boost.sticker_stack_check = false;
                self.save_config();
                if self.wait_ms(500) {
                    return Ok(false);
                }
                let _ = self.press_e()?;
                break 'attempts;
            }

            let mut clicked_yes = 0;
            let mut abort = false;
            for iteration in 1..=16 {
                if self.wait_ms(250) || self.interrupted() {
                    return Ok(false);
                }
                if let Some((x, y)) = self.find_template("yes.png", yes_region, 2, 2)? {
                    if !self.move_then_click(x as i64 - 50, y as i64, width, height, 150)? {
                        return Ok(false);
                    }
                    if self.wait_ms(100) {
                        return Ok(false);
                    }
                    clicked_yes += 1;
                    if clicked_yes >= 4 && !stack_label.contains("Skin") && stack_label != "Voucher"
                    {
                        log_warn!(self.config.account, "Yes/No appeared too many times!");
                        if self.wait_ms(500) {
                            return Ok(false);
                        }
                        let _ = self.press_e()?;
                        abort = true;
                        break;
                    }
                } else if clicked_yes > 0 {
                    break;
                } else if iteration == 16 {
                    log_warn!(
                        self.config.account,
                        "No Tickets left to use!\nSticker Stack has been disabled."
                    );
                    self.config.boost.sticker_stack_check = false;
                    self.save_config();
                    if self.wait_ms(500) {
                        return Ok(false);
                    }
                    let _ = self.press_e()?;
                    abort = true;
                    break;
                }
            }
            if abort {
                break 'attempts;
            }
            if self.wait_ms(2000) {
                return Ok(false);
            }
            log_info!(self.config.account, "Collected Sticker Stack");
            break 'attempts;
        }
        if self.config.boost.sticker_stack_check {
            self.config.boost.last_sticker_stack = now_unix();
            self.save_config();
        }
        Ok(true)
    }

    fn status(&self, state: &str, objective: &str) {
        super::status::record_status(
            self.config.account,
            &self.config.display,
            &self.config.status,
            state,
            objective,
        );
        log_info!(self.config.account, "{state}: {objective}");
    }

    fn add_bug_kills(&mut self, count: i64) {
        super::status::add_bug_kills(self.config.account, self.config, count);
    }

    fn add_boss_kill(&mut self) {
        super::status::add_boss_kill(self.config.account, self.config);
    }

    fn tap(&mut self, key: TapKey, times: u8, hold_ms: u64) -> Result<bool> {
        let stop = self.stop;
        let idle = self.idle;
        let is_interrupted = || interrupted(stop, idle);
        for _ in 0..times {
            if !self
                .input
                .tap_key(key, Duration::from_millis(hold_ms), is_interrupted)?
            {
                return Ok(false);
            }
            if self.wait_ms(20) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn health_detection(&self, right_half: bool) -> Result<Vec<f64>> {
        self.with_screen(|ppm, _, _| Ok(health_detection_in_ppm(ppm, right_half)))
    }

    fn active_honey(&self) -> Result<bool> {
        self.with_screen(|ppm, width, height| {
            let cx = width as i64 / 2;
            let scan = |x: i64, y: i64, w: i64, h: i64, target: [u8; 3], tol: u8| -> bool {
                let x0 = x.clamp(0, width as i64) as usize;
                let y0 = y.clamp(0, height as i64) as usize;
                let x1 = (x + w).clamp(0, width as i64) as usize;
                let y1 = (y + h).clamp(0, height as i64) as usize;
                for py in y0..y1 {
                    for px in x0..x1 {
                        let offset = (py * width + px) * 3;
                        if ppm.pixels[offset].abs_diff(target[0]) <= tol
                            && ppm.pixels[offset + 1].abs_diff(target[1]) <= tol
                            && ppm.pixels[offset + 2].abs_diff(target[2]) <= tol
                        {
                            return true;
                        }
                    }
                }
                false
            };
            if scan(cx - 90, 0, 70, 34, [0xff, 0xe2, 0x80], 20) {
                return Ok(true);
            }
            Ok(self.config.hive_bees < 25 && scan(cx + 210, 0, 70, 34, [0xff, 0xff, 0xff], 20))
        })
    }

    fn amulet_prompt_visible(&self) -> Result<bool> {
        let (width, height) = self.screen_dims()?;
        let cx = width as i64 / 2;
        self.find_template("keep.png", region(cx - 250, 0, 500, height as usize), 2, 2)
            .map(|found| found.is_some())
    }

    fn amulet_prompt(&mut self, decision: u8, kind: &str) -> Result<bool> {
        let (width, height) = self.screen_dims()?;
        let cx = width as i64 / 2;
        let area = region(cx - 250, 0, 500, height as usize);
        let Some((pos_x, pos_y)) = self.find_template("keep.png", area, 2, 2)? else {
            return Ok(false);
        };
        match decision {
            1 => {
                self.status("Keeping", &format!("{kind} Amulet"));
                for _ in 0..10 {
                    let Some((x, y)) = self.find_template("keep.png", area, 2, 2)? else {
                        break;
                    };
                    self.move_then_click(x as i64 + 10, y as i64 + 10, width, height, 200)?;
                }
            }
            2 => {
                self.move_then_click(
                    cx - 250 + pos_x as i64 + 190,
                    pos_y as i64 + 10,
                    width,
                    height,
                    0,
                )?;
                for _ in 0..25 {
                    if let Some((x, y)) = self.find_template(
                        "yes.png",
                        region(cx - 250, 0, 500, height as usize),
                        2,
                        2,
                    )? {
                        self.move_then_click(cx - 250 + x as i64, y as i64, width, height, 0)?;
                        break;
                    }
                    if self.wait_ms(100) {
                        return Ok(false);
                    }
                }
            }
            3 => self.status("Obtained", &format!("{kind} Amulet")),
            _ => {}
        }
        Ok(true)
    }

    fn open_menu(&mut self, tab: Option<&str>) -> Result<bool> {
        let (width, height) = self.screen_dims()?;
        let tabs = [
            ("itemmenu", 30_i64),
            ("questlog", 85),
            ("beemenu", 140),
            ("badgelist", 195),
            ("settingsmenu", 250),
            ("shopmenu", 305),
        ];
        let tab_region = region(0, 72, 350, 80);
        if let Some(wanted) = tab {
            let Some((name, x)) = tabs.iter().find(|(name, _)| *name == wanted) else {
                return Ok(false);
            };
            for _ in 0..10 {
                if self
                    .find_template(&format!("{name}.png"), tab_region, 2, 1)?
                    .is_some()
                {
                    return Ok(true);
                }
                self.click_pointer_at(*x, 120, width, height)?;
                self.click_pointer_at(350, 100, width, height)?;
                if self.wait_ms(500) {
                    return Ok(false);
                }
            }
            Ok(false)
        } else {
            for (name, x) in tabs {
                for _ in 0..10 {
                    if self
                        .find_template(&format!("{name}.png"), tab_region, 2, 1)?
                        .is_none()
                    {
                        break;
                    }
                    self.click_pointer_at(x, 120, width, height)?;
                    self.click_pointer_at(350, 100, width, height)?;
                    if self.wait_ms(500) {
                        return Ok(false);
                    }
                }
            }
            Ok(true)
        }
    }

    fn reset_non_click(&mut self) -> Result<bool> {
        let stop = self.stop;
        let idle = self.idle;
        let is_interrupted = || interrupted(stop, idle);
        self.input.release_all()?;
        for (key, after) in [
            (TapKey::Escape, RESPAWN_KEY_GAP),
            (TapKey::R, RESPAWN_KEY_GAP),
            (TapKey::Enter, RESPAWN_WAIT),
        ] {
            if !self
                .input
                .tap_key(key, Duration::from_millis(120), is_interrupted)?
            {
                return Ok(false);
            }
            if wait_interrupted(after, &is_interrupted) {
                return Ok(false);
            }
        }
        zoom_out_camera(self.input, 5, &is_interrupted)
    }

    fn run_e_route(
        &mut self,
        name: &str,
        route: Vec<TravelAction>,
        after_press_ms: u64,
    ) -> Result<Option<bool>> {
        let mut collected = false;
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(None);
            }
            self.log_travel(name, attempt);
            if !self.reset_to_hive()? {
                return Ok(None);
            }
            if !self.travel(route.clone(), true)? || self.interrupted() {
                return Ok(None);
            }
            if self.e_button_visible()? {
                if !self.press_e()? {
                    return Ok(None);
                }
                if after_press_ms > 0 && self.wait_ms(after_press_ms) {
                    return Ok(None);
                }
                self.status("Collected", name);
                collected = true;
                break;
            }
        }
        Ok(Some(collected))
    }

    fn log_travel(&self, name: &str, attempt: usize) {
        if attempt > 1 {
            log_info!(self.config.account, "Traveling to {name} (Attempt 2)");
        } else {
            log_info!(self.config.account, "Traveling to {name}");
        }
    }

    fn run_clock(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.clock_check
            || now.saturating_sub(self.config.collect.last_clock) <= 3_600
        {
            return Ok(false);
        }
        let route = route::collect_clock_route(self.config.hive_slot, self.config.move_method);
        let finished = self.run_e_route("Wealth Clock", route, 500)?;
        let Some(_) = finished else {
            return Ok(false);
        };
        self.config.collect.last_clock = now_unix();
        self.save_config();
        if self.config.collect.beesmas_active
            && let Some(collected) = self.run_stockings(true)?
        {
            let _ = collected;
        }
        Ok(true)
    }

    fn run_stockings(&mut self, from_clock: bool) -> Result<Option<bool>> {
        let now = now_unix();
        let cooldown = if from_clock { 3_580 } else { 3_600 };
        if !self.config.collect.stockings_check
            || now.saturating_sub(self.config.collect.last_stockings) <= cooldown
        {
            return Ok(Some(false));
        }
        let mut collected = false;
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(None);
            }
            if from_clock && attempt == 1 {
                if self.wait_ms(500) {
                    return Ok(None);
                }
                self.status("Traveling", "Stockings (Clock)");
                let route = route::clock_to_stockings_route();
                if !self.travel(route, false)? || self.interrupted() {
                    return Ok(None);
                }
            } else {
                if !self.reset_to_hive()? {
                    return Ok(None);
                }
                self.log_travel("Stockings", attempt);
                let route =
                    route::collect_stockings_route(self.config.hive_slot, self.config.move_method);
                if !self.travel(route, true)? || self.interrupted() {
                    return Ok(None);
                }
            }
            if self.e_button_visible()? {
                if !self.press_e()? || self.wait_ms(500) {
                    return Ok(None);
                }
                let loot = route::stockings_loot_route();
                if !self.travel(loot, false)? || self.interrupted() {
                    return Ok(None);
                }
                self.status("Collected", "Stockings");
                collected = true;
                break;
            }
        }
        self.config.collect.last_stockings = now_unix();
        self.save_config();
        Ok(Some(collected))
    }

    fn run_wreath(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.beesmas_active
            || !self.config.collect.wreath_check
            || now.saturating_sub(self.config.collect.last_wreath) <= 1_800
        {
            return Ok(false);
        }
        self.status("Traveling", "Honey Wreath");
        if !self.reset_to_hive()? {
            return Ok(false);
        }
        let route = route::collect_wreath_route(self.config.hive_slot);
        if !self.travel(route, true)? || self.interrupted() {
            return Ok(false);
        }
        if self.e_button_visible()? {
            if !self.press_e()? {
                return Ok(false);
            }
            self.config.collect.last_wreath = now_unix();
            self.save_config();
            if self.wait_ms(4_000) {
                return Ok(false);
            }
            let loot = route::wreath_loot_route();
            if !self.travel(loot, false)? || self.interrupted() {
                return Ok(false);
            }
            self.status("Collected", "Honey Wreath");
        }
        let back = route::wreath_return_route();
        if !self.travel(back, false)? {
            return Ok(false);
        }
        Ok(true)
    }

    fn run_beesmas_simple(
        &mut self,
        name: &str,
        route: Vec<TravelAction>,
        press_wait_ms: u64,
        after: Option<Vec<TravelAction>>,
        last: fn(&mut CollectConfig) -> &mut i64,
    ) -> Result<bool> {
        let mut collected = false;
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            self.log_travel(name, attempt);
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            if !self.travel(route.clone(), true)? || self.interrupted() {
                return Ok(false);
            }
            if self.e_button_visible()? {
                if !self.press_e()? {
                    return Ok(false);
                }
                if press_wait_ms > 0 && self.wait_ms(press_wait_ms) {
                    return Ok(false);
                }
                collected = true;
                break;
            }
        }
        if collected
            && let Some(after) = after
            && (!self.travel(after, false)? || self.interrupted())
        {
            return Ok(false);
        }
        self.status("Collected", name);
        *last(&mut self.config.collect) = now_unix();
        self.save_config();
        Ok(true)
    }

    fn run_feast(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.beesmas_active
            || !self.config.collect.feast_check
            || now.saturating_sub(self.config.collect.last_feast) <= 5_400
        {
            return Ok(false);
        }
        let route = route::collect_feast_route(self.config.hive_slot, self.config.move_method);
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            self.log_travel("Beesmas Feast", attempt);
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            if !self.travel(route.clone(), true)? || self.interrupted() {
                return Ok(false);
            }
            if self.e_button_visible()? {
                if !self.press_e()? || self.wait_ms(3_000) {
                    return Ok(false);
                }
                if !self.tap(TapKey::Comma, 1, 20)? {
                    return Ok(false);
                }
                let loot = route::feast_loot_route();
                if !self.travel(loot, false)? || self.interrupted() {
                    return Ok(false);
                }
                self.status("Collected", "Beesmas Feast");
                break;
            }
        }
        self.config.collect.last_feast = now_unix();
        self.save_config();
        Ok(true)
    }

    fn run_gingerbread(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.beesmas_active
            || !self.config.collect.gingerbread_check
            || now.saturating_sub(self.config.collect.last_gingerbread) <= 7_200
        {
            return Ok(false);
        }
        let route = route::collect_gingerbread_route(self.config.hive_slot);
        let finished = self.run_e_route("Gingerbread House", route, 3_000)?;
        if finished.is_none() {
            return Ok(false);
        }
        self.config.collect.last_gingerbread = now_unix();
        self.save_config();
        Ok(true)
    }

    fn run_snow_machine(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.beesmas_active
            || !self.config.collect.snow_machine_check
            || now.saturating_sub(self.config.collect.last_snow_machine) <= 7_200
        {
            return Ok(false);
        }
        let route =
            route::collect_snow_machine_route(self.config.hive_slot, self.config.move_method);
        let mut collected = false;
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            self.log_travel("Snow Machine", attempt);
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            if !self.travel(route.clone(), true)? || self.interrupted() {
                return Ok(false);
            }
            if self.e_button_visible()? {
                if !self.press_e()? {
                    return Ok(false);
                }
                self.status("Collected", "Snow Machine");
                collected = true;
                break;
            }
        }
        self.config.collect.last_snow_machine = now_unix();
        self.save_config();
        if collected {
            let _ = self.run_honeystorm(true)?;
        }
        Ok(true)
    }

    fn run_candles(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.beesmas_active
            || !self.config.collect.candles_check
            || now.saturating_sub(self.config.collect.last_candles) <= 14_400
        {
            return Ok(false);
        }
        let route = route::collect_candles_route(self.config.hive_slot);
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            self.log_travel("Candles", attempt);
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            if !self.travel(route.clone(), true)? || self.interrupted() {
                return Ok(false);
            }
            if self.e_button_visible()? {
                if !self.press_e()? || self.wait_ms(4_000) {
                    return Ok(false);
                }
                let loot = route::candles_loot_route();
                if !self.travel(loot, false)? || self.interrupted() {
                    return Ok(false);
                }
                self.status("Collected", "Candles");
                break;
            }
        }
        self.config.collect.last_candles = now_unix();
        self.save_config();
        Ok(true)
    }

    fn run_samovar(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.beesmas_active
            || !self.config.collect.samovar_check
            || now.saturating_sub(self.config.collect.last_samovar) <= 21_600
        {
            return Ok(false);
        }
        let route = route::collect_samovar_route(self.config.hive_slot, self.config.move_method);
        let loot = route::samovar_loot_route();
        self.run_beesmas_simple("Samovar", route, 5_000, Some(loot), |cfg| {
            &mut cfg.last_samovar
        })
    }

    fn run_lid_art(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.beesmas_active
            || !self.config.collect.lid_art_check
            || now.saturating_sub(self.config.collect.last_lid_art) <= 28_800
        {
            return Ok(false);
        }
        let route = route::collect_lid_art_route(self.config.hive_slot, self.config.move_method);
        let loot = route::lid_art_loot_route();
        self.run_beesmas_simple("Lid Art", route, 5_000, Some(loot), |cfg| {
            &mut cfg.last_lid_art
        })
    }

    fn run_gummy_beacon(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.beesmas_active
            || !self.config.collect.gummy_beacon_check
            || now.saturating_sub(self.config.collect.last_gummy_beacon) <= 28_800
            || self.config.move_method == MoveMethod::Walk
        {
            return Ok(false);
        }
        let route = route::collect_gummy_beacon_route(self.config.hive_slot);
        let finished = self.run_e_route("Gummy Beacon", route, 500)?;
        if finished.is_none() {
            return Ok(false);
        }
        self.config.collect.last_gummy_beacon = now_unix();
        self.save_config();
        Ok(true)
    }

    fn run_rbp_delevel(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.beesmas_active
            || !self.config.collect.rbp_delevel_check
            || now.saturating_sub(self.config.collect.last_rbp_delevel) <= 10_800
            || self.config.move_method == MoveMethod::Walk
        {
            return Ok(false);
        }
        let route = route::collect_rbp_delevel_route(self.config.hive_slot);
        let finished = self.run_e_route("RBP De-Level", route, 500)?;
        if finished.is_none() {
            return Ok(false);
        }
        self.config.collect.last_rbp_delevel = now_unix();
        self.save_config();
        Ok(true)
    }

    fn run_ant(&mut self) -> Result<bool> {
        let now = now_unix();
        let cfg = &self.config.collect;
        let due = cfg.ant_pass_check
            && (cfg.ant_pass_num < 10 || cfg.ant_pass_action == AntPassAction::Challenge)
            && now.saturating_sub(cfg.last_ant_pass) > 7_200;
        if !due {
            return Ok(false);
        }
        let action = cfg.ant_pass_action;
        let buy = cfg.ant_pass_buy_check;
        let (width, height) = self.screen_dims()?;
        let cx = width as i64 / 2;
        let pass_region = region(cx - 200, 0, 400, 125);
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            self.log_travel(
                if action == AntPassAction::Challenge {
                    "Ant Challenge"
                } else {
                    "Ant Pass"
                },
                attempt,
            );
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            let route = route::collect_ant_route();
            if !self.travel(route, true)? || self.interrupted() {
                return Ok(false);
            }
            if self.e_button_visible()? {
                if !self.press_e()? || self.wait_ms(500) {
                    return Ok(false);
                }
                self.config.collect.last_ant_pass = now_unix();
                self.config.collect.ant_pass_num = (self.config.collect.ant_pass_num + 1).min(99);
                self.save_config();
                self.status("Collected", "Ant Pass");
                break;
            }
            let (full, cooldown, none) = self.with_screen(|ppm, _, _| {
                Ok((
                    ocr::find_template_in_ppm(ppm, "passfull.png", pass_region, 2, 2)?.is_some(),
                    ocr::find_template_in_ppm(ppm, "passcooldown.png", pass_region, 2, 2)?
                        .is_some(),
                    ocr::find_template_in_ppm(ppm, "passnone.png", pass_region, 2, 2)?.is_some(),
                ))
            })?;
            if full {
                if self.config.collect.ant_pass_num < 10 {
                    self.status("Confirmed", "10/10 Ant Passes");
                }
                self.config.collect.ant_pass_num = 10;
                break;
            }
            if cooldown {
                self.config.collect.last_ant_pass = now_unix();
                self.save_config();
                break;
            }
            if action != AntPassAction::Challenge && none {
                self.config.collect.ant_pass_num = 0;
                self.status("Aborting", "No Ant Pass in Inventory");
                break;
            }
        }
        if action == AntPassAction::Challenge {
            let mut move_actions = vec![
                act_walk(ACT_FWD_RIGHT, 12.0),
                act_walk(ACT_FWD, 4.0),
                act_wait(500),
            ];
            if !self.travel(std::mem::take(&mut move_actions), false)? || self.interrupted() {
                return Ok(false);
            }
            let battle = vec![
                act_walk(ACT_BACK, 9.0),
                act_walk(ACT_FWD_RIGHT, 3.0),
                act_walk(ACT_FWD, 1.0),
            ];
            let e_found = self.e_button_visible()?;
            for ant_attempt in 1..=2 {
                if self.interrupted() {
                    return Ok(false);
                }
                if self.e_button_visible()? {
                    if !self.press_e()? {
                        return Ok(false);
                    }
                    self.config.collect.ant_pass_num =
                        self.config.collect.ant_pass_num.saturating_sub(1);
                    self.status("Attacking", "Ant Challenge");
                    if self.wait_ms(500) || !self.tap(TapKey::One, 1, 20)? {
                        return Ok(false);
                    }
                    if !self.travel(battle.clone(), false)? || self.interrupted() {
                        return Ok(false);
                    }
                    self.input.hold_left_button()?;
                    let mut keep = false;
                    for scan in 1..=300 {
                        if scan % 10 == 1 {
                            // background stat heartbeat in Natro
                        }
                        if self.amulet_prompt(1, "Ant")? {
                            self.move_pointer_at(cx + 350, 100, width, height)?;
                            keep = true;
                            break;
                        }
                        if self.wait_ms(1_000) {
                            self.input.release_left_button()?;
                            return Ok(false);
                        }
                    }
                    self.input.release_left_button()?;
                    if keep {
                        let _ = ant_attempt;
                        self.config.collect.last_ant_pass = now_unix();
                        self.save_config();
                        return Ok(true);
                    }
                } else if self
                    .find_template("passnone.png", pass_region, 2, 2)?
                    .is_some()
                {
                    self.config.collect.ant_pass_num = 0;
                    if buy && ant_attempt == 1 {
                        let buy_route = vec![
                            act_walk(ACT_LEFT, 6.0),
                            act_walk(ACT_BACK_LEFT, 10.0),
                            act_wait(200),
                        ];
                        if !self.travel(buy_route, false)? || self.interrupted() {
                            return Ok(false);
                        }
                        if self.e_button_visible()? {
                            if !self.press_e()? || self.wait_ms(500) {
                                return Ok(false);
                            }
                            self.status("Bought", "Ant Pass");
                            self.config.collect.ant_pass_num =
                                self.config.collect.ant_pass_num.saturating_add(1);
                        } else {
                            self.status("Aborting", "Cannot buy Ant Pass");
                            break;
                        }
                        let back_route = vec![
                            act_walk(ACT_FWD_RIGHT, 10.0),
                            act_walk(ACT_RIGHT, 6.0),
                            act_wait(200),
                        ];
                        if !self.travel(back_route, false)? || self.interrupted() {
                            return Ok(false);
                        }
                        continue;
                    }
                    self.status("Aborting", "No Ant Pass in Inventory");
                    break;
                }
            }
            let _ = e_found;
        }
        Ok(true)
    }

    fn run_robo_pass(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.robo_pass_check
            || self.config.collect.robo_pass_num >= 10
            || now.saturating_sub(self.config.collect.last_robo_pass) <= 79_200
        {
            return Ok(false);
        }
        let (width, _) = self.screen_dims()?;
        let cx = width as i64 / 2;
        let pass_region = region(cx - 200, 0, 400, 125);
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            self.log_travel("Robo Pass", attempt);
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            let route =
                route::collect_robopass_route(self.config.hive_slot, self.config.move_method);
            if !self.travel(route, true)? || self.interrupted() {
                return Ok(false);
            }
            if self.e_button_visible()? {
                if !self.press_e()? || self.wait_ms(500) {
                    return Ok(false);
                }
                self.config.collect.robo_pass_num =
                    self.config.collect.robo_pass_num.saturating_add(1);
                self.config.collect.last_robo_pass = now_unix();
                self.save_config();
                self.status("Collected", "Robo Pass");
                break;
            }
            let (full, cooldown) = self.with_screen(|ppm, _, _| {
                Ok((
                    ocr::find_template_in_ppm(ppm, "passfull.png", pass_region, 2, 2)?.is_some(),
                    ocr::find_template_in_ppm(ppm, "passcooldown.png", pass_region, 2, 2)?
                        .is_some(),
                ))
            })?;
            if full {
                if self.config.collect.robo_pass_num < 10 {
                    self.status("Confirmed", "10/10 Robo Passes");
                }
                self.config.collect.robo_pass_num = 10;
                break;
            }
            if cooldown {
                self.config.collect.last_robo_pass = now_unix();
                self.save_config();
                break;
            }
        }
        self.config.collect.last_robo_pass = now_unix();
        self.save_config();
        Ok(true)
    }

    fn run_glue_dis(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.glue_dis_check
            || now.saturating_sub(self.config.collect.last_glue_dis) <= 79_200
        {
            return Ok(false);
        }
        let (width, height) = self.screen_dims()?;
        let cx = width as i64 / 2;
        let cy = height as i64 / 2;
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            self.log_travel("Glue Dispenser", attempt);
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            let route =
                route::collect_glue_dis_route(self.config.hive_slot, self.config.move_method);
            if !self.travel(route, true)? || self.interrupted() {
                return Ok(false);
            }
            if !self.open_menu(Some("itemmenu"))? {
                continue;
            }
            let mut gumdrop = None;
            for _ in 0..70 {
                let found = self.with_screen(|ppm, _, _| {
                    let area = region(0, 150, 306.min(ppm.width), ppm.height.saturating_sub(150));
                    ocr::find_template_in_ppm(ppm, "gumdrops.png", area, 10, 5)
                })?;
                if let Some(pos) = found {
                    gumdrop = Some(pos);
                    break;
                }
                self.scroll_pointer_at(30, 200, width, height, 1)?;
                if self.wait_ms(300) {
                    return Ok(false);
                }
            }
            let Some((gx, gy)) = gumdrop else {
                let _ = self.open_menu(None);
                continue;
            };
            self.input
                .drag_left(gx as u32, gy as u32, cx as u32, cy as u32, width, height)?;
            let _ = self.open_menu(None);
            if self.wait_ms(500) {
                return Ok(false);
            }
            let walk = vec![act_walk(ACT_FWD, 6.0), act_wait(500)];
            if !self.travel(walk, false)? || self.interrupted() {
                return Ok(false);
            }
            if self.e_button_visible()? {
                if !self.press_e()? || self.wait_ms(1_000) {
                    return Ok(false);
                }
                self.status("Collected", "Glue Dispenser");
                break;
            }
        }
        self.config.collect.last_glue_dis = now_unix();
        self.save_config();
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    fn capture_region_search(
        &self,
        x: i64,
        y: i64,
        width: usize,
        height: usize,
        name: &str,
        tolerance: u8,
        direction: u8,
    ) -> Result<Option<(i64, i64)>> {
        let (sw, sh) = self.screen_dims()?;
        let x0 = x.clamp(0, sw as i64) as u32;
        let y0 = y.clamp(0, sh as i64) as u32;
        let w = width.min(sw.saturating_sub(x0) as usize);
        let h = height.min(sh.saturating_sub(y0) as usize);
        if w == 0 || h == 0 {
            return Ok(None);
        }
        let bytes = ocr::capture_region_ppm(&self.config.display, x0, y0, w as u32, h as u32)?;
        let ppm = ocr::parse_ppm(&bytes)?;
        Ok(ocr::find_template_in_ppm(
            &ppm,
            name,
            SearchRegion::full(ppm.width, ppm.height),
            tolerance,
            direction,
        )?
        .map(|(px, py)| (i64::from(x0) + px as i64, i64::from(y0) + py as i64)))
    }

    fn capture_tile_shot(&self, x: i64, y: i64, width: usize, height: usize) -> Result<TileShot> {
        let (sw, sh) = self.screen_dims()?;
        let x0 = x.clamp(0, sw as i64) as u32;
        let y0 = y.clamp(0, sh as i64) as u32;
        let w = width.min(sw.saturating_sub(x0) as usize);
        let h = height.min(sh.saturating_sub(y0) as usize);
        let bytes = ocr::capture_region_ppm(&self.config.display, x0, y0, w as u32, h as u32)?;
        let ppm = ocr::parse_ppm(&bytes)?;
        Ok(crop_tile_shot(&ppm, 0, 0, ppm.width, ppm.height))
    }

    fn run_honeystorm(&mut self, from_snow_machine: bool) -> Result<bool> {
        let now = now_unix();
        let due = from_snow_machine
            || (self.config.collect.honeystorm_check
                && now.saturating_sub(self.config.collect.last_honeystorm) > 14_400);
        if !due {
            return Ok(false);
        }
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            if from_snow_machine && attempt == 1 {
                let lead = route::snow_machine_to_honeystorm_route();
                if !self.travel(lead, false)? || self.interrupted() {
                    return Ok(false);
                }
            } else {
                if !self.reset_to_hive()? {
                    return Ok(false);
                }
                self.log_travel("Honeystorm", attempt);
                let route =
                    route::collect_honeystorm_route(self.config.hive_slot, self.config.move_method);
                if !self.travel(route, true)? || self.interrupted() {
                    return Ok(false);
                }
            }
            let mut collected = false;
            if self.config.collect.honeystorm_check && self.e_button_visible()? {
                collected = true;
                if !self.press_e()? {
                    return Ok(false);
                }
                self.status("Collected", "Honeystorm");
                self.config.collect.last_honeystorm = now_unix();
                self.save_config();
            }
            if from_snow_machine || collected {
                self.input.hold_left_button()?;
                let loot = route::honeystorm_loot_route();
                let finished = self.travel(loot, false);
                self.input.release_left_button()?;
                finished?;
                if self.interrupted() {
                    return Ok(false);
                }
                if !collected && self.config.collect.honeystorm_check {
                    continue;
                }
                break;
            }
        }
        if self.config.collect.honeystorm_check {
            self.config.collect.last_honeystorm = now_unix();
            self.save_config();
        }
        Ok(true)
    }

    fn run_honey_lb(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.honey_ss_check
            || utc_hour(now) != 4
            || now.saturating_sub(self.config.collect.last_honey_lb) <= 3_600
        {
            return Ok(false);
        }
        if !self.reset_to_hive()? {
            return Ok(false);
        }
        self.status("Traveling", "Daily Honey LB");
        let route = route::collect_honeylb_route(self.config.hive_slot);
        if !self.travel(route, true)? || self.interrupted() {
            return Ok(false);
        }
        self.status("Reporting", "Daily Honey LB");
        self.config.collect.last_honey_lb = now_unix();
        self.save_config();
        Ok(true)
    }

    fn run_memory_match(&mut self, game: MemoryMatchGame) -> Result<bool> {
        if !self.config.collect.beesmas_active && game == MemoryMatchGame::Winter {
            return Ok(false);
        }
        let now = now_unix();
        if !self.config.collect.memory_match_due(game, now) || self.amulet_prompt_visible()? {
            return Ok(false);
        }
        let (width, height) = self.screen_dims()?;
        let middle_x = width as i64 / 2;
        let middle_y = height as i64 / 2;
        let route =
            route::collect_memory_match_route(game, self.config.hive_slot, self.config.move_method);
        let mut found = false;
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            if !self.reset_non_click()? {
                return Ok(false);
            }
            self.status(
                "Traveling",
                &format!(
                    "{} Memory Match{}",
                    game.as_str(),
                    if attempt > 1 { " (Attempt 2)" } else { "" }
                ),
            );
            if !self.travel(route.clone(), false)? || self.interrupted() {
                return Ok(false);
            }
            if self.e_button_visible()? {
                self.status("Found", &format!("{} Memory Match", game.as_str()));
                if !self.press_e()? || self.wait_ms(100) {
                    return Ok(false);
                }
                self.config.collect.set_memory_match_last(game, now_unix());
                self.save_config();
                if self.wait_ms(1_500) {
                    return Ok(false);
                }
                found = true;
                break;
            }
            if attempt == 2 {
                if game != MemoryMatchGame::Night {
                    self.config.collect.set_memory_match_last(game, now_unix());
                    self.save_config();
                }
                return Ok(true);
            }
        }
        if found {
            self.solve_memory_match(game, middle_x, middle_y)?;
        }
        Ok(true)
    }

    fn solve_memory_match(
        &mut self,
        game: MemoryMatchGame,
        middle_x: i64,
        middle_y: i64,
    ) -> Result<()> {
        let (x_offset, tiles) = match game {
            MemoryMatchGame::Extreme | MemoryMatchGame::Winter => (40_i64, 20_usize),
            _ => (0_i64, 16_usize),
        };
        let mut grid = Vec::with_capacity(20);
        for x in 1..=5_i64 {
            let xcord = middle_x - 200 + 80 * x;
            for y in 1..=4_i64 {
                let ycord = middle_y - 200 + 80 * y;
                grid.push((xcord, ycord));
            }
        }
        let mut temp_tile1 = 0_usize;
        let mut temp_tile2 = 0_usize;
        let mut pair_found = false;
        let mut match_found = false;
        let mut chances = 8_u32;
        let mut last_chance = false;
        let mut seed = now_unix() as u64 ^ (std::process::id() as u64) << 16;
        let mut next_random = || -> usize {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as usize) % tiles + 1
        };
        // Natro uses 1..=Tiles indices; use 1-based tile numbers with a
        // helper mapping into zero-based grid/store slots.
        let mut last_tile = 1_usize;
        let mut click1_tile = 1_usize;
        let mut tile = 1_usize;
        let mut store: Vec<Option<TileShot>> = (0..=20).map(|_| None).collect();
        let mut ignore = [false; 21];
        'chances: for _ in 0..10 {
            if self.interrupted() {
                return Ok(());
            }
            if chances == 2 {
                for _ in 0..1000 {
                    if self.interrupted() {
                        return Ok(());
                    }
                    if self
                        .capture_region_search(
                            middle_x - 275 - x_offset,
                            middle_y - 146,
                            100,
                            100,
                            "Chances1.png",
                            10,
                            2,
                        )?
                        .is_some()
                    {
                        last_chance = true;
                        break;
                    }
                    if self.wait_ms(10) {
                        return Ok(());
                    }
                }
            }
            for click_index in 1..=2 {
                if click_index == 1 {
                    'compare1: for i in 1..=tiles {
                        for j in 1..=tiles {
                            if i == j {
                                continue;
                            }
                            let (Some(left), Some(right)) = (store[i].as_ref(), store[j].as_ref())
                            else {
                                continue;
                            };
                            if ignore[i] || ignore[j] {
                                continue;
                            }
                            if tile_shots_match(left, right) {
                                temp_tile1 = i;
                                temp_tile2 = j;
                                store[i] = None;
                                store[j] = None;
                                pair_found = true;
                                break 'compare1;
                            }
                            pair_found = false;
                        }
                    }
                    if pair_found {
                        last_tile = tile;
                        tile = temp_tile1;
                    }
                } else {
                    if !pair_found || last_chance {
                        let j = tile;
                        for i in 1..=tiles {
                            if i == tile {
                                continue;
                            }
                            let (Some(left), Some(right)) = (store[j].as_ref(), store[i].as_ref())
                            else {
                                continue;
                            };
                            if ignore[i] && !last_chance {
                                continue;
                            }
                            if tile_shots_match(left, right) {
                                temp_tile2 = i;
                                store[i] = None;
                                store[j] = None;
                                match_found = true;
                                break;
                            }
                            match_found = false;
                        }
                        if match_found {
                            last_tile = tile;
                            tile = temp_tile2;
                        }
                    }
                    if pair_found {
                        tile = temp_tile2;
                    }
                }
                if !match_found && !pair_found {
                    for _ in 0..20 {
                        let candidate = next_random();
                        tile = candidate;
                        if store[candidate].is_none() {
                            break;
                        }
                    }
                }
                let (tile_x, tile_y) = grid[tile - 1];
                let click_x = tile_x - x_offset;
                let (width, height) = self.screen_dims()?;
                self.move_pointer_at(click_x, tile_y, width, height)?;
                if self.wait_ms(400) {
                    return Ok(());
                }
                self.click_pointer_at(click_x, tile_y, width, height)?;
                if self.wait_ms(100) {
                    return Ok(());
                }
                self.move_pointer_at(middle_x, middle_y - 190, width, height)?;
                if self.wait_ms(500) {
                    return Ok(());
                }
                let mut item_clicked = false;
                for _ in 0..300 {
                    if self.interrupted() {
                        return Ok(());
                    }
                    let border = self.capture_region_search(
                        click_x - 35,
                        tile_y - 20,
                        45,
                        30,
                        "MMBorder.png",
                        10,
                        2,
                    )?;
                    if border.is_some() {
                        let empty = self.capture_region_search(
                            click_x - 35,
                            tile_y - 20,
                            45,
                            30,
                            "MMEmptyTile.png",
                            25,
                            1,
                        )?;
                        if empty.is_none() {
                            item_clicked = true;
                            break;
                        }
                    }
                    if self.wait_ms(10) {
                        return Ok(());
                    }
                }
                if self.wait_ms(300) {
                    return Ok(());
                }
                if item_clicked
                    && !pair_found
                    && (click_index == 1 || (click_index == 2 && !match_found))
                {
                    let shot = self.capture_tile_shot(click_x - 25, tile_y - 25, 50, 50)?;
                    store[tile] = Some(shot);
                    if !last_chance {
                        let tile_ppm_pixels = store[tile].as_ref().unwrap().pixels.clone();
                        let w = store[tile].as_ref().unwrap().width;
                        let h = store[tile].as_ref().unwrap().height;
                        let tile_ppm = Ppm {
                            width: w,
                            height: h,
                            pixels: &tile_ppm_pixels,
                        };
                        'ignore_check: for (item_index, item) in
                            MEMORY_MATCH_ITEMS.iter().enumerate()
                        {
                            if !self
                                .config
                                .collect
                                .memory_match_ignored(item_index, Some(game))
                            {
                                continue;
                            }
                            for variant in 1..=2 {
                                let name = format!("MM{}{}.png", item.key, variant);
                                if ocr::find_template_in_ppm(
                                    &tile_ppm,
                                    &name,
                                    SearchRegion::full(w, h),
                                    10,
                                    2,
                                )?
                                .is_some()
                                {
                                    ignore[tile] = true;
                                    break 'ignore_check;
                                }
                            }
                        }
                    }
                }
                if click_index == 1 {
                    let chances2 = self.capture_region_search(
                        middle_x - 275 - x_offset,
                        middle_y - 146,
                        100,
                        100,
                        "Chances2.png",
                        10,
                        2,
                    )?;
                    if chances2.is_some() {
                        chances = 2;
                    }
                    click1_tile = tile;
                    if pair_found {
                        tile = temp_tile2;
                    }
                } else {
                    if let (Some(first), Some(second)) =
                        (store[click1_tile].as_ref(), store[tile].as_ref())
                        && tile_shots_match(first, second)
                        && !pair_found
                        && !match_found
                    {
                        store[click1_tile] = None;
                        store[tile] = None;
                        continue 'chances;
                    }
                    if pair_found || match_found {
                        tile = last_tile;
                        pair_found = false;
                        match_found = false;
                    }
                }
                if click_index == 2 && last_chance {
                    break 'chances;
                }
            }
        }
        let (width, height) = self.screen_dims()?;
        self.move_pointer_at(middle_x + 350, 100, width, height)?;
        if self.wait_ms(1_200) {
            return Ok(());
        }
        self.status("Collected", &format!("{} Memory Match", game.as_str()));
        for _ in 0..50 {
            let title = self.capture_region_search(
                middle_x - 250,
                middle_y - 210,
                500,
                50,
                "MMTitle.png",
                8,
                1,
            )?;
            if title.is_none() {
                break;
            }
            if self.wait_ms(250) {
                return Ok(());
            }
        }
        Ok(())
    }

    fn lowright_region(&self, width: u32, height: u32) -> SearchRegion {
        SearchRegion {
            x: (width / 2) as usize,
            y: (height / 2) as usize,
            width: width as usize,
            height: height as usize,
        }
    }

    fn run_mondo(&mut self) -> Result<bool> {
        if self.interrupted() {
            return Ok(false);
        }
        let now = now_unix();
        let boost_interrupt = false;
        if !self
            .config
            .collect
            .mondo_interrupt(now, boost_interrupt, self.config.boost.last_guid)
        {
            return Ok(false);
        }
        let (width, height) = self.screen_dims()?;
        let buff_region = SearchRegion {
            x: 0,
            y: 0,
            width: width as usize,
            height: 150.min(height as usize),
        };
        if self
            .find_template("mondobuff.png", buff_region, 50, 1)?
            .is_some()
        {
            self.config.collect.last_mondo_buff = now_unix();
            self.save_config();
            return Ok(false);
        }
        let action = self.config.collect.mondo_action;
        let secs = self.config.collect.mondo_secs;
        let loot_direction = self.config.collect.mondo_loot_direction;
        let base_speed = self.config.base_speed;
        let mut repeat = true;
        let mut moved = false;
        while repeat {
            if self.interrupted() {
                return Ok(false);
            }
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            self.status("Traveling", &format!("Mondo ({})", action.as_str()));
            let route = route::hive_to_planter(
                FieldKind::MountainTop,
                self.config.hive_slot,
                self.config.move_method,
                self.config.hive_bees,
            );
            if !self.travel(route, false)? || self.interrupted() {
                return Ok(false);
            }
            let setup = vec![act_walk(ACT_RIGHT, 14.0), act_tap(TapKey::Comma, 1, 20)];
            if !self.travel(setup, false)? || self.interrupted() {
                return Ok(false);
            }
            moved = true;
            let mut found = None;
            for _ in 0..20 {
                let bars = self.health_detection(false)?;
                if !bars.is_empty() {
                    found = Some(bars);
                    break;
                }
                if self.wait_ms(250) {
                    return Ok(false);
                }
            }
            let Some(bars) = found else {
                break;
            };
            self.status("Found", "Mondo");
            let mondo_chick = bars.iter().any(|value| (*value - 100.0).abs() > 0.01);
            if !mondo_chick {
                continue;
            }
            self.status("Attacking", "Mondo");
            match action {
                MondoAction::Buff => {
                    repeat = false;
                    for _ in 0..secs {
                        if self.wait_ms(1_000) {
                            return Ok(false);
                        }
                    }
                }
                MondoAction::Tag => {
                    repeat = false;
                    let moves = vec![
                        act_move(ACT_LEFT, scaled_move_ms(base_speed, 2_000.0)),
                        act_move(ACT_BACK, scaled_move_ms(base_speed, 2_000.0)),
                        act_move(ACT_LEFT, scaled_move_ms(base_speed, 1_000.0)),
                        act_move(ACT_FWD, scaled_move_ms(base_speed, 3_500.0)),
                    ];
                    if !self.travel(moves, false)? || self.interrupted() {
                        return Ok(false);
                    }
                    for _ in 0..25 {
                        if self.wait_ms(1_000) {
                            return Ok(false);
                        }
                    }
                }
                MondoAction::Guid => {
                    if self.config.collect.pmondo_guid && !self.runtime.mondo_guid_complete {
                        repeat = false;
                        self.runtime.mondo_guid_complete = true;
                        for _ in 0..210 {
                            let now = now_unix();
                            if now.saturating_sub(self.config.boost.last_guid) > 210
                                || utc_minute(now) >= 15
                            {
                                break;
                            }
                            if self
                                .find_template(
                                    "mondo3.png",
                                    self.lowright_region(width, height),
                                    50,
                                    2,
                                )?
                                .is_none()
                            {
                                break;
                            }
                            if self.wait_ms(1_000) {
                                return Ok(false);
                            }
                        }
                    }
                }
                MondoAction::Kill => {
                    repeat = true;
                    let mut success = false;
                    let mut count = 0_u32;
                    for index in 1..=3600 {
                        if self.interrupted() {
                            return Ok(false);
                        }
                        let bars = self.health_detection(false)?;
                        if bars.is_empty() || (bars.len() == 1 && (bars[0] - 100.0).abs() < 0.01) {
                            count += 1;
                            if count >= 60 {
                                success = true;
                                break;
                            }
                        } else {
                            count = 0;
                        }
                        if index % 4 == 0 {
                            if utc_minute(now_unix()) > 14 {
                                repeat = false;
                                break;
                            }
                            if self
                                .find_template(
                                    "mondo3.png",
                                    self.lowright_region(width, height),
                                    50,
                                    2,
                                )?
                                .is_none()
                            {
                                success = true;
                                break;
                            }
                        }
                        if index % 40 == 0 {
                            let _ = self.open_menu(None);
                        }
                        if index % 240 == 0 {
                            self.click_pointer_at(
                                width as i64 / 2,
                                height as i64 / 2,
                                width,
                                height,
                            )?;
                        }
                        if index == 3600 {
                            repeat = false;
                            break;
                        }
                        if self.wait_ms(250) {
                            return Ok(false);
                        }
                    }
                    if success {
                        self.status("Defeated", "Mondo");
                        repeat = false;
                        if loot_direction != MondoLootDirection::Ignore {
                            let dir = match loot_direction {
                                MondoLootDirection::Random => (now_unix() & 1) as u8 == 1,
                                MondoLootDirection::Right => true,
                                MondoLootDirection::Left => false,
                                MondoLootDirection::Ignore => false,
                            };
                            let (tc, afc) = if dir {
                                (ACT_RIGHT, ACT_LEFT)
                            } else {
                                (ACT_LEFT, ACT_RIGHT)
                            };
                            self.status("Looting", "Mondo");
                            let lead = vec![
                                act_tap(TapKey::Comma, 1, 20),
                                act_walk(ACT_FWD_RIGHT, 7.5),
                                act_walk(tc, 7.5),
                            ];
                            if !self.travel(lead, false)? || self.interrupted() {
                                return Ok(false);
                            }
                            self.input.hold_left_button()?;
                            let started = std::time::Instant::now();
                            for loot_index in 1..=12_u32 {
                                if started.elapsed() > Duration::from_secs(45) || self.interrupted()
                                {
                                    break;
                                }
                                let direction = if loot_index % 2 == 1 { afc } else { tc };
                                let loot = route::loot_route(16.0, 5, direction);
                                if !self.travel(loot, false)? {
                                    break;
                                }
                            }
                            self.input.release_left_button()?;
                        }
                    }
                }
            }
        }
        self.config.collect.last_mondo_buff = now_unix();
        self.save_config();
        Ok(moved)
    }

    fn update_night_detection(&mut self) -> Result<()> {
        if update_night_detection(&self.config.display, &self.config.collect, self.runtime)? {
            self.status("Detected", "Night");
        }
        Ok(())
    }

    fn confirm_night(&mut self) -> Result<bool> {
        if !self.reset_non_click()? {
            return Ok(false);
        }
        self.status("Confirming", "Night");
        if !self.tap(TapKey::PageUp, 10, 20)? {
            return Ok(false);
        }
        for _ in 0..7 {
            if !self.tap(TapKey::O, 1, 20)? || self.wait_ms(25) {
                return Ok(false);
            }
        }
        let (width, height) = self.screen_dims()?;
        let area = if width > 600 && height > 100 {
            region(
                300,
                height as i64 / 2 + 50,
                (width - 600) as usize,
                (height as i64 / 2 - 50).max(1) as usize,
            )
        } else {
            SearchRegion::full(width as usize, height as usize)
        };
        let is_night = self.with_screen(|ppm, _, _| {
            Ok(
                ocr::find_template_in_ppm(ppm, "confirm_night_snow.png", area, 2, 1)?.is_some()
                    || ocr::find_template_in_ppm(ppm, "confirm_night_grass.png", area, 2, 1)?
                        .is_some(),
            )
        })?;
        if !self.tap(TapKey::PageDown, 4, 20)? {
            return Ok(false);
        }
        if is_night {
            self.status("Confirmed", "Night");
        } else {
            self.status("Aborting", "Not night");
        }
        Ok(is_night)
    }

    fn run_night(&mut self) -> Result<bool> {
        if !self.runtime.check_night {
            return Ok(false);
        }
        if !self.confirm_night()? {
            if self.interrupted() {
                return Ok(false);
            }
            self.runtime.check_night = false;
            return Ok(false);
        }
        let now = now_unix();
        if self.config.collect.night_interrupt(true, now, now)
            && self.config.collect.night_memory_match_check
            && now.saturating_sub(self.config.collect.last_night_memory_match) > 28_800
        {
            let _ = self.run_memory_match(MemoryMatchGame::Night)?;
        }
        let _ = self.run_vicious_bee()?;
        self.runtime.check_night = false;
        Ok(true)
    }

    fn open_chat(&mut self) -> Result<bool> {
        self.tap(TapKey::Slash, 1, 50)?;
        self.tap(TapKey::Enter, 1, 50)?;
        self.wait_ms(50);
        Ok(true)
    }

    fn vb_check(&self) -> Result<VbResult> {
        let (width, height) = self.screen_dims()?;
        let chat_width = if width >= 1195 {
            475.0
        } else {
            width as f64 / 2.5
        };
        let chat_height = if height >= 1156 {
            334.0
        } else {
            height as f64 / 3.464
        };
        let x = (width as f64 - 8.0 - chat_width).max(0.0) as i64;
        let y = 40_i64;
        self.with_screen(|ppm, _, _| {
            let area = region(x, y, chat_width as usize, chat_height as usize);
            for name in ["vb_dead2.png", "vb_dead3.png"] {
                if ocr::find_template_in_ppm(ppm, name, area, 5, 1)?.is_some() {
                    return Ok(VbResult::Dead);
                }
            }
            for name in ["vb_found2.png", "vb_found3.png"] {
                if ocr::find_template_in_ppm(ppm, name, area, 5, 1)?.is_some() {
                    return Ok(VbResult::Found);
                }
            }
            Ok(VbResult::None)
        })
    }

    fn walk_with_vb_check(
        &mut self,
        actions: Vec<TravelAction>,
        search: bool,
        field_start: i64,
    ) -> Result<VbOutcome> {
        self.open_chat()?;
        let started = std::time::Instant::now();
        let mut inactive_honey = 0_u32;
        for action in actions {
            if self.interrupted() {
                return Ok(VbOutcome::Interrupted);
            }
            if !self.travel(vec![action], false)? || self.interrupted() {
                return Ok(VbOutcome::Interrupted);
            }
            let result = self.vb_check()?;
            if result != VbResult::None && (search || result != VbResult::Found) {
                return Ok(match result {
                    VbResult::Dead => VbOutcome::Dead,
                    VbResult::Found => VbOutcome::Found,
                    VbResult::None => VbOutcome::None,
                });
            }
            if !self.active_honey()? {
                inactive_honey += 1;
                if inactive_honey >= 10 {
                    return Ok(VbOutcome::Retry);
                }
            }
            if started.elapsed() > Duration::from_secs(20)
                || now_unix().saturating_sub(field_start) > 300
            {
                break;
            }
        }
        Ok(VbOutcome::None)
    }

    fn kill_vb(&mut self, field_name: &str, field_start: i64) -> Result<bool> {
        self.status("Attacking", &format!("Vicious Bee ({field_name})"));
        let battle = vec![
            act_walk(ACT_FWD, 4.0),
            act_wait(1_000),
            act_walk(ACT_RIGHT, 4.0),
            act_wait(1_000),
            act_walk(ACT_BACK, 4.0),
            act_wait(1_000),
            act_walk(ACT_LEFT, 4.0),
        ];
        loop {
            if now_unix().saturating_sub(field_start) > 300 {
                self.status("Aborting", "Vicious Bee - Timeout");
                return Ok(false);
            }
            match self.walk_with_vb_check(battle.clone(), false, field_start)? {
                VbOutcome::Interrupted => return Ok(false),
                VbOutcome::Retry => {
                    self.status("Retrying", &format!("Vicious Bee ({field_name})"));
                    return Ok(false);
                }
                VbOutcome::Dead => {
                    self.status("Killed", &format!("Vicious Bee ({field_name})"));
                    self.config.collect.vb_last_killed = now_unix();
                    super::status::add_vicious_kill(self.config.account, self.config);
                    self.save_config();
                    return Ok(true);
                }
                VbOutcome::Found | VbOutcome::None => {}
            }
        }
    }

    fn run_vicious_bee(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.stinger_check
            || (self.config.collect.stinger_daily_bonus_check
                && now.saturating_sub(self.config.collect.vb_last_killed) < 79_200)
        {
            return Ok(false);
        }
        let fields = [
            VbField {
                name: "Pepper",
                enabled: self.config.collect.stinger_pepper_check,
                bees: 35,
                reps: 1,
                lrdist: 20.0,
                fbdist: 7.0,
                init_right: 10.0,
                init_fwd: 7.0,
                field: FieldKind::Pepper,
            },
            VbField {
                name: "MountainTop",
                enabled: self.config.collect.stinger_mountain_top_check,
                bees: 25,
                reps: 2,
                lrdist: 17.0,
                fbdist: 5.5,
                init_right: 8.5,
                init_fwd: 10.5,
                field: FieldKind::MountainTop,
            },
            VbField {
                name: "Rose",
                enabled: self.config.collect.stinger_rose_check,
                bees: 15,
                reps: 2,
                lrdist: 13.0,
                fbdist: 6.0,
                init_right: 6.5,
                init_fwd: 12.0,
                field: FieldKind::Rose,
            },
            VbField {
                name: "Cactus",
                enabled: self.config.collect.stinger_cactus_check,
                bees: 15,
                reps: 1,
                lrdist: 26.0,
                fbdist: 5.5,
                init_right: 13.0,
                init_fwd: 3.7,
                field: FieldKind::Cactus,
            },
            VbField {
                name: "Spider",
                enabled: self.config.collect.stinger_spider_check,
                bees: 5,
                reps: 2,
                lrdist: 21.0,
                fbdist: 5.7,
                init_right: 10.5,
                init_fwd: 9.5,
                field: FieldKind::Spider,
            },
            VbField {
                name: "Clover",
                enabled: self.config.collect.stinger_clover_check,
                bees: 0,
                reps: 2,
                lrdist: 22.0,
                fbdist: 5.7,
                init_right: 11.0,
                init_fwd: 10.0,
                field: FieldKind::Clover,
            },
        ];
        if !fields.iter().any(|f| f.enabled) {
            return Ok(false);
        }
        let start = now_unix();
        self.status("Starting", "Vicious Bee Cycle");
        let mut fields_checked = 0_u32;
        for VbField {
            name,
            enabled,
            bees,
            reps,
            lrdist,
            fbdist,
            init_right,
            init_fwd,
            field,
        } in fields
        {
            if !enabled || bees >= self.config.hive_bees {
                continue;
            }
            if now_unix().saturating_sub(start) > 300 {
                self.status("Completed", "Vicious Bee — Timeout - 5 minute limit");
                return Ok(true);
            }
            fields_checked += 1;
            let field_start = now_unix();
            let mut attempt = 1_u32;
            'field: while attempt <= 3 {
                if self.interrupted() {
                    return Ok(false);
                }
                if !self.reset_non_click()? {
                    return Ok(false);
                }
                self.status(
                    "Traveling",
                    &format!(
                        "Vicious Bee ({name}){}",
                        if attempt > 1 {
                            format!(" — Attempt {attempt}")
                        } else {
                            String::new()
                        }
                    ),
                );
                let route = route::kill_goto_field_route(
                    field,
                    self.config.hive_slot,
                    self.config.move_method,
                );
                if !self.travel(route, false)? || self.interrupted() {
                    return Ok(false);
                }
                self.status("Searching", &format!("Vicious Bee ({name})"));
                let patterns: Vec<(Vec<TravelAction>, u32)> = vec![
                    (
                        vec![act_walk(ACT_RIGHT, init_right), act_walk(ACT_FWD, init_fwd)],
                        1,
                    ),
                    (
                        vec![
                            act_walk(ACT_LEFT, lrdist),
                            act_walk(ACT_BACK, fbdist),
                            act_walk(ACT_RIGHT, lrdist),
                            act_walk(ACT_BACK, fbdist),
                        ],
                        reps,
                    ),
                    (vec![act_walk(ACT_LEFT, lrdist)], 1),
                ];
                for (actions, count) in patterns {
                    for _ in 0..count {
                        match self.walk_with_vb_check(actions.clone(), true, field_start)? {
                            VbOutcome::Interrupted => return Ok(false),
                            VbOutcome::Retry => {
                                self.status("Warning", "Vicious Bee — Inactive Honey — Retrying");
                                attempt += 1;
                                continue 'field;
                            }
                            VbOutcome::Dead => {
                                self.status("Detected", "Vicious Bee - Killed");
                                self.status("Completed", "Vicious Bee — dead — otherPlayer");
                                return Ok(true);
                            }
                            VbOutcome::Found => {
                                let result = self.kill_vb(name, field_start)?;
                                if self.interrupted() {
                                    return Ok(false);
                                }
                                if result {
                                    self.status(
                                        "Completed",
                                        &format!(
                                            "Vicious Bee — success — killed\nTime: {}s\nFields Checked: {}",
                                            now_unix().saturating_sub(start),
                                            fields_checked
                                        ),
                                    );
                                    return Ok(true);
                                }
                                self.status("Retrying", &format!("Vicious Bee ({name})"));
                                attempt += 1;
                                continue 'field;
                            }
                            VbOutcome::None => {}
                        }
                    }
                }
                break 'field;
            }
        }
        self.status(
            "Completed",
            &format!(
                "Vicious Bee — notfound — All fields checked\nTime: {}s\nFields Checked: {}",
                now_unix().saturating_sub(start),
                fields_checked
            ),
        );
        Ok(true)
    }

    fn reset_and_goto_field(
        &mut self,
        field: FieldKind,
        label: &str,
        wait_ms: u64,
    ) -> Result<bool> {
        self.log_travel(label, 1);
        if !self.reset_to_hive()? {
            return Ok(false);
        }
        if wait_ms > 5_000 && self.wait_ms(wait_ms - 5_000) {
            return Ok(false);
        }
        let route =
            route::kill_goto_field_route(field, self.config.hive_slot, self.config.move_method);
        self.travel(route, true)
    }

    fn wait_for_health(
        &mut self,
        attempts: u32,
        sleep_ms: u64,
        right_half: bool,
    ) -> Result<Option<Vec<f64>>> {
        for _ in 0..attempts {
            let bars = self.health_detection(right_half)?;
            if !bars.is_empty() {
                return Ok(Some(bars));
            }
            if self.wait_ms(sleep_ms) {
                return Ok(None);
            }
        }
        Ok(None)
    }

    #[allow(clippy::too_many_arguments)]
    fn kill_simple_bug(
        &mut self,
        outer: u32,
        inner: u32,
        rotate_at: u8,
        inner_sleep_ms: u64,
        zoom_out: bool,
        outer_sleep_ms: u64,
        kills: i64,
    ) -> Result<bool> {
        if !self.tap(TapKey::PageUp, 4, 20)? {
            return Ok(false);
        }
        self.input.hold_left_button()?;
        let mut rotated = false;
        for outer_index in 1..=outer {
            let mut done = outer_index == outer;
            for inner_index in 1..=inner {
                let bars = self.health_detection(false)?;
                if !bars.is_empty() {
                    break;
                }
                if rotate_at > 0 && inner_index == u32::from(rotate_at) {
                    if !self.tap(TapKey::Comma, 2, 20)? {
                        self.input.release_left_button()?;
                        return Ok(false);
                    }
                    rotated = true;
                }
                if inner_sleep_ms > 0 && self.wait_ms(inner_sleep_ms) {
                    self.input.release_left_button()?;
                    return Ok(false);
                }
                if zoom_out && !self.tap(TapKey::O, 1, 20)? {
                    self.input.release_left_button()?;
                    return Ok(false);
                }
                if inner_index == inner {
                    done = true;
                    break;
                }
            }
            if done {
                break;
            }
            if outer_sleep_ms > 0 && self.wait_ms(outer_sleep_ms) {
                self.input.release_left_button()?;
                return Ok(false);
            }
        }
        if !self.tap(TapKey::PageDown, 4, 20)? {
            self.input.release_left_button()?;
            return Ok(false);
        }
        if rotated && !self.tap(TapKey::Period, 2, 20)? {
            self.input.release_left_button()?;
            return Ok(false);
        }
        if self.wait_ms(500) {
            self.input.release_left_button()?;
            return Ok(false);
        }
        self.input.release_left_button()?;
        self.add_bug_kills(kills);
        Ok(true)
    }

    fn run_bugrun(&mut self) -> Result<bool> {
        if self.interrupted() {
            return Ok(false);
        }
        let now = now_unix();
        let cfg = &self.config.collect;
        let blocked = cfg.night_interrupt(self.runtime.check_night, now, now)
            || cfg.mondo_interrupt(now, false, self.config.boost.last_guid)
            || cfg.beesmas_interrupt(now)
            || cfg.memory_match_interrupt(now);
        if blocked {
            return Ok(false);
        }
        let mut changed = false;
        let hive_bees = self.config.hive_bees;
        let mut bypass = false;
        let mut bug_field_clover = false;
        let mut loop_bug_field = "";

        // Spider
        if self.config.collect.bugrun_spider_check
            && now.saturating_sub(self.config.collect.last_bugrun_spider)
                > self.config.collect.bugrun_cooldown(1_830)
            && hive_bees >= 5
        {
            changed = true;
            self.status("Traveling", "Spider");
            let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(20_000) as u64;
            let mut success = false;
            for attempt in 1..=3 {
                if self.interrupted() {
                    return Ok(false);
                }
                if !self.reset_and_goto_field(FieldKind::Spider, "Spider", wait)? {
                    return Ok(false);
                }
                self.status("Searching", "Spider");
                let Some(_) = self.wait_for_health(20, 150, false)? else {
                    continue;
                };
                self.status("Attacking", "Spider");
                if !self.kill_simple_bug(30, 20, 0, 100, true, 0, 1)? {
                    return Ok(false);
                }
                success = true;
                let _ = attempt;
                break;
            }
            let _ = success;
            self.config.collect.last_bugrun_spider = now_unix();
            self.save_config();
            if self.config.collect.bugrun_spider_loot {
                self.input.hold_left_button()?;
                self.status("Looting", "Spider");
                let mut loot = vec![act_walk(ACT_RIGHT, 3.0)];
                for _ in 0..3 {
                    loot.extend([
                        act_walk(ACT_FWD, 9.0),
                        act_walk(ACT_LEFT, 1.5),
                        act_walk(ACT_BACK, 9.0),
                        act_walk(ACT_LEFT, 1.5),
                    ]);
                }
                loot.push(act_walk(ACT_BACK, 6.0));
                if !self.travel(loot, false)? {
                    self.input.release_left_button()?;
                    return Ok(false);
                }
                self.input.release_left_button()?;
            }
            if self.config.collect.bugrun_ladybugs_check
                && now_unix().saturating_sub(self.config.collect.last_bugrun_ladybugs)
                    > self.config.collect.bugrun_cooldown(330)
            {
                bypass = true;
                self.status("Traveling", "Ladybugs (Strawberry)");
                let mut route = Vec::new();
                if !self.config.collect.bugrun_spider_loot {
                    route.push(act_walk(ACT_BACK, 4.5));
                    route.push(act_walk(ACT_LEFT, 4.5));
                }
                route.push(act_walk(ACT_LEFT, 30.0));
                if !self.travel(route, false)? {
                    return Ok(false);
                }
                if !self.tap(TapKey::Comma, 2, 20)? {
                    return Ok(false);
                }
            } else {
                bypass = false;
            }
        }

        // Ladybugs (Strawberry + Mushroom)
        if self.config.collect.bugrun_ladybugs_check
            && now_unix().saturating_sub(self.config.collect.last_bugrun_ladybugs)
                > self.config.collect.bugrun_cooldown(330)
        {
            changed = true;
            let mut found = false;
            if hive_bees >= 5 {
                loop_bug_field = "strawberry";
                let mut success = false;
                for _attempt in 1..=3 {
                    if self.interrupted() {
                        return Ok(false);
                    }
                    if !bypass {
                        let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(5_000) as u64;
                        if !self.reset_and_goto_field(
                            FieldKind::Strawberry,
                            "Ladybugs (Strawberry)",
                            wait,
                        )? {
                            return Ok(false);
                        }
                        if self.wait_ms(1_000) {
                            return Ok(false);
                        }
                    }
                    bypass = false;
                    self.status("Searching", "Ladybugs (Strawberry)");
                    if self.wait_for_health(20, 150, false)?.is_some() {
                        self.status("Attacking", "Ladybugs (Strawberry)");
                        if !self.kill_simple_bug(10, 10, 5, 100, true, 0, 2)? {
                            return Ok(false);
                        }
                        found = true;
                        success = true;
                    }
                    let _ = found;
                    if success {
                        break;
                    }
                }
                if self.config.collect.bugrun_ladybugs_loot {
                    self.input.hold_left_button()?;
                    self.status("Looting", "Ladybugs (Strawberry)");
                    let mut loot = vec![act_walk(ACT_BACK, 2.0), act_walk(ACT_BACK_RIGHT, 8.0)];
                    for _ in 0..2 {
                        loot.extend([
                            act_walk(ACT_FWD, 14.0),
                            act_walk(ACT_LEFT, 1.5),
                            act_walk(ACT_BACK, 14.0),
                            act_walk(ACT_LEFT, 1.5),
                        ]);
                    }
                    loot.push(act_walk(ACT_FWD, 14.0));
                    if !self.travel(loot, false)? {
                        self.input.release_left_button()?;
                        return Ok(false);
                    }
                    self.input.release_left_button()?;
                }
                self.status("Traveling", "Ladybugs (Mushroom)");
                let route = vec![
                    act_walk(ACT_LEFT, 12.0),
                    act_walk(ACT_BACK, 16.0),
                    act_walk(ACT_BACK_LEFT, 16.0),
                ];
                if !self.travel(route, false)? {
                    return Ok(false);
                }
                bypass = true;
            } else {
                bypass = false;
            }
            // Mushroom
            let mut success = false;
            for _attempt in 1..=3 {
                if self.interrupted() {
                    return Ok(false);
                }
                if !bypass {
                    let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(5_000) as u64;
                    if !self.reset_and_goto_field(
                        FieldKind::Mushroom,
                        "Ladybugs (Mushroom)",
                        wait,
                    )? {
                        return Ok(false);
                    }
                    if !self.tap(TapKey::Comma, 2, 20)? {
                        return Ok(false);
                    }
                }
                bypass = false;
                if self.wait_for_health(20, 150, false)?.is_some() {
                    self.status("Attacking", "Ladybugs (Mushroom)");
                    if !self.kill_simple_bug(10, 20, 10, 100, true, 0, 1)? {
                        return Ok(false);
                    }
                    success = true;
                }
                if success {
                    break;
                }
            }
            if self.config.collect.bugrun_ladybugs_loot {
                self.input.hold_left_button()?;
                self.status("Looting", "Ladybugs (Mushroom)");
                let route = vec![act_walk(ACT_BACK_RIGHT, 5.0), act_walk(ACT_RIGHT, 2.0)];
                if !self.travel(route, false)? {
                    self.input.release_left_button()?;
                    return Ok(false);
                }
                let loot = route::loot_route(9.0, 4, ACT_LEFT);
                if !self.travel(loot, false)? {
                    self.input.release_left_button()?;
                    return Ok(false);
                }
                self.input.release_left_button()?;
            }
        }

        if self.interrupted() {
            return Ok(false);
        }
        let _ = self.run_mondo()?;
        if self.interrupted() {
            return Ok(false);
        }

        // Ladybugs and/or Rhino Beetles (Clover)
        let now = now_unix();
        let lady_due = self.config.collect.bugrun_ladybugs_check
            && now.saturating_sub(self.config.collect.last_bugrun_ladybugs)
                > self.config.collect.bugrun_cooldown(330);
        let rhino_due = self.config.collect.bugrun_rhino_beetles_check
            && now.saturating_sub(self.config.collect.last_bugrun_rhino_beetles)
                > self.config.collect.bugrun_cooldown(330);
        if lady_due || rhino_due {
            changed = true;
            let label = if lady_due && rhino_due {
                "Ladybugs / Rhino Beetles (Clover)"
            } else if lady_due {
                "Ladybugs (Clover)"
            } else {
                "Rhino Beetles (Clover)"
            };
            let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(10_000) as u64;
            let mut success = false;
            for _attempt in 1..=3 {
                if self.interrupted() {
                    return Ok(false);
                }
                if !self.reset_and_goto_field(FieldKind::Clover, label, wait)? {
                    return Ok(false);
                }
                if self.wait_for_health(20, 150, false)?.is_some() {
                    self.status("Attacking", "Clover");
                    if !self.kill_simple_bug(10, 10, 0, 250, false, 0, 2)? {
                        return Ok(false);
                    }
                    success = true;
                }
                if success {
                    break;
                }
            }
            self.config.collect.last_bugrun_ladybugs = now_unix();
            self.save_config();
            let loot_clover = (lady_due && self.config.collect.bugrun_ladybugs_loot)
                || (rhino_due && self.config.collect.bugrun_rhino_beetles_loot);
            if loot_clover {
                self.input.hold_left_button()?;
                self.status("Looting", "Clover");
                let mut loot = vec![
                    act_walk(ACT_RIGHT, 4.0),
                    act_walk(ACT_FWD, 8.0),
                    act_walk(ACT_LEFT, 1.5),
                    act_walk(ACT_BACK, 8.0),
                    act_walk(ACT_LEFT, 1.5),
                    act_walk(ACT_FWD, 8.0),
                    act_walk(ACT_LEFT, 1.5),
                    act_walk(ACT_BACK, 16.0),
                ];
                for _ in 0..2 {
                    loot.extend([
                        act_walk(ACT_LEFT, 1.5),
                        act_walk(ACT_FWD, 8.0),
                        act_walk(ACT_LEFT, 1.5),
                        act_walk(ACT_BACK, 8.0),
                    ]);
                }
                if !self.travel(loot, false)? {
                    self.input.release_left_button()?;
                    return Ok(false);
                }
                self.input.release_left_button()?;
            }
            bug_field_clover = true;
            loop_bug_field = "clover";
        }

        // Rhino Beetles
        let now = now_unix();
        if self.config.collect.bugrun_rhino_beetles_check
            && now.saturating_sub(self.config.collect.last_bugrun_rhino_beetles)
                > self.config.collect.bugrun_cooldown(330)
        {
            changed = true;
            if bug_field_clover {
                if self.wait_ms(5_000) {
                    return Ok(false);
                }
                self.status("Traveling", "Rhino Beetles (Blue Flower)");
                let route = vec![
                    act_walk(ACT_BACK, 22.0),
                    act_tap(TapKey::Comma, 2, 20),
                    act_walk(ACT_BACK, 10.0),
                ];
                if !self.travel(route, false)? {
                    return Ok(false);
                }
            } else {
                let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(5_000) as u64;
                if !self.reset_and_goto_field(
                    FieldKind::BlueFlower,
                    "Rhino Beetles (Blue Flower)",
                    wait,
                )? {
                    return Ok(false);
                }
            }
            let mut success = false;
            for _attempt in 1..=3 {
                if self.interrupted() {
                    return Ok(false);
                }
                if self.wait_for_health(20, 150, false)?.is_some() {
                    self.status("Attacking", "Blue Flower");
                    if !self.kill_simple_bug(12, 20, 10, 100, true, 0, 1)? {
                        return Ok(false);
                    }
                    success = true;
                }
                if success {
                    break;
                }
            }
            if hive_bees < 5 {
                self.config.collect.last_bugrun_rhino_beetles = now_unix();
                self.save_config();
            }
            if self.config.collect.bugrun_rhino_beetles_loot {
                self.input.hold_left_button()?;
                self.status("Looting", "Blue Flower");
                let route = vec![act_walk(ACT_BACK, 2.0), act_walk(ACT_BACK_RIGHT, 5.0)];
                if !self.travel(route, false)? {
                    self.input.release_left_button()?;
                    return Ok(false);
                }
                let loot = route::loot_route(8.0, 3, ACT_LEFT);
                if !self.travel(loot, false)? {
                    self.input.release_left_button()?;
                    return Ok(false);
                }
                self.input.release_left_button()?;
            }
            if hive_bees >= 5 {
                loop_bug_field = "bamboo";
                let mut success = false;
                for _attempt in 1..=3 {
                    if self.interrupted() {
                        return Ok(false);
                    }
                    let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(10_000) as u64;
                    if !self.reset_and_goto_field(
                        FieldKind::Bamboo,
                        "Rhino Beetles (Bamboo)",
                        wait,
                    )? {
                        return Ok(false);
                    }
                    if self.wait_for_health(20, 150, false)?.is_some() {
                        self.status("Attacking", "Bamboo");
                        if !self.kill_simple_bug(15, 20, 10, 100, true, 0, 2)? {
                            return Ok(false);
                        }
                        success = true;
                    }
                    if success {
                        break;
                    }
                }
                if hive_bees < 10 {
                    self.config.collect.last_bugrun_rhino_beetles = now_unix();
                    self.save_config();
                }
                if self.config.collect.bugrun_rhino_beetles_loot {
                    self.input.hold_left_button()?;
                    self.status("Looting", "Bamboo");
                    let mut loot = vec![act_walk(ACT_BACK, 9.0), act_walk(ACT_RIGHT, 1.5)];
                    for _ in 0..2 {
                        loot.extend([
                            act_walk(ACT_FWD, 18.0),
                            act_walk(ACT_LEFT, 1.5),
                            act_walk(ACT_BACK, 18.0),
                            act_walk(ACT_LEFT, 1.5),
                        ]);
                    }
                    loot.push(act_walk(ACT_FWD, 18.0));
                    if !self.travel(loot, false)? {
                        self.input.release_left_button()?;
                        return Ok(false);
                    }
                    self.input.release_left_button()?;
                }
            }
        }

        // Rhino Beetles and/or Mantis (Pineapple)
        let now = now_unix();
        let mantis_due = self.config.collect.bugrun_mantis_check
            && now.saturating_sub(self.config.collect.last_bugrun_mantis)
                > self.config.collect.bugrun_cooldown(1_230);
        let rhino_due = self.config.collect.bugrun_rhino_beetles_check
            && now.saturating_sub(self.config.collect.last_bugrun_rhino_beetles)
                > self.config.collect.bugrun_cooldown(330);
        if hive_bees >= 10 && (mantis_due || rhino_due) {
            changed = true;
            let label = if mantis_due && rhino_due {
                "Rhino Beetles / Mantis (Pineapple)"
            } else if mantis_due {
                "Mantis (Pineapple)"
            } else {
                "Rhino Beetles (Pineapple)"
            };
            let walk_bypass = self.config.collect.bugrun_rhino_beetles_check
                && self.config.move_method == MoveMethod::Walk;
            let mut success = false;
            for attempt in 1..=3 {
                if self.interrupted() {
                    return Ok(false);
                }
                if walk_bypass && attempt == 1 {
                    self.status("Traveling", label);
                    let f = self.config.base_speed;
                    let mut moves = Vec::new();
                    if self.config.collect.bugrun_rhino_beetles_loot {
                        moves.extend([
                            act_move(ACT_FWD_RIGHT, scaled_move_ms(f, 1_000.0)),
                            act_move(ACT_FWD, scaled_move_ms(f, 8_500.0)),
                            act_move(ACT_LEFT, scaled_move_ms(f, 2_500.0)),
                            act_move(ACT_RIGHT, scaled_move_ms(f, 5_500.0)),
                        ]);
                    } else {
                        moves.extend([
                            act_move(ACT_FWD, scaled_move_ms(f, 8_000.0)),
                            act_move(ACT_RIGHT, scaled_move_ms(f, 4_000.0)),
                        ]);
                    }
                    moves.extend([
                        TravelAction::Hold { keys: ACT_FWD },
                        TravelAction::HoldTap { key: TapKey::Space },
                        TravelAction::ReleaseTap { key: TapKey::Space },
                        TravelAction::Release { keys: ACT_FWD },
                        act_tap(TapKey::Comma, 2, 20),
                        act_move(ACT_FWD, scaled_move_ms(f, 14_000.0)),
                        act_wait(200),
                    ]);
                    let _ = self.travel(moves, false)?;
                } else {
                    let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(20_000) as u64;
                    if !self.reset_and_goto_field(FieldKind::Pineapple, label, wait)? {
                        return Ok(false);
                    }
                }
                if self.wait_for_health(20, 150, false)?.is_some() {
                    self.status("Attacking", "Pineapple");
                    if !self.kill_simple_bug(20, 20, 10, 100, true, 250, 2)? {
                        return Ok(false);
                    }
                    success = true;
                }
                if success {
                    break;
                }
            }
            self.config.collect.last_bugrun_rhino_beetles = now_unix();
            if self.config.collect.bugrun_mantis_check && hive_bees < 15 {
                self.config.collect.last_bugrun_mantis = now_unix();
            }
            self.save_config();
            let loot_pineapple = (mantis_due && self.config.collect.bugrun_mantis_loot)
                || (rhino_due && self.config.collect.bugrun_rhino_beetles_loot);
            if loot_pineapple {
                self.input.hold_left_button()?;
                self.status("Looting", "Pineapple");
                let lead = vec![act_move(
                    ACT_BACK_RIGHT,
                    scaled_move_ms(self.config.base_speed, 1_000.0),
                )];
                if !self.travel(lead, false)? {
                    self.input.release_left_button()?;
                    return Ok(false);
                }
                let loot = route::loot_route(13.5, 5, ACT_LEFT);
                if !self.travel(loot, false)? {
                    self.input.release_left_button()?;
                    return Ok(false);
                }
                self.input.release_left_button()?;
            }
        }

        if hive_bees >= 15 {
            if self.interrupted() {
                return Ok(false);
            }
            let _ = self.run_mondo()?;

            // Werewolf
            let now = now_unix();
            if self.config.collect.bugrun_werewolf_check
                && now.saturating_sub(self.config.collect.last_bugrun_werewolf)
                    > self.config.collect.bugrun_cooldown(3_630)
            {
                changed = true;
                let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(20_000) as u64;
                let mut found = false;
                for _attempt in 1..=3 {
                    if self.interrupted() {
                        return Ok(false);
                    }
                    if !self.reset_and_goto_field(FieldKind::Pumpkin, "Werewolf (Pumpkin)", wait)? {
                        return Ok(false);
                    }
                    if self.wait_for_health(20, 150, false)?.is_some() {
                        found = true;
                        break;
                    }
                }
                if found {
                    self.status("Attacking", "Werewolf (Pumpkin)");
                    if !self.tap(TapKey::PageUp, 4, 20)? {
                        return Ok(false);
                    }
                    self.input.hold_left_button()?;
                    let f = self.config.base_speed;
                    let mut final_index = 0_u32;
                    for index in 1..=25_u32 {
                        final_index = index;
                        let keys = match index % 4 {
                            1 => ACT_FWD,
                            2 => ACT_LEFT,
                            3 => ACT_BACK,
                            _ => ACT_RIGHT,
                        };
                        if !self.travel(vec![act_move(keys, scaled_move_ms(f, 1_500.0))], false)? {
                            self.input.release_left_button()?;
                            return Ok(false);
                        }
                        let mut dead = false;
                        for inner in 1..=5_u8 {
                            if !self.health_detection(false)?.is_empty() {
                                dead = true;
                                break;
                            }
                            if inner == 5 {
                                dead = true;
                                break;
                            }
                            if !self.tap(TapKey::O, 1, 20)? || self.wait_ms(250) {
                                self.input.release_left_button()?;
                                return Ok(false);
                            }
                        }
                        if dead {
                            break;
                        }
                    }
                    let _ = self.tap(TapKey::PageDown, 4, 20)?;
                    self.input.release_left_button()?;
                    if self.wait_ms(500) {
                        return Ok(false);
                    }
                    self.config.collect.last_bugrun_werewolf = now_unix();
                    self.add_bug_kills(1);
                    self.save_config();
                    if self.config.collect.bugrun_werewolf_loot {
                        self.input.hold_left_button()?;
                        self.status("Looting", "Werewolf (Pumpkin)");
                        let mut loot = vec![
                            if final_index % 4 == 1 || final_index % 4 == 2 {
                                act_walk(ACT_BACK, 4.5)
                            } else {
                                act_walk(ACT_FWD, 4.5)
                            },
                            if final_index.is_multiple_of(4) || final_index % 4 == 1 {
                                act_walk(ACT_LEFT, 4.5)
                            } else {
                                act_walk(ACT_RIGHT, 4.5)
                            },
                            act_walk(ACT_BACK, 4.0),
                            act_walk(ACT_BACK_LEFT, 6.0),
                        ];
                        for _ in 0..4 {
                            loot.extend([
                                act_walk(ACT_FWD, 14.0),
                                act_walk(ACT_RIGHT, 1.5),
                                act_walk(ACT_BACK, 14.0),
                                act_walk(ACT_RIGHT, 1.5),
                            ]);
                        }
                        loot.push(act_walk(ACT_FWD, 14.0));
                        if !self.travel(loot, false)? {
                            self.input.release_left_button()?;
                            return Ok(false);
                        }
                        self.input.release_left_button()?;
                    }
                }
            }

            // Mantis (Pine Tree)
            let now = now_unix();
            if self.config.collect.bugrun_mantis_check
                && now.saturating_sub(self.config.collect.last_bugrun_mantis)
                    > self.config.collect.bugrun_cooldown(1_230)
            {
                changed = true;
                let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(20_000) as u64;
                let mut success = false;
                for _attempt in 1..=3 {
                    if self.interrupted() {
                        return Ok(false);
                    }
                    if !self.reset_and_goto_field(
                        FieldKind::PineTree,
                        "Mantis (Pine Tree)",
                        wait,
                    )? {
                        return Ok(false);
                    }
                    if self.wait_for_health(20, 200, false)?.is_some() {
                        self.status("Attacking", "Pine Tree");
                        if !self.kill_simple_bug(20, 10, 5, 100, true, 0, 2)? {
                            return Ok(false);
                        }
                        success = true;
                    }
                    if success {
                        break;
                    }
                }
                self.config.collect.last_bugrun_mantis = now_unix();
                self.save_config();
                if self.config.collect.bugrun_mantis_loot {
                    self.input.hold_left_button()?;
                    self.status("Looting", "Pine Tree");
                    let mut loot = vec![act_walk(ACT_BACK, 10.0), act_walk(ACT_LEFT, 1.5)];
                    for _ in 0..3 {
                        loot.extend([
                            act_walk(ACT_FWD, 10.0),
                            act_walk(ACT_LEFT, 1.5),
                            act_walk(ACT_BACK, 10.0),
                            act_walk(ACT_LEFT, 1.5),
                        ]);
                    }
                    loot.extend([
                        act_walk(ACT_FWD, 20.0),
                        act_walk(ACT_RIGHT, 1.5),
                        act_walk(ACT_BACK, 10.0),
                    ]);
                    for _ in 0..3 {
                        loot.extend([
                            act_walk(ACT_RIGHT, 1.5),
                            act_walk(ACT_FWD, 10.0),
                            act_walk(ACT_RIGHT, 1.5),
                            act_walk(ACT_BACK, 10.0),
                        ]);
                    }
                    if !self.travel(loot, false)? {
                        self.input.release_left_button()?;
                        return Ok(false);
                    }
                    self.input.release_left_button()?;
                }
            }

            // Scorpions (Rose)
            let now = now_unix();
            if self.config.collect.bugrun_scorpions_check
                && now.saturating_sub(self.config.collect.last_bugrun_scorpions)
                    > self.config.collect.bugrun_cooldown(1_230)
            {
                changed = true;
                let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(20_000) as u64;
                let mut success = false;
                for _attempt in 1..=3 {
                    if self.interrupted() {
                        return Ok(false);
                    }
                    if !self.reset_and_goto_field(FieldKind::Rose, "Scorpions (Rose)", wait)? {
                        return Ok(false);
                    }
                    let f = self.config.base_speed;
                    let approach = vec![
                        act_move(ACT_BACK, scaled_move_ms(f, 1_000.0)),
                        act_move(ACT_RIGHT, scaled_move_ms(f, 1_500.0)),
                    ];
                    if !self.travel(approach, false)? {
                        return Ok(false);
                    }
                    if self.wait_for_health(20, 150, false)?.is_some() {
                        self.status("Attacking", "Scorpions (Rose)");
                        if !self.tap(TapKey::PageUp, 4, 20)? || !self.tap(TapKey::Comma, 4, 20)? {
                            return Ok(false);
                        }
                        self.input.hold_left_button()?;
                        let mut final_index = 0_u32;
                        for index in 1..=17_u32 {
                            final_index = index;
                            let keys = match index % 4 {
                                1 => ACT_BACK,
                                2 => ACT_RIGHT,
                                3 => ACT_FWD,
                                _ => ACT_LEFT,
                            };
                            if !self
                                .travel(vec![act_move(keys, scaled_move_ms(f, 1_500.0))], false)?
                            {
                                self.input.release_left_button()?;
                                return Ok(false);
                            }
                            let mut dead = false;
                            for inner in 1..=5_u8 {
                                if !self.health_detection(false)?.is_empty() {
                                    dead = true;
                                    break;
                                }
                                if !self.tap(TapKey::O, 1, 20)? || self.wait_ms(250) {
                                    self.input.release_left_button()?;
                                    return Ok(false);
                                }
                                if inner == 5 {
                                    dead = true;
                                    break;
                                }
                            }
                            if dead {
                                break;
                            }
                        }
                        let _ = self.tap(TapKey::PageDown, 4, 20)?;
                        self.input.release_left_button()?;
                        if self.wait_ms(500) {
                            return Ok(false);
                        }
                        self.config.collect.last_bugrun_scorpions = now_unix();
                        self.add_bug_kills(2);
                        self.save_config();
                        if self.config.collect.bugrun_scorpions_loot {
                            self.input.hold_left_button()?;
                            self.status("Looting", "Scorpions (Rose)");
                            let mut loot = vec![
                                if final_index % 4 == 1 || final_index % 4 == 2 {
                                    act_walk(ACT_FWD, 4.5)
                                } else {
                                    act_walk(ACT_BACK, 4.5)
                                },
                                if final_index.is_multiple_of(4) || final_index % 4 == 1 {
                                    act_walk(ACT_RIGHT, 4.5)
                                } else {
                                    act_walk(ACT_LEFT, 4.5)
                                },
                                act_walk(ACT_FWD, 2.0),
                                act_walk(ACT_FWD_LEFT, 10.0),
                            ];
                            for _ in 0..4 {
                                loot.extend([
                                    act_walk(ACT_BACK, 16.0),
                                    act_walk(ACT_RIGHT, 1.5),
                                    act_walk(ACT_FWD, 16.0),
                                    act_walk(ACT_RIGHT, 1.5),
                                ]);
                            }
                            loot.extend([act_walk(ACT_BACK, 16.0), act_walk(ACT_FWD_LEFT, 6.0)]);
                            if !self.travel(loot, false)? {
                                self.input.release_left_button()?;
                                return Ok(false);
                            }
                            self.input.release_left_button()?;
                        } else if self.wait_ms(4_000) {
                            return Ok(false);
                        }
                        success = true;
                    }
                    if success {
                        break;
                    }
                }
            }

            // Bosses (Tunnel Bear, King Beetle, Stump Snail, Commando, Coco Crab)
            if self.config.collect.tunnel_bear_check {
                let _ = self.run_tunnel_bear()?;
            }
            if self.interrupted() {
                return Ok(false);
            }
            if self.config.collect.king_beetle_check {
                let _ = self.run_king_beetle()?;
            }
            if self.interrupted() {
                return Ok(false);
            }
            if self.config.collect.stump_snail_check {
                let _ = self.run_stump_snail()?;
            }
            if self.interrupted() {
                return Ok(false);
            }
            if self.config.collect.commando_check {
                let _ = self.run_commando()?;
            }
            if self.interrupted() {
                return Ok(false);
            }
            if self.config.collect.coco_crab_check {
                let _ = self.run_coco_crab()?;
            }
        }
        let _ = (changed, bug_field_clover, loop_bug_field);
        Ok(changed)
    }

    fn high_region(&self, width: u32, height: u32) -> SearchRegion {
        SearchRegion {
            x: 0,
            y: 0,
            width: width as usize,
            height: (height / 2) as usize,
        }
    }

    fn buff_region(&self, width: u32, height: u32) -> SearchRegion {
        SearchRegion {
            x: 0,
            y: 0,
            width: width as usize,
            height: 150.min(height as usize),
        }
    }

    fn loot_with_tokenlink(
        &mut self,
        length: f32,
        reps: u32,
        direction: &'static [MovementKey],
    ) -> Result<bool> {
        let loot = route::loot_route(length, reps, direction);
        if !self.travel(loot, false)? || self.interrupted() {
            return Ok(false);
        }
        if self.wait_ms(1_000) {
            return Ok(false);
        }
        let (width, height) = self.screen_dims()?;
        let area = SearchRegion {
            x: width.saturating_sub(400) as usize,
            y: height.saturating_sub(400) as usize,
            width: 400.min(width as usize),
            height: 400.min(height as usize),
        };
        let timeout =
            std::time::Instant::now() + Duration::from_secs((length * reps as f32) as u64);
        while std::time::Instant::now() < timeout {
            if self.interrupted() {
                return Ok(false);
            }
            if self.find_template("tokenlink.png", area, 50, 7)?.is_some() {
                break;
            }
            if self.wait_ms(50) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn wait_baby_love(&mut self, width: u32, height: u32) -> Result<bool> {
        self.status("Waiting", "BabyLove Buff");
        if self.wait_ms(1_500) {
            return Ok(false);
        }
        for _ in 0..30 {
            if self
                .find_template("blove.png", self.buff_region(width, height), 25, 1)?
                .is_none()
            {
                break;
            }
            if self.wait_ms(1_000) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn run_tunnel_bear(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.tunnel_bear_check
            || now.saturating_sub(self.config.collect.last_tunnel_bear)
                <= self.config.collect.boss_cooldown(172_800)
        {
            return Ok(false);
        }
        let hive_bees = self.config.hive_bees;
        let base_speed = self.config.base_speed;
        let (width, height) = self.screen_dims()?;
        for _attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(20_000) as u64;
            self.status("Traveling", "Tunnel Bear");
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            let mut actions = route::hive_to_ramp(self.config.hive_slot);
            actions.extend(route::tunnel_bear_route(self.config.move_method));
            if !self.travel(actions, true)? || self.interrupted() {
                return Ok(false);
            }
            if wait > 5_000 && self.wait_ms(wait - 5_000) {
                return Ok(false);
            }
            let confirmed = self.with_screen(|ppm, _, _| {
                let area = SearchRegion {
                    x: 0,
                    y: 0,
                    width: ppm.width,
                    height: ppm.height / 2,
                };
                for index in 1..=3 {
                    let name = format!("tunnelbearconfirm{index}.png");
                    if ocr::find_template_in_ppm(ppm, &name, area, 15, 1)?.is_some() {
                        return Ok(true);
                    }
                }
                Ok(false)
            })?;
            if !confirmed {
                continue;
            }
            if !self.tap(TapKey::Comma, 2, 20)? || !self.tap(TapKey::PageDown, 3, 20)? {
                return Ok(false);
            }
            if self.wait_ms(2_000) {
                return Ok(false);
            }
            if self.config.collect.tunnel_bear_baby_check && !self.wait_baby_love(width, height)? {
                return Ok(false);
            }
            self.status("Searching", "Tunnel Bear");
            let moves = vec![
                act_move(ACT_BACK, scaled_move_ms(base_speed, 6_000.0)),
                act_move(ACT_LEFT, scaled_move_ms(base_speed, 550.0)),
            ];
            if !self.travel(moves, false)? || self.interrupted() {
                return Ok(false);
            }
            let found = self.wait_for_health(20, 250, false)?.is_some();
            let mut tb_dead = false;
            if found {
                if !self.tap(TapKey::PageUp, 3, 20)? {
                    return Ok(false);
                }
                self.status("Attacking", "Tunnel Bear");
                for _ in 0..120 {
                    if self.interrupted() {
                        return Ok(false);
                    }
                    for _ in 0..15 {
                        if self
                            .find_template("tunnelbear.png", self.high_region(width, height), 5, 1)?
                            .is_none()
                        {
                            let back = vec![act_move(ACT_BACK, scaled_move_ms(base_speed, 200.0))];
                            if !self.travel(back, false)? {
                                return Ok(false);
                            }
                        } else {
                            break;
                        }
                    }
                    if self
                        .find_template(
                            "tunnelbeardead.png",
                            self.lowright_region(width, height),
                            25,
                            2,
                        )?
                        .is_some()
                    {
                        tb_dead = true;
                        let _ = self.tap(TapKey::PageDown, 3, 20)?;
                        break;
                    }
                    if self.wait_ms(1_000) {
                        return Ok(false);
                    }
                }
            } else {
                self.config.collect.last_tunnel_bear =
                    now_unix() - self.config.collect.boss_cooldown(172_800) + 7_200;
                self.save_config();
            }
            if tb_dead {
                self.add_boss_kill();
                self.status("Looting", "Tunnel Bear");
                let loot = vec![
                    act_move(ACT_FWD, scaled_move_ms(base_speed, 12_000.0)),
                    act_move(ACT_BACK, scaled_move_ms(base_speed, 18_000.0)),
                ];
                if !self.travel(loot, false)? {
                    return Ok(false);
                }
                self.config.collect.last_tunnel_bear = now_unix();
                self.save_config();
                break;
            }
        }
        Ok(true)
    }

    fn king_dead(&self, width: u32, height: u32) -> Result<bool> {
        Ok(self
            .find_template("king.png", self.lowright_region(width, height), 25, 2)?
            .is_none())
    }

    fn run_king_beetle(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.king_beetle_check
            || now.saturating_sub(self.config.collect.last_king_beetle)
                <= self.config.collect.boss_cooldown(86_400)
        {
            return Ok(false);
        }
        let hive_bees = self.config.hive_bees;
        let base_speed = self.config.base_speed;
        let (width, height) = self.screen_dims()?;
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(20_000) as u64;
            self.log_travel("King Beetle", 1);
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            if wait > 5_000 && self.wait_ms(wait - 5_000) {
                return Ok(false);
            }
            let route = route::kill_goto_field_route(
                FieldKind::BlueFlower,
                self.config.hive_slot,
                self.config.move_method,
            );
            if !self.travel(route, true)? || self.interrupted() {
                return Ok(false);
            }
            let f = base_speed;
            let approach = vec![
                act_move(ACT_FWD_RIGHT, scaled_move_ms(f, 5_000.0)),
                act_move(ACT_FWD, scaled_move_ms(f, 4_000.0)),
                act_tap(TapKey::Period, 2, 20),
                act_wait(1_000),
            ];
            if !self.travel(approach, false)? {
                return Ok(false);
            }
            if self.config.collect.king_beetle_baby_check {
                let back = vec![act_move(ACT_BACK, scaled_move_ms(f, 2_000.0))];
                if !self.travel(back, false)? {
                    return Ok(false);
                }
                if !self.wait_baby_love(width, height)? {
                    return Ok(false);
                }
                let after = vec![
                    act_move(ACT_FWD, scaled_move_ms(f, 1_500.0)),
                    act_move(ACT_LEFT, scaled_move_ms(f, 1_500.0)),
                ];
                if !self.travel(after, false)? {
                    return Ok(false);
                }
            }
            let lair = vec![
                act_walk(ACT_RIGHT, 5.0),
                act_tap(TapKey::Space, 1, 200),
                act_walk(ACT_RIGHT, 3.0),
                act_walk(ACT_FWD_RIGHT, 5.0),
                act_tap(TapKey::Comma, 2, 20),
            ];
            if !self.travel(lair, false)? || self.interrupted() {
                return Ok(false);
            }
            let mut lair_confirmed = false;
            for _ in 0..5 {
                if self
                    .find_template(
                        "kingfloor.png",
                        SearchRegion {
                            x: 0,
                            y: height as usize / 2,
                            width: width as usize,
                            height: height as usize,
                        },
                        10,
                        1,
                    )?
                    .is_some()
                {
                    lair_confirmed = true;
                    break;
                }
                if self.wait_ms(200) {
                    return Ok(false);
                }
            }
            if !lair_confirmed {
                continue;
            }
            self.status("Searching", "King Beetle");
            if self.wait_for_health(20, 250, true)?.is_none() {
                if attempt == 2 {
                    self.config.collect.last_king_beetle =
                        now_unix() - self.config.collect.boss_cooldown(79_200) + 7_200;
                    self.save_config();
                }
                continue;
            }
            self.status("Attacking", "King Beetle");
            if self.wait_ms(2_000) {
                return Ok(false);
            }
            let mut kingdead = false;
            if self.king_dead(width, height)? {
                kingdead = true;
                let moves = vec![
                    act_move(ACT_BACK_RIGHT, scaled_move_ms(f, 1_000.0)),
                    act_move(ACT_BACK, scaled_move_ms(f, 2_500.0)),
                    act_move(ACT_RIGHT, scaled_move_ms(f, 500.0)),
                ];
                if !self.travel(moves, false)? {
                    return Ok(false);
                }
            } else {
                for (move_keys, raw, check_moves) in [
                    (
                        ACT_BACK,
                        2_000.0,
                        vec![
                            (ACT_BACK_RIGHT, 1_000.0),
                            (ACT_BACK, 1_000.0),
                            (ACT_RIGHT, 500.0),
                        ],
                    ),
                    (
                        ACT_RIGHT,
                        2_000.0,
                        vec![(ACT_BACK, 1_500.0), (ACT_LEFT, 1_000.0)],
                    ),
                    (
                        ACT_BACK,
                        2_000.0,
                        vec![(ACT_FWD, 1_250.0), (ACT_LEFT, 1_000.0)],
                    ),
                    (
                        ACT_RIGHT,
                        2_000.0,
                        vec![(ACT_FWD, 1_250.0), (ACT_LEFT, 2_000.0)],
                    ),
                ] {
                    if kingdead {
                        break;
                    }
                    if !self.travel(vec![act_move(move_keys, scaled_move_ms(f, raw))], false)? {
                        return Ok(false);
                    }
                    let pause = if move_keys == ACT_BACK { 1_000 } else { 100 };
                    if self.wait_ms(pause) {
                        return Ok(false);
                    }
                    if self.king_dead(width, height)? {
                        kingdead = true;
                        let mut actions = Vec::new();
                        for (keys, ms) in check_moves {
                            actions.push(act_move(keys, scaled_move_ms(f, ms)));
                        }
                        let _ = self.travel(actions, false)?;
                        break;
                    }
                }
                if !kingdead {
                    for _ in 0..2 {
                        if !self.travel(
                            vec![act_move(ACT_BACK_RIGHT, scaled_move_ms(f, 2_000.0))],
                            false,
                        )? {
                            return Ok(false);
                        }
                        if self.king_dead(width, height)? {
                            kingdead = true;
                            let moves = vec![
                                act_move(ACT_FWD_LEFT, scaled_move_ms(f, 2_500.0)),
                                act_move(ACT_LEFT, scaled_move_ms(f, 2_500.0)),
                            ];
                            let _ = self.travel(moves, false)?;
                            break;
                        }
                    }
                }
                if !kingdead {
                    if self.wait_ms(500) || !self.tap(TapKey::Comma, 1, 20)? {
                        return Ok(false);
                    }
                    for _ in 0..300 {
                        if self.king_dead(width, height)? {
                            kingdead = true;
                            if !self.tap(TapKey::Period, 1, 20)? {
                                return Ok(false);
                            }
                            let moves = vec![
                                act_move(ACT_FWD_LEFT, scaled_move_ms(f, 3_500.0)),
                                act_move(ACT_LEFT, scaled_move_ms(f, 2_500.0)),
                            ];
                            let _ = self.travel(moves, false)?;
                            break;
                        }
                        if self.wait_ms(1_000) {
                            return Ok(false);
                        }
                    }
                }
            }
            if kingdead {
                let decision = if self.config.collect.king_beetle_amulet_mode == 1 {
                    1
                } else {
                    3
                };
                if !self.amulet_prompt(decision, "King Beetle")? {
                    self.status("Looting", "King Beetle");
                    self.input.hold_left_button()?;
                    let ok = self.loot_with_tokenlink(13.5, 7, ACT_RIGHT);
                    self.input.release_left_button()?;
                    ok?;
                }
                self.add_boss_kill();
                self.config.collect.last_king_beetle = now_unix();
                self.save_config();
                break;
            }
        }
        Ok(true)
    }

    fn run_stump_snail(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.stump_snail_check
            || now.saturating_sub(self.config.collect.last_stump_snail)
                <= self.config.collect.boss_cooldown(345_600)
        {
            return Ok(false);
        }
        let hive_bees = self.config.hive_bees;
        let snail_time = self.config.collect.snail_time;
        let amulet_mode = self.config.collect.shell_amulet_mode;
        for attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(20_000) as u64;
            self.status("Traveling", "Stump Snail");
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            if wait > 5_000 && self.wait_ms(wait - 5_000) {
                return Ok(false);
            }
            let route = route::kill_goto_field_route(
                FieldKind::Stump,
                self.config.hive_slot,
                self.config.move_method,
            );
            if !self.travel(route, true)? || self.interrupted() {
                return Ok(false);
            }
            self.status("Searching", "Stump Snail");
            let found = self.wait_for_health(20, 150, false)?.is_some();
            if !self.travel(vec![act_walk(ACT_FWD, 1.0)], false)? {
                return Ok(false);
            }
            let mut ss_dead = false;
            if found {
                self.status("Attacking", "Stump Snail");
                if !self.tap(TapKey::One, 1, 20)? || !self.tap(TapKey::PageUp, 2, 20)? {
                    return Ok(false);
                }
                let start = std::time::Instant::now();
                let mut inactive_honey = 0_u32;
                let cycle = vec![
                    act_walk(ACT_RIGHT, 2.5),
                    act_walk(ACT_FWD, 2.5),
                    act_walk(ACT_LEFT, 2.5),
                    act_walk(ACT_BACK, 5.0),
                    act_walk(ACT_LEFT, 2.5),
                    act_walk(ACT_FWD, 2.5),
                    act_walk(ACT_RIGHT, 5.0),
                    act_walk(ACT_BACK, 2.5),
                    act_walk(ACT_LEFT, 2.5),
                    act_walk(ACT_FWD, 5.0),
                    act_walk(ACT_LEFT, 2.5),
                    act_walk(ACT_BACK, 2.5),
                    act_walk(ACT_RIGHT, 2.5),
                ];
                'snail: loop {
                    if self.interrupted() {
                        return Ok(false);
                    }
                    self.input.hold_left_button()?;
                    for tick in 1..=600_u32 {
                        if self.wait_ms(50) {
                            self.input.release_left_button()?;
                            return Ok(false);
                        }
                        let decision = if amulet_mode == 1 { 1 } else { 3 };
                        if self.amulet_prompt(decision, "Shell")? {
                            ss_dead = true;
                            let _ = self.tap(TapKey::PageDown, 2, 20)?;
                            break 'snail;
                        }
                        if tick % 10 == 0 && !self.active_honey()? {
                            inactive_honey += 1;
                            if inactive_honey >= 10 {
                                break 'snail;
                            }
                        }
                        if tick.is_multiple_of(20)
                            && self.config.collect.mondo_interrupt(
                                now_unix(),
                                false,
                                self.config.boost.last_guid,
                            )
                        {
                            break 'snail;
                        }
                    }
                    self.input.release_left_button()?;
                    if let Some(minutes) = snail_time.minutes()
                        && start.elapsed() > Duration::from_secs(minutes * 60)
                    {
                        self.status("Time Limit", "Stump Snail");
                        self.config.collect.last_stump_snail =
                            now_unix() - self.config.collect.boss_cooldown(345_600) + 1_800;
                        self.save_config();
                        break;
                    }
                    if !self.travel(cycle.clone(), false)? {
                        return Ok(false);
                    }
                }
                let _ = self.input.release_left_button();
            } else {
                self.config.collect.last_stump_snail =
                    now_unix() - self.config.collect.boss_cooldown(345_600) + 7_200;
                self.save_config();
                self.status("Missing", "Stump Snail");
            }
            if ss_dead {
                self.add_boss_kill();
                self.status("Looting", "Stump Snail");
                self.config.collect.last_stump_snail = now_unix();
                self.config.collect.input_snail_health = 100.0;
                self.runtime.initial_snail_health = None;
                self.save_config();
                break;
            } else if attempt == 2 {
                self.config.collect.last_stump_snail =
                    now_unix() - self.config.collect.boss_cooldown(345_600) + 1_800;
                self.save_config();
            }
        }
        Ok(true)
    }

    fn run_commando(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.commando_check
            || now.saturating_sub(self.config.collect.last_commando)
                <= self.config.collect.boss_cooldown(1_800)
        {
            return Ok(false);
        }
        let hive_bees = self.config.hive_bees;
        let (width, height) = self.screen_dims()?;
        let slow = self.config.base_speed < 34.0;
        for _attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            self.status("Traveling", "Commando");
            let mut actions = route::hive_to_ramp(self.config.hive_slot);
            actions.extend(route::commando_route(self.config.move_method, slow));
            if !self.travel(actions, true)? || self.interrupted() {
                return Ok(false);
            }
            let mut found_chick = false;
            for _ in 0..5 {
                if self
                    .find_template("ChickFled.png", self.lowright_region(width, height), 50, 2)?
                    .is_some()
                {
                    found_chick = true;
                    break;
                }
                let repeat = route::commando_repeat_route();
                if !self.travel(repeat, false)? {
                    return Ok(false);
                }
            }
            if !found_chick {
                continue;
            }
            self.status("Searching", "Commando Chick");
            if !self.tap(TapKey::I, 4, 20)? {
                return Ok(false);
            }
            if self.wait_for_health(20, 250, false)?.is_none() {
                self.config.collect.last_commando = now_unix();
                self.save_config();
                self.status("Missing", "Commando Chick");
                continue;
            }
            self.status("Attacking", "Commando Chick");
            let start = std::time::Instant::now();
            let mut cc_dead = false;
            let mut strikes = 0_u32;
            let mut tick = 0_u64;
            'chick: loop {
                if self.interrupted() {
                    return Ok(false);
                }
                tick += 1;
                self.click_pointer_at(width as i64 / 2, height as i64 / 2, width, height)?;
                if self.wait_ms(100) {
                    return Ok(false);
                }
                if self
                    .find_template("ChickDead.png", self.lowright_region(width, height), 50, 2)?
                    .is_some()
                {
                    cc_dead = true;
                    break;
                }
                if tick.is_multiple_of(20)
                    && self.config.collect.mondo_interrupt(
                        now_unix(),
                        false,
                        self.config.boost.last_guid,
                    )
                {
                    break;
                }
                if let Some(minutes) = self.config.collect.chick_time.minutes()
                    && start.elapsed() > Duration::from_secs(minutes * 60)
                {
                    self.status("Time Limit", "Commando Chick");
                    self.config.collect.last_commando =
                        now_unix() - self.config.collect.boss_cooldown(1_800) + 1_800;
                    self.save_config();
                    break;
                }
                for inner in 1..=20_u32 {
                    if !self.health_detection(false)?.is_empty() {
                        break;
                    }
                    if inner == 20 {
                        if strikes <= 10 {
                            strikes += 1;
                        } else {
                            cc_dead = true;
                            break 'chick;
                        }
                    }
                    if self
                        .find_template("ChickDead.png", self.lowright_region(width, height), 50, 2)?
                        .is_some()
                    {
                        cc_dead = true;
                        break 'chick;
                    }
                    if self.wait_ms(250) {
                        return Ok(false);
                    }
                }
            }
            if cc_dead {
                self.status("Defeated", "Commando Chick");
                self.add_boss_kill();
                self.config.collect.last_commando = now_unix();
                self.config.collect.input_chick_health = 100.0;
                self.runtime.initial_chick_health = None;
                self.save_config();
                let _ = hive_bees;
                break;
            }
        }
        Ok(true)
    }

    fn run_coco_crab(&mut self) -> Result<bool> {
        let now = now_unix();
        if !self.config.collect.coco_crab_check
            || now.saturating_sub(self.config.collect.last_coco_crab)
                <= self.config.collect.boss_cooldown(129_600)
        {
            return Ok(false);
        }
        let hive_bees = self.config.hive_bees;
        let base_speed = self.config.base_speed;
        let (width, height) = self.screen_dims()?;
        for attempt in 1..=6 {
            if self.interrupted() {
                return Ok(false);
            }
            let wait = (50_u32.saturating_sub(hive_bees) * 1_000).min(20_000) as u64;
            self.status("Traveling", "Coco Crab");
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            if wait > 5_000 && self.wait_ms(wait - 5_000) {
                return Ok(false);
            }
            let route = route::kill_goto_field_route(
                FieldKind::Coconut,
                self.config.hive_slot,
                self.config.move_method,
            );
            if !self.travel(route, true)? || self.interrupted() {
                return Ok(false);
            }
            if !self.tap(TapKey::One, 1, 20)? {
                return Ok(false);
            }
            let approach = vec![
                act_move(ACT_RIGHT, scaled_move_ms(base_speed, 1_400.0)),
                act_move(ACT_BACK, scaled_move_ms(base_speed, 1_000.0)),
            ];
            if !self.travel(approach, false)? {
                return Ok(false);
            }
            self.status("Searching", "Coco Crab");
            let found = self.wait_for_health(20, 250, false)?.is_some();
            if !found {
                self.config.collect.last_coco_crab =
                    now_unix() - self.config.collect.boss_cooldown(129_600) + 7_200;
                self.save_config();
                self.status("Missing", "Coco Crab");
                continue;
            }
            self.status("Attacking", "Coco Crab");
            let crab_start = std::time::Instant::now();
            let mut dead = false;
            let mut inactive_honey = 0_u32;
            'crab: while crab_start.elapsed() <= Duration::from_secs(900) {
                if self.interrupted() {
                    return Ok(false);
                }
                // 24-second left/right crab movement pattern.
                let mut movement = vec![act_walk(ACT_FWD, 4.0), act_wait(500)];
                for cycle in 1..=2_u32 {
                    movement.push(act_walk(ACT_FWD, 1.0));
                    for _ in 1..=14_u32 {
                        movement.push(act_walk(ACT_LEFT, 2.0));
                        movement.push(act_wait(if cycle == 1 { 20 } else { 330 }));
                    }
                    movement.push(act_walk(ACT_BACK, 1.0));
                    for _ in 1..=14_u32 {
                        movement.push(act_walk(ACT_RIGHT, 2.0));
                        movement.push(act_wait(if cycle == 1 { 20 } else { 330 }));
                    }
                }
                movement.push(act_wait(1_000));
                movement.push(act_walk(ACT_BACK, 6.5));
                movement.push(act_wait(5_000));
                if !self.travel(movement, false)? {
                    return Ok(false);
                }
                for tick in 1..=600_u32 {
                    if self.interrupted() {
                        return Ok(false);
                    }
                    self.click_pointer_at(width as i64 / 2, height as i64 / 2, width, height)?;
                    if self
                        .find_template("crab.png", self.lowright_region(width, height), 70, 2)?
                        .is_some()
                    {
                        dead = true;
                        let _ = self.tap(TapKey::PageUp, 2, 20)?;
                        break 'crab;
                    }
                    if tick % 10 == 0 && !self.active_honey()? {
                        inactive_honey += 1;
                        if inactive_honey >= 10 {
                            break 'crab;
                        }
                    }
                    if self.wait_ms(50) {
                        return Ok(false);
                    }
                }
            }
            if crab_start.elapsed() > Duration::from_secs(900) && !dead {
                self.status("Time Limit", "Coco Crab");
                self.config.collect.last_coco_crab =
                    now_unix() - self.config.collect.boss_cooldown(129_600) + 1_800;
                self.save_config();
                return Ok(true);
            }
            if dead {
                self.status("Defeated", "Coco Crab");
                self.add_boss_kill();
                self.status("Looting", "Coco Crab");
                for direction in [
                    ACT_RIGHT, ACT_LEFT, ACT_RIGHT, ACT_LEFT, ACT_RIGHT, ACT_LEFT,
                ] {
                    let loot = route::loot_route(9.0, 4, direction);
                    if !self.travel(loot, false)? {
                        return Ok(false);
                    }
                }
                self.config.collect.last_coco_crab = now_unix();
                self.save_config();
                break;
            } else if attempt == 2 {
                self.config.collect.last_coco_crab =
                    now_unix() - self.config.collect.boss_cooldown(129_600) + 1_800;
                self.save_config();
                self.status("Failed", "Coco Crab");
            }
        }
        Ok(true)
    }

    fn run_dispenser(&mut self, kind: DispenserKind) -> Result<bool> {
        let now = now_unix();
        let collect = self.config.collect.clone();
        let boost = self.config.boost.clone();
        let (name, check, last, cooldown) = match kind {
            DispenserKind::Honey => (
                "Honey Dispenser",
                collect.honey_dis_check,
                collect.last_honey_dis,
                3_600,
            ),
            DispenserKind::Treat => (
                "Treat Dispenser",
                collect.treat_dis_check,
                collect.last_treat_dis,
                3_600,
            ),
            DispenserKind::Blueberry => (
                "Blueberry Dispenser",
                collect.blueberry_dis_check,
                collect.last_blueberry_dis,
                14_400,
            ),
            DispenserKind::Strawberry => (
                "Strawberry Dispenser",
                collect.strawberry_dis_check,
                collect.last_strawberry_dis,
                14_400,
            ),
            DispenserKind::Coconut => (
                "Coconut Dispenser",
                boost.coconut_dis_check
                    && !(boost.booster_checks.check(FieldKind::Coconut)
                        && boost.boost_chaser_check),
                boost.last_coconut_dis,
                14_400,
            ),
            DispenserKind::Glue => return self.run_glue_dis(),
            DispenserKind::RoyalJelly => (
                "Royal Jelly Dispenser",
                collect.royal_jelly_dis_check && self.config.move_method != MoveMethod::Walk,
                collect.last_royal_jelly_dis,
                79_200,
            ),
        };
        if !check || now.saturating_sub(last) <= cooldown {
            return Ok(false);
        }
        let route = match kind {
            DispenserKind::Honey => route::collect_honey_dis_route(self.config.hive_slot),
            DispenserKind::Treat => {
                route::collect_treat_dis_route(self.config.hive_slot, self.config.move_method)
            }
            DispenserKind::Blueberry => {
                route::collect_blueberry_dis_route(self.config.hive_slot, self.config.move_method)
            }
            DispenserKind::Strawberry => {
                route::collect_strawberry_dis_route(self.config.hive_slot, self.config.hive_bees)
            }
            DispenserKind::Coconut => route::coconut_dis_route(self.config.hive_slot),
            DispenserKind::RoyalJelly => {
                route::collect_royal_jelly_dis_route(self.config.hive_slot)
            }
            DispenserKind::Glue => unreachable!(),
        };
        let result = self.run_e_route(name, route, 500)?;
        let Some(collected) = result else {
            return Ok(false);
        };
        if kind == DispenserKind::RoyalJelly && collected && self.wait_ms(10_000) {
            return Ok(false);
        }
        let timestamp = now_unix();
        match kind {
            DispenserKind::Honey => {
                self.config.collect.last_honey_dis = timestamp;
                self.save_config();
            }
            DispenserKind::Treat => {
                self.config.collect.last_treat_dis = timestamp;
                self.save_config();
            }
            DispenserKind::Blueberry => {
                self.config.collect.last_blueberry_dis = timestamp;
                self.save_config();
            }
            DispenserKind::Strawberry => {
                self.config.collect.last_strawberry_dis = timestamp;
                self.save_config();
            }
            DispenserKind::Coconut => {
                self.config.boost.last_coconut_dis = timestamp;
                self.save_config();
            }
            DispenserKind::RoyalJelly => {
                self.config.collect.last_royal_jelly_dis = timestamp;
                self.save_config();
            }
            DispenserKind::Glue => {}
        }
        Ok(true)
    }

    fn scroll_pointer_at(
        &mut self,
        x: i64,
        y: i64,
        width: u32,
        height: u32,
        steps: i32,
    ) -> Result<()> {
        let (px, py) = self.pointer_xy(x, y, width, height);
        self.input.scroll_pointer(px, py, width, height, steps)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_collect_tick(
    input: &mut InputBackend,
    ocr: &mut OcrMonitor,
    ocr_armed: &mut bool,
    config: &mut GatherConfig,
    speed: &SpeedMonitor,
    stop: &AtomicBool,
    idle: &AtomicBool,
    runtime: &mut CollectRuntime,
    boost_interrupt: bool,
) -> Result<CollectTick> {
    if interrupted(stop, idle) {
        return Ok(CollectTick {
            changed: false,
            interrupted: true,
        });
    }

    let account = config.account;
    let mut state = BlenderShrineState::load(account);
    if state.rotate_blender()
        && let Err(error) = state.save(account)
    {
        log_warn!(
            account,
            "could not save Blender/Wind Shrine state: {error:#}"
        );
    }
    let mut changed = false;
    {
        let mut actions = CollectActions {
            input,
            ocr,
            ocr_armed,
            config,
            speed,
            stop,
            idle,
            state: &mut state,
            runtime,
        };

        if let Err(error) = actions.update_night_detection() {
            log_warn!(account, "night detection failed: {error:#}");
        }

        macro_rules! interrupted_tick {
            () => {
                if actions.interrupted() {
                    let _ = actions.input.release_all();
                    return Ok(CollectTick {
                        changed,
                        interrupted: true,
                    });
                }
            };
        }
        macro_rules! task {
            ($expr:expr) => {{
                interrupted_tick!();
                actions.ocr.deactivate();
                actions.input.release_all()?;
                let ran = $expr?;
                if actions.interrupted() {
                    let _ = actions.input.release_all();
                    return Ok(CollectTick {
                        changed,
                        interrupted: true,
                    });
                }
                if ran {
                    changed = true;
                }
                actions.input.release_all()?;
            }};
        }

        let now = now_unix();
        let night_interrupt =
            actions
                .config
                .collect
                .night_interrupt(actions.runtime.check_night, now, now);
        if night_interrupt {
            task!(actions.run_night());
        }

        let now = now_unix();
        let mondo_interrupt = actions.config.collect.mondo_interrupt(
            now,
            boost_interrupt,
            actions.config.boost.last_guid,
        );
        if !night_interrupt && mondo_interrupt {
            task!(actions.run_mondo());
        }

        let now = now_unix();
        let night_interrupt =
            actions
                .config
                .collect
                .night_interrupt(actions.runtime.check_night, now, now);
        let mondo_interrupt = actions.config.collect.mondo_interrupt(
            now,
            boost_interrupt,
            actions.config.boost.last_guid,
        );
        let kill_blocked = night_interrupt
            || mondo_interrupt
            || boost_interrupt
            || actions.config.collect.beesmas_interrupt(now)
            || actions.config.collect.memory_match_interrupt(now);
        if !kill_blocked {
            task!(actions.run_bugrun());
        }

        let now = now_unix();
        let night_interrupt =
            actions
                .config
                .collect
                .night_interrupt(actions.runtime.check_night, now, now);
        let mondo_interrupt = actions.config.collect.mondo_interrupt(
            now,
            boost_interrupt,
            actions.config.boost.last_guid,
        );
        let collect_blocked = night_interrupt || mondo_interrupt || boost_interrupt;

        if !collect_blocked {
            task!(actions.run_clock());

            // Blender is part of Natro's nm_Collect after the Clock.
            if actions.state.blender_due(now_unix()) {
                interrupted_tick!();
                actions.ocr.deactivate();
                actions.input.release_all()?;
                let finished = actions.run_blender()?;
                actions.input.release_all()?;
                changed = true;
                if !finished {
                    return Ok(CollectTick {
                        changed,
                        interrupted: true,
                    });
                }
            }

            task!(actions.run_ant());
            task!(actions.run_robo_pass());

            for kind in [
                DispenserKind::Honey,
                DispenserKind::Treat,
                DispenserKind::Blueberry,
                DispenserKind::Strawberry,
                DispenserKind::Coconut,
                DispenserKind::Glue,
                DispenserKind::RoyalJelly,
            ] {
                task!(actions.run_dispenser(kind));
            }

            if actions.config.collect.beesmas_active {
                task!(actions.run_wreath());
                task!(
                    actions
                        .run_stockings(false)
                        .map(|value| value.unwrap_or(false))
                );
                task!(actions.run_feast());
                task!(actions.run_gingerbread());
                task!(actions.run_snow_machine());
                task!(actions.run_candles());
                task!(actions.run_samovar());
                task!(actions.run_lid_art());
                task!(actions.run_gummy_beacon());
                task!(actions.run_rbp_delevel());
                task!(actions.run_memory_match(MemoryMatchGame::Winter));
            }

            task!(actions.run_memory_match(MemoryMatchGame::Normal));
            task!(actions.run_memory_match(MemoryMatchGame::Mega));
            task!(actions.run_memory_match(MemoryMatchGame::Extreme));
            task!(actions.run_honeystorm(false));
            task!(actions.run_honey_lb());

            let now = now_unix();
            if actions.config.boost.sticker_printer_check
                && now.saturating_sub(actions.config.boost.last_sticker_printer) > 3_600
            {
                interrupted_tick!();
                actions.ocr.deactivate();
                actions.input.release_all()?;
                let finished = actions.run_sticker_printer()?;
                actions.input.release_all()?;
                changed = true;
                if !finished {
                    return Ok(CollectTick {
                        changed,
                        interrupted: true,
                    });
                }
            }
        }

        let now = now_unix();
        let night_interrupt =
            actions
                .config
                .collect
                .night_interrupt(actions.runtime.check_night, now, now);
        let mondo_interrupt = actions.config.collect.mondo_interrupt(
            now,
            boost_interrupt,
            actions.config.boost.last_guid,
        );
        if !night_interrupt && !mondo_interrupt {
            let now = now_unix();
            if actions.config.boost.sticker_stack_check
                && now.saturating_sub(actions.config.boost.last_sticker_stack)
                    > i64::from(actions.config.boost.sticker_stack_timer)
            {
                interrupted_tick!();
                actions.ocr.deactivate();
                actions.input.release_all()?;
                let finished = actions.run_sticker_stack()?;
                actions.input.release_all()?;
                changed = true;
                if !finished {
                    return Ok(CollectTick {
                        changed,
                        interrupted: true,
                    });
                }
            }

            if actions.state.rotate_shrine()
                && let Err(error) = actions.state.save(actions.config.account)
            {
                log_warn!(
                    actions.config.account,
                    "could not save Blender/Wind Shrine state: {error:#}"
                );
            }
            if actions.state.shrine_due(now_unix()) {
                interrupted_tick!();
                actions.ocr.deactivate();
                actions.input.release_all()?;
                let finished = actions.run_shrine()?;
                actions.input.release_all()?;
                changed = true;
                if !finished {
                    return Ok(CollectTick {
                        changed,
                        interrupted: true,
                    });
                }
            }
        }
    }
    Ok(CollectTick {
        changed,
        interrupted: false,
    })
}

#[cfg(test)]
mod tests {
    use super::health_detection_in_ppm;
    use crate::core::ocr::parse_ppm;

    fn ppm_with_bar(
        width: usize,
        height: usize,
        x0: usize,
        y0: usize,
        health: usize,
        damage: usize,
    ) -> Vec<u8> {
        let mut image = format!("P6\n{width} {height}\n255\n").into_bytes();
        let data = image.len();
        image.extend(std::iter::repeat_n(0_u8, width * height * 3));
        let health_rgb = [0x1f, 0xe7, 0x44];
        let damage_rgb = [0x6b, 0x13, 0x1a];
        for dy in 0..4 {
            for dx in 0..health {
                let pixel = data + ((y0 + dy) * width + x0 + dx) * 3;
                image[pixel..pixel + 3].copy_from_slice(&health_rgb);
            }
            for dx in 0..damage {
                let pixel = data + ((y0 + dy) * width + x0 + health + dx) * 3;
                image[pixel..pixel + 3].copy_from_slice(&damage_rgb);
            }
        }
        image
    }

    #[test]
    fn health_detection_reads_natro_bar_colors() {
        let image = ppm_with_bar(160, 60, 10, 10, 40, 20);
        let ppm = parse_ppm(&image).unwrap();
        let bars = health_detection_in_ppm(&ppm, false);
        assert_eq!(bars.len(), 1);
        assert!((bars[0] - 67.8).abs() < 2.0, "{}", bars[0]);
        // Right-half search ignores the left-side bar.
        assert!(health_detection_in_ppm(&ppm, true).is_empty());
        // An empty screen has no health bars.
        let mut empty = b"P6\n20 10\n255\n".to_vec();
        empty.extend(std::iter::repeat_n(0_u8, 20 * 10 * 3));
        let empty_ppm = parse_ppm(&empty).unwrap();
        assert!(health_detection_in_ppm(&empty_ppm, false).is_empty());
    }
}
