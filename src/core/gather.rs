use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result};
use signal_hook::{
    consts::signal::{SIGINT, SIGTERM, SIGUSR1, SIGUSR2},
    flag::register,
};

use super::config::GatherConfig;
use super::patterns::{PathRunner, PatternIter};
use super::wayland::InputBackend;

/// Entry point of the `beecro --gather ...` helper process.
///
/// Signals from the GUI:
/// - SIGUSR1 — pause: release the key and the left button, keep the virtual
///   devices (and therefore the game's keymap) alive;
/// - SIGUSR2 — resume: press the button again and continue walking;
/// - SIGTERM/SIGINT — release everything and exit.
///
/// Recreating the virtual keyboard on every Start makes the compositor send a
/// fresh keymap to Nightcap, which can crash it. Keeping a single helper alive
/// across Pause/Start avoids that entirely.
pub fn run(config: GatherConfig) -> Result<()> {
    // SAFETY: this process is a single-purpose helper and no other thread
    // reads or writes environment variables.
    unsafe { std::env::set_var("WAYLAND_DISPLAY", &config.display) };

    let stop = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));

    for (signal, flag) in [
        (SIGTERM, Arc::clone(&stop)),
        (SIGINT, Arc::clone(&stop)),
        (SIGUSR1, Arc::clone(&paused)),
    ] {
        register(signal, flag)
            .with_context(|| format!("could not install handler for {signal}"))?;
    }
    // SIGUSR2 clears the pause flag instead of setting it.
    let resume = Arc::clone(&paused);
    // SAFETY: the handler only performs an atomic store, which is async-signal-safe.
    unsafe {
        signal_hook::low_level::register(SIGUSR2, move || resume.store(false, Ordering::Relaxed))
            .context("could not install SIGUSR2 handler")?;
    }

    let mut input = InputBackend::connect().context("could not start input backend")?;
    input
        .hold_left_button()
        .context("could not hold the left mouse button")?;

    let mut path = PatternIter::new(config.pattern, 6);
    let mut runner = PathRunner::new(config.cols, config.rows);
    let milliseconds_per_tile = config.hold_ms;
    let interrupted = || stop.load(Ordering::Relaxed) || paused.load(Ordering::Relaxed);

    eprintln!(
        "gathering on {}: {}x{} field, {} pattern, {} ms per tile",
        config.display,
        config.cols,
        config.rows,
        config.pattern.label(),
        config.hold_ms
    );

    while !stop.load(Ordering::Relaxed) {
        if paused.load(Ordering::Relaxed) {
            input.release_all()?;
            std::thread::sleep(std::time::Duration::from_millis(10));
            continue;
        }
        if !input.button_held() {
            input.hold_left_button()?;
        }

        let step = runner.plan(path.next().expect("patterns repeat forever"));
        let keycodes = input.keycodes(&step.keys);
        let duration = std::time::Duration::from_millis(
            (step.tiles * milliseconds_per_tile as f32).max(1.0) as u64,
        );
        input.walk(&keycodes, duration, &interrupted)?;
    }

    input
        .release_all()
        .context("could not release gathered input")?;
    eprintln!("gather stopped, input released");
    Ok(())
}
