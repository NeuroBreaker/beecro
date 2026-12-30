//! Runtime execution of Natro Macro's Boost-tab actions.
//!
//! Screen templates and timings mirror `nm_fieldBoostCheck`,
//! `nm_fieldBoostBooster`, `nm_fieldBoostDice`, `nm_fieldBoostGlitter`,
//! `nm_toAnyBooster`, `nm_toBooster`, `nm_hotbar`, `nm_autoFieldBoost` and
//! `WhirligigReturn` in `submacros/natro_macro.ahk`. Pure state transitions
//! live in `boost.rs`.

use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::Result;

use super::{
    boost::{
        AfbFlags, BoostColor, BoosterKind, HotbarCondition, auto_field_boost_step, boost_color,
        booster_kind, field_boost_booster_result, field_boost_dice_boosted,
        field_boost_dice_not_boosted, field_boost_glitter_boosted, field_booster_info,
        hotbar_slot_key, next_booster, set_booster_timestamp,
    },
    buffs::SpeedMonitor,
    config::GatherConfig,
    gather::{
        OcrMonitor, RESPAWN_KEY_GAP, RESPAWN_KEY_HOLD, RESPAWN_WAIT, execute_actions,
        wait_interrupted, zoom_out_camera,
    },
    ocr::{self, Ppm, SearchRegion},
    route::{self, FieldKind, TravelAction},
    status,
    wayland::{InputBackend, TapKey},
};
use crate::{log_info, log_warn};

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn interrupted(stop: &AtomicBool, idle: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed)
}

pub(crate) fn save_boost_config(config: &GatherConfig) {
    if let Err(error) = config.save_settings_runtime(config.account) {
        log_warn!(config.account, "could not save boost settings: {error:#}");
    }
}

fn boost_status(config: &GatherConfig, state: &str, objective: &str) {
    status::record_status(
        config.account,
        &config.display,
        &config.status,
        state,
        objective,
    );
}

fn region(x: i64, y: i64, width: usize, height: usize) -> SearchRegion {
    SearchRegion {
        x: x.max(0) as usize,
        y: y.max(0) as usize,
        width,
        height,
    }
}

fn template_name(field: FieldKind, variant: u8) -> String {
    let compact: String = field
        .label()
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    format!("boost_{compact}{variant}.png")
}

/// Natro `nm_fieldBoostCheck(fieldName, variant)`.
pub(crate) fn field_boost_check(display: &str, field: FieldKind, variant: u8) -> Result<bool> {
    let screenshot = ocr::capture_screen(display)?;
    let ppm = ocr::parse_ppm(&screenshot)?;
    field_boost_check_in_ppm(&ppm, field, variant)
}

pub(crate) fn field_boost_check_in_ppm(
    ppm: &Ppm<'_>,
    field: FieldKind,
    variant: u8,
) -> Result<bool> {
    const STRIP_TOP: usize = 36;
    const STRIP_HEIGHT: usize = 38;
    if ppm.width < 38 || ppm.height < STRIP_TOP + STRIP_HEIGHT {
        return Ok(false);
    }
    let tolerance = if variant == 0 || variant == 1 { 35 } else { 50 };
    let name = template_name(field, variant);
    for slot in 0..ppm.width / 38 {
        let x0 = slot * 38;
        let search = SearchRegion {
            x: x0,
            y: STRIP_TOP,
            width: 38,
            height: STRIP_HEIGHT,
        };
        let Some((pos_x, _)) = ocr::find_template_in_ppm(ppm, &name, search, tolerance, 1)? else {
            continue;
        };
        // Natro tests the pixel at the slot start just below the strip.
        let _ = pos_x;
        let pixel_x = x0.min(ppm.width - 1);
        let pixel_y = STRIP_TOP + STRIP_HEIGHT - 1;
        let offset = (pixel_y * ppm.width + pixel_x) * 3;
        let rgb = [
            ppm.pixels[offset],
            ppm.pixels[offset + 1],
            ppm.pixels[offset + 2],
        ];
        match boost_color(rgb) {
            BoostColor::Wind => continue,
            BoostColor::Booster => return Ok(true),
            BoostColor::Other => continue,
        }
    }
    Ok(false)
}

