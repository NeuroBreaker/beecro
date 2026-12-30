use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow};

use super::{
    boost::BoostConfig,
    collect::CollectConfig,
    env::runtime_dir,
    patterns::{PatternKind, PatternOptions, PatternSize},
    planters::PlanterConfig,
    route::{
        FieldDefaults, FieldKind, FieldRouteOptions, MoveMethod, ReturnMethod, RotateDirection,
        SprinklerKind, SprinklerLocation,
    },
    status::StatusConfig,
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

/// One row of Natro Macro's three-field Gather rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldSlot {
    pub field: Option<FieldKind>,
    pub pattern: PatternKind,
    pub pattern_options: PatternOptions,
    pub until_mins: u32,
    pub full_percent: u32,
    pub return_method: ReturnMethod,
    pub sprinkler_location: SprinklerLocation,
    pub sprinkler_distance: u32,
    pub rotate_direction: RotateDirection,
    pub rotate_turns: u8,
    pub drift_comp: bool,
}

impl FieldSlot {
    pub fn from_defaults(field: Option<FieldKind>, defaults: FieldDefaults) -> Self {
        Self {
            field,
            pattern: defaults.pattern,
            pattern_options: defaults.pattern_options,
            until_mins: defaults.until_mins,
            full_percent: defaults.full_percent,
            return_method: defaults.return_method,
            sprinkler_location: defaults.sprinkler_location,
            sprinkler_distance: defaults.sprinkler_distance,
            rotate_direction: defaults.rotate_direction,
            rotate_turns: defaults.rotate_turns,
            drift_comp: defaults.drift_comp,
        }
    }

    pub fn empty() -> Self {
        Self::from_defaults(
            None,
            FieldDefaults {
                pattern: PatternKind::Lines,
                pattern_options: PatternOptions {
                    size: PatternSize::M,
                    reps: 3,
                    facing_corner: false,
                    invert_fb: false,
                    invert_lr: false,
                },
                until_mins: 15,
                full_percent: DEFAULT_FULL_PERCENT,
                return_method: ReturnMethod::Walk,
                sprinkler_location: SprinklerLocation::Center,
                sprinkler_distance: 10,
                rotate_direction: RotateDirection::None,
                rotate_turns: 1,
                drift_comp: false,
            },
        )
    }

    pub fn as_defaults(self) -> Option<FieldDefaults> {
        self.field.map(|_| FieldDefaults {
            pattern: self.pattern,
            pattern_options: self.pattern_options,
            until_mins: self.until_mins,
            full_percent: self.full_percent,
            return_method: self.return_method,
            sprinkler_location: self.sprinkler_location,
            sprinkler_distance: self.sprinkler_distance,
            rotate_direction: self.rotate_direction,
            rotate_turns: self.rotate_turns,
            drift_comp: self.drift_comp,
        })
    }

    pub fn encode(&self) -> String {
        let field = self
            .field
            .map(|field| field.as_str())
            .unwrap_or("None")
            .to_owned();
        [
            field,
            self.pattern.as_str().to_owned(),
            self.pattern_options.size.as_str().to_owned(),
            self.pattern_options.reps.to_string(),
            switch(self.pattern_options.facing_corner).to_owned(),
            switch(self.pattern_options.invert_fb).to_owned(),
            switch(self.pattern_options.invert_lr).to_owned(),
            self.until_mins.to_string(),
            self.full_percent.to_string(),
            self.return_method.as_str().to_owned(),
            self.sprinkler_location.as_str().to_owned(),
            self.sprinkler_distance.to_string(),
            self.rotate_direction.as_str().to_owned(),
            self.rotate_turns.to_string(),
            switch(self.drift_comp).to_owned(),
        ]
        .join(",")
    }

