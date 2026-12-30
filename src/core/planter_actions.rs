//! Runtime execution of Natro Macro's planter workflows.
//!
//! Screen/pointer operations mirror `ba_planter`, `ba_placePlanter`,
//! `ba_harvestPlanter`, `mp_Planter`, `mp_PlantPlanter`,
//! `mp_HarvestPlanter`, `mp_UseGlitter`, `nm_InventorySearch`,
//! `nm_OpenMenu`, `nm_searchForE` and `nm_PlanterTimeUpdate`.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::Result;

use super::{
    buffs::SpeedMonitor,
    config::GatherConfig,
    gather::{
        OcrMonitor, RESPAWN_KEY_GAP, RESPAWN_KEY_HOLD, RESPAWN_WAIT, ROTATE_KEY_GAP,
        execute_actions, wait_interrupted, zoom_out_camera,
    },
    navigate::MovementKey,
    ocr::{self, Ppm, SearchRegion},
    planters::{
        AutoFull, Nectar, PlanterKind, PlanterMode, PlanterState, calculate_harvest,
        manual_max_cycle, planter_stats,
    },
    route::{self, FieldKind, TravelAction},
    wayland::{InputBackend, TapKey},
};
use crate::{log_info, log_warn};

const NO_PLANTER_TIME: i64 = 2_147_483_647;

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn interrupted(stop: &AtomicBool, idle: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuTab {
    ItemMenu,
    QuestLog,
    BeeMenu,
    BadgeList,
    SettingsMenu,
    ShopMenu,
}

impl MenuTab {
    const ALL: [Self; 6] = [
        Self::ItemMenu,
        Self::QuestLog,
        Self::BeeMenu,
        Self::BadgeList,
        Self::SettingsMenu,
        Self::ShopMenu,
    ];

    fn image_name(self) -> &'static str {
        match self {
            Self::ItemMenu => "itemmenu.png",
            Self::QuestLog => "questlog.png",
            Self::BeeMenu => "beemenu.png",
            Self::BadgeList => "badgelist.png",
            Self::SettingsMenu => "settingsmenu.png",
            Self::ShopMenu => "shopmenu.png",
        }
    }

    fn x(self) -> u32 {
        match self {
            Self::ItemMenu => 30,
            Self::QuestLog => 85,
            Self::BeeMenu => 140,
            Self::BadgeList => 195,
            Self::SettingsMenu => 250,
            Self::ShopMenu => 305,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrollDir {
    Down,
    Up,
}

#[derive(Clone, Copy, Debug)]
struct InventoryPos {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// Natro uses a tolerance of 2, but the mocktail/Wayland render shifts UI
/// colors by a few levels (up to ~14 during screen flashes), so the strict
/// menu/item/dialog templates need more headroom.
const UI_TOLERANCE: u8 = 15;

/// Natro `nm_InventorySearch`/`ba_placePlanter` drag the item row at
/// template_y + 190 while the capture region starts at y = 150.
const INVENTORY_ITEM_DY: usize = 40;

fn inventory_item_y(template_y: usize) -> u32 {
    template_y.saturating_add(INVENTORY_ITEM_DY) as u32
}

fn planter_inventory_name(planter: PlanterKind) -> String {
    match planter {
        PlanterKind::PlanterOfPlenty => "Planter of Plenty".to_owned(),
        _ => format!("{} Planter", planter.label()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaceOutcome {
    Placed,
    AlreadyPlanter,
    MaxPlanters,
    NotInField,
    Missing,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HarvestResult {
    Done,
    Failed,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AutoPlaceLoop {
    Placed,
    Stop,
    Failed,
    Interrupted,
}

pub(crate) struct PlanterTick {
    pub changed: bool,
    pub interrupted: bool,
}

struct PlanterActions<'a> {
    input: &'a mut InputBackend,
    ocr: &'a mut OcrMonitor,
    ocr_armed: &'a mut bool,
    config: &'a mut GatherConfig,
    speed: &'a SpeedMonitor,
    stop: &'a AtomicBool,
    idle: &'a AtomicBool,
    state: &'a mut PlanterState,
    changed: bool,
    menu_used: bool,
}

impl<'a> PlanterActions<'a> {
    fn interrupted(&self) -> bool {
        interrupted(self.stop, self.idle)
    }

    fn status(&self, state: &str, objective: &str) {
        super::status::record_status(
            self.config.account,
            &self.config.display,
            &self.config.status,
            state,
            objective,
        );
    }

    fn wait_ms(&self, millis: u64) -> bool {
        let stop = self.stop;
        let idle = self.idle;
        wait_interrupted(Duration::from_millis(millis), &|| interrupted(stop, idle))
    }

    fn mark_changed(&mut self) {
        self.changed = true;
        self.save_state();
    }

    fn save_state(&mut self) {
        if let Err(error) = self.state.save(self.config.account) {
            log_warn!(
                self.config.account,
                "could not save planter state: {error:#}"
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

    fn move_pointer(&mut self, x: u32, y: u32, width: u32, height: u32) -> Result<()> {
        self.input.move_pointer(x, y, width, height)
    }

    fn click_pointer(&mut self, x: u32, y: u32, width: u32, height: u32) -> Result<()> {
        self.input.click_pointer(x, y, width, height)
    }

    fn rotate(&mut self, key: TapKey, times: u8) -> Result<bool> {
        let stop = self.stop;
        let idle = self.idle;
        let is_interrupted = || interrupted(stop, idle);
        for _ in 0..times {
            if !self
                .input
                .tap_key(key, Duration::from_millis(20), is_interrupted)?
            {
                return Ok(false);
            }
            if wait_interrupted(ROTATE_KEY_GAP, &is_interrupted) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn e_button_visible(&self) -> bool {
        self.with_screen(|ppm, width, height| {
            Ok(ocr::find_template_in_ppm(
                ppm,
                "e_button.png",
                SearchRegion::full(width, height),
                10,
                1,
            )?
            .is_some())
        })
        .unwrap_or(false)
    }

    fn prompt_e_visible(&self) -> Result<bool> {
        self.with_screen(|ppm, width, height| {
            let region = SearchRegion {
                x: width.saturating_sub(width / 2 + 200),
                y: 36.min(height),
                width: 200.min(width),
                height: 120.min(height),
            };
            Ok(
                ocr::find_template_in_ppm(ppm, "e_button_prompt.png", region, UI_TOLERANCE, 1)?
                    .is_some(),
            )
        })
    }

    fn yes_dialog_pos(&self) -> Result<Option<(u32, u32, u32, u32)>> {
        self.with_screen(|ppm, width, height| {
            let region = SearchRegion {
                x: (width / 2).saturating_sub(250),
                y: (height / 2).saturating_sub(52),
                width: 500.min(width),
                height: 150.min(height),
            };
            Ok(
                ocr::find_template_in_ppm(ppm, "yes.png", region, UI_TOLERANCE, 2)?
                    .map(|(x, y)| (x as u32, y as u32, width as u32, height as u32)),
            )
        })
    }

    fn dialog_button_pos(
        &self,
        template: &str,
        direction: u8,
    ) -> Result<Option<(u32, u32, u32, u32)>> {
        self.with_screen(|ppm, width, height| {
            let region = SearchRegion {
                x: (width / 2).saturating_sub(250),
                y: (height / 2).saturating_sub(52),
                width: 500.min(width),
                height: 150.min(height),
            };
            Ok(
                ocr::find_template_in_ppm(ppm, template, region, UI_TOLERANCE, direction)?
                    .map(|(x, y)| (x as u32, y as u32, width as u32, height as u32)),
            )
        })
    }

    fn click_confirm_no(&mut self) -> Result<bool> {
        for _ in 0..3 {
            if let Some((x, y, width, height)) = self.dialog_button_pos("no.png", 2)? {
                self.move_pointer(x, y, width, height)?;
                if self.wait_ms(150) {
                    return Ok(false);
                }
                self.click_pointer(x, y, width, height)?;
                if self.wait_ms(100) {
                    return Ok(false);
                }
                self.move_pointer(
                    350.min(width.saturating_sub(1)),
                    100.min(height.saturating_sub(1)),
                    width,
                    height,
                )?;
                return Ok(true);
            }
            if self.wait_ms(50) {
                return Ok(false);
            }
        }
        Ok(false)
    }

    fn click_confirm_yes(&mut self) -> Result<bool> {
        for _ in 0..3 {
            if let Some((x, y, width, height)) = self.yes_dialog_pos()? {
                self.move_pointer(x, y, width, height)?;
                if self.wait_ms(150) {
                    return Ok(false);
                }
                self.click_pointer(x, y, width, height)?;
                if self.wait_ms(100) {
                    return Ok(false);
                }
                self.move_pointer(
                    350.min(width.saturating_sub(1)),
                    100.min(height.saturating_sub(1)),
                    width,
                    height,
                )?;
                return Ok(true);
            }
            if self.wait_ms(50) {
                return Ok(false);
            }
        }
        Ok(false)
    }

    fn travel_to_planter(
        &mut self,
        field: FieldKind,
        extra_wait: Option<Duration>,
    ) -> Result<bool> {
        self.input.release_all()?;
        let stop = self.stop;
        let idle = self.idle;
        let is_interrupted = || interrupted(stop, idle);
        if is_interrupted() {
            return Ok(false);
        }
        // Any planter trip leaves the character away from the gather field,
        // even if the screen interaction later fails or is cancelled.
        self.changed = true;
        let wait = extra_wait.unwrap_or(RESPAWN_WAIT).max(RESPAWN_WAIT);
        for (key, after) in [
            (TapKey::Escape, RESPAWN_KEY_GAP),
            (TapKey::R, RESPAWN_KEY_GAP),
            (TapKey::Enter, wait),
        ] {
            if !self.input.tap_key(key, RESPAWN_KEY_HOLD, is_interrupted)? {
                return Ok(false);
            }
            if wait_interrupted(after, &is_interrupted) {
                return Ok(false);
            }
        }
        if !zoom_out_camera(self.input, 5, &is_interrupted)? {
            return Ok(false);
        }
        let actions = route::hive_to_planter(
            field,
            self.config.hive_slot,
            self.config.move_method,
            self.config.hive_bees,
        );
        if !execute_actions(
            self.input,
            self.ocr,
            self.ocr_armed,
            self.config,
            self.speed,
            actions,
            None,
            &is_interrupted,
        )? {
            return Ok(false);
        }
        if self.wait_ms(100) {
            return Ok(false);
        }
        Ok(true)
    }

    fn menu_tab_visible(&self, tab: MenuTab) -> Result<bool> {
        self.with_screen(|ppm, width, height| {
            let region = SearchRegion {
                x: 0,
                y: 72.min(height),
                width: 350.min(width),
                height: 80.min(height.saturating_sub(72)),
            };
            Ok(
                ocr::find_template_in_ppm(ppm, tab.image_name(), region, UI_TOLERANCE, 1)?
                    .is_some(),
            )
        })
    }

    fn open_menu(&mut self, target: Option<MenuTab>) -> Result<bool> {
        let (width, height) = self.screen_dims()?;
        let neutral_x = 350.min(width.saturating_sub(1));
        let neutral_y = 100.min(height.saturating_sub(1));
        let click_y = 120.min(height.saturating_sub(1));
        if let Some(tab) = target {
            if self.menu_tab_visible(tab)? {
                return Ok(true);
            }
            for other in MenuTab::ALL {
                if other != tab && self.menu_tab_visible(other)? {
                    self.click_pointer(other.x().min(width - 1), click_y, width, height)?;
                    self.click_pointer(neutral_x, neutral_y, width, height)?;
                    if self.wait_ms(500) {
                        return Ok(false);
                    }
                    break;
                }
            }
            for _ in 0..10 {
                if self.interrupted() {
                    return Ok(false);
                }
                if self.menu_tab_visible(tab)? {
                    return Ok(true);
                }
                self.click_pointer(tab.x().min(width - 1), click_y, width, height)?;
                self.click_pointer(neutral_x, neutral_y, width, height)?;
                if self.wait_ms(500) {
                    return Ok(false);
                }
            }
            return self.menu_tab_visible(tab);
        }
        for tab in MenuTab::ALL {
            for _ in 0..10 {
                if self.interrupted() {
                    self.click_pointer(neutral_x, neutral_y, width, height)?;
                    return Ok(false);
                }
                if !self.menu_tab_visible(tab)? {
                    break;
                }
                self.click_pointer(tab.x().min(width - 1), click_y, width, height)?;
                self.click_pointer(neutral_x, neutral_y, width, height)?;
                if self.wait_ms(500) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn item_strip_visible(&self, y: usize, height: usize) -> Result<Option<(usize, usize)>> {
        self.with_screen(|ppm, width, _| {
            let region = SearchRegion {
                x: 0,
                y: y.min(ppm.height),
                width: 9.min(width),
                height: height.min(ppm.height.saturating_sub(y)),
            };
            ocr::find_template_in_ppm(ppm, "item.png", region, UI_TOLERANCE, 1)
        })
    }

    fn inventory_search(
        &mut self,
        item_name: &str,
        direction: ScrollDir,
        prescroll: u32,
        prescroll_dir: Option<ScrollDir>,
        scroll_to_end: bool,
        max: u32,
    ) -> Result<Option<InventoryPos>> {
        if !self.open_menu(Some(MenuTab::ItemMenu))? {
            return Ok(None);
        }
        self.menu_used = true;
        let mut panel_height = 0_usize;
        for _ in 0..40 {
            if self.interrupted() {
                return Ok(None);
            }
            let found = self.with_screen(|ppm, width, height| {
                let y = 150.min(height);
                let region = SearchRegion {
                    x: 0,
                    y,
                    width: 9.min(width),
                    height: height.saturating_sub(y),
                };
                Ok(
                    ocr::find_template_in_ppm(ppm, "item.png", region, UI_TOLERANCE, 2)?
                        .map(|(_, y)| y),
                )
            })?;
            if let Some(y) = found {
                panel_height = y.saturating_sub(150 + 60);
                break;
            }
            if self.wait_ms(50) {
                return Ok(None);
            }
        }
        if panel_height == 0 {
            return Ok(None);
        }

        for attempt in 1..=max {
            if self.interrupted() {
                return Ok(None);
            }
            let mut ready = false;
            for _ in 0..40 {
                if self.item_strip_visible(150, panel_height)?.is_some() {
                    ready = true;
                    break;
                }
                if self.wait_ms(50) {
                    return Ok(None);
                }
            }
            if !ready {
                return Ok(None);
            }
            let found = self.with_screen(|ppm, width, height| {
                let region = SearchRegion {
                    x: 0,
                    y: 150.min(height),
                    width: 306.min(width),
                    height: panel_height.min(height.saturating_sub(150.min(height))),
                };
                Ok(
                    ocr::find_text_line_in_ppm(ppm, region, item_name)?.map(|(_, y)| {
                        InventoryPos {
                            x: 30,
                            y: inventory_item_y(y),
                            width: width as u32,
                            height: height as u32,
                        }
                    }),
                )
            })?;
            if let Some(position) = found {
                return Ok(Some(position));
            }

            let wheel_dir = if attempt <= prescroll {
                prescroll_dir.unwrap_or(direction)
            } else {
                direction
            };
            if attempt == prescroll + 1 {
                if scroll_to_end {
                    let dir = match direction {
                        ScrollDir::Down => ScrollDir::Up,
                        ScrollDir::Up => ScrollDir::Down,
                    };
                    for _ in 0..100 {
                        self.scroll_once(dir)?;
                        if self.wait_ms(50) {
                            return Ok(None);
                        }
                    }
                }
            } else {
                self.scroll_once(wheel_dir)?;
                if self.wait_ms(50) {
                    return Ok(None);
                }
            }
            if self.wait_ms(500) {
                return Ok(None);
            }
        }
        Ok(None)
    }

    fn scroll_once(&mut self, direction: ScrollDir) -> Result<()> {
        let (width, height) = self.screen_dims()?;
        // The current BSS inventory header (title + buttons) reaches past
        // y=200, so scroll over the middle of the item list instead.
        let x = 150.min(width.saturating_sub(1));
        let y = (height / 2).min(height.saturating_sub(1));
        let steps = match direction {
            ScrollDir::Down => 1,
            ScrollDir::Up => -1,
        };
        self.input.scroll_pointer(x, y, width, height, steps)
    }

    fn wait_for_item_strip(&mut self) -> Result<bool> {
        for _ in 0..40 {
            if self.item_strip_visible(150, usize::MAX)?.is_some() {
                return Ok(true);
            }
            if self.wait_ms(50) {
                return Ok(false);
            }
        }
        Ok(false)
    }

    fn place_planter(
        &mut self,
        field: FieldKind,
        planter: PlanterKind,
        _slot_index: usize,
        at_field: bool,
        auto_mode: bool,
        lost: &mut Vec<PlanterKind>,
    ) -> Result<PlaceOutcome> {
        if !at_field && !self.travel_to_planter(field, None)? {
            return Ok(PlaceOutcome::Interrupted);
        }
        let inventory_name = planter_inventory_name(planter);
        let Some(position) =
            self.inventory_search(&inventory_name, ScrollDir::Up, 4, None, true, 70)?
        else {
            if self.interrupted() {
                return Ok(PlaceOutcome::Interrupted);
            }
            log_warn!(
                self.config.account,
                "Missing planter in inventory: {}",
                planter.as_str()
            );
            lost.push(planter);
            return Ok(PlaceOutcome::Missing);
        };
        self.move_pointer(position.x, position.y, position.width, position.height)?;
        if self.wait_ms(100) {
            return Ok(PlaceOutcome::Interrupted);
        }

        let mut first = true;
        for _ in 0..10 {
            if self.interrupted() {
                return Ok(PlaceOutcome::Interrupted);
            }
            if first {
                first = false;
                if !self.wait_for_item_strip()? {
                    if self.interrupted() {
                        return Ok(PlaceOutcome::Interrupted);
                    }
                    log_warn!(
                        self.config.account,
                        "Missing planter while dragging: {}",
                        planter.as_str()
                    );
                    lost.push(planter);
                    return Ok(PlaceOutcome::Missing);
                }
            }
            let (found, yes_visible, width, height) = self.with_screen(|ppm, width, height| {
                let y = 150.min(height);
                let region_height = height.saturating_sub(y);
                let pos = ocr::find_text_line_in_ppm(
                    ppm,
                    SearchRegion {
                        x: 0,
                        y,
                        width: 306.min(width / 2),
                        height: region_height,
                    },
                    &inventory_name,
                )?;
                let yes_region = SearchRegion {
                    x: (width / 2).saturating_sub(250),
                    y,
                    width: 250.min(width / 2),
                    height: region_height,
                };
                let yes = ocr::find_template_in_ppm(ppm, "yes.png", yes_region, UI_TOLERANCE, 2)?
                    .is_some();
                Ok((pos, yes, width as u32, height as u32))
            })?;
            if yes_visible {
                break;
            }
            let Some((_, planter_y)) = found else {
                break;
            };
            self.input.drag_left(
                30.min(width - 1),
                inventory_item_y(planter_y),
                width / 2,
                height / 2,
                width,
                height,
            )?;
            if self.wait_ms(200) {
                return Ok(PlaceOutcome::Interrupted);
            }
        }

        let mut confirmed = false;
        for attempt in 1..=50 {
            for _ in 0..3 {
                if let Some((x, y, width, height)) = self.yes_dialog_pos()? {
                    self.move_pointer(x, y, width, height)?;
                    if self.wait_ms(150) {
                        return Ok(PlaceOutcome::Interrupted);
                    }
                    self.click_pointer(x, y, width, height)?;
                    if self.wait_ms(100) {
                        return Ok(PlaceOutcome::Interrupted);
                    }
                    self.move_pointer(
                        350.min(width.saturating_sub(1)),
                        100.min(height.saturating_sub(1)),
                        width,
                        height,
                    )?;
                    confirmed = true;
                    break;
                }
                if self.wait_ms(50) {
                    return Ok(PlaceOutcome::Interrupted);
                }
            }
            if confirmed {
                break;
            }
            if attempt == 50 {
                log_warn!(
                    self.config.account,
                    "Missing planter while confirming: {}",
                    planter.as_str()
                );
                lost.push(planter);
                return Ok(PlaceOutcome::Missing);
            }
            if self.wait_ms(100) {
                return Ok(PlaceOutcome::Interrupted);
            }
        }

        for _ in 0..10 {
            if self.wait_ms(100) {
                return Ok(PlaceOutcome::Interrupted);
            }
            let (three, already, standing) = self.with_screen(|ppm, width, height| {
                let region = SearchRegion {
                    x: width / 2,
                    y: height / 2,
                    width: width - width / 2,
                    height: height - height / 2,
                };
                Ok((
                    ocr::find_template_in_ppm(ppm, "3Planters.png", region, 30, 1)?.is_some(),
                    ocr::find_template_in_ppm(ppm, "planteralready.png", region, 30, 1)?.is_some(),
                    ocr::find_template_in_ppm(ppm, "standing.png", region, 30, 1)?.is_some(),
                ))
            })?;
            if three {
                if auto_mode {
                    self.reduce_max_allowed();
                }
                log_warn!(self.config.account, "3 Planters already placed!");
                if self.wait_ms(500) {
                    return Ok(PlaceOutcome::Interrupted);
                }
                return Ok(PlaceOutcome::MaxPlanters);
            }
            if already {
                return Ok(PlaceOutcome::AlreadyPlanter);
            }
            if standing {
                return Ok(PlaceOutcome::NotInField);
            }
        }
        Ok(PlaceOutcome::Placed)
    }

    fn reduce_max_allowed(&mut self) {
        let new_max = self.config.planter.max_allowed_planters.saturating_sub(1);
        self.config.planter.max_allowed_planters = new_max;
        log_warn!(
            self.config.account,
            "Failed to place planter; MaxAllowedPlanters reduced to {new_max}"
        );
        if let Some(mut settings) = GatherConfig::load_settings(self.config.account) {
            settings.planter.max_allowed_planters = new_max;
            if let Err(error) = settings.save_settings(self.config.account) {
                log_warn!(
                    self.config.account,
                    "could not save reduced MaxAllowedPlanters: {error:#}"
                );
            }
        }
    }

    fn save_placed_planter(
        &mut self,
        field: FieldKind,
        planter: PlanterKind,
        slot_index: usize,
        nectar: Nectar,
    ) -> Result<()> {
        let now = now_unix();
        let current_percent =
            ocr::nectar_percent(&self.config.display, nectar.rgb()).unwrap_or(0.0);
        let Some(estimate) = calculate_harvest(
            &self.config.planter,
            self.state,
            field,
            planter,
            nectar,
            current_percent,
            now,
        ) else {
            return Ok(());
        };
        {
            let slot = &mut self.state.slots[slot_index];
            slot.name = Some(planter);
            slot.field = Some(field);
            slot.nectar = Some(nectar);
            slot.harvest_time = estimate.harvest_time;
            slot.est_percent = estimate.est_percent;
            slot.glitter = 0;
            slot.glitter_c = 0;
            slot.harvest_full = None;
            slot.harvest_now = false;
            slot.hold = false;
            slot.smoking = false;
        }
        self.state.set_last_field(nectar, field);
        if !self.config.planter.harvest_full_grown {
            let new_time = estimate.harvest_time;
            for (index, slot) in self.state.slots.iter_mut().enumerate() {
                if index != slot_index
                    && slot.harvest_time > new_time
                    && slot.harvest_time < new_time + 600
                {
                    slot.harvest_time = new_time;
                }
            }
        }
        self.mark_changed();
        log_info!(
            self.config.account,
            "placed {} in {} for {} (harvest in {}s, est {}%)",
            planter.label(),
            field.label(),
            nectar.as_str(),
            estimate.harvest_interval_secs,
            estimate.est_percent
        );
        self.status(
            "Placing",
            &format!("{} ({})", planter.label(), field.label()),
        );
        Ok(())
    }

    fn auto_place_loop(
        &mut self,
        nectar: Nectar,
        slot_index: usize,
        mut next_field: Option<FieldKind>,
        mut next_planter: Option<PlanterKind>,
    ) -> Result<AutoPlaceLoop> {
        let mut lost = Vec::new();
        let mut at_field = false;
        for _attempt in 1..=10 {
            if self.interrupted() {
                return Ok(AutoPlaceLoop::Interrupted);
            }
            let (Some(field), Some(planter)) = (next_field, next_planter) else {
                return Ok(AutoPlaceLoop::Failed);
            };
            match self.place_planter(field, planter, slot_index, at_field, true, &mut lost)? {
                PlaceOutcome::Placed => {
                    self.save_placed_planter(field, planter, slot_index, nectar)?;
                    return Ok(AutoPlaceLoop::Placed);
                }
                PlaceOutcome::AlreadyPlanter => {
                    let (_, next) = self.config.planter.next_field_for_nectar(
                        nectar,
                        self.state.last_field(nectar),
                        &self.state.occupied_fields(),
                    );
                    if let Some(field) = next {
                        self.state.set_last_field(nectar, field);
                        self.mark_changed();
                        next_field = Some(field);
                        next_planter = self.config.planter.next_planter(
                            field,
                            &self.state.used_planters(),
                            &[],
                        );
                    } else {
                        next_field = None;
                        next_planter = None;
                    }
                    lost.clear();
                    at_field = false;
                }
                PlaceOutcome::MaxPlanters => {
                    self.open_menu(None)?;
                    return Ok(AutoPlaceLoop::Stop);
                }
                PlaceOutcome::NotInField => {
                    at_field = false;
                }
                PlaceOutcome::Missing => {
                    next_planter = next_field.and_then(|field| {
                        self.config
                            .planter
                            .next_planter(field, &self.state.used_planters(), &lost)
                    });
                    if next_planter.is_none() {
                        self.open_menu(None)?;
                        return Ok(AutoPlaceLoop::Failed);
                    }
                    at_field = true;
                }
                PlaceOutcome::Interrupted => return Ok(AutoPlaceLoop::Interrupted),
            }
        }
        log_warn!(
            self.config.account,
            "Failed to place planter in 10 tries! MaxAllowedPlanters has been reduced."
        );
        self.reduce_max_allowed();
        Ok(AutoPlaceLoop::Failed)
    }

    fn auto_stage(&mut self, stage: u8) -> Result<bool> {
        let current_field_nectar = Nectar::for_field(self.config.field);
        let priorities = self.config.planter.priorities;
        let mut low_to_high: Vec<(f64, usize, Nectar)> = Vec::new();
        if stage == 2 {
            for (slot, priority) in priorities.iter().enumerate() {
                if let Some(nectar) = priority {
                    let sum = self.state.estimated_percent(*nectar)
                        + ocr::nectar_percent(&self.config.display, nectar.rgb()).unwrap_or(0.0);
                    low_to_high.push((sum, slot, *nectar));
                }
            }
            low_to_high.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let order_len = if stage == 2 { low_to_high.len() } else { 5 };
        for order_index in 0..order_len {
            if self.interrupted() {
                return Ok(true);
            }
            let (nectar, priority_slot, next_threshold) = if stage == 2 {
                let (percent, slot, nectar) = low_to_high[order_index];
                (
                    nectar,
                    slot,
                    low_to_high
                        .get(order_index + 1)
                        .map(|entry| entry.0)
                        .or(Some(percent)),
                )
            } else {
                let Some(nectar) = priorities[order_index] else {
                    continue;
                };
                (nectar, order_index, None)
            };
            let mut max_nectar_planters = nectar
                .fields()
                .iter()
                .filter(|field| self.config.planter.field_enabled(**field))
                .count();
            let mut nectar_planters_placed = self
                .state
                .slots
                .iter()
                .filter(|slot| slot.nectar == Some(nectar))
                .count();
            let slots = self.state.empty_slots();
            for planter_num in slots {
                if self.interrupted() {
                    return Ok(true);
                }
                let max_planters = self.config.planter.max_planters();
                let max_allowed = self.config.planter.max_allowed_planters as usize;
                let planters_placed = self
                    .state
                    .slots
                    .iter()
                    .filter(|slot| slot.name.is_some())
                    .count();
                if planters_placed >= max_planters || planters_placed >= max_allowed {
                    self.open_menu(None)?;
                    return Ok(true);
                }
                let (next_field, _is_current_sip) = if nectar == current_field_nectar
                    && !self.config.planter.goto_planter_field
                    && self.config.planter.gather_field_sipping
                {
                    max_nectar_planters = 1;
                    (Some(self.config.field), true)
                } else {
                    let (_, next) = self.config.planter.next_field_for_nectar(
                        nectar,
                        self.state.last_field(nectar),
                        &self.state.occupied_fields(),
                    );
                    (next, false)
                };
                let next_planter = next_field.and_then(|field| {
                    self.config
                        .planter
                        .next_planter(field, &self.state.used_planters(), &[])
                });
                let (Some(field), Some(planter)) = (next_field, next_planter) else {
                    break;
                };
                if planters_placed >= max_planters
                    || planters_placed >= max_allowed
                    || nectar_planters_placed >= max_nectar_planters
                {
                    break;
                }
                let nectar_percent =
                    ocr::nectar_percent(&self.config.display, nectar.rgb()).unwrap_or(0.0);
                let estimated = self.state.estimated_percent(nectar);
                let should_attempt = match stage {
                    1 => {
                        if nectar == current_field_nectar && estimated > 0.0 {
                            false
                        } else {
                            nectar_percent + estimated
                                < self.config.planter.min_percent[priority_slot] as f64
                        }
                    }
                    2 => match next_threshold {
                        None => true,
                        Some(_) if order_index + 1 == low_to_high.len() => true,
                        Some(threshold) => nectar_percent + estimated <= threshold,
                    },
                    _ => true,
                };
                if should_attempt {
                    match self.auto_place_loop(nectar, planter_num, Some(field), Some(planter))? {
                        AutoPlaceLoop::Placed => {
                            nectar_planters_placed += 1;
                        }
                        AutoPlaceLoop::Stop => return Ok(true),
                        AutoPlaceLoop::Interrupted => return Ok(true),
                        AutoPlaceLoop::Failed => {}
                    }
                    if self.interrupted() {
                        return Ok(true);
                    }
                } else {
                    break;
                }
                let planters_placed = self
                    .state
                    .slots
                    .iter()
                    .filter(|slot| slot.name.is_some())
                    .count();
                if planters_placed >= max_planters || planters_placed >= max_allowed {
                    self.open_menu(None)?;
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn run_auto_tick(&mut self) -> Result<()> {
        if self.config.planter.mode != PlanterMode::Automatic || self.interrupted() {
            return Ok(());
        }
        let current_field_nectar = Nectar::for_field(self.config.field);
        for _outer in 0..2 {
            if self.interrupted() {
                return Ok(());
            }
            for priority_slot in 0..5 {
                let Some(nectar) = self.config.planter.priorities[priority_slot] else {
                    break;
                };
                let estimated = self.state.estimated_percent(nectar);
                let nectar_percent =
                    ocr::nectar_percent(&self.config.display, nectar.rgb()).unwrap_or(0.0);
                let now = now_unix();
                if nectar == current_field_nectar
                    && !self.config.planter.harvest_full_grown
                    && self.config.planter.gather_field_sipping
                {
                    let mut due = false;
                    for slot in &mut self.state.slots {
                        if slot.field != Some(self.config.field) && slot.nectar == Some(nectar) {
                            slot.harvest_time = now - 1;
                            due = true;
                        }
                    }
                    if due {
                        self.mark_changed();
                    }
                }
                if self.config.planter.automatic_harvest_interval
                    && (nectar_percent > 99.0
                        || (nectar_percent > 90.0 && nectar_percent + estimated > 110.0)
                        || nectar_percent + estimated > 120.0)
                {
                    let mut due = false;
                    for slot in &mut self.state.slots {
                        if slot.nectar == Some(nectar) {
                            slot.harvest_time = now - 1;
                            due = true;
                        }
                    }
                    if due {
                        self.mark_changed();
                    }
                }
            }
            for slot_index in 0..3 {
                if self.interrupted() {
                    return Ok(());
                }
                let slot = &self.state.slots[slot_index];
                if slot.harvest_time < now_unix() && slot.name.is_some() && slot.field.is_some() {
                    let mut harvested = false;
                    for _ in 0..5 {
                        match self.harvest_planter(slot_index, false)? {
                            HarvestResult::Done => {
                                harvested = true;
                                break;
                            }
                            HarvestResult::Failed => {}
                            HarvestResult::Interrupted => return Ok(()),
                        }
                    }
                    if !harvested {
                        log_warn!(
                            self.config.account,
                            "Failed to harvest planter in slot {}; clearing data",
                            slot_index + 1
                        );
                        self.state.slots[slot_index].clear();
                        self.mark_changed();
                    }
                }
            }
        }
        if self.interrupted() {
            return Ok(());
        }
        let max_planters = self.config.planter.max_planters();
        if max_planters == 0 {
            return Ok(());
        }
        let planters_placed = self
            .state
            .slots
            .iter()
            .filter(|slot| slot.name.is_some())
            .count();
        if planters_placed >= max_planters
            || self
                .config
                .planter
                .priorities
                .iter()
                .all(|priority| priority.is_none())
            || self.state.empty_slots().is_empty()
        {
            return Ok(());
        }
        if self.auto_stage(1)? || self.interrupted() {
            return Ok(());
        }
        if self.auto_stage(2)? || self.interrupted() {
            return Ok(());
        }
        let _ = self.auto_stage(3)?;
        if !self.interrupted() {
            self.open_menu(None)?;
        }
        Ok(())
    }

    fn advance_manual_cycle(&mut self, slot_index: usize) {
        let max = manual_max_cycle(&self.config.planter.manual, slot_index).max(1);
        let current = self.state.manual_cycle[slot_index].clamp(1, 9) as usize;
        self.state.manual_cycle[slot_index] = ((current % max) + 1) as u8;
        self.mark_changed();
    }

    fn manual_place(&mut self, slot_index: usize) -> Result<()> {
        let max_cycle = manual_max_cycle(&self.config.planter.manual, slot_index).max(1);
        let mut chosen = None;
        for _ in 0..max_cycle {
            if self.interrupted() {
                return Ok(());
            }
            let cycle_index = (self.state.manual_cycle[slot_index].clamp(1, 9) as usize) - 1;
            let cycle = self.config.planter.manual.cycles[slot_index][cycle_index];
            let (Some(field), Some(planter)) = (cycle.field, cycle.planter) else {
                self.advance_manual_cycle(slot_index);
                continue;
            };
            let conflict = self
                .state
                .slots
                .iter()
                .any(|slot| slot.field == Some(field) || slot.name == Some(planter));
            if conflict {
                self.advance_manual_cycle(slot_index);
                continue;
            }
            chosen = Some((cycle, field, planter));
            break;
        }
        let Some((cycle, field, planter)) = chosen else {
            return Ok(());
        };
        let mut lost = Vec::new();
        match self.place_planter(field, planter, slot_index, false, false, &mut lost)? {
            PlaceOutcome::Placed => {
                let now = now_unix();
                let nectar = Nectar::for_field(field);
                let harvest_time = match cycle.auto_full {
                    AutoFull::Timed => {
                        now + (3600.0 * self.config.planter.manual.harvest_interval.hours()) as i64
                    }
                    AutoFull::Full => {
                        let hours = planter_stats(field, planter)
                            .map(|stats| stats.hours)
                            .unwrap_or(2.0);
                        now + (hours * 3600.0).round() as i64
                    }
                };
                let mut aligned = harvest_time;
                for slot in &self.state.slots {
                    if slot.harvest_time < aligned && slot.harvest_time > aligned - 300 {
                        aligned = slot.harvest_time;
                    }
                }
                let glitter_c = u32::from(cycle.glitter);
                {
                    let slot = &mut self.state.slots[slot_index];
                    slot.name = Some(planter);
                    slot.field = Some(field);
                    slot.nectar = Some(nectar);
                    slot.harvest_time = aligned;
                    slot.est_percent = 0.0;
                    slot.glitter = 0;
                    slot.glitter_c = glitter_c;
                    slot.harvest_full = Some(cycle.auto_full);
                    slot.harvest_now = false;
                    slot.hold = false;
                    slot.smoking = false;
                }
                self.mark_changed();
                log_info!(
                    self.config.account,
                    "manually placed {} in {}",
                    planter.label(),
                    field.label()
                );
                self.status(
                    "Placing",
                    &format!("{} ({})", planter.label(), field.label()),
                );
                let slot = &self.state.slots[slot_index];
                if now - self.state.last_glitter >= 900 && slot.glitter_c > 0 && slot.glitter == 0 {
                    self.use_glitter(slot_index, true)?;
                }
            }
            PlaceOutcome::Interrupted => {}
            outcome => log_warn!(
                self.config.account,
                "manual planter placement failed for {} in {}: {outcome:?}",
                planter.label(),
                field.label()
            ),
        }
        Ok(())
    }

    fn use_glitter(&mut self, slot_index: usize, at_field: bool) -> Result<()> {
        let Some(slot) = self.state.slots.get(slot_index).cloned() else {
            return Ok(());
        };
        let (Some(field), Some(planter)) = (slot.field, slot.name) else {
            return Ok(());
        };
        if !at_field && !self.travel_to_planter(field, None)? {
            return Ok(());
        }
        let Some(position) =
            self.inventory_search("Glitter", ScrollDir::Down, 0, None, true, 70)?
        else {
            if !self.interrupted() {
                log_warn!(self.config.account, "Missing Glitter");
            }
            return Ok(());
        };
        self.move_pointer(position.x, position.y, position.width, position.height)?;
        if self.wait_ms(100) {
            return Ok(());
        }
        let mut first = true;
        for _ in 0..10 {
            if self.interrupted() {
                return Ok(());
            }
            if first {
                first = false;
                if !self.wait_for_item_strip()? {
                    if !self.interrupted() {
                        log_warn!(self.config.account, "Missing Glitter");
                    }
                    return Ok(());
                }
            }
            let (found, width, height) = self.with_screen(|ppm, width, height| {
                let y = 150.min(height);
                let region = SearchRegion {
                    x: 0,
                    y,
                    width: 306.min(width),
                    height: height.saturating_sub(y),
                };
                Ok((
                    ocr::find_text_line_in_ppm(ppm, region, "Glitter")?,
                    width as u32,
                    height as u32,
                ))
            })?;
            let Some((_, y)) = found else {
                break;
            };
            self.input.drag_left(
                30.min(width - 1),
                inventory_item_y(y),
                width / 2,
                height / 2,
                width,
                height,
            )?;
            if self.wait_ms(200) {
                return Ok(());
            }
        }
        let now = now_unix();
        self.state.last_glitter = now;
        let slot = &mut self.state.slots[slot_index];
        slot.glitter = now;
        let remaining = slot.harvest_time.saturating_sub(now);
        slot.harvest_time = now + ((remaining as f64) * 0.75) as i64;
        self.mark_changed();
        log_info!(
            self.config.account,
            "used glitter on {} ({})",
            planter.label(),
            field.label()
        );
        Ok(())
    }

    fn search_for_e(&mut self) -> Result<bool> {
        let (width, height) = self.screen_dims()?;
        self.move_pointer(
            350.min(width.saturating_sub(1)),
            100.min(height.saturating_sub(1)),
            width,
            height,
        )?;
        let mut found = false;
        'search: for i in 1..=8_u8 {
            for _ in 0..2 {
                if self.interrupted() {
                    self.input.release_keys()?;
                    return Ok(false);
                }
                let forward = self.input.keycodes(&[MovementKey::W]);
                self.input.press_keys(&forward)?;
                let stop = self.stop;
                let idle = self.idle;
                let is_interrupted = || interrupted(stop, idle);
                let _ = self.input.wait_tiles(
                    3.0 * i as f32,
                    || self.speed.speed(),
                    &is_interrupted,
                )?;
                self.input.release_some(&forward)?;
                if self.interrupted() {
                    return Ok(false);
                }
                if !self.rotate(TapKey::Period, 2)? {
                    return Ok(false);
                }
                if self.e_button_visible() {
                    found = true;
                    break 'search;
                }
            }
        }
        if !found {
            // Keep checking briefly in case the prompt appears after the final turn.
            for _ in 0..5 {
                if self.wait_ms(200) {
                    return Ok(false);
                }
                if self.e_button_visible() {
                    found = true;
                    break;
                }
            }
        }
        if found {
            for attempt in 1..=10 {
                if attempt == 10 {
                    found = false;
                    break;
                }
                if self.wait_ms(500) {
                    return Ok(false);
                }
                if self.e_button_visible() {
                    break;
                }
                let back = self.input.keycodes(&[MovementKey::S]);
                let stop = self.stop;
                let idle = self.idle;
                let is_interrupted = || interrupted(stop, idle);
                if self
                    .input
                    .walk_tiles(&back, 1.5, || self.speed.speed(), &is_interrupted)
                    .is_err()
                {
                    return Ok(false);
                }
                if self.wait_ms(5) {
                    return Ok(false);
                }
            }
        }
        Ok(found)
    }

    fn planter_time_update(&mut self, field: FieldKind) -> Result<()> {
        for slot_index in 0..3 {
            if self.interrupted() {
                return Ok(());
            }
            let slot = self.state.slots[slot_index].clone();
            if slot.field != Some(field) || slot.name.is_none() {
                continue;
            }
            let applies = match self.config.planter.mode {
                PlanterMode::Automatic => self.config.planter.harvest_full_grown,
                PlanterMode::Manual => slot.harvest_full == Some(AutoFull::Full),
                PlanterMode::Off => false,
            };
            if !applies {
                continue;
            }
            let Some(planter) = slot.name else {
                continue;
            };
            let grow_time = planter_stats(field, planter)
                .map(|stats| stats.hours)
                .unwrap_or(2.0);
            if !self.rotate(TapKey::PageUp, 4)? {
                return Ok(());
            }
            if self.wait_ms(200) {
                return Ok(());
            }
            let now = now_unix();
            let prior = 1.0 - ((slot.harvest_time - now) as f64 / 3600.0 / grow_time);
            let mut result = None;
            let mut rotated_left = false;
            for attempt in 1..=20 {
                if self.interrupted() {
                    return Ok(());
                }
                let progress = ocr::planter_progress(&self.config.display).ok().flatten();
                if let Some(progress) = progress
                    && progress > 0.0
                    && progress <= 1.0
                {
                    if (progress - prior).abs() <= 0.10 {
                        result = Some(progress);
                        break;
                    }
                    if self.wait_ms(2000) {
                        return Ok(());
                    }
                    if !self.rotate(TapKey::Period, 2)? {
                        return Ok(());
                    }
                    if self.wait_ms(100) {
                        return Ok(());
                    }
                    let second = ocr::planter_progress(&self.config.display).ok().flatten();
                    if !self.rotate(TapKey::Comma, 2)? {
                        return Ok(());
                    }
                    if self.wait_ms(100) {
                        return Ok(());
                    }
                    if let Some(second) = second
                        && second > 0.0
                        && second <= 1.0
                        && (second - progress).abs() <= 0.10
                    {
                        result = Some((progress + second) / 2.0);
                        break;
                    }
                }
                if self.wait_ms(100) {
                    return Ok(());
                }
                if !self
                    .input
                    .tap_key(TapKey::O, Duration::from_millis(20), || {
                        interrupted(self.stop, self.idle)
                    })?
                {
                    return Ok(());
                }
                if attempt == 10 {
                    if !self.rotate(TapKey::Comma, 2)? {
                        return Ok(());
                    }
                    rotated_left = true;
                }
            }
            if !self.rotate(TapKey::PageDown, 4)? {
                return Ok(());
            }
            if rotated_left && !self.rotate(TapKey::Period, 2)? {
                return Ok(());
            }
            if self.wait_ms(500) {
                return Ok(());
            }
            if let Some(progress) = result {
                let harvest_time =
                    now_unix() + ((1.0 - progress) * grow_time * 3600.0).round() as i64;
                self.state.slots[slot_index].harvest_time = harvest_time;
                self.mark_changed();
                log_info!(
                    self.config.account,
                    "detected {} progress in {}: {:.0}%",
                    planter.label(),
                    field.label(),
                    progress * 100.0
                );
            }
        }
        Ok(())
    }

    fn harvest_planter(&mut self, slot_index: usize, manual: bool) -> Result<HarvestResult> {
        let slot = self.state.slots[slot_index].clone();
        let (Some(planter), Some(field)) = (slot.name, slot.field) else {
            return Ok(HarvestResult::Failed);
        };
        let planter_label = format!("{} ({})", planter.label(), field.label());
        self.status("Traveling", &planter_label);
        let gather_loot = if manual {
            self.config.planter.manual.gather_loot
        } else {
            self.config.planter.gather_planter_loot
        };
        let extra_wait = if gather_loot
            && matches!(
                field,
                FieldKind::Rose
                    | FieldKind::PineTree
                    | FieldKind::Pumpkin
                    | FieldKind::Cactus
                    | FieldKind::Spider
            ) {
            Some(Duration::from_millis(
                ((60_u32.saturating_sub(self.config.hive_bees.min(60))) as u64 * 1000).min(20_000),
            ))
        } else {
            None
        };
        if !self.travel_to_planter(field, extra_wait)? {
            return Ok(HarvestResult::Interrupted);
        }
        let mut found = false;
        for attempt in 1..=5 {
            if self.e_button_visible() {
                found = true;
                break;
            }
            if attempt < 5 && self.wait_ms(200) {
                return Ok(HarvestResult::Interrupted);
            }
        }
        if !found {
            found = self.search_for_e()?;
            if self.interrupted() {
                return Ok(HarvestResult::Interrupted);
            }
        }
        if !found {
            let phantom = self
                .inventory_search(
                    &planter_inventory_name(planter),
                    ScrollDir::Up,
                    4,
                    None,
                    true,
                    70,
                )?
                .is_some();
            if self.interrupted() {
                return Ok(HarvestResult::Interrupted);
            }
            if phantom {
                log_info!(
                    self.config.account,
                    "Found {} in inventory; clearing phantom planter data",
                    planter.as_str()
                );
                if manual {
                    let cycle_index =
                        (self.state.manual_cycle[slot_index].clamp(1, 9) as usize) - 1;
                    let cycle = self.config.planter.manual.cycles[slot_index][cycle_index];
                    if cycle.planter == Some(planter) && cycle.field == Some(field) {
                        self.advance_manual_cycle(slot_index);
                    }
                }
                self.state.slots[slot_index].clear();
                self.mark_changed();
                return Ok(HarvestResult::Done);
            }
            return Ok(HarvestResult::Failed);
        }

        if manual {
            let puff = self.config.planter.manual.puff_mode_all
                && self.config.planter.manual.puff_mode[slot_index]
                && !self.state.slots[slot_index].harvest_now;
            if puff {
                if self.wait_ms(200) {
                    return Ok(HarvestResult::Interrupted);
                }
                self.planter_time_update(field)?;
                if self.wait_ms(1000) {
                    return Ok(HarvestResult::Interrupted);
                }
                if now_unix() >= self.state.slots[slot_index].harvest_time {
                    log_info!(
                        self.config.account,
                        "Holding {} in {}",
                        planter.label(),
                        field.label()
                    );
                    if self.wait_ms(2000) {
                        return Ok(HarvestResult::Interrupted);
                    }
                    self.state.slots[slot_index].hold = true;
                    self.mark_changed();
                }
                return Ok(HarvestResult::Done);
            }
        }

        self.status("Collecting", &planter_label);
        let stop = self.stop;
        let idle = self.idle;
        let is_interrupted = || interrupted(stop, idle);
        if !self
            .input
            .tap_key(TapKey::E, Duration::from_millis(100), is_interrupted)?
        {
            return Ok(HarvestResult::Interrupted);
        }
        for attempt in 1..=50 {
            let visible = self.prompt_e_visible().unwrap_or(true);
            if !visible {
                break;
            }
            if self.wait_ms(100) {
                return Ok(HarvestResult::Interrupted);
            }
            if attempt == 50 {
                return Ok(HarvestResult::Failed);
            }
        }
        if self.wait_ms(50) {
            return Ok(HarvestResult::Interrupted);
        }
        let full_guard = if manual {
            slot.harvest_full == Some(AutoFull::Full) && !slot.harvest_now
        } else {
            self.config.planter.harvest_full_grown && !slot.harvest_now
        };
        if full_guard {
            if self.click_confirm_no()? {
                self.planter_time_update(field)?;
                return Ok(HarvestResult::Done);
            }
        } else if !self.click_confirm_yes()? && self.interrupted() {
            return Ok(HarvestResult::Interrupted);
        }

        if manual {
            let cycle_index = (self.state.manual_cycle[slot_index].clamp(1, 9) as usize) - 1;
            let cycle = self.config.planter.manual.cycles[slot_index][cycle_index];
            if cycle.planter == Some(planter) && cycle.field == Some(field) {
                self.advance_manual_cycle(slot_index);
            }
        }
        self.state.slots[slot_index].clear();
        self.mark_changed();
        super::status::add_planter_collected(self.config.account, self.config);
        self.status("Collected", &planter_label);
        log_info!(
            self.config.account,
            "harvested {} from {}",
            planter.label(),
            field.label()
        );
        let loot = if manual {
            self.config.planter.manual.gather_loot
        } else {
            self.config.planter.gather_planter_loot
        };
        if loot {
            log_info!(
                self.config.account,
                "looting {} loot in {}",
                planter.label(),
                field.label()
            );
            if self.wait_ms(1000) {
                return Ok(HarvestResult::Interrupted);
            }
            self.walk(&[MovementKey::S, MovementKey::D], 7.0)?;
            if self.interrupted() {
                return Ok(HarvestResult::Interrupted);
            }
            if !self.loot_sweep()? {
                return Ok(HarvestResult::Interrupted);
            }
        }
        let convert = if manual {
            self.config.planter.manual.convert_full_bag
        } else {
            self.config.planter.convert_full_bag_harvest
        };
        if convert {
            let full = ocr::capture_pollen(&self.config.display)
                .map(|pollen| pollen.percent() >= 95.0)
                .unwrap_or(false);
            if full {
                if loot && matches!(field, FieldKind::Cactus | FieldKind::Sunflower) {
                    if self.wait_ms(200) {
                        return Ok(HarvestResult::Interrupted);
                    }
                    self.walk(&[MovementKey::D], 4.5)?;
                    if self.wait_ms(200) {
                        return Ok(HarvestResult::Interrupted);
                    }
                }
                let mut actions = route::walk_from_field(
                    field,
                    self.config.hive_slot,
                    self.config.hive_bees,
                    self.config.move_method,
                );
                actions.push(TravelAction::FindHiveSlot);
                if !execute_actions(
                    self.input,
                    self.ocr,
                    self.ocr_armed,
                    self.config,
                    self.speed,
                    actions,
                    None,
                    &is_interrupted,
                )? {
                    return Ok(HarvestResult::Interrupted);
                }
            }
        }
        Ok(HarvestResult::Done)
    }

    fn walk(&mut self, keys: &[MovementKey], tiles: f32) -> Result<bool> {
        let codes = self.input.keycodes(keys);
        let stop = self.stop;
        let idle = self.idle;
        let is_interrupted = || interrupted(stop, idle);
        let remaining =
            self.input
                .walk_tiles(&codes, tiles, || self.speed.speed(), &is_interrupted)?;
        Ok(remaining <= 0.0 && !is_interrupted())
    }

    fn loot_sweep(&mut self) -> Result<bool> {
        for _ in 0..5 {
            for (keys, tiles) in [
                (&[MovementKey::W][..], 9.0_f32),
                (&[MovementKey::A][..], 1.5),
                (&[MovementKey::S][..], 9.0),
                (&[MovementKey::A][..], 1.5),
            ] {
                if !self.walk(keys, tiles)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn run_manual_tick(&mut self) -> Result<()> {
        if self.config.planter.mode != PlanterMode::Manual {
            return Ok(());
        }
        for _outer in 0..2 {
            for slot_index in 0..3 {
                if self.interrupted() {
                    return Ok(());
                }
                if self.config.planter.manual.cycles[slot_index][0]
                    .field
                    .is_none()
                {
                    continue;
                }
                if self.state.slots[slot_index].field.is_none() {
                    let slot = &mut self.state.slots[slot_index];
                    if slot.harvest_now || slot.hold || slot.smoking {
                        slot.harvest_now = false;
                        slot.hold = false;
                        slot.smoking = false;
                        self.mark_changed();
                    }
                }
                let puff = self.config.planter.manual.puff_mode_all
                    && self.config.planter.manual.puff_mode[slot_index];
                if !puff
                    || self.state.slots[slot_index].field.is_none()
                    || self.state.slots[slot_index].harvest_now
                {
                    let slot = &mut self.state.slots[slot_index];
                    if slot.hold || slot.smoking {
                        slot.hold = false;
                        slot.smoking = false;
                        self.mark_changed();
                    }
                }
                if self.state.slots[slot_index].harvest_time > NO_PLANTER_TIME - 1 {
                    self.manual_place(slot_index)?;
                    continue;
                }
                let slot = self.state.slots[slot_index].clone();
                if !slot.hold && slot.name.is_some() && slot.field.is_some() {
                    if now_unix() >= slot.harvest_time {
                        let _ = self.harvest_planter(slot_index, true)?;
                    }
                    if self.interrupted() {
                        return Ok(());
                    }
                    let slot = self.state.slots[slot_index].clone();
                    if let (Some(field), Some(planter)) = (slot.field, slot.name)
                        && slot.harvest_full == Some(AutoFull::Full)
                        && now_unix() - self.state.last_glitter >= 900
                        && slot.glitter_c > 0
                        && slot.glitter == 0
                    {
                        let grow_time = planter_stats(field, planter)
                            .map(|stats| stats.hours)
                            .unwrap_or(2.0);
                        if slot.harvest_time - now_unix()
                            >= (3600.0 * grow_time * 0.5).round() as i64
                        {
                            self.use_glitter(slot_index, false)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

/// Screen action status starts after the final menu closure.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_planter_tick(
    input: &mut InputBackend,
    ocr: &mut OcrMonitor,
    ocr_armed: &mut bool,
    config: &mut GatherConfig,
    speed: &SpeedMonitor,
    stop: &AtomicBool,
    idle: &AtomicBool,
    state: &mut PlanterState,
) -> Result<PlanterTick> {
    let mode = config.planter.mode;
    if mode == PlanterMode::Off || interrupted(stop, idle) {
        return Ok(PlanterTick {
            changed: false,
            interrupted: interrupted(stop, idle),
        });
    }
    ocr.deactivate();
    *state = PlanterState::load(config.account);
    input.release_all()?;
    let mut actions = PlanterActions {
        input,
        ocr,
        ocr_armed,
        config,
        speed,
        stop,
        idle,
        state,
        changed: false,
        menu_used: false,
    };
    match mode {
        PlanterMode::Automatic => actions.run_auto_tick()?,
        PlanterMode::Manual => actions.run_manual_tick()?,
        PlanterMode::Off => {}
    }
    if actions.menu_used && !actions.interrupted() {
        actions.open_menu(None)?;
    }
    actions.input.release_all()?;
    let changed = actions.changed;
    let was_interrupted = actions.interrupted();
    Ok(PlanterTick {
        changed,
        interrupted: was_interrupted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_item_y_matches_natro_drag_offset() {
        // Search region starts at y = 150 and Natro adds 190 to the
        // bitmap-relative hit.
        assert_eq!(inventory_item_y(150), 190);
        assert_eq!(inventory_item_y(400), 440);
    }
}
