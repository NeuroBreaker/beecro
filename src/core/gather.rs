use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, Result};
use signal_hook::{
    consts::signal::{SIGHUP, SIGINT, SIGTERM, SIGUSR1, SIGUSR2},
    flag::register,
};

use super::config::GatherConfig;
use super::patterns::{PathRunner, PatternIter};
use super::wayland::InputBackend;

/// Entry point of the `beecro --gather ...` helper process.
///
/// Signals from the GUI:
/// - SIGUSR1 — pause: release the key and the left button, keep the route
///   position and the virtual devices;
/// - SIGHUP — stop: release everything and discard the route position, so the
///   next Start begins from the centre with fresh settings;
/// - SIGUSR2 — start/resume: apply the settings written by the GUI to the
///   helper's control file and start walking;
/// - SIGTERM/SIGINT — release everything and exit.
///
/// Recreating the virtual keyboard on every Start makes the compositor send a
/// fresh keymap to Nightcap, which can crash it. Keeping a single helper alive
/// across Pause/Stop/Start avoids that entirely while still letting Start pick
/// up changes made in the GUI.
pub fn run(config: GatherConfig) -> Result<()> {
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
    input
        .hold_left_button()
        .context("could not hold the left mouse button")?;

    let mut path = PatternIter::new(config.pattern, 6);
    let mut runner = PathRunner::new(config.cols, config.rows);
    let mut milliseconds_per_tile = config.hold_ms;
    let interrupted = || stop.load(Ordering::Relaxed) || idle.load(Ordering::Relaxed);

    announce(&config);

    while !stop.load(Ordering::Relaxed) {
        if idle.load(Ordering::Relaxed) {
            input.release_all()?;
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }

        if start_requested.swap(false, Ordering::Relaxed) {
            let rebuild = apply_control_file(
                &control_path,
                &mut config,
                reset_route.swap(false, Ordering::Relaxed),
            );
            if rebuild {
                path = PatternIter::new(config.pattern, 6);
                runner = PathRunner::new(config.cols, config.rows);
                milliseconds_per_tile = config.hold_ms;
                announce(&config);
            }
        }

        if !input.button_held() {
            input.hold_left_button()?;
        }

        let step = runner.plan(path.next().expect("patterns repeat forever"));
        let keycodes = input.keycodes(&step.keys);
        let duration =
            Duration::from_millis((step.tiles * milliseconds_per_tile as f32).max(1.0) as u64);
        input.walk(&keycodes, duration, &interrupted)?;
    }

    let _ = std::fs::remove_file(&control_path);
    input
        .release_all()
        .context("could not release gathered input")?;
    eprintln!("gather stopped, input released");
    Ok(())
}

fn announce(config: &GatherConfig) {
    eprintln!(
        "gathering on {}: {}x{} field, {} pattern, {} ms per tile",
        config.display,
        config.cols,
        config.rows,
        config.pattern.label(),
        config.hold_ms
    );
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