    pub fn decode(raw: &str) -> Result<Self> {
        let parts: Vec<&str> = raw.split(',').collect();
        if parts.len() != 15 {
            return Err(anyhow!("field rotation slot has {} values", parts.len()));
        }
        let parse_bool = |raw: &str, name: &str| -> Result<bool> {
            parse_switch(raw).ok_or_else(|| anyhow!("invalid {name}: {raw}"))
        };
        let parse_u32 = |raw: &str, name: &str| -> Result<u32> {
            raw.parse::<u32>()
                .map_err(|error| anyhow!("invalid {name}: {error}"))
        };
        let field = if parts[0].eq_ignore_ascii_case("none") {
            None
        } else {
            Some(FieldKind::parse(parts[0]).ok_or_else(|| anyhow!("unknown field: {}", parts[0]))?)
        };
        let pattern =
            PatternKind::parse(parts[1]).ok_or_else(|| anyhow!("unknown pattern: {}", parts[1]))?;
        let size = PatternSize::parse(parts[2])
            .ok_or_else(|| anyhow!("unknown pattern size: {}", parts[2]))?;
        let reps = parse_u32(parts[3], "pattern reps")?.clamp(1, 9);
        let return_method = ReturnMethod::parse(parts[9])
            .ok_or_else(|| anyhow!("unknown return method: {}", parts[9]))?;
        let sprinkler_location = SprinklerLocation::parse(parts[10])
            .ok_or_else(|| anyhow!("unknown sprinkler location: {}", parts[10]))?;
        let rotate_direction = RotateDirection::parse(parts[12])
            .ok_or_else(|| anyhow!("unknown rotate direction: {}", parts[12]))?;
        Ok(Self {
            field,
            pattern,
            pattern_options: PatternOptions {
                size,
                reps,
                facing_corner: parse_bool(parts[4], "facing corner")?,
                invert_fb: parse_bool(parts[5], "invert F/B")?,
                invert_lr: parse_bool(parts[6], "invert L/R")?,
            },
            until_mins: parse_u32(parts[7], "until mins")?.clamp(1, 9_999),
            full_percent: parse_u32(parts[8], "full percent")?.clamp(1, 100),
            return_method,
            sprinkler_location,
            sprinkler_distance: parse_u32(parts[11], "sprinkler distance")?.clamp(1, 10),
            rotate_direction,
            rotate_turns: u8::try_from(parse_u32(parts[13], "rotate times")?.clamp(1, 4))
                .unwrap_or(1),
            drift_comp: parse_bool(parts[14], "drift comp")?,
        })
    }
}

fn encode_rotation(rotation: &[FieldSlot; 3]) -> String {
    rotation
        .iter()
        .map(FieldSlot::encode)
        .collect::<Vec<_>>()
        .join("|")
}

fn decode_rotation(raw: &str) -> Result<[FieldSlot; 3]> {
    let parts: Vec<&str> = raw.split('|').collect();
    if parts.len() != 3 {
        return Err(anyhow!("field rotation needs 3 slots"));
    }
    let slots = [
        FieldSlot::decode(parts[0])?,
        FieldSlot::decode(parts[1])?,
        FieldSlot::decode(parts[2])?,
    ];
    if slots[0].field.is_none() {
        return Err(anyhow!("field rotation slot 1 cannot be None"));
    }
    Ok(slots)
}

fn encode_defaults(defaults: &FieldDefaults) -> String {
    [
        defaults.pattern.as_str().to_owned(),
        defaults.pattern_options.size.as_str().to_owned(),
        defaults.pattern_options.reps.to_string(),
        switch(defaults.pattern_options.facing_corner).to_owned(),
        switch(defaults.pattern_options.invert_fb).to_owned(),
        switch(defaults.pattern_options.invert_lr).to_owned(),
        defaults.until_mins.to_string(),
        defaults.full_percent.to_string(),
        defaults.return_method.as_str().to_owned(),
        defaults.sprinkler_location.as_str().to_owned(),
        defaults.sprinkler_distance.to_string(),
        defaults.rotate_direction.as_str().to_owned(),
        defaults.rotate_turns.to_string(),
        switch(defaults.drift_comp).to_owned(),
    ]
    .join(",")
}

fn decode_defaults(raw: &str) -> Result<FieldDefaults> {
    let slot = FieldSlot::decode(&format!("Sunflower,{raw}"))
        .map_err(|error| anyhow!("invalid field defaults: {error}"))?;
    slot.as_defaults()
        .ok_or_else(|| anyhow!("invalid field defaults"))
}

fn encode_custom_defaults(defaults: &BTreeMap<FieldKind, FieldDefaults>) -> String {
    if defaults.is_empty() {
        return "-".to_owned();
    }
    defaults
        .iter()
        .map(|(field, values)| format!("{},{}", field.as_str(), encode_defaults(values)))
        .collect::<Vec<_>>()
        .join(";")
}

fn decode_custom_defaults(raw: &str) -> Result<BTreeMap<FieldKind, FieldDefaults>> {
    let mut map = BTreeMap::new();
    if raw.is_empty() || raw == "-" {
        return Ok(map);
    }
    for entry in raw.split(';') {
        let (field, values) = entry
            .split_once(',')
            .ok_or_else(|| anyhow!("invalid field defaults entry: {entry}"))?;
        let field = FieldKind::parse(field).ok_or_else(|| anyhow!("unknown field: {field}"))?;
        map.insert(field, decode_defaults(values)?);
    }
    Ok(map)
}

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
    /// How long to stay in the current field before rotating, in minutes.
    pub until_mins: u32,
    /// Sprinkler start location from Natro's `nm_setSprinkler`.
    pub sprinkler_location: SprinklerLocation,
    /// Sprinkler distance (1..=10), scaled against the field dimensions.
    pub sprinkler_distance: u32,
    /// Camera rotation applied after placing the sprinkler.
    pub rotate_direction: RotateDirection,
    /// Number of camera rotation key presses (1..=4).
    pub rotate_turns: u8,
    /// Whether field drift compensation runs after a pattern cycle.
    pub drift_comp: bool,
    /// Natro Macro's three-field Gather rotation rows.
    pub rotation: [FieldSlot; 3],
    /// Active row of `rotation` in the helper process (0..=2).
    pub current_slot: u8,
    /// Per-field defaults saved from the Gather page ("Save default" buttons).
    pub custom_field_defaults: BTreeMap<FieldKind, FieldDefaults>,
    /// Natro Macro planter settings (automatic/manual planters and timer UI).
    pub planter: PlanterConfig,
    /// Natro Macro Boost-tab settings and runtime counters/timestamps.
    pub boost: BoostConfig,
    /// Natro Macro Collect/Kill-tab settings and runtime timestamps.
    pub collect: CollectConfig,
    /// Natro Macro Status-tab settings, statistics and runtime timers.
    pub status: StatusConfig,
}

