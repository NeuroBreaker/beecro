use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow};

use super::{env::runtime_dir, patterns::PatternKind};

/// BSS has six hive slots. Slot 6 is the default used by Natro Macro.
pub const DEFAULT_HIVE_SLOT: u32 = 6;
pub const DEFAULT_OCR_INTERVAL_MS: u64 = 5_000;
pub const DEFAULT_FULL_PERCENT: u32 = 100;
/// Base BSS movement speed without temporary buffs, in studs per second.
pub const DEFAULT_BASE_SPEED: f64 = 28.0;

/// Everything the headless input helper needs to know.
///
/// The GUI passes these values on the command line when it spawns the helper,
/// so the helper is a completely standalone process: it does not need the GTK
/// app, the nested Sway IPC socket or any shared memory to do its job.
#[derive(Clone, Debug, PartialEq)]
pub struct GatherConfig {
    /// WAYLAND_DISPLAY of the nested Sway that hosts the game.
    pub display: String,
    /// Number of horizontal cells of the field.
    pub cols: u32,
    /// Number of vertical cells of the field.
    pub rows: u32,
    /// Base BSS movement speed (without temporary buffs), in studs/s.
    pub base_speed: f64,
    /// Field coverage pattern (Natro Macro style).
    pub pattern: PatternKind,
    /// Hive slot (1..=6) used as the starting point for the Pine Tree route.
    pub hive_slot: u32,
    /// Whether the Pollen counter is read with OCR while gathering.
    pub ocr_enabled: bool,
    /// Pause between two OCR readings, in milliseconds.
    pub ocr_interval_ms: u64,
    /// The backpack counts as full at this percentage of pollen capacity.
    pub full_percent: u32,
}

impl GatherConfig {
    pub fn new(
        display: String,
        cols: u32,
        rows: u32,
        base_speed: f64,
        pattern: PatternKind,
    ) -> Self {
        let base_speed = if base_speed.is_finite() {
            base_speed.clamp(1.0, 500.0)
        } else {
            DEFAULT_BASE_SPEED
        };
        Self {
            display,
            cols: cols.max(2),
            rows: rows.max(2),
            base_speed,
            pattern,
            hive_slot: DEFAULT_HIVE_SLOT,
            ocr_enabled: true,
            ocr_interval_ms: DEFAULT_OCR_INTERVAL_MS,
            full_percent: DEFAULT_FULL_PERCENT,
        }
    }

    pub fn with_hive_slot(mut self, hive_slot: u32) -> Self {
        self.hive_slot = hive_slot.clamp(1, 6);
        self
    }

    pub fn with_ocr(mut self, enabled: bool, interval_ms: u64, full_percent: u32) -> Self {
        self.ocr_enabled = enabled;
        self.ocr_interval_ms = interval_ms.clamp(500, 300_000);
        self.full_percent = full_percent.clamp(1, 100);
        self
    }

    pub fn with_display(mut self, display: String) -> Self {
        self.display = display;
        self
    }

    /// Returns `Ok(Some(config))` when this process was started as
    /// `beecro --gather <display> <cols> <rows> <base_speed> <pattern>
    /// [hive_slot] [ocr_interval_ms] [full_percent] [on|off]`.
    pub fn from_args() -> Result<Option<Self>> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let Some(position) = args.iter().position(|arg| arg == "--gather") else {
            return Ok(None);
        };

