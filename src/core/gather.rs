use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, anyhow};
use signal_hook::{
    consts::signal::{SIGHUP, SIGINT, SIGTERM, SIGUSR1, SIGUSR2},
    flag::register,
};

use super::boost_actions::{BoostRuntime, HotbarState, save_boost_config};
use super::buffs::SpeedMonitor;
use super::collect_actions::{
    CollectRuntime, CollectTick, run_collect_tick, update_night_detection,
};
use super::config::GatherConfig;
use super::navigate::MovementKey;
use super::ocr::{self, Pollen};
use super::patterns::{PatternIter, PatternKind, PatternOptions, Step};
use super::planter_actions::{PlanterTick, run_planter_tick};
use super::planters::{PlanterMode, PlanterState};
use super::route::{
    self, FieldKind, ReturnMethod, RotateDirection, SprinklerLocation, TravelAction,
};
use super::status;
use super::wayland::{InputBackend, TapKey};
use crate::{log_info, log_warn};

pub(crate) const RESPAWN_KEY_HOLD: Duration = Duration::from_millis(50);
pub(crate) const RESPAWN_KEY_GAP: Duration = Duration::from_millis(300);
pub(crate) const RESPAWN_WAIT: Duration = Duration::from_millis(5_000);
pub(crate) const ROTATE_KEY_GAP: Duration = Duration::from_millis(20);
const CONVERT_KEY_HOLD: Duration = Duration::from_millis(100);
const SPRINKLER_JUMP_DELAY: Duration = Duration::from_millis(200);
const SPRINKLER_KEY_HOLD: Duration = Duration::from_millis(20);
const SPRINKLER_REST: Duration = Duration::from_millis(500);
const CANNON_JUMP_HOLD: Duration = Duration::from_millis(100);
const CANNON_POLL_TIMEOUT: Duration = Duration::from_secs(10);
const SPRINKLER_TEMPLATE_WIDTH: usize = 11;
const SPRINKLER_TEMPLATE_HEIGHT: usize = 13;
const SPRINKLER_TOP_MARGIN: usize = 75;
const SPRINKLER_COLOR_TOLERANCE: u8 = 50;
const SPRINKLER_COLORS: [[u8; 3]; 2] = [[1, 216, 255], [142, 255, 255]];
const DRIFT_STEP: Duration = Duration::from_millis(20);
const DRIFT_MAX_STEPS: usize = 300;
const CONVERT_NO_OCR_WAIT: Duration = Duration::from_secs(2);
const CONVERT_TIMEOUT: Duration = Duration::from_secs(120);
const CONVERT_FIRST_READING_TIMEOUT: Duration = Duration::from_secs(10);
const CONVERT_CHECK_INTERVAL_MS: u64 = 1_000;
const OCR_ERROR_REPEAT: Duration = Duration::from_secs(60);