impl GatherConfig {
    pub fn new(account: u32, display: String, base_speed: f64, pattern: PatternKind) -> Self {
        let base_speed = if base_speed.is_finite() {
            base_speed.clamp(1.0, 500.0)
        } else {
            DEFAULT_BASE_SPEED
        };
        let field = FieldKind::default();
        let defaults = field.defaults();
        let slot = FieldSlot::from_defaults(
            Some(field),
            FieldDefaults {
                pattern,
                ..defaults
            },
        );
        let rotation = [slot, FieldSlot::empty(), FieldSlot::empty()];
        Self {
            account,
            display,
            base_speed,
            sensitivity: DEFAULT_SENSITIVITY,
            pattern: slot.pattern,
            pattern_options: slot.pattern_options,
            field,
            move_method: MoveMethod::default(),
            return_method: slot.return_method,
            hive_bees: DEFAULT_HIVE_BEES,
            sprinkler: SprinklerKind::default(),
            hive_slot: DEFAULT_HIVE_SLOT,
            ocr_enabled: true,
            ocr_interval_ms: DEFAULT_OCR_INTERVAL_MS,
            full_percent: slot.full_percent,
            until_mins: slot.until_mins,
            sprinkler_location: slot.sprinkler_location,
            sprinkler_distance: slot.sprinkler_distance,
            rotate_direction: slot.rotate_direction,
            rotate_turns: slot.rotate_turns,
            drift_comp: slot.drift_comp,
            rotation,
            current_slot: 0,
            custom_field_defaults: BTreeMap::new(),
            planter: PlanterConfig::default(),
            boost: BoostConfig::default(),
            collect: CollectConfig::default(),
            status: StatusConfig::default(),
        }
    }

    pub fn field_defaults(&self, field: FieldKind) -> FieldDefaults {
        self.custom_field_defaults
            .get(&field)
            .copied()
            .unwrap_or_else(|| field.defaults())
    }

    pub fn route_options(&self) -> FieldRouteOptions {
        FieldRouteOptions {
            sprinkler_location: self.sprinkler_location,
            sprinkler_distance: self.sprinkler_distance,
            rotate_direction: self.rotate_direction,
            rotate_turns: self.rotate_turns,
        }
    }

    /// Copies one rotation row into the effective gather fields.
    pub fn apply_slot(&mut self, index: usize) {
        let index = index % 3;
        self.current_slot = index as u8;
        let slot = self.rotation[index];
        if let Some(field) = slot.field {
            self.field = field;
            self.pattern = slot.pattern;
            self.pattern_options = slot.pattern_options;
            self.until_mins = slot.until_mins;
            self.full_percent = slot.full_percent;
            self.return_method = slot.return_method;
            self.sprinkler_location = slot.sprinkler_location;
            self.sprinkler_distance = slot.sprinkler_distance;
            self.rotate_direction = slot.rotate_direction;
            self.rotate_turns = slot.rotate_turns;
            self.drift_comp = slot.drift_comp;
        }
    }

    /// Advances to the next non-None field row, wrapping from 3 to 1.
    pub fn advance_slot(&mut self) -> bool {
        let current = usize::from(self.current_slot) % 3;
        for step in 1..=3 {
            let next = (current + step) % 3;
            if self.rotation[next].field.is_some() {
                let changed = next != current;
                self.apply_slot(next);
                return changed;
            }
        }
        false
    }

    fn sync_active_slot(&mut self) {
        let index = usize::from(self.current_slot) % 3;
        let slot = &mut self.rotation[index];
        slot.field = Some(self.field);
        slot.pattern = self.pattern;
        slot.pattern_options = self.pattern_options;
        slot.until_mins = self.until_mins;
        slot.full_percent = self.full_percent;
        slot.return_method = self.return_method;
        slot.sprinkler_location = self.sprinkler_location;
        slot.sprinkler_distance = self.sprinkler_distance;
        slot.rotate_direction = self.rotate_direction;
        slot.rotate_turns = self.rotate_turns;
        slot.drift_comp = self.drift_comp;
    }

    pub fn with_planter(mut self, planter: PlanterConfig) -> Self {
        self.planter = planter;
        self
    }

    pub fn with_boost(mut self, boost: BoostConfig) -> Self {
        self.boost = boost;
        self
    }

