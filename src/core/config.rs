use anyhow::{Result, anyhow};

/// Everything the headless input helper needs to know.
///
/// The GUI passes these values on the command line when it spawns the helper,
/// so the helper is a completely standalone process: it does not need the GTK
/// app, the nested Sway IPC socket or any shared memory to do its job.
#[derive(Clone, Debug)]
pub struct GatherConfig {
    /// WAYLAND_DISPLAY of the nested Sway that hosts the game.
    pub display: String,
    /// Number of horizontal cells of the field.
    pub cols: u32,
    /// Number of vertical cells of the field.
    pub rows: u32,
    /// How long one W/A/S/D key stays pressed.
    pub hold_ms: u64,
    /// Idle time between two key presses.
    pub delay_ms: u64,
}

impl GatherConfig {
    pub fn new(display: String, cols: u32, rows: u32, hold_ms: u64, delay_ms: u64) -> Self {
        Self {
            display,
            // The navigator needs a rectangle with at least two cells on each
            // axis so that it can always make a bounded turn.
            cols: cols.max(2),
            rows: rows.max(2),
            hold_ms: hold_ms.clamp(40, 5_000),
            delay_ms: delay_ms.clamp(0, 5_000),
        }
    }

    /// Returns `Ok(Some(config))` when this process was started as
    /// `beecro --gather <display> <cols> <rows> <hold_ms> <delay_ms>`.
    pub fn from_args() -> Result<Option<Self>> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let Some(position) = args.iter().position(|arg| arg == "--gather") else {
            return Ok(None);
        };

        let values = &args[position + 1..];
        let get = |index: usize, name: &str| -> Result<String> {
            values
                .get(index)
                .cloned()
                .ok_or_else(|| anyhow!("missing {name} for --gather"))
        };

        let parse = |index: usize, name: &str| -> Result<u64> {
            let raw = get(index, name)?;
            raw.parse::<u64>()
                .map_err(|error| anyhow!("invalid {name}: {error}"))
        };

        Ok(Some(Self::new(
            get(0, "display")?,
            parse(1, "columns")? as u32,
            parse(2, "rows")? as u32,
            parse(3, "hold time")?,
            parse(4, "delay")?,
        )))
    }
}
