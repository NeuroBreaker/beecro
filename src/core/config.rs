use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow};

use super::{
    env::runtime_dir,
    patterns::{PatternKind, PatternOptions, PatternSize},
    planters::PlanterConfig,
    route::{FieldKind, MoveMethod, ReturnMethod, SprinklerKind},
};

/// BSS has six hive slots. Slot 6 is the default used by Natro Macro.
pub const DEFAULT_HIVE_SLOT: u32 = 6;
pub const DEFAULT_OCR_INTERVAL_MS: u64 = 5_000;
pub const DEFAULT_FULL_PERCENT: u32 = 95;
/// Base BSS movement speed without temporary buffs, in studs per second.
pub const DEFAULT_BASE_SPEED: f64 = 28.0;
/// Roblox MouseSensitivity where 1.0 is the game default.
pub const DEFAULT_SENSITIVITY: f64 = 1.0;
/// Number of bees in the hive, used by Natro's route branch thresholds.
pub const DEFAULT_HIVE_BEES: u32 = 50;

/// Everything the headless input helper needs to know.
///
/// The GUI passes these values on the command line when it spawns the helper,
/// so the helper is a completely standalone process: it does not need the GTK
/// app, the nested Sway IPC socket or any shared memory to do its job.
#[derive(Clone, Debug, PartialEq)]
pub struct GatherConfig {
    /// Account number used to tag log lines.
    pub account: u32,
    /// WAYLAND_DISPLAY of the nested Sway that hosts the game.
    pub display: String,
    /// Base BSS movement speed (without temporary buffs), in studs/s.
    pub base_speed: f64,
    /// Roblox camera sensitivity, where 1.0 is the game default.
    pub sensitivity: f64,
    /// Field coverage pattern (Natro Macro style).
    pub pattern: PatternKind,
    /// Natro Macro pattern size, repetitions and direction options.
    pub pattern_options: PatternOptions,
    /// Field whose Natro travel path is used after a respawn.
    pub field: FieldKind,
    /// Natro movement method for field and planter routes (Cannon or Walk).
    pub move_method: MoveMethod,
    /// How a full backpack returns to the hive (Walk or Reset).
    pub return_method: ReturnMethod,
    /// Number of bees in the hive (0..=50), used by route branches.
    pub hive_bees: u32,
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
    /// Natro Macro planter settings (automatic/manual planters and timer UI).
    pub planter: PlanterConfig,
}

impl GatherConfig {
    pub fn new(account: u32, display: String, base_speed: f64, pattern: PatternKind) -> Self {
        let base_speed = if base_speed.is_finite() {
            base_speed.clamp(1.0, 500.0)
        } else {
            DEFAULT_BASE_SPEED
        };
        let field = FieldKind::default();
        Self {
            account,
            display,
            base_speed,
            sensitivity: DEFAULT_SENSITIVITY,
            pattern,
            pattern_options: field.defaults().pattern_options,
            field,
            move_method: MoveMethod::default(),
            return_method: ReturnMethod::default(),
            hive_bees: DEFAULT_HIVE_BEES,
            sprinkler: SprinklerKind::default(),
            hive_slot: DEFAULT_HIVE_SLOT,
            ocr_enabled: true,
            ocr_interval_ms: DEFAULT_OCR_INTERVAL_MS,
            full_percent: DEFAULT_FULL_PERCENT,
            planter: PlanterConfig::default(),
        }
    }

    pub fn with_planter(mut self, planter: PlanterConfig) -> Self {
        self.planter = planter;
        self
    }

    pub fn with_field(mut self, field: FieldKind) -> Self {
        self.field = field;
        self
    }

    pub fn with_pattern_options(mut self, options: PatternOptions) -> Self {
        self.pattern_options = PatternOptions {
            reps: options.reps.clamp(1, 9),
            ..options
        };
        self
    }

    pub fn with_move_method(mut self, move_method: MoveMethod) -> Self {
        self.move_method = move_method;
        self
    }

    pub fn with_return_method(mut self, return_method: ReturnMethod) -> Self {
        self.return_method = return_method;
        self
    }