/// Entry point of the `beecro --gather ...` helper process.
///
/// Signals from the GUI:
/// - SIGUSR1 — pause: release the key and the left button, keep the route
///   position and the virtual devices;
/// - SIGHUP — stop: release everything and discard the route position, so the
///   next Start respawns, travels to the selected field and starts fresh;
/// - SIGUSR2 — start/resume: apply the settings written by the GUI to the
///   helper's control file and start walking;
/// - SIGTERM/SIGINT — release everything and exit.
///
/// Recreating the virtual keyboard on every Start makes the compositor send a
/// fresh keymap to Nightcap, which can crash it. Keeping a single helper alive
/// across Pause/Stop/Start avoids that entirely while still letting Start pick
/// up changes made in the GUI.
pub fn run(config: GatherConfig) -> Result<()> {
    if let Some(expected_parent) = std::env::var("BEECRO_PARENT_PID")
        .ok()
        .and_then(|pid| pid.parse::<i32>().ok())
    {
        // SAFETY: prctl only installs a parent-death signal for this process.
        unsafe {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
        }
        // SAFETY: getppid has no preconditions.
        if unsafe { libc::getppid() } != expected_parent {
            return Ok(());
        }
    }

    // SAFETY: this process is a single-purpose helper and no other thread
    // reads or writes environment variables.
    unsafe { std::env::set_var("WAYLAND_DISPLAY", &config.display) };

    let mut config = config;
    let stop = Arc::new(AtomicBool::new(false));
    let idle = Arc::new(AtomicBool::new(false));
    let reset_route = Arc::new(AtomicBool::new(false));
    let start_requested = Arc::new(AtomicBool::new(false));

    for (signal, flag) in [
        (SIGTERM, Arc::clone(&stop)),
        (SIGINT, Arc::clone(&stop)),
        (SIGUSR1, Arc::clone(&idle)),
        (SIGHUP, Arc::clone(&idle)),
    ] {
        register(signal, flag)
            .with_context(|| format!("could not install handler for {signal}"))?;
    }

    // Stop (SIGHUP) also means the route must be rebuilt on the next Start.
    let reset_flag = Arc::clone(&reset_route);
    // SAFETY: the handler only performs an atomic store, which is async-signal-safe.
    unsafe {
        signal_hook::low_level::register(SIGHUP, move || reset_flag.store(true, Ordering::Relaxed))
            .context("could not install SIGHUP handler")?;
    }

    // Start (SIGUSR2) leaves the idle loop and asks for fresh settings.
    let resume = Arc::clone(&idle);
    let start_flag = Arc::clone(&start_requested);
    // SAFETY: the handler only performs atomic stores, which are async-signal-safe.
    unsafe {
        signal_hook::low_level::register(SIGUSR2, move || {
            resume.store(false, Ordering::Relaxed);
            start_flag.store(true, Ordering::Relaxed);
        })
        .context("could not install SIGUSR2 handler")?;
    }

    let control_path = GatherConfig::control_path(std::process::id())
        .context("could not locate the helper control file")?;

    let mut input = InputBackend::connect().context("could not start input backend")?;
    let mut ocr = OcrMonitor::spawn(config.display.clone(), config.account);
    ocr.configure(&config);
    let mut speed = SpeedMonitor::spawn(config.display.clone(), config.base_speed);
    speed.configure(config.base_speed);

    let mut pattern_iter = PatternIter::with_options(config.pattern, config.pattern_options);
    let mut ocr_armed = true;
    let mut resume_step: Option<Step> = None;
    let mut planter_state = PlanterState::load(config.account);
    let mut user_gather = UserGatherSettings::from_config(&config);
    if apply_manual_gather_override(&mut config, &mut planter_state, &user_gather, true) {
        pattern_iter = PatternIter::with_options(config.pattern, config.pattern_options);
        ocr.configure(&config);
    }
    // Both a fresh Start and Start after Stop respawn and travel to the
    // selected field before running the pattern.
    let mut pending_transition = Some(TransitionKind::StartAtField);
    let mut pending_rotate_field = false;
    let mut field_started = Instant::now();
    let mut gather_start_unix = unix_now();
    let mut boost_runtime = BoostRuntime::new(&config);
    let mut collect_runtime = CollectRuntime::default();
    let mut last_night_scan = Instant::now() - Duration::from_secs(10);
    let mut active_boost_override: Option<FieldKind> = None;
    let mut idle_handled = false;
    let mut stop_logged = false;

    announce(&config);
    status::helper_begin(&mut config, true, false);

    while !stop.load(Ordering::Relaxed) {
        if idle.load(Ordering::Relaxed) {
            if !idle_handled {
                idle_handled = true;
                let stopped = reset_route.load(Ordering::Relaxed);
                stop_logged = stopped;
                status::helper_idle(&mut config, stopped);
            } else if reset_route.load(Ordering::Relaxed) && !stop_logged {
                stop_logged = true;
                status::helper_idle(&mut config, true);
            }
            input.release_all()?;
            ocr.deactivate();
            speed.set_active(false);
            thread::sleep(Duration::from_millis(10));
            continue;
        }
        idle_handled = false;

        if start_requested.swap(false, Ordering::Relaxed) {
            let reset_requested = reset_route.swap(false, Ordering::Relaxed);
            stop_logged = false;
            let previous_effective = UserGatherSettings::from_config(&config);
            let previous_user = user_gather.clone();
            let rebuild = apply_control_file(&control_path, &mut config, reset_requested);
            let next_user = UserGatherSettings::from_config(&config);
            let user_route_changed = next_user != previous_user;
            if reset_requested || user_route_changed {
                pending_transition = Some(TransitionKind::StartAtField);
                pending_rotate_field = false;
                ocr_armed = true;
                user_gather = next_user;
                let _ = apply_manual_gather_override(
                    &mut config,
                    &mut planter_state,
                    &user_gather,
                    true,
                );
            } else if pending_transition.is_none() {
                // Pause/Resume keeps the effective (possibly manual-planter
                // overridden) field and pattern from the paused cycle.
                config.field = previous_effective.field;
                config.pattern = previous_effective.pattern;
                config.pattern_options = previous_effective.pattern_options;
                config.full_percent = previous_effective.full_percent;
                config.until_mins = previous_effective.until_mins;
                config.return_method = previous_effective.return_method;
                config.sprinkler_location = previous_effective.sprinkler_location;
                config.sprinkler_distance = previous_effective.sprinkler_distance;
                config.rotate_direction = previous_effective.rotate_direction;
                config.rotate_turns = previous_effective.rotate_turns;
                config.drift_comp = previous_effective.drift_comp;
                user_gather = next_user;
            } else {
                user_gather = next_user;
                let _ = apply_manual_gather_override(
                    &mut config,
                    &mut planter_state,
                    &user_gather,
                    true,
                );
            }
            if rebuild {
                announce(&config);
            }
            ocr.configure(&config);
            speed.configure(config.base_speed);
            speed.set_active(true);
            boost_runtime.on_start(&config, reset_requested);
            field_started = Instant::now();
            status::helper_begin(&mut config, reset_requested, pending_transition.is_none());
        }

        // A full backpack starts the return + travel sequence, and Pause in
        // the middle of that sequence resumes from the respawn on Start so the
        // character never ends up halfway along a route.
        if let Some(kind) = pending_transition {
            resume_step = None;
            ocr.deactivate();
            let rotated = pending_rotate_field;
            if config.status.gather_start > 0 {
                let reason = match kind {
                    TransitionKind::BackpackFull => "Bag Limit",
                    TransitionKind::FieldDone => "Time Limit",
                    TransitionKind::StartAtField => "Interrupted",
                };
                status::end_gather(&mut config, reason);
            }

            // Natro's priority loop runs Night/Mondo/Bugrun/Collect before
            // Boost/GoGather; collect actions may reset/travel on their own.
            let boost_interrupt = boost_runtime.gather_boost_interrupt(&config, unix_now());
            match run_collect_boundary(
                &mut input,
                &mut ocr,
                &mut ocr_armed,
                &mut config,
                &speed,
                &stop,
                &idle,
                &mut collect_runtime,
                boost_interrupt,
            )? {
                CollectBoundary::Interrupted => {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    continue;
                }
                CollectBoundary::Transition | CollectBoundary::Continue => {}
            }

            // Natro's Boost action runs before GoGather; free field boosters
            // and Boost Chaser's Coconut trip happen before field selection.
            match boost_runtime.run_any_booster(
                &mut input,
                &mut ocr,
                &mut ocr_armed,
                &mut config,
                &speed,
                &stop,
                &idle,
            ) {
                Ok(_) => {}
                Err(error) => {
                    log_warn!(config.account, "booster action failed: {error:#}");
                }
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if idle.load(Ordering::Relaxed) {
                continue;
            }

            let boost_override = match boost_runtime.select_boosted_field(&config) {
                Ok(field) => field,
                Err(error) => {
                    log_warn!(config.account, "boost chaser scan failed: {error:#}");
                    None
                }
            };
            if boost_override.is_none()
                && active_boost_override.is_some()
                && !rotated
                && kind == TransitionKind::StartAtField
            {
                config.apply_slot(usize::from(config.current_slot));
                ocr.configure(&config);
            }

            match run_transition(
                &mut input,
                &mut ocr,
                &mut ocr_armed,
                &mut config,
                &speed,
                &stop,
                &idle,
                &mut boost_runtime,
                kind,
                rotated,
                boost_override,
            )? {
                TransitionResult::Completed => {
                    pending_transition = None;
                    pending_rotate_field = false;
                    active_boost_override = boost_override;
                    if rotated {
                        if boost_override.is_some() {
                            let mut slot_config = config.clone();
                            slot_config.apply_slot(usize::from(config.current_slot));
                            user_gather = UserGatherSettings::from_config(&slot_config);
                        } else {
                            user_gather = UserGatherSettings::from_config(&config);
                        }
                    }
                    reset_gather_route(&config, &mut pattern_iter);
                    ocr.configure(&config);
                    resume_step = None;
                    let boost_interrupt = boost_runtime.gather_boost_interrupt(&config, unix_now());
                    let planter_result = if boost_interrupt {
                        PlanterBoundary::Continue
                    } else {
                        run_planter_boundary(
                            &mut input,
                            &mut ocr,
                            &mut ocr_armed,
                            &mut config,
                            &speed,
                            &stop,
                            &idle,
                            &mut planter_state,
                            &user_gather,
                            &mut pattern_iter,
                            false,
                        )?
                    };
                    match planter_result {
                        PlanterBoundary::Transition => {
                            pending_transition = Some(TransitionKind::StartAtField);
                            continue;
                        }
                        PlanterBoundary::Interrupted => {
                            if stop.load(Ordering::Relaxed) {
                                break;
                            }
                            pending_transition = Some(TransitionKind::StartAtField);
                            continue;
                        }
                        PlanterBoundary::Continue => {}
                    }
                    gather_start_unix = unix_now();
                    let arrival_field = config.field;
                    if let Err(error) = boost_runtime.on_arrival(
                        &mut input,
                        &mut config,
                        arrival_field,
                        &stop,
                        &idle,
                    ) {
                        log_warn!(config.account, "on-arrival boost check failed: {error:#}");
                    }
                    if config.ocr_enabled {
                        ocr.activate();
                    }
                    input.hold_left_button()?;
                    field_started = Instant::now();
                    log_info!(
                        config.account,
                        "arrived at {}; gathering route reset",
                        config.field.label()
                    );
                    status::begin_gather(&mut config);
                    continue;
                }
                TransitionResult::Interrupted => {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    // Pause in the middle of a transition restarts from the
                    // respawn on the next Start so the character never ends up
                    // halfway along a route.
                    pending_transition = Some(TransitionKind::StartAtField);
                    pending_rotate_field = false;
                    active_boost_override = boost_override;
                    if rotated {
                        user_gather = UserGatherSettings::from_config(&config);
                    }
                    continue;
                }
            }
        }

        if stop.load(Ordering::Relaxed) {
            break;
        }
        if idle.load(Ordering::Relaxed) {
            continue;
        }

        if !input.button_held() {
            input.hold_left_button()?;
        }
        if config.ocr_enabled && !ocr.is_active() {
            ocr.activate();
        }

        let current_field = config.field;
        if let Err(error) = boost_runtime.tick(
            &mut input,
            &mut config,
            current_field,
            HotbarState::Gathering,
            gather_start_unix,
            &stop,
            &idle,
        ) {
            log_warn!(config.account, "boost tick failed: {error:#}");
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if idle.load(Ordering::Relaxed) {
            continue;
        }
        if !input.button_held() {
            input.hold_left_button()?;
        }

        let scan_now = Instant::now();
        if scan_now.duration_since(last_night_scan) >= Duration::from_secs(1) {
            last_night_scan = scan_now;
            match update_night_detection(&config.display, &config.collect, &mut collect_runtime) {
                Ok(true) => status::record_status(
                    config.account,
                    &config.display,
                    &config.status,
                    "Detected",
                    "Night",
                ),
                Ok(false) => {}
                Err(error) => {
                    log_warn!(config.account, "night detection failed: {error:#}");
                }
            }
        }
        let now_unix = unix_now();
        let boost_interrupt = boost_runtime.gather_boost_interrupt(&config, now_unix);
        let collect_due = !boost_interrupt
            && (config
                .collect
                .night_interrupt(collect_runtime.check_night, now_unix, now_unix)
                || config.collect.mondo_interrupt(
                    now_unix,
                    boost_interrupt,
                    config.boost.last_guid,
                )
                || config.collect.bugrun_interrupt(now_unix)
                || config.collect.beesmas_interrupt(now_unix)
                || config.collect.memory_match_interrupt(now_unix));
        if collect_due {
            ocr.deactivate();
            input.release_all()?;
            match run_collect_boundary(
                &mut input,
                &mut ocr,
                &mut ocr_armed,
                &mut config,
                &speed,
                &stop,
                &idle,
                &mut collect_runtime,
                boost_interrupt,
            )? {
                CollectBoundary::Continue => {
                    if config.ocr_enabled {
                        ocr.activate();
                    }
                }
                CollectBoundary::Transition | CollectBoundary::Interrupted => {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    pending_transition = Some(TransitionKind::StartAtField);
                    continue;
                }
            }
        }

        if time_limit_reached(&config, field_started) {
            log_time_limit(&config);
            ocr.deactivate();
            input.release_all()?;
            pending_transition = Some(TransitionKind::FieldDone);
            pending_rotate_field = true;
            continue;
        }

        if let Some(pollen) = ocr.poll(&config, &mut ocr_armed)
            && handle_full_backpack(
                &mut input,
                &mut ocr,
                &mut ocr_armed,
                &mut config,
                &boost_runtime,
                pollen,
                &stop,
                &idle,
            )?
        {
            pending_transition = Some(TransitionKind::BackpackFull);
            pending_rotate_field = true;
            continue;
        }

        let mut step = next_step(&mut resume_step, &mut pattern_iter);
        let mut full_pollen = None;
        let mut time_up = false;
        let mut action_interrupted = false;

        if let Some((key, mut times)) = step.rotation {
            let is_interrupted = || stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed);
            while times > 0 {
                if is_interrupted() {
                    action_interrupted = true;
                    break;
                }
                let hold_ms = if matches!(key, TapKey::Comma | TapKey::Period) {
                    route::rotation_hold_ms(20, config.sensitivity)
                } else {
                    20
                };
                times -= 1;
                if !input.tap_key(key, Duration::from_millis(hold_ms), is_interrupted)?
                    || wait_interrupted(ROTATE_KEY_GAP, &is_interrupted)
                {
                    action_interrupted = true;
                    break;
                }
            }
            step.rotation = (times > 0).then_some((key, times));
        }
        if !action_interrupted && step.zoom_out_taps > 0 {
            let is_interrupted = || stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed);
            let mut remaining = step.zoom_out_taps;
            for _ in 0..step.zoom_out_taps {
                if is_interrupted() {
                    break;
                }
                remaining -= 1;
                if !input.tap_key(TapKey::O, Duration::from_millis(20), is_interrupted)?
                    || wait_interrupted(ROTATE_KEY_GAP, &is_interrupted)
                {
                    break;
                }
            }
            step.zoom_out_taps = remaining;
            action_interrupted = remaining > 0;
        }
        if !action_interrupted && (!step.keys.is_empty() || step.tiles > 0.0) {
            let keycodes = input.keycodes(step.keys);
            let remaining = {
                let mut poll = || {
                    if stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed) {
                        return true;
                    }
                    if let Some(pollen) = ocr.poll(&config, &mut ocr_armed) {
                        full_pollen = Some(pollen);
                        return true;
                    }
                    if time_limit_reached(&config, field_started) {
                        time_up = true;
                        return true;
                    }
                    false
                };
                input.walk_tiles(
                    &keycodes,
                    step.tiles,
                    || speed.speed_with_cap(step.haste_cap),
                    &mut poll,
                )?
            };
            if let Some(pollen) = full_pollen
                && handle_full_backpack(
                    &mut input,
                    &mut ocr,
                    &mut ocr_armed,
                    &mut config,
                    &boost_runtime,
                    pollen,
                    &stop,
                    &idle,
                )?
            {
                pending_transition = Some(TransitionKind::BackpackFull);
                pending_rotate_field = true;
                continue;
            }
            if time_up {
                log_time_limit(&config);
                ocr.deactivate();
                input.release_all()?;
                pending_transition = Some(TransitionKind::FieldDone);
                pending_rotate_field = true;
                continue;
            }
            if remaining > 0.0 {
                step.tiles = remaining;
                resume_step = Some(step);
                continue;
            }
            step.keys = &[];
            step.tiles = 0.0;
        }
        if action_interrupted {
            resume_step = Some(step);
            continue;
        }

        if let Some(wait) = step.wait {
            let remaining_wait = {
                let mut poll = || {
                    if stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed) {
                        return true;
                    }
                    if let Some(pollen) = ocr.poll(&config, &mut ocr_armed) {
                        full_pollen = Some(pollen);
                        return true;
                    }
                    if time_limit_reached(&config, field_started) {
                        time_up = true;
                        return true;
                    }
                    false
                };
                wait_for(wait, &mut poll)
            };
            if let Some(pollen) = full_pollen
                && handle_full_backpack(
                    &mut input,
                    &mut ocr,
                    &mut ocr_armed,
                    &mut config,
                    &boost_runtime,
                    pollen,
                    &stop,
                    &idle,
                )?
            {
                pending_transition = Some(TransitionKind::BackpackFull);
                pending_rotate_field = true;
                continue;
            }
            if time_up {
                log_time_limit(&config);
                ocr.deactivate();
                input.release_all()?;
                pending_transition = Some(TransitionKind::FieldDone);
                pending_rotate_field = true;
                continue;
            }
            if !remaining_wait.is_zero() {
                step.wait = Some(remaining_wait);
                resume_step = Some(step);
                continue;
            }
            step.wait = None;
        }

        if pattern_iter.take_cycle_finished() {
            if config.pattern != PatternKind::Stationary && config.drift_comp {
                drift_compensate(&mut input, &config, &stop, &idle)?;
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if idle.load(Ordering::Relaxed) {
                continue;
            }
            let boost_interrupt = boost_runtime.gather_boost_interrupt(&config, unix_now());
            let planter_result = if boost_interrupt {
                PlanterBoundary::Continue
            } else {
                run_planter_boundary(
                    &mut input,
                    &mut ocr,
                    &mut ocr_armed,
                    &mut config,
                    &speed,
                    &stop,
                    &idle,
                    &mut planter_state,
                    &user_gather,
                    &mut pattern_iter,
                    true,
                )?
            };
            match planter_result {
                PlanterBoundary::Transition => {
                    pending_transition = Some(TransitionKind::StartAtField);
                }
                PlanterBoundary::Interrupted => {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    pending_transition = Some(TransitionKind::StartAtField);
                }
                PlanterBoundary::Continue => {
                    match run_collect_boundary(
                        &mut input,
                        &mut ocr,
                        &mut ocr_armed,
                        &mut config,
                        &speed,
                        &stop,
                        &idle,
                        &mut collect_runtime,
                        boost_interrupt,
                    )? {
                        CollectBoundary::Transition => {
                            pending_transition = Some(TransitionKind::StartAtField);
                        }
                        CollectBoundary::Interrupted => {
                            if stop.load(Ordering::Relaxed) {
                                break;
                            }
                            pending_transition = Some(TransitionKind::StartAtField);
                        }
                        CollectBoundary::Continue => {}
                    }
                }
            }
        }
    }

    ocr.deactivate();
    status::helper_exit(&mut config);
    let _ = std::fs::remove_file(&control_path);
    input
        .release_all()
        .context("could not release gathered input")?;
    log_info!(config.account, "gather stopped, input released");
    Ok(())
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[allow(clippy::too_many_arguments)]
fn handle_full_backpack(
    input: &mut InputBackend,
    ocr: &mut OcrMonitor,
    ocr_armed: &mut bool,
    config: &mut GatherConfig,
    boost_runtime: &BoostRuntime,
    pollen: Pollen,
    stop: &AtomicBool,
    idle: &AtomicBool,
) -> Result<bool> {
    if let Some(key) = boost_runtime.micro_converter_key() {
        let now = unix_now();
        let elapsed = now.saturating_sub(config.boost.last_micro_converter);
        if elapsed > 30 {
            if BoostRuntime::use_micro_converter(key, input, stop, idle)? {
                config.boost.last_micro_converter = unix_now();
                save_boost_config(config);
                log_info!(
                    config.account,
                    "backpack full; used Micro-Converter hotbar key"
                );
                *ocr_armed = true;
            }
            return Ok(false);
        }
        if elapsed <= 10 {
            *ocr_armed = true;
            return Ok(false);
        }
    }
    log_full_backpack(config.account, pollen, config.field, config.return_method);
    ocr.deactivate();
    input.release_all()?;
    Ok(true)
}