fn boosted_field_groups() -> [(FieldKind, bool); 16] {
    // Natro scans blue, mountain, red, coconut, then Mountain Top. The bool
    // marks the two fields that use variant 1 in the gather field check.
    [
        (FieldKind::PineTree, false),
        (FieldKind::Bamboo, false),
        (FieldKind::BlueFlower, false),
        (FieldKind::Stump, false),
        (FieldKind::Cactus, false),
        (FieldKind::Pumpkin, false),
        (FieldKind::Pineapple, false),
        (FieldKind::Spider, false),
        (FieldKind::Clover, false),
        (FieldKind::Dandelion, false),
        (FieldKind::Sunflower, false),
        (FieldKind::Rose, false),
        (FieldKind::Strawberry, false),
        (FieldKind::Mushroom, false),
        (FieldKind::Pepper, false),
        (FieldKind::Coconut, true),
    ]
}

fn is_other_variant_field(field: FieldKind) -> bool {
    matches!(field, FieldKind::Coconut | FieldKind::MountainTop)
}

pub(crate) struct BoostRuntime {
    started_at: i64,
    last_booster: Option<BoosterKind>,
    afb: AfbFlags,
    active_hotkeys: Vec<ActiveHotkey>,
    micro_converter_key: Option<TapKey>,
    whirligig_key: Option<TapKey>,
    snowflake_slot: Option<u8>,
    gather_field_boosted_start: i64,
    last_background: Instant,
    last_gather_tick: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActiveHotkey {
    condition: HotbarCondition,
    slot: u8,
    seconds: u32,
    last: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HotbarState {
    Gathering,
    Converting,
    Attacking,
}

impl BoostRuntime {
    pub(crate) fn new(config: &GatherConfig) -> Self {
        let now = now_unix();
        let mut runtime = Self {
            started_at: now,
            last_booster: None,
            afb: AfbFlags::default(),
            active_hotkeys: Vec::new(),
            micro_converter_key: None,
            whirligig_key: None,
            snowflake_slot: None,
            gather_field_boosted_start: now - 3600,
            last_background: Instant::now() - Duration::from_secs(10),
            last_gather_tick: Instant::now() - Duration::from_secs(10),
        };
        runtime.configure_hotkeys(config);
        runtime
    }

    /// Called whenever the helper receives Start/SIGUSR2. A Stop->Start reset
    /// clears the session auto-field-boost flags and starts a fresh hours timer,
    /// like Natro's start macro hotkey.
    pub(crate) fn on_start(&mut self, config: &GatherConfig, reset: bool) {
        self.configure_hotkeys(config);
        if reset {
            let now = now_unix();
            self.started_at = now;
            self.afb = AfbFlags::default();
            self.gather_field_boosted_start = now - 3600;
            self.last_background = Instant::now() - Duration::from_secs(10);
            self.last_gather_tick = Instant::now() - Duration::from_secs(10);
        }
    }

    fn configure_hotkeys(&mut self, config: &GatherConfig) {
        self.active_hotkeys.clear();
        for condition in [
            HotbarCondition::Always,
            HotbarCondition::Attacking,
            HotbarCondition::Gathering,
            HotbarCondition::AtHive,
            HotbarCondition::GatherStart,
        ] {
            for index in 0..6 {
                if config.boost.hotbar_while[index] == condition {
                    let slot = index as u8 + 2;
                    self.active_hotkeys.push(ActiveHotkey {
                        condition,
                        slot,
                        seconds: config.boost.hotbar_time[index],
                        last: config.boost.last_hotkey[index],
                    });
                }
            }
        }
        if let Some(index) =
            (0..6).find(|index| config.boost.hotbar_while[*index] == HotbarCondition::Snowflake)
        {
            self.snowflake_slot = Some(index as u8 + 2);
            self.active_hotkeys.push(ActiveHotkey {
                condition: HotbarCondition::Snowflake,
                slot: index as u8 + 2,
                seconds: config.boost.hotbar_time[index],
                last: config.boost.last_hotkey[index],
            });
        } else {
            self.snowflake_slot = None;
        }
        self.micro_converter_key = Self::first_slot_for(config, HotbarCondition::Microconverter);
        self.whirligig_key = Self::first_slot_for(config, HotbarCondition::Whirligig);
    }

    fn first_slot_for(config: &GatherConfig, condition: HotbarCondition) -> Option<TapKey> {
        (0..6)
            .find(|index| config.boost.hotbar_while[*index] == condition)
            .and_then(|index| hotbar_slot_key(index as u8 + 2))
    }

    pub(crate) fn micro_converter_key(&self) -> Option<TapKey> {
        self.micro_converter_key
    }

    pub(crate) fn whirligig_key(&self) -> Option<TapKey> {
        self.whirligig_key
    }

    /// Natro `nm_GatherBoostInterrupt`: boosted gathering blocks collection and
    /// planter interruptions for 15 minutes (or while Glitter is active).
    pub(crate) fn gather_boost_interrupt(&self, config: &GatherConfig, now: i64) -> bool {
        now.saturating_sub(self.gather_field_boosted_start) < 900
            || now.saturating_sub(config.boost.last_glitter) < 900
    }

    /// Natro Boost Chaser pre-gather field scan.
    pub(crate) fn select_boosted_field(
        &mut self,
        config: &GatherConfig,
    ) -> Result<Option<FieldKind>> {
        if !config.boost.boost_chaser_check {
            return Ok(None);
        }
        for (field, _) in boosted_field_groups() {
            if !config.boost.booster_checks.check(field) {
                continue;
            }
            if field_boost_check(&config.display, field, 1)? {
                let now = now_unix();
                if now.saturating_sub(self.gather_field_boosted_start) > 900
                    && now.saturating_sub(config.boost.last_glitter) > 900
                {
                    self.gather_field_boosted_start = now;
                }
                return Ok(Some(field));
            }
        }
        if field_boost_check(&config.display, FieldKind::MountainTop, 1)? {
            let now = now_unix();
            if now.saturating_sub(self.gather_field_boosted_start) > 900
                && now.saturating_sub(config.boost.last_glitter) > 900
            {
                self.gather_field_boosted_start = now;
            }
            return Ok(Some(FieldKind::MountainTop));
        }
        Ok(None)
    }

    /// Natro GoGather boosted-field detection performed before travel.
    pub(crate) fn detect_selected_field_boost(
        &mut self,
        config: &GatherConfig,
        field: FieldKind,
    ) -> Result<()> {
        let variant = if is_other_variant_field(field) { 1 } else { 3 };
        let now = now_unix();
        if field_boost_check(&config.display, field, variant)?
            && now.saturating_sub(self.gather_field_boosted_start) > 2_700
            && field_boost_check(&config.display, field, 0)?
        {
            self.gather_field_boosted_start = now;
        }
        Ok(())
    }

    pub(crate) fn needs_afb_booster(&self) -> bool {
        self.afb.use_booster
    }

    /// Natro calls `nm_autoFieldBoost` and `nm_fieldBoostGlitter` immediately
    /// after arriving at the gathering field, before the pattern starts.
    pub(crate) fn on_arrival(
        &mut self,
        input: &mut InputBackend,
        config: &mut GatherConfig,
        field: FieldKind,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<()> {
        let before = config.boost.clone();
        let now = now_unix();
        auto_field_boost_step(
            &mut config.boost,
            now,
            self.started_at,
            field,
            &mut self.afb,
        );
        if config.boost.auto_field_boost_active != before.auto_field_boost_active {
            log_info!(
                config.account,
                "Auto Field Boost {}",
                if config.boost.auto_field_boost_active {
                    "activated"
                } else {
                    "deactivated"
                }
            );
        }
        if config.boost != before {
            save_boost_config(config);
        }
        if self.afb.use_glitter {
            self.field_boost_glitter(input, config, field, stop, idle)?;
        }
        self.last_background = Instant::now() - Duration::from_secs(10);
        self.last_gather_tick = Instant::now() - Duration::from_secs(10);
        Ok(())
    }

    /// Periodic gather/background work: AFB dice/glitter and hotbar slots.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick(
        &mut self,
        input: &mut InputBackend,
        config: &mut GatherConfig,
        field: FieldKind,
        state: HotbarState,
        gather_start_unix: i64,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<()> {
        if interrupted(stop, idle) {
            return Ok(());
        }
        let now = Instant::now();
        if now.duration_since(self.last_background) >= Duration::from_secs(2) {
            self.last_background = now;
            if self.afb.rolling_dice
                && let Err(error) = self.field_boost_dice(input, config, field)
            {
                log_warn!(config.account, "auto field boost dice failed: {error:#}");
            }
            if let Err(error) = self.run_hotbar(input, config, state, gather_start_unix, stop, idle)
            {
                log_warn!(config.account, "hotbar action failed: {error:#}");
            }
        }
        if now.duration_since(self.last_gather_tick) >= Duration::from_secs(1) {
            self.last_gather_tick = now;
            let before = config.boost.clone();
            let now_unix = now_unix();
            auto_field_boost_step(
                &mut config.boost,
                now_unix,
                self.started_at,
                field,
                &mut self.afb,
            );
            if config.boost.auto_field_boost_active != before.auto_field_boost_active {
                log_info!(
                    config.account,
                    "Auto Field Boost {}",
                    if config.boost.auto_field_boost_active {
                        "activated"
                    } else {
                        "deactivated"
                    }
                );
            }
            if config.boost != before {
                save_boost_config(config);
            }
            if self.afb.use_glitter
                && !self.field_boost_glitter(input, config, field, stop, idle)?
            {
                return Ok(());
            }
        }
        Ok(())
    }

    /// Run AFB periodic work during conversion (`At Hive` hotbar and hours
    /// limit), without requiring field-boost checks.
    pub(crate) fn tick_convert(
        &mut self,
        input: &mut InputBackend,
        config: &mut GatherConfig,
        field: FieldKind,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<()> {
        if interrupted(stop, idle) {
            return Ok(());
        }
        let now = Instant::now();
        if now.duration_since(self.last_background) >= Duration::from_secs(2) {
            self.last_background = now;
            if self.afb.rolling_dice {
                let _ = self.field_boost_dice(input, config, field);
            }
            let _ = self.run_hotbar(input, config, HotbarState::Converting, 0, stop, idle);
        }
        if now.duration_since(self.last_gather_tick) >= Duration::from_secs(1) {
            self.last_gather_tick = now;
            let now_u = now_unix();
            let before = config.boost.clone();
            auto_field_boost_step(
                &mut config.boost,
                now_u,
                self.started_at,
                field,
                &mut self.afb,
            );
            if config.boost != before {
                save_boost_config(config);
            }
        }
        Ok(())
    }

    fn tap_hotbar(
        input: &mut InputBackend,
        key: TapKey,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<bool> {
        input.tap_key(key, Duration::from_millis(20), || interrupted(stop, idle))
    }

    fn field_boost_dice(
        &mut self,
        input: &mut InputBackend,
        config: &mut GatherConfig,
        field: FieldKind,
    ) -> Result<()> {
        let boosted = field_boost_check(&config.display, field, 0)?;
        let now = now_unix();
        if !boosted {
            if let Some(slot) = config.boost.afb_dice_hotbar
                && let Some(key) = hotbar_slot_key(slot)
            {
                input.tap_key(key, Duration::from_millis(20), || false)?;
            }
            field_boost_dice_not_boosted(&mut config.boost, &mut self.afb);
            if !config.boost.afb_dice_enable {
                log_info!(config.account, "Auto Field Boost: dice limit reached");
            }
            if !config.boost.auto_field_boost_active {
                log_info!(config.account, "Auto Field Boost deactivated");
            }
            save_boost_config(config);
        } else {
            field_boost_dice_boosted(&mut config.boost, field, now, &mut self.afb);
            save_boost_config(config);
            log_info!(config.account, "Field was Boosted: Dice");
            boost_status(config, "Boosted", "Field was Boosted: Dice");
        }
        Ok(())
    }

    fn field_boost_glitter(
        &mut self,
        input: &mut InputBackend,
        config: &mut GatherConfig,
        field: FieldKind,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<bool> {
        if !self.afb.use_glitter {
            return Ok(true);
        }
        let Some(slot) = config.boost.afb_glitter_hotbar else {
            return Ok(true);
        };
        let Some(key) = hotbar_slot_key(slot) else {
            return Ok(true);
        };
        if !Self::tap_hotbar(input, key, stop, idle)? {
            return Ok(false);
        }
        if wait_interrupted(Duration::from_secs(2), &|| interrupted(stop, idle)) {
            return Ok(false);
        }
        let boosted = field_boost_check(&config.display, field, 0)?;
        if boosted {
            let now = now_unix();
            field_boost_glitter_boosted(&mut config.boost, field, now, &mut self.afb);
            if !config.boost.afb_glitter_enable {
                log_info!(config.account, "Auto Field Boost: glitter limit reached");
            }
            if !config.boost.auto_field_boost_active {
                log_info!(config.account, "Auto Field Boost deactivated");
            }
            save_boost_config(config);
            log_info!(config.account, "Field was Boosted: Glitter");
            boost_status(config, "Boosted", "Field was Boosted: Glitter");
        }
        Ok(true)
    }

    fn run_hotbar(
        &mut self,
        input: &mut InputBackend,
        config: &mut GatherConfig,
        state: HotbarState,
        gather_start: i64,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<()> {
        let now = now_unix();
        let mut chosen: Option<(usize, u8, i64, i64)> = None;
        for (index, entry) in self.active_hotkeys.iter().enumerate() {
            if now.saturating_sub(entry.last) <= i64::from(entry.seconds) {
                continue;
            }
            let condition_ok = match entry.condition {
                HotbarCondition::Always => true,
                HotbarCondition::Attacking => state == HotbarState::Attacking,
                HotbarCondition::Gathering => state == HotbarState::Gathering,
                HotbarCondition::AtHive => state == HotbarState::Converting,
                HotbarCondition::GatherStart => {
                    state == HotbarState::Gathering && now.saturating_sub(gather_start) < 10
                }
                HotbarCondition::Snowflake => snowflake_below_max(
                    &config.display,
                    config.boost.hotbar_max[usize::from(entry.slot) - 2],
                )?
                .unwrap_or(false),
                _ => false,
            };
            if !condition_ok {
                continue;
            }
            let active_last =
                if entry.condition == HotbarCondition::GatherStart && entry.seconds <= 10 {
                    now.saturating_add(10)
                } else {
                    now
                };
            chosen = Some((index, entry.slot, now, active_last));
            break;
        }
        let Some((index, slot, now, active_last)) = chosen else {
            return Ok(());
        };
        let Some(key) = hotbar_slot_key(slot) else {
            return Ok(());
        };
        if !Self::tap_hotbar(input, key, stop, idle)? {
            return Ok(());
        }
        if let Some(entry) = self.active_hotkeys.get_mut(index) {
            entry.last = active_last;
        }
        config.boost.last_hotkey[usize::from(slot) - 2] = now;
        save_boost_config(config);
        Ok(())
    }

    /// Shared Natro `nm_toBooster(location)` body used by both Auto Field
    /// Boost and Boost Chaser. Returns `None` when interrupted.
    #[allow(clippy::too_many_arguments)]
    fn use_booster_location(
        &mut self,
        input: &mut InputBackend,
        ocr: &mut OcrMonitor,
        ocr_armed: &mut bool,
        config: &mut GatherConfig,
        speed: &SpeedMonitor,
        kind: BoosterKind,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<Option<bool>> {
        let is_interrupted = || interrupted(stop, idle);
        let label = match kind {
            BoosterKind::Mountain => "Mountain Top Booster".to_owned(),
            BoosterKind::Coconut => "Coconut Dispenser".to_owned(),
            _ => format!("{} Field Booster", kind.label()),
        };
        let fields: &[FieldKind] = match kind {
            BoosterKind::Blue => &[
                FieldKind::PineTree,
                FieldKind::Bamboo,
                FieldKind::BlueFlower,
                FieldKind::Stump,
            ],
            BoosterKind::Red => &[
                FieldKind::Rose,
                FieldKind::Strawberry,
                FieldKind::Mushroom,
                FieldKind::Pepper,
            ],
            BoosterKind::Mountain => &[
                FieldKind::Cactus,
                FieldKind::Pumpkin,
                FieldKind::Pineapple,
                FieldKind::Spider,
                FieldKind::Clover,
                FieldKind::Dandelion,
                FieldKind::Sunflower,
            ],
            BoosterKind::Coconut => &[FieldKind::Coconut],
        };
        for attempt in 1..=2 {
            if is_interrupted() {
                return Ok(None);
            }
            log_info!(
                config.account,
                "Traveling to {}{}",
                label,
                if attempt > 1 { " (Attempt 2)" } else { "" }
            );
            boost_status(
                config,
                "Traveling",
                &format!("{}{}", label, if attempt > 1 { " (Attempt 2)" } else { "" }),
            );
            if !reset_to_hive(input, &is_interrupted)? {
                return Ok(None);
            }
            let mut actions = vec![TravelAction::ConvertPollen];
            match kind {
                BoosterKind::Coconut => actions.extend(route::coconut_dis_route(config.hive_slot)),
                _ => actions.extend(route::booster_route(
                    kind,
                    config.hive_slot,
                    config.move_method,
                )),
            }
            if !execute_actions(
                input,
                ocr,
                ocr_armed,
                config,
                speed,
                actions,
                None,
                &is_interrupted,
            )? {
                return Ok(None);
            }
            if is_interrupted() {
                return Ok(None);
            }
            if !e_button_visible(input, config)? {
                if attempt == 2 {
                    let rollback = if kind == BoosterKind::Coconut {
                        7_200
                    } else {
                        1_500
                    };
                    set_booster_timestamp(&mut config.boost, kind, now_unix() - rollback);
                    save_boost_config(config);
                }
                continue;
            }
            if !press_e(input, stop, idle)?
                || wait_interrupted(Duration::from_secs(1), &is_interrupted)
            {
                return Ok(None);
            }
            set_booster_timestamp(&mut config.boost, kind, now_unix());
            save_boost_config(config);
            let post = route::booster_post_use_route(kind, config.base_speed);
            if !execute_actions(
                input,
                ocr,
                ocr_armed,
                config,
                speed,
                post,
                None,
                &is_interrupted,
            )? {
                return Ok(None);
            }
            let mut found = false;
            for scan in 1..=10 {
                if is_interrupted() {
                    return Ok(None);
                }
                for candidate in fields {
                    if field_boost_check(&config.display, *candidate, 1)? {
                        log_info!(config.account, "Boosted {}", candidate.label());
                        boost_status(config, "Boosted", &format!("{} Field", candidate.label()));
                        found = true;
                        break;
                    }
                }
                if found {
                    break;
                }
                if scan < 10 && wait_interrupted(Duration::from_millis(200), &is_interrupted) {
                    return Ok(None);
                }
                if scan == 10 {
                    log_warn!(config.account, "Could not find field boost!");
                }
            }
            return Ok(Some(true));
        }
        Ok(Some(false))
    }

    /// Natro `nm_fieldBoostBooster`, called from the reset/transition path.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_afb_booster(
        &mut self,
        input: &mut InputBackend,
        ocr: &mut OcrMonitor,
        ocr_armed: &mut bool,
        config: &mut GatherConfig,
        speed: &SpeedMonitor,
        field: FieldKind,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<bool> {
        if !self.afb.use_booster {
            return Ok(true);
        }
        let (booster, _) = field_booster_info(field);
        let Some(kind) = booster_kind(booster) else {
            self.afb.use_booster = false;
            return Ok(true);
        };
        self.afb.use_booster = false;
        log_info!(config.account, "Boosting Field: Booster");
        boost_status(config, "Boosted", "Boosting Field: Booster");
        let is_interrupted = || interrupted(stop, idle);
        if self
            .use_booster_location(input, ocr, ocr_armed, config, speed, kind, stop, idle)?
            .is_none()
        {
            self.afb.use_booster = true;
            return Ok(false);
        }
        if wait_interrupted(Duration::from_secs(5), &is_interrupted) {
            return Ok(false);
        }
        let boosted = field_boost_check(&config.display, field, 0)?;
        let now = now_unix();
        field_boost_booster_result(&mut config.boost, field, boosted, now);
        if boosted {
            log_info!(config.account, "Field was Boosted: Booster");
            boost_status(config, "Boosted", "Field was Boosted: Booster");
        }
        save_boost_config(config);
        Ok(true)
    }

    /// Natro `nm_toAnyBooster`: travel to and use the next eligible free field
    /// booster (or Coconut dispenser for Boost Chaser).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_any_booster(
        &mut self,
        input: &mut InputBackend,
        ocr: &mut OcrMonitor,
        ocr_armed: &mut bool,
        config: &mut GatherConfig,
        speed: &SpeedMonitor,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<bool> {
        let now = now_unix();
        let Some(kind) = next_booster(&config.boost, now, &mut self.last_booster) else {
            return Ok(false);
        };
        log_info!(config.account, "Using {} booster", kind.label());
        boost_status(config, "Traveling", &format!("{} Booster", kind.label()));
        let used = self
            .use_booster_location(input, ocr, ocr_armed, config, speed, kind, stop, idle)?
            .unwrap_or(false);
        Ok(used)
    }

    /// Natro `WhirligigReturn` hotbar check. Returns true when the hotbar
    /// contained a Whirligig and the macro returned to the hive.
    pub(crate) fn try_whirligig_return(
        &mut self,
        input: &mut InputBackend,
        config: &mut GatherConfig,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<bool> {
        let Some(key) = self.whirligig_key else {
            return Ok(false);
        };
        let now = now_unix();
        if now.saturating_sub(config.boost.last_whirligig) <= 180 {
            return Ok(false);
        }
        let is_interrupted = || interrupted(stop, idle);
        let screenshot = ocr::capture_screen(&config.display)?;
        let ppm = ocr::parse_ppm(&screenshot)?;
        let width = ppm.width;
        let height = ppm.height;
        let area = region(
            width as i64 / 2 - 260,
            height as i64 - 101,
            525.min(width),
            66.min(height),
        );
        let visible = ocr::find_template_in_ppm(&ppm, "whirligig.png", area, 10, 3)?.is_some();
        if !visible {
            log_warn!(config.account, "No Whirligigs");
            return Ok(false);
        }
        if !input.tap_key(key, Duration::from_millis(20), is_interrupted)? {
            return Ok(false);
        }
        if wait_interrupted(Duration::from_secs(2), &is_interrupted) {
            return Ok(false);
        }
        for key in [TapKey::PageDown; 10] {
            if !input.tap_key(key, Duration::from_millis(20), is_interrupted)? {
                return Ok(false);
            }
        }
        for key in [TapKey::PageUp; 7] {
            if !input.tap_key(key, Duration::from_millis(20), is_interrupted)? {
                return Ok(false);
            }
        }
        for key in [TapKey::I; 10] {
            if !input.tap_key(key, Duration::from_millis(20), is_interrupted)? {
                return Ok(false);
            }
        }
        // Rotate towards the hive until the Make Honey / Collect Pollen
        // prompt is visible, then restore the standard post-respawn view.
        let mut confirmed = false;
        for step in 0..16 {
            if is_interrupted() {
                return Ok(false);
            }
            if ocr::hive_prompt_visible(&config.display).unwrap_or(false) {
                for _ in 0..4 {
                    input.tap_key(TapKey::Period, Duration::from_millis(20), is_interrupted)?;
                }
                zoom_out_camera(input, 5, &is_interrupted)?;
                confirmed = true;
                break;
            }
            input.tap_key(TapKey::Period, Duration::from_millis(20), is_interrupted)?;
            if wait_interrupted(Duration::from_millis(250), &is_interrupted) {
                return Ok(false);
            }
            let _ = step;
        }
        if !confirmed {
            log_warn!(config.account, "Unable to confirm hive!");
        }
        config.boost.last_whirligig = now_unix();
        save_boost_config(config);
        Ok(true)
    }

    pub(crate) fn use_micro_converter(
        key: TapKey,
        input: &mut InputBackend,
        stop: &AtomicBool,
        idle: &AtomicBool,
    ) -> Result<bool> {
        input.tap_key(key, Duration::from_millis(20), || interrupted(stop, idle))
    }
}

fn reset_to_hive(input: &mut InputBackend, interrupted: &impl Fn() -> bool) -> Result<bool> {
    input.release_all()?;
    for (key, after) in [
        (TapKey::Escape, RESPAWN_KEY_GAP),
        (TapKey::R, RESPAWN_KEY_GAP),
        (TapKey::Enter, RESPAWN_WAIT),
    ] {
        if !input.tap_key(key, RESPAWN_KEY_HOLD, interrupted)? {
            return Ok(false);
        }
        if wait_interrupted(after, interrupted) {
            return Ok(false);
        }
    }
    zoom_out_camera(input, 5, interrupted)
}

fn press_e(input: &mut InputBackend, stop: &AtomicBool, idle: &AtomicBool) -> Result<bool> {
    input.tap_key(TapKey::E, Duration::from_millis(100), || {
        interrupted(stop, idle)
    })
}

fn e_button_visible(input: &mut InputBackend, config: &GatherConfig) -> Result<bool> {
    let _ = input;
    let screenshot = ocr::capture_screen(&config.display)?;
    let ppm = ocr::parse_ppm(&screenshot)?;
    let area = SearchRegion {
        x: 0,
        y: 0,
        width: ppm.width,
        height: ppm.height / 2,
    };
    Ok(ocr::find_template_in_ppm(&ppm, "e_button.png", area, 30, 1)?.is_some())
}

fn snowflake_below_max(display: &str, max_percent: u32) -> Result<Option<bool>> {
    let screenshot = ocr::capture_screen(display)?;
    let ppm = ocr::parse_ppm(&screenshot)?;
    if ppm.height < 80 || ppm.width < 40 {
        return Ok(None);
    }
    let area = SearchRegion {
        x: 0,
        y: 30,
        width: ppm.width,
        height: 50,
    };
    let science = ocr::find_template_in_ppm(&ppm, "science.png", area, 0, 1)?.is_some();
    let e_button = ocr::find_template_in_ppm(&ppm, "e_button.png", area, 0, 1)?.is_some();
    if !science || e_button {
        return Ok(None);
    }
    let snowflake_area = SearchRegion {
        x: 0,
        y: 50,
        width: ppm.width,
        height: 30,
    };
    let Some((icon_x, _)) =
        ocr::find_template_in_ppm(&ppm, "snowflake_identifier.png", snowflake_area, 0, 7)?
    else {
        return Ok(Some(0 < max_percent));
    };
    let digits_area = SearchRegion {
        x: icon_x.saturating_sub(32),
        y: 45,
        width: 25,
        height: 35,
    };
    let mut digits: BTreeMap<usize, u8> = BTreeMap::new();
    for digit in (0..=9_u8).rev() {
        if digit == 1 || digit == 3 {
            continue;
        }
        let name = format!("buffdigit{digit}.png");
        for (x, _) in ocr::find_all_templates_in_ppm(&ppm, &name, digits_area, 1)? {
            digits.insert(x, digit);
        }
    }
    for digit in [1_u8, 3_u8] {
        let name = format!("buffdigit{digit}.png");
        for (x, _) in ocr::find_all_templates_in_ppm(&ppm, &name, digits_area, 1)? {
            if (digit == 1 && digits.get(&x.saturating_sub(5)) == Some(&4))
                || (digit == 3 && digits.get(&x.saturating_sub(1)) == Some(&8))
            {
                continue;
            }
            digits.insert(x, digit);
        }
    }
    if digits.is_empty() {
        // Icon present but digits unreadable: Natro treats this as 100% or
        // indeterminate and does not use Snowflake.
        return Ok(Some(false));
    }
    let text: String = digits
        .values()
        .map(|digit| char::from(b'0' + *digit))
        .collect();
    let Ok(value) = text.parse::<u32>() else {
        return Ok(Some(false));
    };
    Ok(Some(value < max_percent))
}