    pub fn with_hive_bees(mut self, hive_bees: u32) -> Self {
        self.hive_bees = hive_bees.min(50);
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
    /// `beecro --gather <display> <base_speed> <pattern>
    /// [hive_slot] [ocr_interval_ms] [full_percent] [on|off] [field]
    /// [sprinkler] [sensitivity] [move_method] [hive_bees]
    /// [pattern_size] [pattern_reps] [facing_corner] [invert_fb] [invert_lr]
    /// [account] [return_method] [planter_settings]`.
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

        let pattern_name = get(2, "pattern")?;
        let pattern = PatternKind::parse(pattern_name)
            .ok_or_else(|| anyhow!("unknown pattern: {pattern_name}"))?;
        let hive_slot = parse_optional_u32(3, "hive slot")?.unwrap_or(DEFAULT_HIVE_SLOT);
        let ocr_interval_ms = parse_optional(4, "OCR interval")?.unwrap_or(DEFAULT_OCR_INTERVAL_MS);
        let ocr_enabled = match values.get(6) {
            Some(raw) => parse_switch(raw)
                .ok_or_else(|| anyhow!("invalid OCR switch: {raw} (expected on or off)"))?,
            None => true,
        };
        let field = match values.get(7) {
            Some(raw) => FieldKind::parse(raw).ok_or_else(|| anyhow!("unknown field: {raw}"))?,
            None => FieldKind::default(),
        };
        let field_defaults = field.defaults();
        let full_percent = parse_optional_u32(5, "full backpack percentage")?
            .unwrap_or(field_defaults.full_percent);
        let sprinkler = match values.get(8) {
            Some(raw) => {
                SprinklerKind::parse(raw).ok_or_else(|| anyhow!("unknown sprinkler: {raw}"))?
            }
            None => SprinklerKind::default(),
        };
        let sensitivity = match values.get(9) {
            Some(raw) => raw
                .parse::<f64>()
                .map_err(|error| anyhow!("invalid sensitivity: {error}"))?,
            None => DEFAULT_SENSITIVITY,
        };
        let move_method = match values.get(10) {
            Some(raw) => {
                MoveMethod::parse(raw).ok_or_else(|| anyhow!("unknown move method: {raw}"))?
            }
            None => MoveMethod::default(),
        };
        let hive_bees = parse_optional_u32(11, "hive bees")?.unwrap_or(DEFAULT_HIVE_BEES);
        let pattern_size = match values.get(12) {
            Some(raw) => {
                PatternSize::parse(raw).ok_or_else(|| anyhow!("unknown pattern size: {raw}"))?
            }
            None => field_defaults.pattern_options.size,
        };
        let pattern_reps =
            parse_optional_u32(13, "pattern reps")?.unwrap_or(field_defaults.pattern_options.reps);
        let parse_option_switch = |index: usize, name: &str, default: bool| -> Result<bool> {
            match values.get(index) {
                Some(raw) => parse_switch(raw)
                    .ok_or_else(|| anyhow!("invalid {name}: {raw} (expected on or off)")),
                None => Ok(default),
            }
        };
        let pattern_options = PatternOptions {
            size: pattern_size,
            reps: pattern_reps,
            facing_corner: parse_option_switch(
                14,
                "facing corner",
                field_defaults.pattern_options.facing_corner,
            )?,
            invert_fb: parse_option_switch(
                15,
                "invert F/B",
                field_defaults.pattern_options.invert_fb,
            )?,
            invert_lr: parse_option_switch(
                16,
                "invert L/R",
                field_defaults.pattern_options.invert_lr,
            )?,
        };
        let account = parse_optional_u32(17, "account")?.unwrap_or(1);
        let return_method = match values.get(18) {
            Some(raw) => {
                ReturnMethod::parse(raw).ok_or_else(|| anyhow!("unknown return method: {raw}"))?
            }
            None => ReturnMethod::default(),
        };
        let planter = match values.get(19) {
            Some(raw) => PlanterConfig::decode(raw)?,
            None => PlanterConfig::default(),
        };

        Ok(Self::new(
            account,
            get(0, "display")?.to_owned(),
            parse_speed(1, "base speed")?,
            pattern,
        )
        .with_field(field)
        .with_sprinkler(sprinkler)
        .with_sensitivity(sensitivity)
        .with_hive_slot(hive_slot)
        .with_move_method(move_method)
        .with_return_method(return_method)
        .with_hive_bees(hive_bees)
        .with_pattern_options(pattern_options)
        .with_ocr(ocr_enabled, ocr_interval_ms, full_percent)
        .with_planter(planter))
    }