fn apply_field_override(config: &mut GatherConfig, field: FieldKind) {
    let defaults = config.field_defaults(field);
    config.field = field;
    config.pattern = defaults.pattern;
    config.pattern_options = defaults.pattern_options;
    config.full_percent = defaults.full_percent;
    config.until_mins = defaults.until_mins;
    config.return_method = defaults.return_method;
    config.sprinkler_location = defaults.sprinkler_location;
    config.sprinkler_distance = defaults.sprinkler_distance;
    config.rotate_direction = defaults.rotate_direction;
    config.rotate_turns = defaults.rotate_turns;
    config.drift_comp = defaults.drift_comp;
}

fn announce(config: &GatherConfig) {
    log_info!(
        config.account,
        "gathering on {}: {} ({}), {} pattern, base speed {:.2} studs/s",
        config.display,
        config.field.label(),
        config.move_method.label(),
        config.pattern.label(),
        config.base_speed
    );
}

#[derive(Clone, PartialEq)]
struct UserGatherSettings {
    field: FieldKind,
    pattern: PatternKind,
    pattern_options: PatternOptions,
    full_percent: u32,
    until_mins: u32,
    return_method: ReturnMethod,
    sprinkler_location: SprinklerLocation,
    sprinkler_distance: u32,
    rotate_direction: RotateDirection,
    rotate_turns: u8,
    drift_comp: bool,
}

