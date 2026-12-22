use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow};

use super::{env::runtime_dir, patterns::PatternKind};

/// Everything the headless input helper needs to know.
///
/// The GUI passes these values on the command line when it spawns the helper,
/// so the helper is a completely standalone process: it does not need the GTK
/// app, the nested Sway IPC socket or any shared memory to do its job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GatherConfig {
    /// WAYLAND_DISPLAY of the nested Sway that hosts the game.
    pub display: String,
    /// Number of horizontal cells of the field.
    pub cols: u32,
    /// Number of vertical cells of the field.
    pub rows: u32,
    /// How long one tile of a path leg is held.
    pub hold_ms: u64,
    /// Field coverage pattern (Natro Macro style).
    pub pattern: PatternKind,
}

impl GatherConfig {
    pub fn new(display: String, cols: u32, rows: u32, hold_ms: u64, pattern: PatternKind) -> Self {
        Self {
            display,
            cols: cols.max(2),
            rows: rows.max(2),
            hold_ms: hold_ms.clamp(40, 5_000),
            pattern,
        }
    }

    /// Returns `Ok(Some(config))` when this process was started as
    /// `beecro --gather <display> <cols> <rows> <hold_ms> <pattern>`.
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

        let pattern_name = get(4, "pattern")?;
        let pattern = PatternKind::parse(&pattern_name)
            .ok_or_else(|| anyhow!("unknown pattern: {pattern_name}"))?;

        Ok(Some(Self::new(
            get(0, "display")?,
            parse(1, "columns")? as u32,
            parse(2, "rows")? as u32,
            parse(3, "hold time")?,
            pattern,
        )))
    }

    /// Where the GUI leaves fresh settings for an already running helper.
    ///
    /// Each helper owns a file named after its pid, so a new Start simply
    /// overwrites the previous settings instead of queueing control messages.
    pub fn control_path(pid: u32) -> Result<PathBuf> {
        let dir = Path::new(&runtime_dir()?).join("beecro");
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&dir)
            .with_context(|| format!("could not create {}", dir.display()))?;
        Ok(dir.join(format!("gather-{pid}.conf")))
    }

    /// Settings as written to `control_path` by the GUI.
    pub fn control_line(&self) -> String {
        format!(
            "{} {} {} {}\n",
            self.cols,
            self.rows,
            self.hold_ms,
            self.pattern.as_str()
        )
    }

    /// Applies settings written by the GUI, keeping the helper's display.
    pub fn apply_control(&mut self, text: &str) -> Result<()> {
        let values: Vec<&str> = text.split_whitespace().collect();
        let get = |index: usize, name: &str| -> Result<&str> {
            values
                .get(index)
                .copied()
                .ok_or_else(|| anyhow!("missing {name} in control settings"))
        };
        let parse = |index: usize, name: &str| -> Result<u64> {
            get(index, name)?
                .parse::<u64>()
                .map_err(|error| anyhow!("invalid {name}: {error}"))
        };

        let pattern_name = get(3, "pattern")?;
        let pattern = PatternKind::parse(pattern_name)
            .ok_or_else(|| anyhow!("unknown pattern: {pattern_name}"))?;

        *self = Self::new(
            self.display.clone(),
            parse(0, "columns")? as u32,
            parse(1, "rows")? as u32,
            parse(2, "hold time")?,
            pattern,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::GatherConfig;
    use crate::core::patterns::PatternKind;

    #[test]
    fn control_settings_round_trip() {
        let original = GatherConfig::new("wayland-1".into(), 8, 5, 180, PatternKind::Diamonds);
        let mut updated = GatherConfig::new("wayland-1".into(), 4, 3, 320, PatternKind::Snake);

        updated.apply_control(&original.control_line()).unwrap();
        assert_eq!(updated, original);

        assert!(updated.apply_control("4 3").is_err());
        assert!(updated.apply_control("4 3 100 NoSuch").is_err());
    }
}