    pub fn with_collect(mut self, collect: CollectConfig) -> Self {
        self.collect = collect;
        self
    }

    pub fn with_status(mut self, status: StatusConfig) -> Self {
        self.status = status;
        self
    }

    pub fn with_field(mut self, field: FieldKind) -> Self {
        let defaults = self.field_defaults(field);
        self.field = field;
        self.until_mins = defaults.until_mins;
        self.sprinkler_location = defaults.sprinkler_location;
        self.sprinkler_distance = defaults.sprinkler_distance;
        self.rotate_direction = defaults.rotate_direction;
        self.rotate_turns = defaults.rotate_turns;
        self.drift_comp = defaults.drift_comp;
        self.sync_active_slot();
        self
    }

    pub fn with_pattern_options(mut self, options: PatternOptions) -> Self {
        self.pattern_options = PatternOptions {
            reps: options.reps.clamp(1, 9),
            ..options
        };
        self.sync_active_slot();
        self
    }

    pub fn with_rotation(mut self, rotation: [FieldSlot; 3], current_slot: u8) -> Self {
        self.rotation = rotation;
        self.current_slot = current_slot.min(2);
        self.apply_slot(usize::from(self.current_slot));
        self
    }

    pub fn with_custom_field_defaults(
        mut self,
        defaults: BTreeMap<FieldKind, FieldDefaults>,
    ) -> Self {
        self.custom_field_defaults = defaults;
        self
    }

    pub fn with_move_method(mut self, move_method: MoveMethod) -> Self {
        self.move_method = move_method;
        self
    }