        Self::from_helper_values(&args[position + 1..]).map(Some)
    }

    fn from_helper_values(values: &[String]) -> Result<Self> {
        let get = |index: usize, name: &str| -> Result<&str> {
            values
                .get(index)
                .map(String::as_str)
                .ok_or_else(|| anyhow!("missing {name} for --gather"))
        };
        let parse = |index: usize, name: &str| -> Result<u64> {
            let raw = get(index, name)?;
            raw.parse::<u64>()
                .map_err(|error| anyhow!("invalid {name}: {error}"))
        };
        let parse_speed = |index: usize, name: &str| -> Result<f64> {
            let raw = get(index, name)?;
            raw.parse::<f64>()
                .map_err(|error| anyhow!("invalid {name}: {error}"))
        };
        let parse_optional = |index: usize, name: &str| -> Result<Option<u64>> {
            let Some(raw) = values.get(index) else {
                return Ok(None);
            };
            raw.parse::<u64>()
                .map(Some)
                .map_err(|error| anyhow!("invalid {name}: {error}"))
        };

        let pattern_name = get(4, "pattern")?;
        let pattern = PatternKind::parse(pattern_name)
            .ok_or_else(|| anyhow!("unknown pattern: {pattern_name}"))?;
        let hive_slot = parse_optional(5, "hive slot")?.unwrap_or(DEFAULT_HIVE_SLOT as u64) as u32;
        let ocr_interval_ms = parse_optional(6, "OCR interval")?.unwrap_or(DEFAULT_OCR_INTERVAL_MS);
        let full_percent = parse_optional(7, "full backpack percentage")?
            .unwrap_or(DEFAULT_FULL_PERCENT as u64) as u32;
        let ocr_enabled = match values.get(8) {
            Some(raw) => parse_switch(raw)
                .ok_or_else(|| anyhow!("invalid OCR switch: {raw} (expected on or off)"))?,
            None => true,
        };

        Ok(Self::new(
            get(0, "display")?.to_owned(),
            parse(1, "columns")? as u32,
            parse(2, "rows")? as u32,
            parse_speed(3, "base speed")?,
            pattern,
        )
        .with_hive_slot(hive_slot)
        .with_ocr(ocr_enabled, ocr_interval_ms, full_percent))
    }

    /// Command line arguments used to spawn a fresh helper process.
    pub fn cli_args(&self) -> Vec<String> {
        vec![
            "--gather".to_owned(),
            self.display.clone(),
            self.cols.to_string(),
            self.rows.to_string(),
            self.base_speed.to_string(),
            self.pattern.as_str().to_owned(),
            self.hive_slot.to_string(),
            self.ocr_interval_ms.to_string(),
            self.full_percent.to_string(),
            switch(self.ocr_enabled).to_owned(),
        ]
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
            "{} {} {} {} {} {} {} {}\n",
            self.cols,
            self.rows,
            self.base_speed,
            self.pattern.as_str(),
            self.hive_slot,
            self.ocr_interval_ms,
            self.full_percent,
            switch(self.ocr_enabled)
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
        let parse_speed = |index: usize, name: &str| -> Result<f64> {
            get(index, name)?
                .parse::<f64>()
                .map_err(|error| anyhow!("invalid {name}: {error}"))
        };
        let parse_optional = |index: usize, name: &str| -> Result<Option<u64>> {
            let Some(raw) = values.get(index) else {
                return Ok(None);
            };
            raw.parse::<u64>()
                .map(Some)
                .map_err(|error| anyhow!("invalid {name}: {error}"))
        };

        let pattern_name = get(3, "pattern")?;
        let pattern = PatternKind::parse(pattern_name)
            .ok_or_else(|| anyhow!("unknown pattern: {pattern_name}"))?;
        let hive_slot = parse_optional(4, "hive slot")?.unwrap_or(DEFAULT_HIVE_SLOT as u64) as u32;
        let ocr_interval_ms = parse_optional(5, "OCR interval")?.unwrap_or(DEFAULT_OCR_INTERVAL_MS);
        let full_percent = parse_optional(6, "full backpack percentage")?
            .unwrap_or(DEFAULT_FULL_PERCENT as u64) as u32;
        let previous_switch = self.ocr_enabled;
        let ocr_enabled = match values.get(7) {
            Some(raw) => parse_switch(raw)
                .ok_or_else(|| anyhow!("invalid OCR switch: {raw} (expected on or off)"))?,
            None => previous_switch,
        };

        *self = Self::new(
            self.display.clone(),
            parse(0, "columns")? as u32,
            parse(1, "rows")? as u32,
            parse_speed(2, "base speed")?,
            pattern,
        )
        .with_hive_slot(hive_slot)
        .with_ocr(ocr_enabled, ocr_interval_ms, full_percent);
        Ok(())
    }
}

fn switch(enabled: bool) -> &'static str {
    if enabled { "on" } else { "off" }
}

fn parse_switch(raw: &str) -> Option<bool> {
    match raw.to_ascii_lowercase().as_str() {
        "on" | "true" | "1" | "yes" => Some(true),
        "off" | "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_FULL_PERCENT, DEFAULT_HIVE_SLOT, DEFAULT_OCR_INTERVAL_MS, GatherConfig};
    use crate::core::patterns::PatternKind;

    #[test]
    fn control_settings_round_trip() {
        let original = GatherConfig::new("wayland-1".into(), 8, 5, 28.0, PatternKind::Diamonds)
            .with_hive_slot(3)
            .with_ocr(true, 2_500, 97);
        let mut updated = GatherConfig::new("wayland-1".into(), 4, 3, 32.2, PatternKind::Snake);

        updated.apply_control(&original.control_line()).unwrap();
        assert_eq!(updated, original);

        assert!(updated.apply_control("4 3").is_err());
        assert!(updated.apply_control("4 3 28.0 NoSuch").is_err());
        assert!(
            updated
                .apply_control("4 3 28.0 Snake 6 5000 100 maybe")
                .is_err()
        );
    }

    #[test]
    fn default_settings_fill_omitted_fields() {
        let mut config = GatherConfig::new("wayland-1".into(), 4, 3, 32.2, PatternKind::Snake);
        config.apply_control("5 4 28.0 Lines").unwrap();
        assert_eq!(config.cols, 5);
        assert_eq!(config.rows, 4);
        assert_eq!(config.base_speed, 28.0);
        assert_eq!(config.pattern, PatternKind::Lines);
        assert_eq!(config.hive_slot, DEFAULT_HIVE_SLOT);
        assert_eq!(config.ocr_interval_ms, DEFAULT_OCR_INTERVAL_MS);
        assert_eq!(config.full_percent, DEFAULT_FULL_PERCENT);
        assert!(config.ocr_enabled);
    }

    #[test]
    fn helper_arguments_round_trip() {
        let original = GatherConfig::new("wayland-2".into(), 6, 5, 32.2, PatternKind::Fork)
            .with_hive_slot(2)
            .with_ocr(false, 7_000, 95);
        let args = original.cli_args();
        assert_eq!(args[0], "--gather");
        let parsed = GatherConfig::from_helper_values(&args[1..]).unwrap();
        assert_eq!(parsed, original);

        let defaults = vec![
            "wayland-2".to_owned(),
            "6".to_owned(),
            "5".to_owned(),
            "32.2".to_owned(),
            "Snake".to_owned(),
        ];
        let parsed = GatherConfig::from_helper_values(&defaults).unwrap();
        assert_eq!(parsed.hive_slot, DEFAULT_HIVE_SLOT);
        assert!(parsed.ocr_enabled);
    }
}
