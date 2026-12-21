use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result};
use signal_hook::{
    consts::signal::{SIGINT, SIGTERM},
    flag::register,
};

use super::config::GatherConfig;
use super::navigate::FieldNavigator;
use super::wayland::InputBackend;

/// Entry point of the `beecro --gather ...` helper process.
///
/// On SIGTERM/SIGINT (sent by Pause/Stop) the helper releases the pressed key
/// and the left button before exiting, so the game is never left with stuck
/// input. If the process is killed outright, the compositor still destroys its
/// virtual devices, but an explicit release is much more reliable.
pub fn run(config: GatherConfig) -> Result<()> {
    // SAFETY: this process is a single-purpose helper and no other thread
    // reads or writes environment variables.
    unsafe { std::env::set_var("WAYLAND_DISPLAY", &config.display) };

    let stop = Arc::new(AtomicBool::new(false));
    let _term = register(SIGTERM, Arc::clone(&stop)).context("could not install SIGTERM handler")?;
    let _interrupt =
        register(SIGINT, Arc::clone(&stop)).context("could not install SIGINT handler")?;

    let mut input = InputBackend::connect().context("could not start input backend")?;
    input
        .hold_left_button()
        .context("could not hold the left mouse button")?;

    let mut navigator = FieldNavigator::new(config.cols, config.rows);
    let hold = std::time::Duration::from_millis(config.hold_ms);

    eprintln!(
        "gathering on {}: {}x{} field, {} ms taps",
        config.display, config.cols, config.rows, config.hold_ms
    );

    while !stop.load(Ordering::Relaxed) {
        let keycode = input.keycode(navigator.next());
        input.tap(keycode, hold, &stop)?;
    }

    input.release_all().context("could not release gathered input")?;
    eprintln!("gather stopped, input released");
    Ok(())
}
