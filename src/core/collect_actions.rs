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
    config::GatherConfig,
    gather::{
        OcrMonitor, RESPAWN_KEY_GAP, RESPAWN_KEY_HOLD, RESPAWN_WAIT, execute_actions,
        wait_interrupted, zoom_out_camera,
    },
    ocr::{self, Ppm, SearchRegion},
    route::{self, TravelAction},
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

fn region(x: i64, y: i64, width: usize, height: usize) -> SearchRegion {
    SearchRegion {
        x: x.max(0) as usize,
        y: y.max(0) as usize,
        width,
        height,
    }
}

pub(crate) struct CollectTick {
    /// The helper left the field (or spent time resetting/traveling), so the
    /// gather loop must respawn/travel back to the field.
    pub changed: bool,
    pub interrupted: bool,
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

    fn run_coconut_dis(&mut self) -> Result<bool> {
        for _attempt in 1..=2 {
            if self.interrupted() {
                return Ok(false);
            }
            if !self.reset_to_hive()? {
                return Ok(false);
            }
            let actions = route::coconut_dis_route(self.config.hive_slot);
            if !self.travel(actions, true)? || self.interrupted() {
                return Ok(false);
            }
            if self.e_button_visible()? {
                if !self.press_e()? || self.wait_ms(500) {
                    return Ok(false);
                }
                log_info!(self.config.account, "Collected Coconut Dispenser");
                break;
            }
        }
        self.config.boost.last_coconut_dis = now_unix();
        self.save_config();
        Ok(true)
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
    boost_interrupt: bool,
) -> Result<CollectTick> {
    if interrupted(stop, idle) {
        return Ok(CollectTick {
            changed: false,
            interrupted: true,
        });
    }

    let mut state = BlenderShrineState::load(config.account);
    if state.rotate_blender()
        && let Err(error) = state.save(config.account)
    {
        log_warn!(
            config.account,
            "could not save Blender/Wind Shrine state: {error:#}"
        );
    }
    let mut changed = false;

    if !boost_interrupt && state.blender_due(now_unix()) {
        ocr.deactivate();
        input.release_all()?;
        let mut actions = CollectActions {
            input,
            ocr,
            ocr_armed,
            config,
            speed,
            stop,
            idle,
            state: &mut state,
        };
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

    if interrupted(stop, idle) {
        return Ok(CollectTick {
            changed,
            interrupted: true,
        });
    }

    let now = now_unix();
    let coconut_due = !boost_interrupt
        && config.boost.coconut_dis_check
        && now.saturating_sub(config.boost.last_coconut_dis) > 14_400
        && !(config.boost.booster_checks.check(route::FieldKind::Coconut)
            && config.boost.boost_chaser_check);
    if coconut_due {
        ocr.deactivate();
        input.release_all()?;
        let mut actions = CollectActions {
            input,
            ocr,
            ocr_armed,
            config,
            speed,
            stop,
            idle,
            state: &mut state,
        };
        let finished = actions.run_coconut_dis()?;
        actions.input.release_all()?;
        changed = true;
        if !finished {
            return Ok(CollectTick {
                changed,
                interrupted: true,
            });
        }
    }

    if interrupted(stop, idle) {
        return Ok(CollectTick {
            changed,
            interrupted: true,
        });
    }

    let now = now_unix();
    if !boost_interrupt
        && config.boost.sticker_printer_check
        && now.saturating_sub(config.boost.last_sticker_printer) > 3_600
    {
        ocr.deactivate();
        input.release_all()?;
        let mut actions = CollectActions {
            input,
            ocr,
            ocr_armed,
            config,
            speed,
            stop,
            idle,
            state: &mut state,
        };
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

    if interrupted(stop, idle) {
        return Ok(CollectTick {
            changed,
            interrupted: true,
        });
    }

    let now = now_unix();
    if config.boost.sticker_stack_check
        && now.saturating_sub(config.boost.last_sticker_stack)
            > i64::from(config.boost.sticker_stack_timer)
    {
        ocr.deactivate();
        input.release_all()?;
        let mut actions = CollectActions {
            input,
            ocr,
            ocr_armed,
            config,
            speed,
            stop,
            idle,
            state: &mut state,
        };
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

    if interrupted(stop, idle) {
        return Ok(CollectTick {
            changed,
            interrupted: true,
        });
    }

    if state.rotate_shrine()
        && let Err(error) = state.save(config.account)
    {
        log_warn!(
            config.account,
            "could not save Blender/Wind Shrine state: {error:#}"
        );
    }
    if state.shrine_due(now_unix()) {
        ocr.deactivate();
        input.release_all()?;
        let mut actions = CollectActions {
            input,
            ocr,
            ocr_armed,
            config,
            speed,
            stop,
            idle,
            state: &mut state,
        };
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

    Ok(CollectTick {
        changed,
        interrupted: false,
    })
}
