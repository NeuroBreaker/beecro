use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow};

use super::{
    env::runtime_dir,
    patterns::PatternKind,
    route::{FieldKind, SprinklerKind},
};

/// BSS has six hive slots. Slot 6 is the default used by Natro Macro.
pub const DEFAULT_HIVE_SLOT: u32 = 6;
pub const DEFAULT_OCR_INTERVAL_MS: u64 = 5_000;
pub const DEFAULT_FULL_PERCENT: u32 = 100;
/// Base BSS movement speed without temporary buffs, in studs per second.
pub const DEFAULT_BASE_SPEED: f64 = 28.0;
/// Roblox MouseSensitivity where 1.0 is the game default.
pub const DEFAULT_SENSITIVITY: f64 = 1.0;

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
    /// Roblox camera sensitivity, where 1.0 is the game default.
    pub sensitivity: f64,
    /// Field coverage pattern (Natro Macro style).
    pub pattern: PatternKind,
    /// Field whose Natro travel path is used after a respawn.
    pub field: FieldKind,
    /// Sprinkler placed after arriving at the field (None disables it).
    pub sprinkler: SprinklerKind,
    /// Hive slot (1..=6) used as the starting point for the field route.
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
            sensitivity: DEFAULT_SENSITIVITY,
            pattern,
            field: FieldKind::default(),
            sprinkler: SprinklerKind::default(),
            hive_slot: DEFAULT_HIVE_SLOT,
            ocr_enabled: true,
            ocr_interval_ms: DEFAULT_OCR_INTERVAL_MS,
            full_percent: DEFAULT_FULL_PERCENT,
        }
    }

    pub fn with_field(mut self, field: FieldKind) -> Self {
        self.field = field;
        self
    }

    pub fn with_sprinkler(mut self, sprinkler: SprinklerKind) -> Self {
        self.sprinkler = sprinkler;
        self
    }

    pub fn with_sensitivity(mut self, sensitivity: f64) -> Self {
        self.sensitivity = if sensitivity.is_finite() {
            sensitivity.clamp(0.01, 10.0)
        } else {
            DEFAULT_SENSITIVITY
        };
        self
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
    /// [hive_slot] [ocr_interval_ms] [full_percent] [on|off] [field]
    /// [sprinkler] [sensitivity]`.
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
        let parse_u32 = |index: usize, name: &str| -> Result<u32> {
            let raw = get(index, name)?;
            raw.parse::<u32>()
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
        let parse_optional_u32 = |index: usize, name: &str| -> Result<Option<u32>> {
            let Some(raw) = values.get(index) else {
                return Ok(None);
            };
            raw.parse::<u32>()
                .map(Some)
                .map_err(|error| anyhow!("invalid {name}: {error}"))
        };

        let pattern_name = get(4, "pattern")?;
        let pattern = PatternKind::parse(pattern_name)
            .ok_or_else(|| anyhow!("unknown pattern: {pattern_name}"))?;
        let hive_slot = parse_optional_u32(5, "hive slot")?.unwrap_or(DEFAULT_HIVE_SLOT);
        let ocr_interval_ms = parse_optional(6, "OCR interval")?.unwrap_or(DEFAULT_OCR_INTERVAL_MS);
        let full_percent =
            parse_optional_u32(7, "full backpack percentage")?.unwrap_or(DEFAULT_FULL_PERCENT);
        let ocr_enabled = match values.get(8) {
            Some(raw) => parse_switch(raw)
                .ok_or_else(|| anyhow!("invalid OCR switch: {raw} (expected on or off)"))?,
            None => true,
        };
        let field = match values.get(9) {
            Some(raw) => FieldKind::parse(raw).ok_or_else(|| anyhow!("unknown field: {raw}"))?,
            None => FieldKind::default(),
        };
        let sprinkler = match values.get(10) {
            Some(raw) => {
                SprinklerKind::parse(raw).ok_or_else(|| anyhow!("unknown sprinkler: {raw}"))?
            }
            None => SprinklerKind::default(),
        };
        let sensitivity = match values.get(11) {
            Some(raw) => raw
                .parse::<f64>()
                .map_err(|error| anyhow!("invalid sensitivity: {error}"))?,
            None => DEFAULT_SENSITIVITY,
        };

        Ok(Self::new(
            get(0, "display")?.to_owned(),
            parse_u32(1, "columns")?,
            parse_u32(2, "rows")?,
            parse_speed(3, "base speed")?,
            pattern,
        )
        .with_field(field)
        .with_sprinkler(sprinkler)
        .with_sensitivity(sensitivity)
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
            self.field.as_str().to_owned(),
            self.sprinkler.as_str().to_owned(),
            self.sensitivity.to_string(),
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
            "{} {} {} {} {} {} {} {} {} {} {}\n",
            self.cols,
            self.rows,
            self.base_speed,
            self.pattern.as_str(),
            self.hive_slot,
            self.ocr_interval_ms,
            self.full_percent,
            switch(self.ocr_enabled),
            self.field.as_str(),
            self.sprinkler.as_str(),
            self.sensitivity
        )
    }

    /// Where the GUI persists this account's settings between runs.
    pub fn settings_path(account: u32) -> Result<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .ok_or_else(|| anyhow!("neither XDG_CONFIG_HOME nor HOME is set"))?;
        Ok(base.join("beecro").join(format!("settings-{account}.toml")))
    }

    /// Loads persisted settings; missing or invalid files fall back to defaults.
    pub fn load_settings(account: u32) -> Option<Self> {
        let path = Self::settings_path(account).ok()?;
        Self::load_settings_file(&path)
    }

    pub fn save_settings(&self, account: u32) -> Result<()> {
        let path = Self::settings_path(account)?;
        self.save_settings_file(&path)
    }

    fn load_settings_file(path: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        let mut values = std::collections::HashMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, raw) = line.split_once('=')?;
            let raw = raw.trim();
            let raw = raw
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .unwrap_or(raw);
            values.insert(key.trim(), raw);
        }

        let number = |key: &str, default: u64| -> Option<u64> {
            match values.get(key) {
                Some(raw) => raw.parse().ok(),
                None => Some(default),
            }
        };
        let float = |key: &str, default: f64| -> Option<f64> {
            match values.get(key) {
                Some(raw) => raw.parse().ok(),
                None => Some(default),
            }
        };
        let pattern = match values.get("pattern") {
            Some(raw) => PatternKind::parse(raw)?,
            None => PatternKind::default(),
        };
        let field = match values.get("field") {
            Some(raw) => FieldKind::parse(raw)?,
            None => FieldKind::default(),
        };
        let sprinkler = match values.get("sprinkler") {
            Some(raw) => SprinklerKind::parse(raw)?,
            None => SprinklerKind::default(),
        };
        let ocr_enabled = match values.get("ocr_enabled") {
            Some(raw) => parse_switch(raw)?,
            None => true,
        };

        Some(
            Self::new(
                String::new(),
                u32::try_from(number("columns", 2)?).ok()?,
                u32::try_from(number("rows", 2)?).ok()?,
                float("base_speed", DEFAULT_BASE_SPEED)?,
                pattern,
            )
            .with_field(field)
            .with_sprinkler(sprinkler)
            .with_sensitivity(float("sensitivity", DEFAULT_SENSITIVITY)?)
            .with_hive_slot(u32::try_from(number("hive_slot", DEFAULT_HIVE_SLOT as u64)?).ok()?)
            .with_ocr(
                ocr_enabled,
                number("ocr_interval_ms", DEFAULT_OCR_INTERVAL_MS)?,
                u32::try_from(number("full_percent", DEFAULT_FULL_PERCENT as u64)?).ok()?,
            ),
        )
    }

    fn save_settings_file(&self, path: &Path) -> Result<()> {
        let parent = path.parent().context("settings path has no parent")?;
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(parent)
            .with_context(|| format!("could not create {}", parent.display()))?;
        let temporary = path.with_extension("tmp");
        let text = format!(
            concat!(
                "columns = {}\n",
                "rows = {}\n",
                "base_speed = {:?}\n",
                "sensitivity = {:?}\n",
                "pattern = \"{}\"\n",
                "field = \"{}\"\n",
                "sprinkler = \"{}\"\n",
                "hive_slot = {}\n",
                "ocr_enabled = {}\n",
                "ocr_interval_ms = {}\n",
                "full_percent = {}\n",
            ),
            self.cols,
            self.rows,
            self.base_speed,
            self.sensitivity,
            self.pattern.as_str(),
            self.field.as_str(),
            self.sprinkler.as_str(),
            self.hive_slot,
            self.ocr_enabled,
            self.ocr_interval_ms,
            self.full_percent,
        );
        fs::write(&temporary, text)
            .with_context(|| format!("could not write {}", temporary.display()))?;
        fs::rename(&temporary, path)
            .with_context(|| format!("could not replace {}", path.display()))?;
        Ok(())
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
        let parse_u32 = |index: usize, name: &str| -> Result<u32> {
            get(index, name)?
                .parse::<u32>()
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
        let parse_optional_u32 = |index: usize, name: &str| -> Result<Option<u32>> {
            let Some(raw) = values.get(index) else {
                return Ok(None);
            };
            raw.parse::<u32>()
                .map(Some)
                .map_err(|error| anyhow!("invalid {name}: {error}"))
        };

        let pattern_name = get(3, "pattern")?;
        let pattern = PatternKind::parse(pattern_name)
            .ok_or_else(|| anyhow!("unknown pattern: {pattern_name}"))?;
        let hive_slot = parse_optional_u32(4, "hive slot")?.unwrap_or(DEFAULT_HIVE_SLOT);
        let ocr_interval_ms = parse_optional(5, "OCR interval")?.unwrap_or(DEFAULT_OCR_INTERVAL_MS);
        let full_percent =
            parse_optional_u32(6, "full backpack percentage")?.unwrap_or(DEFAULT_FULL_PERCENT);
        let previous_switch = self.ocr_enabled;
        let ocr_enabled = match values.get(7) {
            Some(raw) => parse_switch(raw)
                .ok_or_else(|| anyhow!("invalid OCR switch: {raw} (expected on or off)"))?,
            None => previous_switch,
        };
        let field = match values.get(8) {
            Some(raw) => FieldKind::parse(raw).ok_or_else(|| anyhow!("unknown field: {raw}"))?,
            None => self.field,
        };
        let sprinkler = match values.get(9) {
            Some(raw) => {
                SprinklerKind::parse(raw).ok_or_else(|| anyhow!("unknown sprinkler: {raw}"))?
            }
            None => self.sprinkler,
        };
        let sensitivity = match values.get(10) {
            Some(raw) => raw
                .parse::<f64>()
                .map_err(|error| anyhow!("invalid sensitivity: {error}"))?,
            None => self.sensitivity,
        };

        *self = Self::new(
            self.display.clone(),
            parse_u32(0, "columns")?,
            parse_u32(1, "rows")?,
            parse_speed(2, "base speed")?,
            pattern,
        )
        .with_field(field)
        .with_sprinkler(sprinkler)
        .with_sensitivity(sensitivity)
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
    use super::{
        DEFAULT_FULL_PERCENT, DEFAULT_HIVE_SLOT, DEFAULT_OCR_INTERVAL_MS, DEFAULT_SENSITIVITY,
        GatherConfig,
    };
    use crate::core::patterns::PatternKind;
    use crate::core::route::{FieldKind, SprinklerKind};

    #[test]
    fn control_settings_round_trip() {
        let original = GatherConfig::new("wayland-1".into(), 8, 5, 28.0, PatternKind::Diamonds)
            .with_field(FieldKind::Sunflower)
            .with_sprinkler(SprinklerKind::Diamond)
            .with_sensitivity(1.5)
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
        assert!(
            updated
                .apply_control("4 3 28.0 Snake 6 5000 100 on PineTree NoSuch")
                .is_err()
        );
        assert!(
            updated
                .apply_control("4294967296 3 28.0 Snake 6 5000 100 on PineTree None")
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
        assert_eq!(config.field, FieldKind::PineTree);
        assert_eq!(config.sprinkler, SprinklerKind::None);
        assert_eq!(config.sensitivity, DEFAULT_SENSITIVITY);
        assert_eq!(config.hive_slot, DEFAULT_HIVE_SLOT);
        assert_eq!(config.ocr_interval_ms, DEFAULT_OCR_INTERVAL_MS);
        assert_eq!(config.full_percent, DEFAULT_FULL_PERCENT);
        assert!(config.ocr_enabled);
    }

    #[test]
    fn helper_arguments_round_trip() {
        let original = GatherConfig::new("wayland-2".into(), 6, 5, 32.2, PatternKind::Fork)
            .with_field(FieldKind::Coconut)
            .with_sprinkler(SprinklerKind::Golden)
            .with_sensitivity(0.75)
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
        assert_eq!(parsed.field, FieldKind::PineTree);
        assert_eq!(parsed.sprinkler, SprinklerKind::None);
        assert_eq!(parsed.sensitivity, DEFAULT_SENSITIVITY);
        assert!(parsed.ocr_enabled);
    }

    #[test]
    fn settings_file_round_trip() {
        let original = GatherConfig::new("".into(), 7, 4, 31.5, PatternKind::Diamonds)
            .with_field(FieldKind::Rose)
            .with_sprinkler(SprinklerKind::Supreme)
            .with_sensitivity(0.5)
            .with_hive_slot(2)
            .with_ocr(false, 3_000, 90);
        let path = std::env::temp_dir().join(format!(
            "beecro-settings-test-{}/settings.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());

        original.save_settings_file(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("columns = 7\n"));
        assert!(saved.contains("ocr_enabled = false\n"));
        assert_eq!(GatherConfig::load_settings_file(&path), Some(original));

        std::fs::write(&path, "broken").unwrap();
        assert_eq!(GatherConfig::load_settings_file(&path), None);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