impl UserGatherSettings {
    fn from_config(config: &GatherConfig) -> Self {
        Self {
            field: config.field,
            pattern: config.pattern,
            pattern_options: config.pattern_options,
            full_percent: config.full_percent,
            until_mins: config.until_mins,
            return_method: config.return_method,
            sprinkler_location: config.sprinkler_location,
            sprinkler_distance: config.sprinkler_distance,
            rotate_direction: config.rotate_direction,
            rotate_turns: config.rotate_turns,
            drift_comp: config.drift_comp,
        }
    }
}

fn time_limit_reached(config: &GatherConfig, field_started: Instant) -> bool {
    config.until_mins > 0
        && field_started.elapsed() >= Duration::from_secs(u64::from(config.until_mins) * 60)
}

fn log_time_limit(config: &GatherConfig) {
    log_info!(
        config.account,
        "time limit reached after {} min in {}; rotating field",
        config.until_mins,
        config.field.label()
    );
}

enum PlanterBoundary {
    Continue,
    Transition,
    Interrupted,
}

enum CollectBoundary {
    Continue,
    Transition,
    Interrupted,
}

#[allow(clippy::too_many_arguments)]
fn run_collect_boundary(
    input: &mut InputBackend,
    ocr: &mut OcrMonitor,
    ocr_armed: &mut bool,
    config: &mut GatherConfig,
    speed: &SpeedMonitor,
    stop: &AtomicBool,
    idle: &AtomicBool,
    collect_runtime: &mut CollectRuntime,
    boost_interrupt: bool,
) -> Result<CollectBoundary> {
    let CollectTick {
        changed,
        interrupted,
    } = match run_collect_tick(
        input,
        ocr,
        ocr_armed,
        config,
        speed,
        stop,
        idle,
        collect_runtime,
        boost_interrupt,
    ) {
        Ok(tick) => tick,
        Err(error) => {
            log_warn!(config.account, "collect action failed: {error:#}");
            input.release_all()?;
            return Ok(CollectBoundary::Transition);
        }
    };
    if interrupted {
        return Ok(CollectBoundary::Interrupted);
    }
    if changed {
        return Ok(CollectBoundary::Transition);
    }
    Ok(CollectBoundary::Continue)
}

#[allow(clippy::too_many_arguments)]
fn run_planter_boundary(
    input: &mut InputBackend,
    ocr: &mut OcrMonitor,
    ocr_armed: &mut bool,
    config: &mut GatherConfig,
    speed: &SpeedMonitor,
    stop: &AtomicBool,
    idle: &AtomicBool,
    planter_state: &mut PlanterState,
    user_gather: &UserGatherSettings,
    pattern_iter: &mut PatternIter,
    new_gather_cycle: bool,
) -> Result<PlanterBoundary> {
    if config.planter.mode == PlanterMode::Off {
        return Ok(PlanterBoundary::Continue);
    }
    let PlanterTick {
        changed,
        interrupted,
    } = match run_planter_tick(
        input,
        ocr,
        ocr_armed,
        config,
        speed,
        stop,
        idle,
        planter_state,
    ) {
        Ok(tick) => tick,
        Err(error) => {
            log_warn!(config.account, "planter action failed: {error:#}");
            config.planter.mode = PlanterMode::Off;
            input.release_all()?;
            return Ok(PlanterBoundary::Interrupted);
        }
    };
    if interrupted {
        return Ok(PlanterBoundary::Interrupted);
    }
    let override_changed = if changed || new_gather_cycle {
        apply_manual_gather_override(config, planter_state, user_gather, true)
    } else {
        false
    };
    if changed || override_changed {
        reset_gather_route(config, pattern_iter);
        ocr.configure(config);
        return Ok(PlanterBoundary::Transition);
    }
    Ok(PlanterBoundary::Continue)
}

fn manual_gather_target(config: &GatherConfig, state: &PlanterState) -> Option<(usize, FieldKind)> {
    if config.planter.mode != PlanterMode::Manual || !config.planter.manual.gather_all {
        return None;
    }
    let eligible = [
        config.planter.manual.gather[0] && state.slots[0].field.is_some() && !state.slots[0].hold,
        config.planter.manual.gather[1] && state.slots[1].field.is_some() && !state.slots[1].hold,
        config.planter.manual.gather[2] && state.slots[2].field.is_some() && !state.slots[2].hold,
    ];
    if !eligible.iter().any(|value| *value) {
        return None;
    }
    let last = state.last_planter_gather_slot.clamp(1, 3) as usize;
    for step in 1..=3 {
        let slot = (last - 1 + step) % 3;
        if eligible[slot] {
            return state.slots[slot].field.map(|field| (slot, field));
        }
    }
    None
}

fn apply_manual_gather_override(
    config: &mut GatherConfig,
    state: &mut PlanterState,
    user: &UserGatherSettings,
    advance: bool,
) -> bool {
    let mut field = user.field;
    let mut pattern = user.pattern;
    let mut pattern_options = user.pattern_options;
    let mut full_percent = user.full_percent;
    let mut until_mins = user.until_mins;
    let mut return_method = user.return_method;
    let mut sprinkler_location = user.sprinkler_location;
    let mut sprinkler_distance = user.sprinkler_distance;
    let mut rotate_direction = user.rotate_direction;
    let mut rotate_turns = user.rotate_turns;
    let mut drift_comp = user.drift_comp;
    if let Some((slot, target_field)) = manual_gather_target(config, state) {
        if advance {
            state.last_planter_gather_slot = (slot + 1) as u32;
            if let Err(error) = state.save(config.account) {
                log_warn!(
                    config.account,
                    "could not save manual planter gather slot: {error:#}"
                );
            }
        }
        let defaults = config.field_defaults(target_field);
        field = target_field;
        pattern = defaults.pattern;
        pattern_options = defaults.pattern_options;
        full_percent = defaults.full_percent;
        until_mins = defaults.until_mins;
        return_method = defaults.return_method;
        sprinkler_location = defaults.sprinkler_location;
        sprinkler_distance = defaults.sprinkler_distance;
        rotate_direction = defaults.rotate_direction;
        rotate_turns = defaults.rotate_turns;
        drift_comp = defaults.drift_comp;
    }
    let changed = config.field != field
        || config.pattern != pattern
        || config.pattern_options != pattern_options
        || config.full_percent != full_percent
        || config.until_mins != until_mins
        || config.return_method != return_method
        || config.sprinkler_location != sprinkler_location
        || config.sprinkler_distance != sprinkler_distance
        || config.rotate_direction != rotate_direction
        || config.rotate_turns != rotate_turns
        || config.drift_comp != drift_comp;
    if changed {
        config.field = field;
        config.pattern = pattern;
        config.pattern_options = pattern_options;
        config.full_percent = full_percent;
        config.until_mins = until_mins;
        config.return_method = return_method;
        config.sprinkler_location = sprinkler_location;
        config.sprinkler_distance = sprinkler_distance;
        config.rotate_direction = rotate_direction;
        config.rotate_turns = rotate_turns;
        config.drift_comp = drift_comp;
    }
    changed
}

