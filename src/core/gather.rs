use anyhow::{Context, Result};

use super::config::GatherConfig;
use super::navigate::FieldNavigator;
use super::wayland::InputBackend;

/// Entry point of the `beecro --gather ...` helper process.
///
/// The helper owns the virtual devices for its whole lifetime. Killing the
/// process therefore releases the left button and all keys, because the
/// compositor destroys the virtual devices when the Wayland connection closes.
pub fn run(config: GatherConfig) -> Result<()> {
    // This executable is a single-purpose helper, so setting the variable for
    // the process is safe and lets wayland-client pick the nested compositor.
    let display = &config.display;
    // SAFETY: this process is a single-purpose helper and no other thread
    // reads or writes environment variables.
    unsafe { std::env::set_var("WAYLAND_DISPLAY", display) };

    let mut input = InputBackend::connect().context("could not start input backend")?;
    input
        .hold_left_button()
        .context("could not hold the left mouse button")?;

    let mut navigator = FieldNavigator::new(config.cols, config.rows);
    let hold = std::time::Duration::from_millis(config.hold_ms);
    let delay = std::time::Duration::from_millis(config.delay_ms);

    eprintln!(
        "gathering on {display}: {}x{} field, {} ms taps, {} ms pauses",
        config.cols, config.rows, config.hold_ms, config.delay_ms
    );

    loop {
        let keycode = input.keycode(navigator.next());
        input.tap(keycode, hold)?;
        std::thread::sleep(delay);
    }
}