    pub fn with_return_method(mut self, return_method: ReturnMethod) -> Self {
        self.return_method = return_method;
        self.sync_active_slot();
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
        self.sync_active_slot();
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
    /// [account] [return_method] [planter_settings] [rotation]
    /// [field_defaults] [current_slot] [boost_settings] [collect_settings]
    /// [status_settings]`.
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
        let boost = match values.get(23) {
            Some(raw) => BoostConfig::decode(raw)?,
            None => BoostConfig::default(),
        };
        let collect = match values.get(24) {
            Some(raw) => CollectConfig::decode(raw)?,
            None => CollectConfig::default(),
        };
        let status = match values.get(25) {
            Some(raw) => StatusConfig::decode(raw)?,
            None => StatusConfig::default(),
        };

        let mut config = Self::new(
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
        .with_planter(planter)
        .with_boost(boost)
        .with_collect(collect)
        .with_status(status);
        if let Some(raw) = values.get(21) {
            config.custom_field_defaults = decode_custom_defaults(raw)?;
        }
        if let Some(raw) = values.get(20) {
            config.rotation = decode_rotation(raw)?;
        }
        if let Some(raw) = values.get(22) {
            let slot = raw
                .parse::<u8>()
                .map_err(|error| anyhow!("invalid current slot: {error}"))?
                .min(2);
            config.current_slot = slot;
        }
        if config.rotation[usize::from(config.current_slot) % 3]
            .field
            .is_none()
        {
            config.current_slot = 0;
        }
        config.apply_slot(usize::from(config.current_slot));
        Ok(config)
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
            encode_rotation(&self.rotation),
            encode_custom_defaults(&self.custom_field_defaults),
            self.current_slot.to_string(),
            self.boost.encode(),
            self.collect.encode(),
            self.status.encode(),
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
            "{} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}\n",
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
            self.planter.encode(),
            encode_rotation(&self.rotation),
            encode_custom_defaults(&self.custom_field_defaults),
            self.boost.encode(),
            self.collect.encode(),
            self.status.encode()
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

    pub fn rotation_state_path(account: u32) -> Option<PathBuf> {
        Self::settings_path(account)
            .ok()
            .map(|path| path.with_file_name(format!("rotation-{account}.slot")))
    }

    /// Remembers the active Field Rotation row across restarts, like Natro's
    /// `CurrentFieldNum`.
    pub fn save_rotation_state(&self) {
        if let Some(path) = Self::rotation_state_path(self.account) {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(path, self.current_slot.to_string());
        }
    }

    /// Loads persisted settings; missing or invalid files fall back to defaults.
    pub fn load_settings(account: u32) -> Option<Self> {
        let path = Self::settings_path(account).ok()?;
        let mut config = Self::load_settings_file(&path, account)?;
        if let Some(path) = Self::rotation_state_path(account)
            && let Ok(raw) = fs::read_to_string(path)
            && let Ok(slot) = raw.trim().parse::<u8>()
        {
            let slot = usize::from(slot.min(2));
            if config.rotation[slot].field.is_some() {
                config.apply_slot(slot);
            }
        }
        Some(config)
    }

    pub fn save_settings(&self, account: u32) -> Result<()> {
        let path = Self::settings_path(account)?;
        let mut merged = self.clone();
        if let Some(disk) = Self::load_settings_file(&path, account) {
            merged.boost.copy_counters_from(&disk.boost);
            merged.collect.copy_counters_from(&disk.collect);
            merged.status = disk.status;
        }
        merged.save_settings_file(&path)
    }

    /// Saves the Status page's settings and reset statistics while preserving
    /// helper-owned Boost/Collect runtime fields.
    pub fn save_status_settings(&self, account: u32) -> Result<()> {
        let path = Self::settings_path(account)?;
        let mut merged = self.clone();
        if let Some(disk) = Self::load_settings_file(&path, account) {
            merged.boost.copy_counters_from(&disk.boost);
            merged.collect.copy_counters_from(&disk.collect);
        }
        merged.save_settings_file(&path)
    }

    /// Saves a helper's runtime Boost changes into the existing settings file
    /// while preserving static options changed by the GUI.
    pub fn save_settings_runtime(&self, account: u32) -> Result<()> {
        let path = Self::settings_path(account)?;
        let mut merged = Self::load_settings_file(&path, account).unwrap_or_else(|| self.clone());
        merged.boost.copy_runtime_from(&self.boost);
        merged.collect.copy_runtime_from(&self.collect);
        merged.save_settings_file(&path)
    }

    /// Saves helper-owned Status statistics/timers while preserving GUI
    /// Discord settings and log order.
    pub fn save_settings_status_runtime(&self, account: u32) -> Result<()> {
        let path = Self::settings_path(account)?;
        let mut merged = Self::load_settings_file(&path, account).unwrap_or_else(|| self.clone());
        merged.status.copy_runtime_from(&self.status);
        merged.save_settings_file(&path)
    }

    /// Merges helper-owned Boost runtime fields from disk into this config.
    pub fn merge_disk_boost_runtime(&mut self, account: u32) {
        if let Some(disk) = Self::load_settings(account) {
            self.boost.copy_runtime_from(&disk.boost);
            self.collect.copy_runtime_from(&disk.collect);
            self.status.copy_runtime_from(&disk.status);
        }
    }

    /// Merges helper-owned Status statistics/timers from disk.
    pub fn merge_disk_status_runtime(&mut self, account: u32) {
        if let Some(disk) = Self::load_settings(account) {
            self.status.copy_runtime_from(&disk.status);
        }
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
        let custom_field_defaults = match values.get("custom_field_defaults") {
            Some(raw) => decode_custom_defaults(raw).ok()?,
            None => BTreeMap::new(),
        };
        let field_defaults = custom_field_defaults
            .get(&field)
            .copied()
            .unwrap_or_else(|| field.defaults());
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
        let boost = match values.get("boost") {
            Some(raw) => BoostConfig::decode(raw).ok()?,
            None => BoostConfig::default(),
        };
        let collect = match values.get("collect") {
            Some(raw) => CollectConfig::decode(raw).ok()?,
            None => CollectConfig::default(),
        };
        let status = match values.get("status") {
            Some(raw) => StatusConfig::decode(raw).ok()?,
            None => StatusConfig::default(),
        };

        let mut config = Self::new(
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
        .with_planter(planter)
        .with_boost(boost)
        .with_collect(collect)
        .with_status(status)
        .with_custom_field_defaults(custom_field_defaults);
        config.until_mins = u32::try_from(number("until_mins", field_defaults.until_mins as u64)?)
            .ok()?
            .clamp(1, 9_999);
        config.sprinkler_location = match values.get("sprinkler_location") {
            Some(raw) => SprinklerLocation::parse(raw)?,
            None => field_defaults.sprinkler_location,
        };
        config.sprinkler_distance = u32::try_from(number(
            "sprinkler_distance",
            field_defaults.sprinkler_distance as u64,
        )?)
        .ok()?
        .clamp(1, 10);
        config.rotate_direction = match values.get("rotate_direction") {
            Some(raw) => RotateDirection::parse(raw)?,
            None => field_defaults.rotate_direction,
        };
        config.rotate_turns =
            u8::try_from(number("rotate_turns", field_defaults.rotate_turns as u64)?.clamp(1, 4))
                .ok()?;
        config.drift_comp = bool_setting("drift_comp", field_defaults.drift_comp)?;
        config.sync_active_slot();
        if let Some(raw) = values.get("rotation") {
            config.rotation = decode_rotation(raw).ok()?;
        }
        if let Some(raw) = values.get("current_slot") {
            config.current_slot = raw.parse::<u8>().ok()?.min(2);
        }
        if config.rotation[usize::from(config.current_slot) % 3]
            .field
            .is_none()
        {
            config.current_slot = 0;
        }
        config.apply_slot(usize::from(config.current_slot));
        Some(config)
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
                "until_mins = {}\n",
                "sprinkler_location = \"{}\"\n",
                "sprinkler_distance = {}\n",
                "rotate_direction = \"{}\"\n",
                "rotate_turns = {}\n",
                "drift_comp = {}\n",
                "current_slot = {}\n",
                "rotation = \"{}\"\n",
                "custom_field_defaults = \"{}\"\n",
                "planters = \"{}\"\n",
                "boost = \"{}\"\n",
                "collect = \"{}\"\n",
                "status = \"{}\"\n",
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
            self.until_mins,
            self.sprinkler_location.as_str(),
            self.sprinkler_distance,
            self.rotate_direction.as_str(),
            self.rotate_turns,
            self.drift_comp,
            self.current_slot,
            encode_rotation(&self.rotation),
            encode_custom_defaults(&self.custom_field_defaults),
            self.planter.encode(),
            self.boost.encode(),
            self.collect.encode(),
            self.status.encode(),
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
        let custom_field_defaults = match values.get(20) {
            Some(raw) => decode_custom_defaults(raw)?,
            None => self.custom_field_defaults.clone(),
        };
        let boost = match values.get(21) {
            Some(raw) => BoostConfig::decode(raw)?,
            None => self.boost.clone(),
        };
        let collect = match values.get(22) {
            Some(raw) => CollectConfig::decode(raw)?,
            None => self.collect.clone(),
        };
        let status = match values.get(23) {
            Some(raw) => StatusConfig::decode(raw)?,
            None => self.status.clone(),
        };
        let previous_slot = usize::from(self.current_slot) % 3;
        let has_rotation = values.get(19).is_some();

        let mut next = Self::new(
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
        .with_planter(planter)
        .with_boost(boost)
        .with_collect(collect)
        .with_status(status)
        .with_custom_field_defaults(custom_field_defaults);
        if let Some(raw) = values.get(19) {
            next.rotation = decode_rotation(raw)?;
        }
        if has_rotation {
            let mut slot = previous_slot;
            if next.rotation[slot].field.is_none() {
                slot = 0;
            }
            next.current_slot = slot as u8;
        } else {
            next.current_slot = 0;
            next.sync_active_slot();
        }
        next.apply_slot(usize::from(next.current_slot));
        *self = next;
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
        DEFAULT_SENSITIVITY, FieldSlot, GatherConfig,
    };
    use crate::core::patterns::{PatternKind, PatternOptions, PatternSize};
    use crate::core::planters::{PlanterConfig, PlanterMode};
    use crate::core::route::{
        FieldKind, MoveMethod, ReturnMethod, RotateDirection, SprinklerKind, SprinklerLocation,
    };
    use std::collections::BTreeMap;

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

    fn test_rotation() -> (
        [FieldSlot; 3],
        BTreeMap<FieldKind, crate::core::route::FieldDefaults>,
    ) {
        let mut rose_defaults = FieldKind::Rose.defaults();
        rose_defaults.until_mins = 7;
        rose_defaults.return_method = ReturnMethod::Reset;
        rose_defaults.sprinkler_location = SprinklerLocation::Upper;
        rose_defaults.sprinkler_distance = 3;
        rose_defaults.rotate_direction = RotateDirection::Left;
        rose_defaults.rotate_turns = 3;
        rose_defaults.drift_comp = true;
        rose_defaults.pattern_options.invert_fb = true;
        let mut custom = BTreeMap::new();
        custom.insert(FieldKind::Rose, rose_defaults);

        let mut first =
            FieldSlot::from_defaults(Some(FieldKind::PineTree), FieldKind::PineTree.defaults());
        first.pattern = PatternKind::Fork;
        first.until_mins = 20;
        first.full_percent = 90;
        first.sprinkler_location = SprinklerLocation::LowerLeft;
        first.sprinkler_distance = 7;
        first.rotate_direction = RotateDirection::Right;
        first.rotate_turns = 2;
        first.drift_comp = true;

        let second = FieldSlot::from_defaults(Some(FieldKind::Rose), rose_defaults);
        let mut third = FieldSlot::empty();
        third.field = Some(FieldKind::Bamboo);
        third.until_mins = 5;
        ([first, second, third], custom)
    }

    #[test]
    fn field_rotation_round_trips_and_skips_none_slots() {
        let (rotation, custom) = test_rotation();
        let mut config = GatherConfig::new(3, "wayland-1".into(), 28.0, PatternKind::Snake)
            .with_rotation(rotation, 0)
            .with_custom_field_defaults(custom.clone());
        assert_eq!(config.field, FieldKind::PineTree);
        assert_eq!(config.until_mins, 20);
        assert_eq!(config.sprinkler_location, SprinklerLocation::LowerLeft);
        assert_eq!(
            config.field_defaults(FieldKind::Rose),
            custom[&FieldKind::Rose]
        );

        assert!(config.advance_slot());
        assert_eq!(config.current_slot, 1);
        assert_eq!(config.field, FieldKind::Rose);
        assert_eq!(config.return_method, ReturnMethod::Reset);
        assert_eq!(config.rotate_turns, 3);
        assert!(config.drift_comp);

        assert!(config.advance_slot());
        assert_eq!(config.current_slot, 2);
        assert_eq!(config.field, FieldKind::Bamboo);
        assert_eq!(config.until_mins, 5);

        assert!(config.advance_slot());
        assert_eq!(config.current_slot, 0);
        assert_eq!(config.field, FieldKind::PineTree);

        let mut with_none = GatherConfig::new(3, "wayland-1".into(), 28.0, PatternKind::Snake)
            .with_rotation([rotation[0], FieldSlot::empty(), rotation[2]], 0);
        assert!(with_none.advance_slot());
        assert_eq!(with_none.current_slot, 2);
        assert_eq!(with_none.field, FieldKind::Bamboo);
        assert!(with_none.advance_slot());
        assert_eq!(with_none.current_slot, 0);

        let mut singleton = GatherConfig::new(3, "wayland-1".into(), 28.0, PatternKind::Snake);
        assert!(!singleton.advance_slot());
        assert_eq!(singleton.current_slot, 0);
    }

    #[test]
    fn rotation_and_custom_defaults_round_trip_all_formats() {
        let (rotation, custom) = test_rotation();
        let mut rotation_with_none = rotation;
        rotation_with_none[1] = FieldSlot::empty();
        let original = GatherConfig::new(5, String::new(), 32.2, PatternKind::Fork)
            .with_move_method(MoveMethod::Walk)
            .with_hive_bees(30)
            .with_sprinkler(SprinklerKind::Golden)
            .with_hive_slot(2)
            .with_ocr(false, 7_000, 95)
            .with_custom_field_defaults(custom.clone())
            .with_rotation(rotation_with_none, 2);

        let args = original.cli_args();
        let parsed = GatherConfig::from_helper_values(&args[1..]).unwrap();
        assert_eq!(parsed, original);

        let mut updated = GatherConfig::new(1, String::new(), 28.0, PatternKind::Snake);
        updated.current_slot = 2;
        updated.apply_control(&original.control_line()).unwrap();
        assert_eq!(updated, original);

        let path = std::env::temp_dir().join(format!(
            "beecro-rotation-test-{}/settings.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        original.save_settings_file(&path).unwrap();
        assert_eq!(GatherConfig::load_settings_file(&path, 5), Some(original));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn boost_settings_round_trip_all_formats() {
        let mut boost = crate::core::boost::BoostConfig::default();
        boost.field_booster = [
            super::super::boost::FieldBooster::Blue,
            super::super::boost::FieldBooster::Red,
            super::super::boost::FieldBooster::None,
        ];
        boost.field_booster_mins = 30;
        boost.boost_chaser_check = true;
        boost.booster_checks.set(FieldKind::Coconut, true);
        boost.hotbar_while[0] = super::super::boost::HotbarCondition::AtHive;
        boost.hotbar_time[0] = 1234;
        boost.hotbar_max[0] = 55;
        boost.last_hotkey[0] = 42;
        boost.auto_field_boost_active = true;
        boost.auto_field_boost_refresh = 9.5;
        boost.afb_dice_enable = true;
        boost.afb_dice_hotbar = Some(3);
        boost.afb_glitter_hotbar = Some(7);
        boost.afb_hours_limit_enable = true;
        boost.afb_hours_limit = 1.25;
        boost.field_last_boosted = 1_700_000_000;
        boost.field_last_boosted_by = super::super::boost::BoostSource::Dice;
        boost.field_next_boosted_by = super::super::boost::BoostSource::Glitter;
        boost.field_boost_stacks = 2;
        boost.afb_dice_used = 3;
        boost.last_sticker_stack = 1_700_000_100;
        boost.sticker_stack_check = true;
        boost.sticker_stack_item = super::super::boost::StickerStackItem::StickerTickets;
        boost.sticker_stack_mode = 1;
        boost.sticker_stack_timer = 3600;
        boost.sticker_stack_hive = true;
        boost.sticker_printer_check = true;
        boost.sticker_printer_egg = super::super::boost::StickerPrinterEgg::Gold;
        boost.last_coconut_dis = 1_700_000_200;
        boost.coconut_dis_check = true;
        let original =
            GatherConfig::new(6, String::new(), 28.0, PatternKind::Snake).with_boost(boost);

        let args = original.cli_args();
        let parsed = GatherConfig::from_helper_values(&args[1..]).unwrap();
        assert_eq!(parsed, original);

        let mut updated = GatherConfig::new(1, String::new(), 28.0, PatternKind::Snake);
        updated.apply_control(&original.control_line()).unwrap();
        assert_eq!(updated, original);

        let path = std::env::temp_dir().join(format!(
            "beecro-boost-test-{}/settings.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        original.save_settings_file(&path).unwrap();
        assert_eq!(GatherConfig::load_settings_file(&path, 6), Some(original));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn collect_settings_round_trip_all_formats() {
        let mut collect = crate::core::collect::CollectConfig::default();
        collect.clock_check = false;
        collect.mondo_buff_check = true;
        collect.mondo_action = crate::core::collect::MondoAction::Kill;
        collect.mondo_loot_direction = crate::core::collect::MondoLootDirection::Right;
        collect.ant_pass_check = true;
        collect.ant_pass_action = crate::core::collect::AntPassAction::Challenge;
        collect.beesmas_active = true;
        collect.normal_memory_match_check = true;
        collect.match_ignores.set(0, 31);
        collect.monster_respawn_time = 15;
        collect.bugrun_spider_check = true;
        collect.bugrun_spider_loot = true;
        collect.bugrun_interrupt_check = true;
        collect.king_beetle_check = true;
        collect.king_beetle_amulet_mode = 3;
        collect.snail_time = crate::core::collect::BossTime::Kill;
        collect.input_snail_health = 42.5;
        collect.chick_level = 19;
        collect.chick_time = crate::core::collect::BossTime::Mins5;
        collect.input_chick_health = 12.25;
        collect.stinger_check = true;
        collect.vb_last_killed = 1_700_000_000;
        let original =
            GatherConfig::new(6, String::new(), 28.0, PatternKind::Snake).with_collect(collect);

        let args = original.cli_args();
        let parsed = GatherConfig::from_helper_values(&args[1..]).unwrap();
        assert_eq!(parsed, original);

        let mut updated = GatherConfig::new(1, String::new(), 28.0, PatternKind::Snake);
        updated.apply_control(&original.control_line()).unwrap();
        assert_eq!(updated, original);

        let path = std::env::temp_dir().join(format!(
            "beecro-collect-test-{}/settings.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        original.save_settings_file(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("collect = \""));
        assert_eq!(GatherConfig::load_settings_file(&path, 6), Some(original));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn status_settings_round_trip_all_formats() {
        let mut status = crate::core::status::StatusConfig {
            log_reverse: true,
            total_runtime: 1234,
            session_runtime: 56,
            total_gather_time: 78,
            total_convert_time: 90,
            total_vicious_kills: 1,
            session_vicious_kills: 2,
            total_boss_kills: 3,
            session_boss_kills: 4,
            total_bug_kills: 5,
            session_bug_kills: 6,
            total_planters_collected: 7,
            session_planters_collected: 8,
            total_quests_complete: 9,
            session_quests_complete: 10,
            total_disconnects: 11,
            session_disconnects: 12,
            discord_mode: crate::core::status::DiscordMode::Bot,
            discord_check: true,
            webhook: "https://discord.com/api/webhooks/1/abc?x=y;z".to_owned(),
            bot_token: "abc.def_ghi".to_owned(),
            main_channel_check: false,
            main_channel_id: "123456789012345678".to_owned(),
            report_channel_check: false,
            report_channel_id: "123456789012345679".to_owned(),
            discord_uid: "&123456789012345678".to_owned(),
            discord_uid_commands: "&123456789012345679".to_owned(),
            honey_ss_check: true,
            unexpected_death_ping_check: true,
            night_announcement_check: true,
            night_announcement_name: "Tester".to_owned(),
            night_announcement_ping_id: "&123456789012345678".to_owned(),
            night_announcement_webhook: "https://discord.com/api/webhooks/2/xyz".to_owned(),
            priv_server: "https://www.roblox.com/games/1537690962/?privateServerLinkCode=abc"
                .to_owned(),
            macro_start: 1_700_000_000,
            gather_start: 1_700_000_001,
            convert_start: 1_700_000_002,
            ..crate::core::status::StatusConfig::default()
        };
        status.log_reverse = true;
        let original =
            GatherConfig::new(6, String::new(), 28.0, PatternKind::Snake).with_status(status);

        let args = original.cli_args();
        assert_eq!(args.len(), 27);
        let parsed = GatherConfig::from_helper_values(&args[1..]).unwrap();
        assert_eq!(parsed, original);
        let mut legacy = args[1..].to_vec();
        legacy.pop();
        assert_eq!(
            GatherConfig::from_helper_values(&legacy).unwrap().status,
            crate::core::status::StatusConfig::default()
        );

        let mut updated = GatherConfig::new(1, String::new(), 28.0, PatternKind::Snake);
        updated.apply_control(&original.control_line()).unwrap();
        assert_eq!(updated, original);

        let path = std::env::temp_dir().join(format!(
            "beecro-status-test-{}/settings.toml",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        original.save_settings_file(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("status = \""));
        assert_eq!(GatherConfig::load_settings_file(&path, 6), Some(original));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn rotated_slot_round_trips_through_clipboard_token() {
        let (rotation, _) = test_rotation();
        for slot in rotation {
            assert_eq!(FieldSlot::decode(&slot.encode()).unwrap(), slot);
        }
        assert!(
            FieldSlot::decode(
                "Sunflower,Lines,M,3,off,off,off,10,95,Walk,Center,10,None,1,off,extra"
            )
            .is_err()
        );
        let mut none = FieldSlot::empty();
        none.field = Some(FieldKind::Clover);
        assert_eq!(FieldSlot::decode(&none.encode()).unwrap(), none);
    }
}