fn next_step(resume_step: &mut Option<Step>, pattern_iter: &mut PatternIter) -> Step {
    resume_step
        .take()
        .unwrap_or_else(|| pattern_iter.next().expect("patterns repeat forever"))
}

fn reset_gather_route(config: &GatherConfig, pattern_iter: &mut PatternIter) {
    *pattern_iter = PatternIter::with_options(config.pattern, config.pattern_options);
}

/// Waits for `duration` while polling Pause/Stop and OCR, returning the
/// remaining time if interrupted early.
fn wait_for(duration: Duration, interrupted: &mut impl FnMut() -> bool) -> Duration {
    let deadline = Instant::now() + duration;
    loop {
        if interrupted() {
            return deadline.saturating_duration_since(Instant::now());
        }
        let now = Instant::now();
        if now >= deadline {
            return Duration::ZERO;
        }
        thread::sleep((deadline - now).min(Duration::from_millis(20)));
    }
}

fn log_full_backpack(
    account: u32,
    pollen: Pollen,
    field: crate::core::route::FieldKind,
    return_method: ReturnMethod,
) {
    let travel = match return_method {
        ReturnMethod::Walk => "walking back to hive, then traveling to",
        ReturnMethod::Reset => "respawning and traveling to",
    };
    log_info!(
        account,
        "backpack full at {:.1}% ({}/{}), {} {}",
        pollen.percent(),
        pollen.current,
        pollen.capacity,
        travel,
        field.label()
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TransitionKind {
    StartAtField,
    BackpackFull,
    FieldDone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TransitionResult {
    Completed,
    Interrupted,
}

pub(crate) fn wait_interrupted(duration: Duration, interrupted: &impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + duration;
    loop {
        if interrupted() {
            return true;
        }
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        thread::sleep((deadline - now).min(Duration::from_millis(5)));
    }
}

fn cannon_visible(display: &str) -> bool {
    ocr::red_cannon_visible(display).unwrap_or(false)
}

fn is_sprinkler_pixel(rgb: &[u8]) -> bool {
    SPRINKLER_COLORS.iter().any(|color| {
        rgb[0].abs_diff(color[0]) <= SPRINKLER_COLOR_TOLERANCE
            && rgb[1].abs_diff(color[1]) <= SPRINKLER_COLOR_TOLERANCE
            && rgb[2].abs_diff(color[2]) <= SPRINKLER_COLOR_TOLERANCE
    })
}

/// Find the solid 11x13 neon-blue saturator template from Natro's
/// `nm_LocateSprinkler`, searching below the top 75 px of the HUD.
fn locate_sprinkler_in_ppm(ppm: &ocr::Ppm) -> Option<(usize, usize)> {
    if ppm.width < SPRINKLER_TEMPLATE_WIDTH
        || ppm.height < SPRINKLER_TOP_MARGIN + SPRINKLER_TEMPLATE_HEIGHT
    {
        return None;
    }
    let center_x = ppm.width / 2;
    let center_y = ppm.height / 2;
    let mut best: Option<((usize, usize), usize)> = None;
    for y in SPRINKLER_TOP_MARGIN..=ppm.height - SPRINKLER_TEMPLATE_HEIGHT {
        for x in 0..=ppm.width - SPRINKLER_TEMPLATE_WIDTH {
            let pixel = |dx: usize, dy: usize| {
                let offset = ((y + dy) * ppm.width + x + dx) * 3;
                &ppm.pixels[offset..offset + 3]
            };
            if !is_sprinkler_pixel(pixel(
                SPRINKLER_TEMPLATE_WIDTH / 2,
                SPRINKLER_TEMPLATE_HEIGHT / 2,
            )) {
                continue;
            }
            let mut matched = true;
            'template: for dy in 0..SPRINKLER_TEMPLATE_HEIGHT {
                for dx in 0..SPRINKLER_TEMPLATE_WIDTH {
                    if !is_sprinkler_pixel(pixel(dx, dy)) {
                        matched = false;
                        break 'template;
                    }
                }
            }
            if matched {
                let px = x + SPRINKLER_TEMPLATE_WIDTH / 2;
                let py = y + SPRINKLER_TEMPLATE_HEIGHT / 2;
                let distance = px.abs_diff(center_x).pow(2) + py.abs_diff(center_y).pow(2);
                if best.is_none_or(|(_, closest)| distance < closest) {
                    best = Some(((x, y), distance));
                }
            }
        }
    }
    best.map(|(position, _)| position)
}

fn capture_sprinkler(display: &str) -> Result<Option<(usize, usize, usize, usize)>> {
    let screenshot = ocr::capture_screen(display)?;
    let ppm = ocr::parse_ppm(&screenshot)?;
    Ok(locate_sprinkler_in_ppm(&ppm).map(|(x, y)| (x, y, ppm.width, ppm.height)))
}

/// Natro Macro `nm_fieldDriftCompensation`: if the saturator is outside the
/// centre box after a complete pattern cycle, walk towards it until the
/// camera puts it back in the box.
fn drift_compensate(
    input: &mut InputBackend,
    config: &GatherConfig,
    stop: &AtomicBool,
    idle: &AtomicBool,
) -> Result<()> {
    let interrupted = || stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed);
    if interrupted() {
        return Ok(());
    }
    let Ok(Some((_, _, width, height))) = capture_sprinkler(&config.display) else {
        return Ok(());
    };
    let win_up = (height as f64 / 2.14).floor() as usize;
    let win_down = (height as f64 / 1.88).floor() as usize;
    let win_left = (width as f64 / 2.14).floor() as usize;
    let win_right = (width as f64 / 1.88).floor() as usize;
    let left_key = input.keycodes(&[MovementKey::A]);
    let right_key = input.keycodes(&[MovementKey::D]);
    let forward_key = input.keycodes(&[MovementKey::W]);
    let back_key = input.keycodes(&[MovementKey::S]);

    for _ in 0..DRIFT_MAX_STEPS {
        if interrupted() {
            input.release_keys()?;
            return Ok(());
        }
        let mut located = match capture_sprinkler(&config.display) {
            Ok(location) => location,
            Err(_) => break,
        };
        if located.is_none() {
            for _ in 0..25 {
                if interrupted() {
                    input.release_keys()?;
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(20));
                located = match capture_sprinkler(&config.display) {
                    Ok(location) => location,
                    Err(_) => break,
                };
                if located.is_some() {
                    break;
                }
            }
        }
        let Some((x, y, _, _)) = located else {
            break;
        };
        let mut keys = Vec::new();
        if x < win_left {
            keys.push(left_key[0]);
        } else if x > win_right {
            keys.push(right_key[0]);
        }
        if y < win_up {
            keys.push(forward_key[0]);
        } else if y > win_down {
            keys.push(back_key[0]);
        }
        if keys.is_empty() {
            break;
        }
        input.press_keys(&keys)?;
        let interrupted = wait_interrupted(DRIFT_STEP, &interrupted);
        input.release_some(&keys)?;
        if interrupted {
            return Ok(());
        }
    }
    input.release_keys()?;
    Ok(())
}

pub(crate) fn zoom_out_camera(
    input: &mut InputBackend,
    times: u8,
    interrupted: &impl Fn() -> bool,
) -> Result<bool> {
    for _ in 0..times {
        if !input.tap_key(TapKey::O, RESPAWN_KEY_HOLD, interrupted)? {
            return Ok(false);
        }
        if wait_interrupted(Duration::from_millis(50), interrupted) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Natro Macro `nm_findHiveSlot`: after a walk-back path, hold Left until the
/// player's own hive prompt (`Make Honey` / `Collect Pollen`) is visible, then
/// retry with small Right corrections if the prompt was overrun.
pub(crate) fn find_hive_slot(
    input: &mut InputBackend,
    config: &GatherConfig,
    speed: &SpeedMonitor,
    interrupted: &impl Fn() -> bool,
) -> Result<bool> {
    if interrupted() {
        return Ok(false);
    }
    let prompt_visible = || ocr::hive_prompt_visible(&config.display).unwrap_or(false);
    let mut found = prompt_visible();
    if !found {
        let left = input.keycodes(&[MovementKey::A]);
        input.press_keys(&left)?;
        let started = Instant::now();
        while !interrupted() && started.elapsed() < Duration::from_secs(15) {
            if prompt_visible() {
                found = true;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        input.release_some(&left)?;
        if interrupted() {
            return Ok(false);
        }
    }

    if !found {
        log_warn!(
            config.account,
            "hive prompt was not found after walking back; restarting from respawn"
        );
        return Ok(false);
    }

    let right = input.keycodes(&[MovementKey::D]);
    for attempt in 1..=10 {
        if attempt == 10 {
            break;
        }
        if interrupted() {
            return Ok(false);
        }
        if wait_interrupted(Duration::from_millis(500), interrupted) {
            return Ok(false);
        }
        if prompt_visible() {
            return Ok(true);
        }
        input.walk_tiles(&right, 1.5, || speed.speed(), interrupted)?;
    }
    log_warn!(
        config.account,
        "hive prompt was not confirmed after walking back; restarting from respawn"
    );
    Ok(false)
}

/// Natro Macro `nm_gotoCannon`: jump up the ramp, slide right, hold Right
/// while watching for the prompt, then back up in 1.5-tile steps if the prompt
/// was overrun. Retries from the ramp up to 10 times. Returns `false` only
/// when Pause/Stop interrupted the approach.
fn run_to_cannon(
    input: &mut InputBackend,
    config: &GatherConfig,
    speed: &SpeedMonitor,
    interrupted: &impl Fn() -> bool,
) -> Result<bool> {
    let right = input.keycodes(&[MovementKey::D]);
    let left = input.keycodes(&[MovementKey::A]);
    let forward = input.keycodes(&[MovementKey::W]);
    let space = input.tap_keycode(TapKey::Space);

    for _ in 0..10 {
        if interrupted() {
            input.release_keys()?;
            return Ok(false);
        }
        input.release_keys()?;
        input.press_keys(&[space, right[0]])?;
        if wait_interrupted(CANNON_JUMP_HOLD, interrupted) {
            input.release_keys()?;
            return Ok(false);
        }
        input.release_some(&[space])?;
        input.wait_tiles(2.0, || speed.speed(), interrupted)?;
        if interrupted() {
            input.release_keys()?;
            return Ok(false);
        }
        input.release_some(&[right[0]])?;
        input.press_keys(&[forward[0], right[0]])?;
        input.wait_tiles(1.5, || speed.speed(), interrupted)?;
        if interrupted() {
            input.release_keys()?;
            return Ok(false);
        }
        input.release_some(&[forward[0], right[0]])?;

        input.press_keys(&[right[0]])?;
        let started = Instant::now();
        let mut found = false;
        while !interrupted() && started.elapsed() < CANNON_POLL_TIMEOUT {
            if cannon_visible(&config.display) {
                found = true;
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        input.release_some(&[right[0]])?;
        if interrupted() {
            input.release_keys()?;
            return Ok(false);
        }

        if found {
            let mut still_visible = false;
            for attempt in 1..=10 {
                if interrupted() {
                    input.release_keys()?;
                    return Ok(false);
                }
                if attempt == 10 {
                    break;
                }
                if wait_interrupted(Duration::from_millis(500), interrupted) {
                    input.release_keys()?;
                    return Ok(false);
                }
                if cannon_visible(&config.display) {
                    still_visible = true;
                    break;
                }
                input.walk_tiles(&left, 1.5, || speed.speed(), interrupted)?;
                if interrupted() {
                    input.release_keys()?;
                    return Ok(false);
                }
            }
            if still_visible {
                return Ok(true);
            }
        }

        // Natro's path-side nm_Reset + nm_gotoRamp before retrying.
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
        if !zoom_out_camera(input, 5, interrupted)? {
            return Ok(false);
        }
        for action in route::hive_to_ramp(config.hive_slot) {
            if let TravelAction::Walk { keys, tiles } = action {
                let keycodes = input.keycodes(keys);
                input.walk_tiles(&keycodes, tiles, || speed.speed(), interrupted)?;
            }
        }
    }

    Err(anyhow!(
        "cannon prompt was not detected after 10 approach attempts"
    ))
}

fn uses_walk_return(kind: TransitionKind, return_method: ReturnMethod) -> bool {
    matches!(
        kind,
        TransitionKind::BackpackFull | TransitionKind::FieldDone
    ) && return_method == ReturnMethod::Walk
}

#[allow(clippy::too_many_arguments)]
fn run_transition(
    input: &mut InputBackend,
    ocr: &mut OcrMonitor,
    ocr_armed: &mut bool,
    config: &mut GatherConfig,
    speed: &SpeedMonitor,
    stop: &AtomicBool,
    idle: &AtomicBool,
    boost_runtime: &mut BoostRuntime,
    kind: TransitionKind,
    rotate_field: bool,
    boost_override: Option<FieldKind>,
) -> Result<TransitionResult> {
    let interrupted = || stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed);
    input.release_all()?;
    if interrupted() {
        return Ok(TransitionResult::Interrupted);
    }

    let from_field = config.field;
    let from_options = config.route_options();
    let from_return_method = config.return_method;
    if rotate_field {
        config.advance_slot();
        config.save_rotation_state();
        ocr.configure(config);
    }
    if let Some(field) = boost_override {
        apply_field_override(config, field);
        ocr.configure(config);
        log_info!(
            config.account,
            "Boost Chaser selected {} (boosted field)",
            field.label()
        );
    }
    let to_field = config.field;
    let to_options = config.route_options();

    let afb_booster_ran = boost_runtime.needs_afb_booster();
    if !boost_runtime.run_afb_booster(input, ocr, ocr_armed, config, speed, to_field, stop, idle)? {
        return Ok(TransitionResult::Interrupted);
    }
    if interrupted() {
        return Ok(TransitionResult::Interrupted);
    }
    if let Err(error) = boost_runtime.detect_selected_field_boost(config, to_field) {
        log_warn!(config.account, "boosted field detection failed: {error:#}");
    }

    let mut whirligig_used = false;
    if matches!(
        kind,
        TransitionKind::BackpackFull | TransitionKind::FieldDone
    ) && !afb_booster_ran
        && boost_runtime.whirligig_key().is_some()
    {
        match boost_runtime.try_whirligig_return(input, config, stop, idle) {
            Ok(true) => whirligig_used = true,
            Ok(false) => {}
            Err(error) => log_warn!(config.account, "whirligig return failed: {error:#}"),
        }
        if interrupted() {
            return Ok(TransitionResult::Interrupted);
        }
    }

    let actions =
        if uses_walk_return(kind, from_return_method) && !afb_booster_ran && !whirligig_used {
            route::walk_return_to_field(
                from_field,
                to_field,
                config.hive_slot,
                config.hive_bees,
                config.sprinkler,
                config.move_method,
                config.base_speed,
                from_options,
                to_options,
            )
        } else {
            if !whirligig_used {
                for (key, after) in [
                    (TapKey::Escape, RESPAWN_KEY_GAP),
                    (TapKey::R, RESPAWN_KEY_GAP),
                    (TapKey::Enter, RESPAWN_WAIT),
                ] {
                    if !input.tap_key(key, RESPAWN_KEY_HOLD, interrupted)? {
                        return Ok(TransitionResult::Interrupted);
                    }
                    if wait_interrupted(after, &interrupted) {
                        return Ok(TransitionResult::Interrupted);
                    }
                }

                // Natro's hive camera reset ends with ZoomOut 5.
                if !zoom_out_camera(input, 5, &interrupted)? {
                    return Ok(TransitionResult::Interrupted);
                }
            }

            route::respawn_to_field(
                to_field,
                config.hive_slot,
                config.sprinkler,
                config.move_method,
                config.base_speed,
                to_options,
            )
        };
    let mut convert_hook = |input: &mut InputBackend, config: &mut GatherConfig| {
        boost_runtime.tick_convert(input, config, to_field, stop, idle)
    };
    if !execute_actions(
        input,
        ocr,
        ocr_armed,
        config,
        speed,
        actions,
        Some(&mut convert_hook),
        &interrupted,
    )? {
        return Ok(TransitionResult::Interrupted);
    }

    if interrupted() {
        return Ok(TransitionResult::Interrupted);
    }
    Ok(TransitionResult::Completed)
}

pub(crate) type ConvertHook<'a> =
    dyn FnMut(&mut InputBackend, &mut GatherConfig) -> Result<()> + 'a;

/// Execute Natro travel actions synchronously while polling Pause/Stop.
///
/// Returns `false` when interrupted before all actions finished. Planter
/// travel reuses this same executor so goto-planter paths share the cannon,
/// walk, sprinkler, and rotation handling with field routes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_actions(
    input: &mut InputBackend,
    ocr: &mut OcrMonitor,
    ocr_armed: &mut bool,
    config: &mut GatherConfig,
    speed: &SpeedMonitor,
    actions: Vec<TravelAction>,
    mut convert_hook: Option<&mut ConvertHook<'_>>,
    interrupted: &impl Fn() -> bool,
) -> Result<bool> {
    for action in actions {
        if interrupted() {
            return Ok(false);
        }
        match action {
            TravelAction::Walk { keys, tiles } => {
                let keycodes = input.keycodes(keys);
                input.walk_tiles(&keycodes, tiles, || speed.speed(), interrupted)?;
            }
            TravelAction::Advance { tiles } => {
                input.wait_tiles(tiles, || speed.speed(), interrupted)?;
            }
            TravelAction::Move { keys, millis } => {
                let keycodes = input.keycodes(keys);
                input.press_keys(&keycodes)?;
                let was_interrupted = wait_interrupted(Duration::from_millis(millis), interrupted);
                input.release_some(&keycodes)?;
                if was_interrupted {
                    return Ok(false);
                }
            }
            TravelAction::Hold { keys } => {
                let keycodes = input.keycodes(keys);
                input.press_keys(&keycodes)?;
            }
            TravelAction::Release { keys } => {
                let keycodes = input.keycodes(keys);
                input.release_some(&keycodes)?;
            }
            TravelAction::HoldTap { key } => {
                let keycode = input.tap_keycode(key);
                input.press_keys(&[keycode])?;
            }
            TravelAction::ReleaseTap { key } => {
                let keycode = input.tap_keycode(key);
                input.release_some(&[keycode])?;
            }
            TravelAction::Wait { millis } => {
                if wait_interrupted(Duration::from_millis(millis), interrupted) {
                    return Ok(false);
                }
            }
            TravelAction::Tap {
                key,
                times,
                hold_ms,
            } => {
                let hold_ms = if matches!(key, TapKey::Comma | TapKey::Period) {
                    route::rotation_hold_ms(hold_ms, config.sensitivity)
                } else {
                    hold_ms
                };
                for _ in 0..times {
                    if !input.tap_key(key, Duration::from_millis(hold_ms), interrupted)? {
                        return Ok(false);
                    }
                    if wait_interrupted(ROTATE_KEY_GAP, interrupted) {
                        return Ok(false);
                    }
                }
            }
            TravelAction::ConvertPollen => {
                if !input.tap_key(TapKey::E, CONVERT_KEY_HOLD, interrupted)? {
                    return Ok(false);
                }
                if wait_for_conversion(
                    input,
                    ocr,
                    config,
                    ocr_armed,
                    &mut convert_hook,
                    interrupted,
                )? {
                    return Ok(false);
                }
            }
            TravelAction::GoToCannon => {
                if !run_to_cannon(input, config, speed, interrupted)? {
                    input.release_all()?;
                    return Ok(false);
                }
            }
            TravelAction::FindHiveSlot => {
                if !find_hive_slot(input, config, speed, interrupted)? {
                    return Ok(false);
                }
            }
            TravelAction::JumpSprinkler => {
                let space = input.tap_keycode(TapKey::Space);
                let one = input.tap_keycode(TapKey::One);
                input.press_keys(&[space])?;
                if wait_interrupted(SPRINKLER_JUMP_DELAY, interrupted) {
                    input.release_some(&[space])?;
                    return Ok(false);
                }
                input.press_keys(&[one])?;
                if wait_interrupted(SPRINKLER_KEY_HOLD, interrupted) {
                    input.release_some(&[one, space])?;
                    return Ok(false);
                }
                input.release_some(&[one, space])?;
                if wait_interrupted(SPRINKLER_REST, interrupted) {
                    return Ok(false);
                }
            }
        }
    }
    if interrupted() {
        return Ok(false);
    }
    Ok(true)
}

/// Wait until OCR sees the backpack nearly empty after the interact key
/// started pollen conversion at the hive.
///
/// Returns `true` if Pause/Stop interrupted the wait. OCR runs on its own
/// thread here too, with a short interval so a long configured gather OCR
/// interval cannot delay departure. If OCR fails or the counter never drops,
/// the wait is bounded and travel continues instead of hanging forever.
fn wait_for_conversion(
    input: &mut InputBackend,
    ocr: &mut OcrMonitor,
    config: &mut GatherConfig,
    ocr_armed: &mut bool,
    convert_hook: &mut Option<&mut ConvertHook<'_>>,
    interrupted: &impl Fn() -> bool,
) -> Result<bool> {
    if interrupted() {
        return Ok(true);
    }
    status::begin_convert(config);
    if !config.ocr_enabled {
        let was_interrupted = wait_interrupted(CONVERT_NO_OCR_WAIT, interrupted);
        if !was_interrupted && let Some(hook) = convert_hook.as_mut() {
            hook(input, config)?;
        }
        status::end_convert(config, !was_interrupted);
        return Ok(interrupted());
    }

    ocr.set_interval_ms(config.ocr_interval_ms.min(CONVERT_CHECK_INTERVAL_MS));
    ocr.activate();
    let started = Instant::now();
    let mut saw_reading = false;
    let mut finished = false;

    while !interrupted() {
        if let Some(hook) = convert_hook.as_mut() {
            hook(input, config)?;
        }
        let _ = ocr.poll(config, ocr_armed);
        if let Some(pollen) = ocr.last_reading() {
            saw_reading = true;
            // Conversion should empty the backpack; allow a tiny OCR noise
            // margin so a misread digit in `0/...` is not treated as pollen.
            if pollen.percent() <= 1.0 {
                finished = true;
                break;
            }
        }

        let elapsed = started.elapsed();
        if !saw_reading && elapsed >= CONVERT_FIRST_READING_TIMEOUT {
            log_warn!(
                config.account,
                "OCR did not report conversion progress; continuing to travel"
            );
            break;
        }
        if saw_reading && elapsed >= CONVERT_TIMEOUT {
            log_warn!(
                config.account,
                "backpack still full after {} s conversion wait; continuing to travel",
                CONVERT_TIMEOUT.as_secs()
            );
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }

    ocr.deactivate();
    // Restore the normal gather OCR interval (and enabled switch).
    ocr.configure(config);
    if finished {
        log_info!(
            config.account,
            "backpack converted, continuing to {}",
            config.field.label()
        );
    }
    status::end_convert(config, finished);
    Ok(interrupted())
}

/// Reads the settings left by the GUI and applies them to `config`.
///
/// Returns whether the route has to start over: either Stop requested a reset
/// or one of the configured values actually changed.
fn apply_control_file(
    path: &std::path::Path,
    config: &mut GatherConfig,
    reset_requested: bool,
) -> bool {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return reset_requested,
        Err(error) => {
            log_warn!(config.account, "could not read control settings: {error}");
            return reset_requested;
        }
    };
    let _ = std::fs::remove_file(path);

    let previous = config.clone();
    match config.apply_control(&text) {
        Ok(()) => reset_requested || *config != previous,
        Err(error) => {
            log_warn!(
                config.account,
                "ignoring invalid control settings: {error:#}"
            );
            reset_requested
        }
    }
}

enum OcrEvent {
    Reading { epoch: u64, pollen: Pollen },
    Failure { epoch: u64, message: String },
}

/// Background Pollen OCR monitor.
///
/// The worker owns the blocking `grim`/`tesseract` calls so gathering never
/// pauses while a screenshot is being read. The main loop polls the receiver
/// between path legs and inside `InputBackend::walk`, so a full backpack is
/// noticed even during a long held leg. An epoch counter discards results
/// that were captured before Pause/Stop or before a transition.
pub(crate) struct OcrMonitor {
    account: u32,
    active: Arc<AtomicBool>,
    enabled: Arc<AtomicBool>,
    interval_ms: Arc<AtomicU64>,
    epoch: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    receiver: mpsc::Receiver<OcrEvent>,
    last_reading: Option<Pollen>,
    last_error: Option<(String, Instant)>,
}

impl OcrMonitor {
    fn spawn(display: String, account: u32) -> Self {
        let active = Arc::new(AtomicBool::new(false));
        let enabled = Arc::new(AtomicBool::new(true));
        let interval_ms = Arc::new(AtomicU64::new(crate::core::config::DEFAULT_OCR_INTERVAL_MS));
        let epoch = Arc::new(AtomicU64::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();

        let worker_active = Arc::clone(&active);
        let worker_enabled = Arc::clone(&enabled);
        let worker_interval = Arc::clone(&interval_ms);
        let worker_epoch = Arc::clone(&epoch);
        let worker_cancel = Arc::clone(&cancel);
        thread::spawn(move || {
            ocr_worker(
                display,
                worker_active,
                worker_enabled,
                worker_interval,
                worker_epoch,
                worker_cancel,
                sender,
            );
        });

        Self {
            account,
            active,
            enabled,
            interval_ms,
            epoch,
            cancel,
            receiver,
            last_reading: None,
            last_error: None,
        }
    }

    fn configure(&mut self, config: &GatherConfig) {
        self.enabled.store(config.ocr_enabled, Ordering::Relaxed);
        self.interval_ms
            .store(config.ocr_interval_ms, Ordering::Relaxed);
        if !config.ocr_enabled {
            self.deactivate();
        }
    }

    fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    fn set_interval_ms(&mut self, interval_ms: u64) {
        self.interval_ms
            .store(interval_ms.clamp(500, 300_000), Ordering::Relaxed);
    }

    fn last_reading(&self) -> Option<Pollen> {
        self.last_reading
    }

    fn activate(&mut self) {
        if self.active.load(Ordering::Relaxed) {
            return;
        }
        self.epoch.fetch_add(1, Ordering::Relaxed);
        while self.receiver.try_recv().is_ok() {}
        self.last_reading = None;
        self.active.store(true, Ordering::Relaxed);
    }

    pub(crate) fn deactivate(&mut self) {
        if !self.active.swap(false, Ordering::Relaxed) {
            return;
        }
        self.epoch.fetch_add(1, Ordering::Relaxed);
        self.last_reading = None;
    }

    /// Drain OCR results and return the reading that should trigger a reset.
    ///
    /// The trigger is armed once per full/empty cycle: after a full reading
    /// fires, another full reading is ignored until OCR observes the backpack
    /// below the threshold. This prevents an endless respawn loop if the
    /// backpack remains full (for example because resetting does not convert
    /// the pollen).
    fn poll(&mut self, config: &GatherConfig, armed: &mut bool) -> Option<Pollen> {
        let epoch = self.epoch.load(Ordering::Relaxed);
        loop {
            match self.receiver.try_recv() {
                Ok(OcrEvent::Reading {
                    epoch: event_epoch,
                    pollen,
                }) if event_epoch == epoch => {
                    self.last_error = None;
                    self.last_reading = Some(pollen);
                    if pollen.is_full(config.full_percent) {
                        if *armed {
                            *armed = false;
                            return Some(pollen);
                        }
                    } else {
                        *armed = true;
                    }
                }
                Ok(OcrEvent::Failure {
                    epoch: event_epoch,
                    message,
                }) if event_epoch == epoch => {
                    self.log_error(message);
                }
                Ok(_) => {}
                Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected) => return None,
            }
        }
    }

    fn log_error(&mut self, message: String) {
        let now = Instant::now();
        let should_log = match &self.last_error {
            Some((_, at)) => now.duration_since(*at) >= OCR_ERROR_REPEAT,
            None => true,
        };
        if should_log {
            log_warn!(self.account, "OCR unavailable: {message}");
            self.last_error = Some((message, now));
        }
    }
}

impl Drop for OcrMonitor {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn ocr_worker(
    display: String,
    active: Arc<AtomicBool>,
    enabled: Arc<AtomicBool>,
    interval_ms: Arc<AtomicU64>,
    epoch: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    sender: mpsc::Sender<OcrEvent>,
) {
    let mut last_capture: Option<Instant> = None;
    let mut was_running = false;

    while !cancel.load(Ordering::Relaxed) {
        let running = active.load(Ordering::Relaxed) && enabled.load(Ordering::Relaxed);
        if !running {
            was_running = false;
            last_capture = None;
            thread::sleep(Duration::from_millis(20));
            continue;
        }
        if !was_running {
            was_running = true;
            last_capture = None;
        }

        if let Some(last) = last_capture {
            let interval =
                Duration::from_millis(interval_ms.load(Ordering::Relaxed).clamp(500, 300_000));
            let now = Instant::now();
            let due = last + interval;
            if now < due {
                thread::sleep((due - now).min(Duration::from_millis(20)));
                continue;
            }
        }

        let run_epoch = epoch.load(Ordering::Relaxed);
        let event = match ocr::capture_pollen(&display) {
            Ok(pollen) => OcrEvent::Reading {
                epoch: run_epoch,
                pollen,
            },
            Err(error) => OcrEvent::Failure {
                epoch: run_epoch,
                message: format!("{error:#}"),
            },
        };
        if sender.send(event).is_err() {
            break;
        }
        last_capture = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::{TransitionKind, locate_sprinkler_in_ppm, next_step, uses_walk_return};
    use crate::core::ocr;
    use crate::core::patterns::{PatternIter, PatternKind};
    use crate::core::route::ReturnMethod;

    fn ppm_with_block(color: [u8; 3], block: Option<(usize, usize, usize)>) -> Vec<u8> {
        let (width, height) = (100, 160);
        let mut data = format!("P6\n{width} {height}\n255\n").into_bytes();
        let mut pixels = vec![0_u8; width * height * 3];
        if let Some((x0, y0, size)) = block {
            for y in y0..y0 + 13 {
                for x in x0..x0 + size {
                    let offset = (y * width + x) * 3;
                    pixels[offset..offset + 3].copy_from_slice(&color);
                }
            }
        }
        data.extend(pixels);
        data
    }

    #[test]
    fn locates_neon_sprinkler_template_below_hud() {
        let data = ppm_with_block([1, 216, 255], Some((40, 80, 11)));
        let ppm = ocr::parse_ppm(&data).unwrap();
        assert_eq!(locate_sprinkler_in_ppm(&ppm), Some((40, 80)));

        let data = ppm_with_block([142, 255, 255], Some((12, 90, 11)));
        let winter = ocr::parse_ppm(&data).unwrap();
        assert_eq!(locate_sprinkler_in_ppm(&winter), Some((12, 90)));

        let data = ppm_with_block([1, 216, 255], Some((40, 80, 10)));
        let partial = ocr::parse_ppm(&data).unwrap();
        assert_eq!(locate_sprinkler_in_ppm(&partial), None);
    }

    #[test]
    fn walk_return_is_only_used_for_full_backpack_walk() {
        assert!(uses_walk_return(
            TransitionKind::BackpackFull,
            ReturnMethod::Walk
        ));
        assert!(!uses_walk_return(
            TransitionKind::BackpackFull,
            ReturnMethod::Reset
        ));
        assert!(!uses_walk_return(
            TransitionKind::StartAtField,
            ReturnMethod::Walk
        ));
        assert!(!uses_walk_return(
            TransitionKind::StartAtField,
            ReturnMethod::Reset
        ));
    }

    #[test]
    fn interrupted_leg_resumes_before_advancing_the_pattern() {
        let mut pattern = PatternIter::new(PatternKind::Snake, 6);
        let mut resume = None;
        let first = next_step(&mut resume, &mut pattern);
        assert_eq!(first.tiles, 11.0);

        resume = Some(super::Step {
            keys: first.keys,
            tiles: 4.0,
            wait: None,
            haste_cap: first.haste_cap,
            rotation: None,
            zoom_out_taps: 0,
        });
        let resumed = next_step(&mut resume, &mut pattern);
        assert_eq!(resumed.keys, first.keys);
        assert_eq!(resumed.tiles, 4.0);

        let next = next_step(&mut resume, &mut pattern);
        assert_eq!(next.keys, &[crate::core::navigate::MovementKey::W]);
        assert_eq!(next.tiles, 1.0);
    }
}