    /// Command line arguments used to spawn a fresh helper process.
    pub fn cli_args(&self) -> Vec<String> {
        vec![
            "--gather".to_owned(),
            self.display.clone(),
            self.base_speed.to_string(),
            self.pattern.as_str().to_owned(),
            self.hive_slot.to_string(),
            self.ocr_interval_ms.to_string(),
            self.full_percent.to_string(),
            switch(self.ocr_enabled).to_owned(),
            self.field.as_str().to_owned(),
            self.sprinkler.as_str().to_owned(),
            self.sensitivity.to_string(),
            self.move_method.as_str().to_owned(),
            self.hive_bees.to_string(),
            self.pattern_options.size.as_str().to_owned(),
            self.pattern_options.reps.to_string(),
            switch(self.pattern_options.facing_corner).to_owned(),
            switch(self.pattern_options.invert_fb).to_owned(),
            switch(self.pattern_options.invert_lr).to_owned(),
            self.account.to_string(),
            self.return_method.as_str().to_owned(),
            self.planter.encode(),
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
            "{} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}\n",
            self.base_speed,
            self.pattern.as_str(),
            self.hive_slot,
            self.ocr_interval_ms,
            self.full_percent,
            switch(self.ocr_enabled),
            self.field.as_str(),
            self.sprinkler.as_str(),
            self.sensitivity,
            self.move_method.as_str(),
            self.hive_bees,
            self.pattern_options.size.as_str(),
            self.pattern_options.reps,
            switch(self.pattern_options.facing_corner),
            switch(self.pattern_options.invert_fb),
            switch(self.pattern_options.invert_lr),
            self.account,
            self.return_method.as_str(),
            self.planter.encode()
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
        Self::load_settings_file(&path, account)
    }

    pub fn save_settings(&self, account: u32) -> Result<()> {
        let path = Self::settings_path(account)?;
        self.save_settings_file(&path)
    }

    fn load_settings_file(path: &Path, account: u32) -> Option<Self> {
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
        let field = match values.get("field") {
            Some(raw) => FieldKind::parse(raw)?,
            None => FieldKind::default(),
        };
        let field_defaults = field.defaults();
        let pattern = match values.get("pattern") {
            Some(raw) => PatternKind::parse(raw)?,
            None => field_defaults.pattern,
        };
        let sprinkler = match values.get("sprinkler") {
            Some(raw) => SprinklerKind::parse(raw)?,
            None => SprinklerKind::default(),
        };
        let move_method = match values.get("move_method") {
            Some(raw) => MoveMethod::parse(raw)?,
            None => MoveMethod::default(),
        };
        let return_method = match values.get("return_method") {
            Some(raw) => ReturnMethod::parse(raw)?,
            None => ReturnMethod::default(),
        };
        let ocr_enabled = match values.get("ocr_enabled") {
            Some(raw) => parse_switch(raw)?,
            None => true,
        };
        let pattern_size = match values.get("pattern_size") {
            Some(raw) => PatternSize::parse(raw)?,
            None => field_defaults.pattern_options.size,
        };
        let pattern_reps = u32::try_from(number(
            "pattern_reps",
            field_defaults.pattern_options.reps as u64,
        )?)
        .ok()?;
        let bool_setting = |key: &str, default: bool| -> Option<bool> {
            match values.get(key) {
                Some(raw) => parse_switch(raw),
                None => Some(default),
            }
        };
        let planter = match values.get("planters") {
            Some(raw) => PlanterConfig::decode(raw).ok()?,
            None => PlanterConfig::default(),
        };

        Some(
            Self::new(
                account,
                String::new(),
                float("base_speed", DEFAULT_BASE_SPEED)?,
                pattern,
            )
            .with_field(field)
            .with_move_method(move_method)
            .with_return_method(return_method)
            .with_hive_bees(u32::try_from(number("hive_bees", DEFAULT_HIVE_BEES as u64)?).ok()?)
            .with_sprinkler(sprinkler)
            .with_sensitivity(float("sensitivity", DEFAULT_SENSITIVITY)?)
            .with_hive_slot(u32::try_from(number("hive_slot", DEFAULT_HIVE_SLOT as u64)?).ok()?)
            .with_pattern_options(PatternOptions {
                size: pattern_size,
                reps: pattern_reps,
                facing_corner: bool_setting(
                    "pattern_facing_corner",
                    field_defaults.pattern_options.facing_corner,
                )?,
                invert_fb: bool_setting(
                    "pattern_invert_fb",
                    field_defaults.pattern_options.invert_fb,
                )?,
                invert_lr: bool_setting(
                    "pattern_invert_lr",
                    field_defaults.pattern_options.invert_lr,
                )?,
            })
            .with_ocr(
                ocr_enabled,
                number("ocr_interval_ms", DEFAULT_OCR_INTERVAL_MS)?,
                u32::try_from(number("full_percent", field_defaults.full_percent as u64)?).ok()?,
            )
            .with_planter(planter),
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
                "base_speed = {:?}\n",
                "sensitivity = {:?}\n",
                "pattern = \"{}\"\n",
                "pattern_size = \"{}\"\n",
                "pattern_reps = {}\n",
                "pattern_facing_corner = {}\n",
                "pattern_invert_fb = {}\n",
                "pattern_invert_lr = {}\n",
                "field = \"{}\"\n",
                "move_method = \"{}\"\n",
                "return_method = \"{}\"\n",
                "hive_bees = {}\n",
                "sprinkler = \"{}\"\n",
                "hive_slot = {}\n",
                "ocr_enabled = {}\n",
                "ocr_interval_ms = {}\n",
                "full_percent = {}\n",
                "planters = \"{}\"\n",
            ),
            self.base_speed,
            self.sensitivity,
            self.pattern.as_str(),
            self.pattern_options.size.as_str(),
            self.pattern_options.reps,
            self.pattern_options.facing_corner,
            self.pattern_options.invert_fb,
            self.pattern_options.invert_lr,
            self.field.as_str(),
            self.move_method.as_str(),
            self.return_method.as_str(),
            self.hive_bees,
            self.sprinkler.as_str(),
            self.hive_slot,
            self.ocr_enabled,
            self.ocr_interval_ms,
            self.full_percent,
            self.planter.encode(),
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

        let pattern_name = get(1, "pattern")?;
        let pattern = PatternKind::parse(pattern_name)
            .ok_or_else(|| anyhow!("unknown pattern: {pattern_name}"))?;
        let hive_slot = parse_optional_u32(2, "hive slot")?.unwrap_or(DEFAULT_HIVE_SLOT);
        let ocr_interval_ms = parse_optional(3, "OCR interval")?.unwrap_or(DEFAULT_OCR_INTERVAL_MS);
        let full_percent =
            parse_optional_u32(4, "full backpack percentage")?.unwrap_or(DEFAULT_FULL_PERCENT);
        let previous_switch = self.ocr_enabled;
        let ocr_enabled = match values.get(5) {
            Some(raw) => parse_switch(raw)
                .ok_or_else(|| anyhow!("invalid OCR switch: {raw} (expected on or off)"))?,
            None => previous_switch,
        };
        let field = match values.get(6) {
            Some(raw) => FieldKind::parse(raw).ok_or_else(|| anyhow!("unknown field: {raw}"))?,
            None => self.field,
        };
        let sprinkler = match values.get(7) {
            Some(raw) => {
                SprinklerKind::parse(raw).ok_or_else(|| anyhow!("unknown sprinkler: {raw}"))?
            }
            None => self.sprinkler,
        };
        let sensitivity = match values.get(8) {
            Some(raw) => raw
                .parse::<f64>()
                .map_err(|error| anyhow!("invalid sensitivity: {error}"))?,
            None => self.sensitivity,
        };
        let move_method = match values.get(9) {
            Some(raw) => {
                MoveMethod::parse(raw).ok_or_else(|| anyhow!("unknown move method: {raw}"))?
            }
            None => self.move_method,
        };
        let hive_bees = parse_optional_u32(10, "hive bees")?.unwrap_or(self.hive_bees);
        let mut pattern_options = self.pattern_options;
        if let Some(raw) = values.get(11) {
            pattern_options.size =
                PatternSize::parse(raw).ok_or_else(|| anyhow!("unknown pattern size: {raw}"))?;
        }
        if let Some(raw) = values.get(12) {
            pattern_options.reps = raw
                .parse::<u32>()
                .map_err(|error| anyhow!("invalid pattern reps: {error}"))?;
        }
        let parse_option_switch = |index: usize, name: &str, previous: bool| -> Result<bool> {
            match values.get(index) {
                Some(raw) => parse_switch(raw)
                    .ok_or_else(|| anyhow!("invalid {name}: {raw} (expected on or off)")),
                None => Ok(previous),
            }
        };
        pattern_options.facing_corner =
            parse_option_switch(13, "facing corner", pattern_options.facing_corner)?;
        pattern_options.invert_fb =
            parse_option_switch(14, "invert F/B", pattern_options.invert_fb)?;
        pattern_options.invert_lr =
            parse_option_switch(15, "invert L/R", pattern_options.invert_lr)?;
        let account = parse_optional_u32(16, "account")?.unwrap_or(self.account);
        let return_method = match values.get(17) {
            Some(raw) => {
                ReturnMethod::parse(raw).ok_or_else(|| anyhow!("unknown return method: {raw}"))?
            }
            None => self.return_method,
        };
        let planter = match values.get(18) {
            Some(raw) => PlanterConfig::decode(raw)?,
            None => self.planter.clone(),
        };

        *self = Self::new(
            account,
            self.display.clone(),
            parse_speed(0, "base speed")?,
            pattern,
        )
        .with_field(field)
        .with_move_method(move_method)
        .with_return_method(return_method)
        .with_hive_bees(hive_bees)
        .with_sprinkler(sprinkler)
        .with_sensitivity(sensitivity)
        .with_hive_slot(hive_slot)
        .with_pattern_options(pattern_options)
        .with_ocr(ocr_enabled, ocr_interval_ms, full_percent)
        .with_planter(planter);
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
        DEFAULT_FULL_PERCENT, DEFAULT_HIVE_BEES, DEFAULT_HIVE_SLOT, DEFAULT_OCR_INTERVAL_MS,
        DEFAULT_SENSITIVITY, GatherConfig,
    };
    use crate::core::patterns::{PatternKind, PatternOptions, PatternSize};
    use crate::core::planters::{PlanterConfig, PlanterMode};
    use crate::core::route::{FieldKind, MoveMethod, ReturnMethod, SprinklerKind};

    fn pattern_options() -> PatternOptions {
        PatternOptions {
            size: PatternSize::L,
            reps: 4,
            facing_corner: true,
            invert_fb: true,
            invert_lr: true,
        }
    }

    #[test]
    fn control_settings_round_trip() {
        let original = GatherConfig::new(2, "wayland-1".into(), 28.0, PatternKind::Diamonds)
            .with_pattern_options(pattern_options())
            .with_field(FieldKind::Sunflower)
            .with_move_method(MoveMethod::Walk)
            .with_return_method(ReturnMethod::Reset)
            .with_hive_bees(12)
            .with_sprinkler(SprinklerKind::Diamond)
            .with_sensitivity(1.5)
            .with_hive_slot(3)
            .with_ocr(true, 2_500, 97)
            .with_planter(PlanterConfig {
                mode: PlanterMode::Automatic,
                max_allowed_planters: 2,
                ..PlanterConfig::default()
            });
        let mut updated = GatherConfig::new(1, "wayland-1".into(), 32.2, PatternKind::Snake);

        updated.apply_control(&original.control_line()).unwrap();
        assert_eq!(updated, original);

        assert!(updated.apply_control("28.0").is_err());
        assert!(updated.apply_control("28.0 NoSuch").is_err());
        assert!(
            updated
                .apply_control("28.0 Snake 6 5000 100 maybe")
                .is_err()
        );
        assert!(
            updated
                .apply_control("28.0 Snake 6 5000 100 on PineTree NoSuch")
                .is_err()
        );
        assert!(
            updated
                .apply_control("28.0 Snake 4294967296 5000 100 on PineTree None")
                .is_err()
        );
        assert!(
            updated
                .apply_control("28.0 Snake 6 5000 100 on PineTree None 1.0 Sideways")
                .is_err()
        );
        assert!(
            updated
                .apply_control("28.0 Snake 6 5000 100 on PineTree None 1.0 Cannon many")
                .is_err()
        );
        assert!(
            updated
                .apply_control("28.0 Snake 6 5000 100 on PineTree None 1.0 Cannon 50 XXXL")
                .is_err()
        );
        assert!(
            updated
                .apply_control("28.0 Snake 6 5000 100 on PineTree None 1.0 Cannon 50 M many")
                .is_err()
        );
        assert!(
            updated
                .apply_control("28.0 Snake 6 5000 100 on PineTree None 1.0 Cannon 50 M 4 off off off 1 Sideways")
                .is_err()
        );
    }

    #[test]
    fn default_settings_fill_omitted_fields() {
        let mut config = GatherConfig::new(1, "wayland-1".into(), 32.2, PatternKind::Snake);
        config.apply_control("28.0 Lines").unwrap();
        assert_eq!(config.account, 1);
        assert_eq!(config.base_speed, 28.0);
        assert_eq!(config.pattern, PatternKind::Lines);
        assert_eq!(
            config.pattern_options,
            FieldKind::Sunflower.defaults().pattern_options
        );
        assert_eq!(config.field, FieldKind::Sunflower);
        assert_eq!(config.move_method, MoveMethod::Cannon);
        assert_eq!(config.return_method, ReturnMethod::Walk);
        assert_eq!(config.hive_bees, DEFAULT_HIVE_BEES);
        assert_eq!(config.sprinkler, SprinklerKind::Supreme);
        assert_eq!(config.sensitivity, DEFAULT_SENSITIVITY);
        assert_eq!(config.hive_slot, DEFAULT_HIVE_SLOT);
        assert_eq!(config.ocr_interval_ms, DEFAULT_OCR_INTERVAL_MS);
        assert_eq!(config.full_percent, DEFAULT_FULL_PERCENT);
        assert!(config.ocr_enabled);
    }

    #[test]
    fn helper_arguments_round_trip() {
        let original = GatherConfig::new(5, "wayland-2".into(), 32.2, PatternKind::Fork)
            .with_pattern_options(pattern_options())
            .with_field(FieldKind::Coconut)
            .with_move_method(MoveMethod::Walk)
            .with_return_method(ReturnMethod::Reset)
            .with_hive_bees(30)
            .with_sprinkler(SprinklerKind::Golden)
            .with_sensitivity(0.75)
            .with_hive_slot(2)
            .with_ocr(false, 7_000, 95)
            .with_planter(PlanterConfig {
                mode: PlanterMode::Manual,
                ..PlanterConfig::default()
            });
        let args = original.cli_args();
        assert_eq!(args[0], "--gather");
        let parsed = GatherConfig::from_helper_values(&args[1..]).unwrap();
        assert_eq!(parsed, original);

        let defaults = vec![
            "wayland-2".to_owned(),
            "32.2".to_owned(),
            "Snake".to_owned(),
        ];
        let parsed = GatherConfig::from_helper_values(&defaults).unwrap();
        assert_eq!(parsed.account, 1);
        assert_eq!(parsed.hive_slot, DEFAULT_HIVE_SLOT);
        assert_eq!(
            parsed.pattern_options,
            FieldKind::Sunflower.defaults().pattern_options
        );
        assert_eq!(parsed.field, FieldKind::Sunflower);
        assert_eq!(parsed.move_method, MoveMethod::Cannon);
        assert_eq!(parsed.return_method, ReturnMethod::Walk);
        assert_eq!(parsed.hive_bees, DEFAULT_HIVE_BEES);
        assert_eq!(parsed.sprinkler, SprinklerKind::Supreme);
        assert_eq!(parsed.sensitivity, DEFAULT_SENSITIVITY);
        assert_eq!(parsed.full_percent, DEFAULT_FULL_PERCENT);
        assert!(parsed.ocr_enabled);
    }

    #[test]
    fn settings_file_round_trip() {
        let original = GatherConfig::new(4, "".into(), 31.5, PatternKind::Diamonds)
            .with_pattern_options(pattern_options())
            .with_field(FieldKind::Rose)
            .with_move_method(MoveMethod::Walk)
            .with_return_method(ReturnMethod::Reset)
            .with_hive_bees(8)
            .with_sprinkler(SprinklerKind::Supreme)
            .with_sensitivity(0.5)
            .with_hive_slot(2)
            .with_ocr(false, 3_000, 90)
            .with_planter(PlanterConfig {
                mode: PlanterMode::Automatic,
                harvest_full_grown: true,
                ..PlanterConfig::default()
            });
        let path = std::env::temp_dir().join(format!(
            "beecro-settings-test-{}/settings.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());

        original.save_settings_file(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("pattern_size = \"L\"\n"));
        assert!(!saved.contains("columns"));
        assert!(saved.contains("pattern_invert_fb = true\n"));
        assert!(saved.contains("return_method = \"Reset\"\n"));
        assert!(saved.contains("ocr_enabled = false\n"));
        assert!(saved.contains("planters = \"2,"));
        assert_eq!(GatherConfig::load_settings_file(&path, 4), Some(original));

        std::fs::write(&path, "broken").unwrap();
        assert_eq!(GatherConfig::load_settings_file(&path, 4), None);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
