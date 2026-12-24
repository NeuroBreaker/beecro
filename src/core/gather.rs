use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use signal_hook::{
    consts::signal::{SIGHUP, SIGINT, SIGTERM, SIGUSR1, SIGUSR2},
    flag::register,
};

use super::buffs::SpeedMonitor;
use super::config::GatherConfig;
use super::navigate::MovementKey;
use super::ocr::{self, Pollen};
use super::patterns::{PathRunner, PatternIter, PatternKind, PlannedStep};
use super::route::{self, TravelAction};
use super::wayland::{InputBackend, TapKey};

const RESPAWN_KEY_HOLD: Duration = Duration::from_millis(50);
const RESPAWN_KEY_GAP: Duration = Duration::from_millis(300);
const RESPAWN_WAIT: Duration = Duration::from_millis(5_000);
const ROTATE_KEY_GAP: Duration = Duration::from_millis(20);
const CONVERT_KEY_HOLD: Duration = Duration::from_millis(100);
const SPRINKLER_JUMP_DELAY: Duration = Duration::from_millis(200);
const SPRINKLER_KEY_HOLD: Duration = Duration::from_millis(20);
const SPRINKLER_REST: Duration = Duration::from_millis(500);
const CANNON_JUMP_HOLD: Duration = Duration::from_millis(100);
const CANNON_SEARCH_STEP_TILES: f32 = 1.0;
// Natro's 10 jump cycles cover up to ~30 tiles right; with a single jump the
// crawl must cover the same remaining distance before giving up.
const CANNON_SEARCH_STEPS: usize = 30;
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
    let mut ocr = OcrMonitor::spawn(config.display.clone());
    ocr.configure(&config);
    let mut speed = SpeedMonitor::spawn(config.display.clone(), config.base_speed);
    speed.configure(config.base_speed);

    let mut pattern_iter = PatternIter::new(config.pattern, 6);
    let mut runner = PathRunner::new(config.cols, config.rows);
    let mut ocr_armed = true;
    let mut resume_step: Option<PlannedStep> = None;
    // Both a fresh Start and Start after Stop respawn and travel to the
    // selected field before running the pattern.
    let mut pending_transition = true;

    announce(&config);

    while !stop.load(Ordering::Relaxed) {
        if idle.load(Ordering::Relaxed) {
            input.release_all()?;
            ocr.deactivate();
            speed.set_active(false);
            thread::sleep(Duration::from_millis(10));
            continue;
        }

        if start_requested.swap(false, Ordering::Relaxed) {
            let reset_requested = reset_route.swap(false, Ordering::Relaxed);
            let previous_field = config.field;
            let previous_pattern = config.pattern;
            let previous_cols = config.cols;
            let previous_rows = config.rows;
            let rebuild = apply_control_file(&control_path, &mut config, reset_requested);
            if reset_requested
                || config.field != previous_field
                || config.pattern != previous_pattern
                || config.cols != previous_cols
                || config.rows != previous_rows
            {
                pending_transition = true;
                ocr_armed = true;
            }
            if rebuild {
                announce(&config);
            }
            ocr.configure(&config);
            speed.configure(config.base_speed);
            speed.set_active(true);
        }

        // A full backpack starts the respawn + travel sequence, and Pause in
        // the middle of that sequence resumes it from the respawn on Start so
        // the character never ends up halfway along a route.
        if pending_transition {
            resume_step = None;
            ocr.deactivate();
            match run_respawn_and_travel(
                &mut input,
                &mut ocr,
                &mut ocr_armed,
                &config,
                &speed,
                &stop,
                &idle,
            )? {
                TransitionResult::Completed => {
                    pending_transition = false;
                    reset_gather_route(&config, &mut pattern_iter, &mut runner);
                    if config.ocr_enabled {
                        ocr.activate();
                    }
                    input.hold_left_button()?;
                    eprintln!("arrived at {}; gathering route reset", config.field.label());
                    continue;
                }
                TransitionResult::Interrupted => {
                    if stop.load(Ordering::Relaxed) {
                        break;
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

        if let Some(pollen) = ocr.poll(&config, &mut ocr_armed) {
            log_full_backpack(pollen, config.field);
            ocr.deactivate();
            input.release_all()?;
            pending_transition = true;
            continue;
        }

        let mut step = next_step(&mut resume_step, &mut runner, &mut pattern_iter);
        let keycodes = input.keycodes(&step.keys);

        let mut full_pollen = None;
        let remaining = {
            let mut poll = || {
                if stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed) {
                    return true;
                }
                if let Some(pollen) = ocr.poll(&config, &mut ocr_armed) {
                    full_pollen = Some(pollen);
                    return true;
                }
                false
            };
            input.walk_tiles(&keycodes, step.tiles, || speed.speed(), &mut poll)?
        };

        if let Some(pollen) = full_pollen {
            log_full_backpack(pollen, config.field);
            ocr.deactivate();
            input.release_all()?;
            pending_transition = true;
            continue;
        }
        if remaining > 0.0 {
            step.tiles = remaining;
            resume_step = Some(step);
        }
    }

    ocr.deactivate();
    let _ = std::fs::remove_file(&control_path);
    input
        .release_all()
        .context("could not release gathered input")?;
    eprintln!("gather stopped, input released");
    Ok(())
}

fn announce(config: &GatherConfig) {
    eprintln!(
        "gathering on {}: {} ({}x{}), {} pattern, base speed {:.2} studs/s",
        config.display,
        config.field.label(),
        config.cols,
        config.rows,
        config.pattern.label(),
        config.base_speed
    );
}

fn next_step(
    resume_step: &mut Option<PlannedStep>,
    runner: &mut PathRunner,
    pattern_iter: &mut PatternIter,
) -> PlannedStep {
    resume_step
        .take()
        .unwrap_or_else(|| runner.plan(pattern_iter.next().expect("patterns repeat forever")))
}

fn reset_gather_route(
    config: &GatherConfig,
    pattern_iter: &mut PatternIter,
    runner: &mut PathRunner,
) {
    *pattern_iter = PatternIter::new(config.pattern, 6);
    *runner = if config.pattern == PatternKind::CornerXSnake {
        PathRunner::at_bottom_left(config.cols, config.rows)
    } else {
        PathRunner::new(config.cols, config.rows)
    };
}

fn log_full_backpack(pollen: Pollen, field: crate::core::route::FieldKind) {
    eprintln!(
        "backpack full at {:.1}% ({}/{}), respawning and traveling to {}",
        pollen.percent(),
        pollen.current,
        pollen.capacity,
        field.label()
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TransitionResult {
    Completed,
    Interrupted,
}

fn wait_interrupted(duration: Duration, interrupted: &impl Fn() -> bool) -> bool {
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

/// Natro Macro `nm_gotoCannon`: hop forward/right up the ramp and stop when
/// the cannon prompt appears at the top centre. Returns `false` only when
/// Pause/Stop interrupted the approach; an unreachable cannon is an error.
fn run_to_cannon(
    input: &mut InputBackend,
    config: &GatherConfig,
    speed: &SpeedMonitor,
    interrupted: &impl Fn() -> bool,
) -> Result<bool> {
    let right = input.keycodes(&[MovementKey::D]);
    let forward = input.keycodes(&[MovementKey::W]);
    let space = input.tap_keycode(TapKey::Space);

    if interrupted() {
        return Ok(false);
    }
    // One jump up the ramp, then slide right towards the cannon.
    input.press_keys(&[space, right[0]])?;
    if wait_interrupted(CANNON_JUMP_HOLD, interrupted) {
        return Ok(false);
    }
    input.release_some(&[space])?;
    input.wait_tiles(2.0, || speed.speed(), interrupted)?;
    if interrupted() {
        return Ok(false);
    }
    input.press_keys(&[forward[0]])?;
    input.wait_tiles(1.5, || speed.speed(), interrupted)?;
    input.release_all()?;
    if interrupted() {
        return Ok(false);
    }
    if cannon_visible(&config.display) {
        return Ok(true);
    }

    // A grim screenshot takes about a second on the nested compositor, so
    // stop before every prompt check instead of sliding while capturing.
    for _ in 0..CANNON_SEARCH_STEPS {
        if interrupted() {
            return Ok(false);
        }
        input.walk_tiles(
            &right,
            CANNON_SEARCH_STEP_TILES,
            || speed.speed(),
            interrupted,
        )?;
        if interrupted() {
            return Ok(false);
        }
        if cannon_visible(&config.display) {
            return Ok(true);
        }
    }

    Err(anyhow!(
        "cannon prompt was not detected after searching {:.0} tiles",
        CANNON_SEARCH_STEPS as f32 * CANNON_SEARCH_STEP_TILES
    ))
}

fn run_respawn_and_travel(
    input: &mut InputBackend,
    ocr: &mut OcrMonitor,
    ocr_armed: &mut bool,
    config: &GatherConfig,
    speed: &SpeedMonitor,
    stop: &AtomicBool,
    idle: &AtomicBool,
) -> Result<TransitionResult> {
    let interrupted = || stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed);
    input.release_all()?;
    if interrupted() {
        return Ok(TransitionResult::Interrupted);
    }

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

    // O zooms the camera out; two presses after respawn restore the route view.
    for _ in 0..2 {
        if !input.tap_key(TapKey::O, RESPAWN_KEY_HOLD, interrupted)? {
            return Ok(TransitionResult::Interrupted);
        }
        if wait_interrupted(RESPAWN_KEY_GAP, &interrupted) {
            return Ok(TransitionResult::Interrupted);
        }
    }

    let mut actions = route::respawn_to_field(config.field, config.hive_slot, config.sprinkler);
    actions.extend(route::pattern_start_route(
        config.pattern,
        config.field,
        config.cols,
        config.rows,
    ));
    for action in actions {
        if interrupted() {
            return Ok(TransitionResult::Interrupted);
        }
        match action {
            TravelAction::Walk { keys, tiles } => {
                let keycodes = input.keycodes(keys);
                input.walk_tiles(&keycodes, tiles, || speed.speed(), &interrupted)?;
            }
            TravelAction::Advance { tiles } => {
                input.wait_tiles(tiles, || speed.speed(), &interrupted)?;
            }
            TravelAction::Hold { keys } => {
                let keycodes = input.keycodes(keys);
                input.press_keys(&keycodes)?;
            }
            TravelAction::Release { keys } => {
                let keycodes = input.keycodes(keys);
                input.release_some(&keycodes)?;
            }
            TravelAction::Wait { millis } => {
                if wait_interrupted(Duration::from_millis(millis), &interrupted) {
                    return Ok(TransitionResult::Interrupted);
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
                        return Ok(TransitionResult::Interrupted);
                    }
                    if wait_interrupted(ROTATE_KEY_GAP, &interrupted) {
                        return Ok(TransitionResult::Interrupted);
                    }
                }
            }
            TravelAction::ConvertPollen => {
                if !input.tap_key(TapKey::E, CONVERT_KEY_HOLD, interrupted)? {
                    return Ok(TransitionResult::Interrupted);
                }
                if wait_for_conversion(ocr, config, ocr_armed, &interrupted) {
                    return Ok(TransitionResult::Interrupted);
                }
            }
            TravelAction::GoToCannon => {
                if !run_to_cannon(input, config, speed, &interrupted)? {
                    input.release_all()?;
                    return Ok(TransitionResult::Interrupted);
                }
            }
            TravelAction::JumpSprinkler => {
                let space = input.tap_keycode(TapKey::Space);
                let one = input.tap_keycode(TapKey::One);
                input.press_keys(&[space])?;
                if wait_interrupted(SPRINKLER_JUMP_DELAY, &interrupted) {
                    input.release_some(&[space])?;
                    return Ok(TransitionResult::Interrupted);
                }
                input.press_keys(&[one])?;
                if wait_interrupted(SPRINKLER_KEY_HOLD, &interrupted) {
                    input.release_some(&[one, space])?;
                    return Ok(TransitionResult::Interrupted);
                }
                input.release_some(&[one, space])?;
                if wait_interrupted(SPRINKLER_REST, &interrupted) {
                    return Ok(TransitionResult::Interrupted);
                }
            }
        }
    }

    if interrupted() {
        return Ok(TransitionResult::Interrupted);
    }
    Ok(TransitionResult::Completed)
}

/// Wait until OCR sees the backpack nearly empty after the interact key
/// started pollen conversion at the hive.
///
/// Returns `true` if Pause/Stop interrupted the wait. OCR runs on its own
/// thread here too, with a short interval so a long configured gather OCR
/// interval cannot delay departure. If OCR fails or the counter never drops,
/// the wait is bounded and travel continues instead of hanging forever.
fn wait_for_conversion(
    ocr: &mut OcrMonitor,
    config: &GatherConfig,
    ocr_armed: &mut bool,
    interrupted: &impl Fn() -> bool,
) -> bool {
    if interrupted() {
        return true;
    }
    if !config.ocr_enabled {
        return wait_interrupted(CONVERT_NO_OCR_WAIT, interrupted);
    }

    ocr.set_interval_ms(config.ocr_interval_ms.min(CONVERT_CHECK_INTERVAL_MS));
    ocr.activate();
    let started = Instant::now();
    let mut saw_reading = false;
    let mut finished = false;

    while !interrupted() {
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
            eprintln!("OCR did not report conversion progress; continuing to travel");
            break;
        }
        if saw_reading && elapsed >= CONVERT_TIMEOUT {
            eprintln!(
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
        eprintln!("backpack converted, continuing to {}", config.field.label());
    }
    interrupted()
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
            eprintln!("could not read control settings: {error}");
            return reset_requested;
        }
    };
    let _ = std::fs::remove_file(path);

    let previous = config.clone();
    match config.apply_control(&text) {
        Ok(()) => reset_requested || *config != previous,
        Err(error) => {
            eprintln!("ignoring invalid control settings: {error:#}");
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
struct OcrMonitor {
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
    fn spawn(display: String) -> Self {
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

    fn deactivate(&mut self) {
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
            eprintln!("OCR unavailable: {message}");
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
    use super::next_step;
    use crate::core::patterns::{PathRunner, PatternIter, PatternKind};

    #[test]
    fn interrupted_leg_resumes_before_advancing_the_pattern() {
        let mut runner = PathRunner::new(100, 100);
        let mut pattern = PatternIter::new(PatternKind::Snake, 6);
        let mut resume = None;
        let first = next_step(&mut resume, &mut runner, &mut pattern);
        assert_eq!(first.tiles, 11.0);

        resume = Some(super::PlannedStep {
            keys: first.keys.clone(),
            tiles: 4.0,
        });
        let resumed = next_step(&mut resume, &mut runner, &mut pattern);
        assert_eq!(resumed.keys, first.keys);
        assert_eq!(resumed.tiles, 4.0);

        let next = next_step(&mut resume, &mut runner, &mut pattern);
        assert_eq!(next.keys, vec![crate::core::navigate::MovementKey::S]);
        assert_eq!(next.tiles, 1.0);
    }
}
