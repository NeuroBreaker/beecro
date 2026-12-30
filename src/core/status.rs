//! Natro Macro Status tab state, statistics and Discord delivery.
//!
//! Adapted from Natro Macro (GPL-3.0) `submacros/Status.ahk`,
//! `submacros/natro_macro.ahk` (`nm_setStatus`, `nm_setStats`,
//! `nm_WebhookGUI`, `nm_NightAnnouncementGUI`) and `lib/Discord.ahk`.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Result, anyhow};

use super::{config::GatherConfig, env::runtime_dir};
use crate::log_warn;

const STATUS_LOG_LINES: usize = 15;
const MOON_PNG: &[u8] = include_bytes!("../../resources/images/status/moon.png");

const COLOR_RED: i64 = 15_085_139;
const COLOR_PURPLE: i64 = 7_036_559;
const COLOR_BLUE: i64 = 48_355;
const COLOR_YELLOW: i64 = 14_408_468;
const COLOR_GATHERING: i64 = 9_755_247;
const COLOR_CONVERTING: i64 = 8_871_681;
const COLOR_GREEN: i64 = 48_128;
const COLOR_ORANGE: i64 = 16_366_336;
const COLOR_WHITE: i64 = 15_658_739;
const COLOR_DEFAULT: i64 = 3_223_350;
const EASTER_EGG_COLORS: [i64; 7] = [
    16_711_680, 16_744_192, 16_776_960, 65_280, 255, 4_915_330, 9_699_539,
];

static EASTER_EGG_INDEX: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscordMode {
    Webhook,
    Bot,
}

impl DiscordMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Webhook => "Webhook",
            Self::Bot => "Bot",
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "0" | "webhook" => Some(Self::Webhook),
            "1" | "bot" => Some(Self::Bot),
            _ => None,
        }
    }
}

/// Natro Macro `[Status]` settings, persisted statistics and active timers.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusConfig {
    pub log_reverse: bool,

    pub total_runtime: i64,
    pub session_runtime: i64,
    pub total_gather_time: i64,
    pub session_gather_time: i64,
    pub total_convert_time: i64,
    pub session_convert_time: i64,
    pub total_vicious_kills: i64,
    pub session_vicious_kills: i64,
    pub total_boss_kills: i64,
    pub session_boss_kills: i64,
    pub total_bug_kills: i64,
    pub session_bug_kills: i64,
    pub total_planters_collected: i64,
    pub session_planters_collected: i64,
    pub total_quests_complete: i64,
    pub session_quests_complete: i64,
    pub total_disconnects: i64,
    pub session_disconnects: i64,

    pub discord_mode: DiscordMode,
    pub discord_check: bool,
    pub webhook: String,
    pub bot_token: String,
    pub main_channel_check: bool,
    pub main_channel_id: String,
    pub report_channel_check: bool,
    pub report_channel_id: String,
    pub webhook_easter_egg: bool,
    pub ss_check: bool,
    pub ss_debugging: bool,
    pub critical_ss_check: bool,
    pub amulet_ss_check: bool,
    pub machine_ss_check: bool,
    pub balloon_ss_check: bool,
    pub vicious_ss_check: bool,
    pub death_ss_check: bool,
    pub planter_ss_check: bool,
    pub honey_ss_check: bool,
    pub honey_update_ss_check: bool,
    pub critical_check: bool,
    pub discord_uid: String,
    pub discord_uid_commands: String,
    pub critical_error_ping_check: bool,
    pub disconnect_ping_check: bool,
    pub game_frozen_ping_check: bool,
    pub phantom_ping_check: bool,
    pub unexpected_death_ping_check: bool,
    pub emergency_balloon_ping_check: bool,
    pub command_prefix: String,

    pub night_announcement_check: bool,
    pub night_announcement_name: String,
    pub night_announcement_ping_id: String,
    pub night_announcement_webhook: String,
    pub priv_server: String,

    /// Start time of the current active runtime, or 0 when paused/stopped.
    pub macro_start: i64,
    /// Start time of the current active gather interval, or 0.
    pub gather_start: i64,
    /// Start time of the current active convert interval, or 0.
    pub convert_start: i64,
}

impl Default for StatusConfig {
    fn default() -> Self {
        Self {
            log_reverse: false,
            total_runtime: 0,
            session_runtime: 0,
            total_gather_time: 0,
            session_gather_time: 0,
            total_convert_time: 0,
            session_convert_time: 0,
            total_vicious_kills: 0,
            session_vicious_kills: 0,
            total_boss_kills: 0,
            session_boss_kills: 0,
            total_bug_kills: 0,
            session_bug_kills: 0,
            total_planters_collected: 0,
            session_planters_collected: 0,
            total_quests_complete: 0,
            session_quests_complete: 0,
            total_disconnects: 0,
            session_disconnects: 0,
            discord_mode: DiscordMode::Webhook,
            discord_check: false,
            webhook: String::new(),
            bot_token: String::new(),
            main_channel_check: true,
            main_channel_id: String::new(),
            report_channel_check: true,
            report_channel_id: String::new(),
            webhook_easter_egg: false,
            ss_check: false,
            ss_debugging: false,
            critical_ss_check: true,
            amulet_ss_check: true,
            machine_ss_check: true,
            balloon_ss_check: true,
            vicious_ss_check: true,
            death_ss_check: true,
            planter_ss_check: true,
            honey_ss_check: false,
            honey_update_ss_check: true,
            critical_check: false,
            discord_uid: String::new(),
            discord_uid_commands: String::new(),
            critical_error_ping_check: true,
            disconnect_ping_check: true,
            game_frozen_ping_check: true,
            phantom_ping_check: true,
            unexpected_death_ping_check: false,
            emergency_balloon_ping_check: false,
            command_prefix: "?".to_owned(),
            night_announcement_check: false,
            night_announcement_name: String::new(),
            night_announcement_ping_id: String::new(),
            night_announcement_webhook: String::new(),
            priv_server: String::new(),
            macro_start: 0,
            gather_start: 0,
            convert_start: 0,
        }
    }
}

fn escape_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '%' => out.push_str("%25"),
            ';' => out.push_str("%3B"),
            '=' => out.push_str("%3D"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_value(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[index + 1..index + 3])
            && let Ok(value) = u8::from_str_radix(hex, 16)
        {
            out.push(value);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn bool_str(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

fn parse_bool(raw: &str) -> Result<bool> {
    match raw {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(anyhow!("invalid status switch: {raw}")),
    }
}

impl StatusConfig {
    pub fn encode(&self) -> String {
        let mut fields: Vec<(&str, String)> = Vec::new();
        let mut push = |key: &'static str, value: String| fields.push((key, value));
        push("v", "1".to_owned());
        for (key, value) in [
            ("log_reverse", self.log_reverse),
            ("discord_check", self.discord_check),
            ("main_channel_check", self.main_channel_check),
            ("report_channel_check", self.report_channel_check),
            ("webhook_easter_egg", self.webhook_easter_egg),
            ("ss_check", self.ss_check),
            ("ss_debugging", self.ss_debugging),
            ("critical_ss_check", self.critical_ss_check),
            ("amulet_ss_check", self.amulet_ss_check),
            ("machine_ss_check", self.machine_ss_check),
            ("balloon_ss_check", self.balloon_ss_check),
            ("vicious_ss_check", self.vicious_ss_check),
            ("death_ss_check", self.death_ss_check),
            ("planter_ss_check", self.planter_ss_check),
            ("honey_ss_check", self.honey_ss_check),
            ("honey_update_ss_check", self.honey_update_ss_check),
            ("critical_check", self.critical_check),
            ("critical_error_ping_check", self.critical_error_ping_check),
            ("disconnect_ping_check", self.disconnect_ping_check),
            ("game_frozen_ping_check", self.game_frozen_ping_check),
            ("phantom_ping_check", self.phantom_ping_check),
            (
                "unexpected_death_ping_check",
                self.unexpected_death_ping_check,
            ),
            (
                "emergency_balloon_ping_check",
                self.emergency_balloon_ping_check,
            ),
            ("night_announcement_check", self.night_announcement_check),
        ] {
            push(key, bool_str(value).to_owned());
        }
        for (key, value) in [
            ("discord_mode", self.discord_mode.as_str().to_owned()),
            ("webhook", escape_value(&self.webhook)),
            ("bot_token", escape_value(&self.bot_token)),
            ("main_channel_id", escape_value(&self.main_channel_id)),
            ("report_channel_id", escape_value(&self.report_channel_id)),
            ("discord_uid", escape_value(&self.discord_uid)),
            (
                "discord_uid_commands",
                escape_value(&self.discord_uid_commands),
            ),
            ("command_prefix", escape_value(&self.command_prefix)),
            (
                "night_announcement_name",
                escape_value(&self.night_announcement_name),
            ),
            (
                "night_announcement_ping_id",
                escape_value(&self.night_announcement_ping_id),
            ),
            (
                "night_announcement_webhook",
                escape_value(&self.night_announcement_webhook),
            ),
            ("priv_server", escape_value(&self.priv_server)),
        ] {
            push(key, value);
        }
        for (key, value) in [
            ("total_runtime", self.total_runtime),
            ("session_runtime", self.session_runtime),
            ("total_gather_time", self.total_gather_time),
            ("session_gather_time", self.session_gather_time),
            ("total_convert_time", self.total_convert_time),
            ("session_convert_time", self.session_convert_time),
            ("total_vicious_kills", self.total_vicious_kills),
            ("session_vicious_kills", self.session_vicious_kills),
            ("total_boss_kills", self.total_boss_kills),
            ("session_boss_kills", self.session_boss_kills),
            ("total_bug_kills", self.total_bug_kills),
            ("session_bug_kills", self.session_bug_kills),
            ("total_planters_collected", self.total_planters_collected),
            (
                "session_planters_collected",
                self.session_planters_collected,
            ),
            ("total_quests_complete", self.total_quests_complete),
            ("session_quests_complete", self.session_quests_complete),
            ("total_disconnects", self.total_disconnects),
            ("session_disconnects", self.session_disconnects),
            ("macro_start", self.macro_start),
            ("gather_start", self.gather_start),
            ("convert_start", self.convert_start),
        ] {
            push(key, value.to_string());
        }
        fields
            .into_iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    pub fn decode(raw: &str) -> Result<Self> {
        if raw.trim().is_empty() {
            return Ok(Self::default());
        }
        let mut config = Self::default();
        for entry in raw.split(';') {
            if entry.trim().is_empty() {
                continue;
            }
            let (key, value) = entry
                .split_once('=')
                .ok_or_else(|| anyhow!("invalid status entry: {entry}"))?;
            let key = key.trim();
            let value = value.trim();
            let parse_i64 = |name: &str| -> Result<i64> {
                value
                    .parse::<i64>()
                    .map_err(|error| anyhow!("invalid {name}: {error}"))
            };
            let parse_bool_field = |name: &str| -> Result<bool> {
                parse_bool(value).map_err(|_| anyhow!("invalid {name}: {value}"))
            };
            match key {
                "v" => {
                    if value != "1" {
                        return Err(anyhow!("unsupported status config version: {value}"));
                    }
                }
                "log_reverse" => config.log_reverse = parse_bool_field(key)?,
                "discord_check" => config.discord_check = parse_bool_field(key)?,
                "main_channel_check" => config.main_channel_check = parse_bool_field(key)?,
                "report_channel_check" => config.report_channel_check = parse_bool_field(key)?,
                "webhook_easter_egg" => config.webhook_easter_egg = parse_bool_field(key)?,
                "ss_check" => config.ss_check = parse_bool_field(key)?,
                "ss_debugging" => config.ss_debugging = parse_bool_field(key)?,
                "critical_ss_check" => config.critical_ss_check = parse_bool_field(key)?,
                "amulet_ss_check" => config.amulet_ss_check = parse_bool_field(key)?,
                "machine_ss_check" => config.machine_ss_check = parse_bool_field(key)?,
                "balloon_ss_check" => config.balloon_ss_check = parse_bool_field(key)?,
                "vicious_ss_check" => config.vicious_ss_check = parse_bool_field(key)?,
                "death_ss_check" => config.death_ss_check = parse_bool_field(key)?,
                "planter_ss_check" => config.planter_ss_check = parse_bool_field(key)?,
                "honey_ss_check" => config.honey_ss_check = parse_bool_field(key)?,
                "honey_update_ss_check" => config.honey_update_ss_check = parse_bool_field(key)?,
                "critical_check" => config.critical_check = parse_bool_field(key)?,
                "critical_error_ping_check" => {
                    config.critical_error_ping_check = parse_bool_field(key)?
                }
                "disconnect_ping_check" => config.disconnect_ping_check = parse_bool_field(key)?,
                "game_frozen_ping_check" => config.game_frozen_ping_check = parse_bool_field(key)?,
                "phantom_ping_check" => config.phantom_ping_check = parse_bool_field(key)?,
                "unexpected_death_ping_check" => {
                    config.unexpected_death_ping_check = parse_bool_field(key)?
                }
                "emergency_balloon_ping_check" => {
                    config.emergency_balloon_ping_check = parse_bool_field(key)?
                }
                "night_announcement_check" => {
                    config.night_announcement_check = parse_bool_field(key)?
                }
                "discord_mode" => {
                    config.discord_mode = DiscordMode::parse(value)
                        .ok_or_else(|| anyhow!("invalid discord mode: {value}"))?
                }
                "webhook" => config.webhook = unescape_value(value),
                "bot_token" => config.bot_token = unescape_value(value),
                "main_channel_id" => config.main_channel_id = unescape_value(value),
                "report_channel_id" => config.report_channel_id = unescape_value(value),
                "discord_uid" => config.discord_uid = unescape_value(value),
                "discord_uid_commands" => config.discord_uid_commands = unescape_value(value),
                "command_prefix" => config.command_prefix = unescape_value(value),
                "night_announcement_name" => config.night_announcement_name = unescape_value(value),
                "night_announcement_ping_id" => {
                    config.night_announcement_ping_id = unescape_value(value)
                }
                "night_announcement_webhook" => {
                    config.night_announcement_webhook = unescape_value(value)
                }
                "priv_server" => config.priv_server = unescape_value(value),
                "total_runtime" => config.total_runtime = parse_i64(key)?,
                "session_runtime" => config.session_runtime = parse_i64(key)?,
                "total_gather_time" => config.total_gather_time = parse_i64(key)?,
                "session_gather_time" => config.session_gather_time = parse_i64(key)?,
                "total_convert_time" => config.total_convert_time = parse_i64(key)?,
                "session_convert_time" => config.session_convert_time = parse_i64(key)?,
                "total_vicious_kills" => config.total_vicious_kills = parse_i64(key)?,
                "session_vicious_kills" => config.session_vicious_kills = parse_i64(key)?,
                "total_boss_kills" => config.total_boss_kills = parse_i64(key)?,
                "session_boss_kills" => config.session_boss_kills = parse_i64(key)?,
                "total_bug_kills" => config.total_bug_kills = parse_i64(key)?,
                "session_bug_kills" => config.session_bug_kills = parse_i64(key)?,
                "total_planters_collected" => config.total_planters_collected = parse_i64(key)?,
                "session_planters_collected" => config.session_planters_collected = parse_i64(key)?,
                "total_quests_complete" => config.total_quests_complete = parse_i64(key)?,
                "session_quests_complete" => config.session_quests_complete = parse_i64(key)?,
                "total_disconnects" => config.total_disconnects = parse_i64(key)?,
                "session_disconnects" => config.session_disconnects = parse_i64(key)?,
                "macro_start" => config.macro_start = parse_i64(key)?,
                "gather_start" => config.gather_start = parse_i64(key)?,
                "convert_start" => config.convert_start = parse_i64(key)?,
                other => return Err(anyhow!("unknown status setting: {other}")),
            }
        }
        Ok(config)
    }

    /// Copy helper-owned statistics and active timers from another config.
    pub fn copy_runtime_from(&mut self, other: &Self) {
        self.total_runtime = other.total_runtime;
        self.session_runtime = other.session_runtime;
        self.total_gather_time = other.total_gather_time;
        self.session_gather_time = other.session_gather_time;
        self.total_convert_time = other.total_convert_time;
        self.session_convert_time = other.session_convert_time;
        self.total_vicious_kills = other.total_vicious_kills;
        self.session_vicious_kills = other.session_vicious_kills;
        self.total_boss_kills = other.total_boss_kills;
        self.session_boss_kills = other.session_boss_kills;
        self.total_bug_kills = other.total_bug_kills;
        self.session_bug_kills = other.session_bug_kills;
        self.total_planters_collected = other.total_planters_collected;
        self.session_planters_collected = other.session_planters_collected;
        self.total_quests_complete = other.total_quests_complete;
        self.session_quests_complete = other.session_quests_complete;
        self.total_disconnects = other.total_disconnects;
        self.session_disconnects = other.session_disconnects;
        self.macro_start = other.macro_start;
        self.gather_start = other.gather_start;
        self.convert_start = other.convert_start;
    }

    pub fn reset_total(&mut self) {
        self.total_runtime = 0;
        self.total_gather_time = 0;
        self.total_convert_time = 0;
        self.total_vicious_kills = 0;
        self.total_boss_kills = 0;
        self.total_bug_kills = 0;
        self.total_planters_collected = 0;
        self.total_quests_complete = 0;
        self.total_disconnects = 0;
    }

    pub fn reset_session(&mut self) {
        self.session_runtime = 0;
        self.session_gather_time = 0;
        self.session_convert_time = 0;
        self.session_vicious_kills = 0;
        self.session_boss_kills = 0;
        self.session_bug_kills = 0;
        self.session_planters_collected = 0;
        self.session_quests_complete = 0;
        self.session_disconnects = 0;
    }

    pub fn add_vicious_kill(&mut self) {
        self.total_vicious_kills += 1;
        self.session_vicious_kills += 1;
    }

    pub fn add_boss_kill(&mut self) {
        self.total_boss_kills += 1;
        self.session_boss_kills += 1;
    }

    pub fn add_bug_kills(&mut self, count: i64) {
        self.total_bug_kills += count;
        self.session_bug_kills += count;
    }

    pub fn add_planter_collected(&mut self) {
        self.total_planters_collected += 1;
        self.session_planters_collected += 1;
    }

    fn active_deltas(&self, now: i64) -> (i64, i64, i64) {
        let runtime = if self.macro_start > 0 {
            now.saturating_sub(self.macro_start).max(0)
        } else {
            0
        };
        let gather = if self.gather_start > 0 {
            now.saturating_sub(self.gather_start).max(0)
        } else {
            0
        };
        let convert = if self.convert_start > 0 {
            now.saturating_sub(self.convert_start).max(0)
        } else {
            0
        };
        (runtime, gather, convert)
    }

    /// Text shown in Natro's Total and Session columns.
    pub fn stats_strings(&self, now: i64) -> (String, String) {
        let (runtime_delta, gather_delta, convert_delta) = self.active_deltas(now);
        let total = format!(
            "Runtime: {}\nGather: {}\nConvert: {}\nViciousKills={}\nBossKills={}\nBugKills={}\nPlantersCollected={}\nQuestsComplete={}\nDisconnects={}",
            format_duration(self.total_runtime + runtime_delta),
            format_duration(self.total_gather_time + gather_delta),
            format_duration(self.total_convert_time + convert_delta),
            self.total_vicious_kills,
            self.total_boss_kills,
            self.total_bug_kills,
            self.total_planters_collected,
            self.total_quests_complete,
            self.total_disconnects,
        );
        let session = format!(
            "Runtime: {}\nGather: {}\nConvert: {}\nViciousKills={}\nBossKills={}\nBugKills={}\nPlantersCollected={}\nQuestsComplete={}\nDisconnects={}",
            format_duration(self.session_runtime + runtime_delta),
            format_duration(self.session_gather_time + gather_delta),
            format_duration(self.session_convert_time + convert_delta),
            self.session_vicious_kills,
            self.session_boss_kills,
            self.session_bug_kills,
            self.session_planters_collected,
            self.session_quests_complete,
            self.session_disconnects,
        );
        (total, session)
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn format_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

fn format_mmss(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn local_hms(now: i64) -> (i32, i32, i32) {
    // SAFETY: localtime_r only reads `now` and writes into `tm`.
    unsafe {
        let time = now as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&time, &mut tm).is_null() {
            return (0, 0, 0);
        }
        (tm.tm_hour, tm.tm_min, tm.tm_sec)
    }
}

fn utc_timestamp(now: i64) -> String {
    // SAFETY: gmtime_r only reads `now` and writes into `tm`.
    unsafe {
        let time = now as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::gmtime_r(&time, &mut tm).is_null() {
            return String::new();
        }
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    }
}

fn first_line(text: &str) -> &str {
    text.split(['\n', '\r']).next().unwrap_or(text)
}

fn format_log_line(now: i64, state: &str, objective: &str) -> String {
    let (hour, minute, second) = local_hms(now);
    format!(
        "[{hour}:{minute}:{second}] {state}: {}",
        first_line(objective)
    )
}

fn log_path(account: u32) -> Option<PathBuf> {
    let dir = Path::new(&runtime_dir().ok()?).join("beecro");
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&dir)
        .ok()?;
    Some(dir.join(format!("status-{account}.log")))
}

/// Natro initialises the Status Log with `Startup: UI` when the UI opens.
pub fn init_log(account: u32) {
    let Some(path) = log_path(account) else {
        return;
    };
    let line = format_log_line(unix_now(), "Startup", "UI");
    let _ = fs::write(path, format!("{line}\n"));
}

fn append_log_line(account: u32, line: &str) {
    let Some(path) = log_path(account) else {
        return;
    };
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(format!("{line}\n").as_bytes());
    }
}

/// Returns the most recent status entries (oldest first, at most 15).
pub fn read_log(account: u32) -> Vec<String> {
    let Some(path) = log_path(account) else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let lines: Vec<String> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_owned)
        .collect();
    let start = lines.len().saturating_sub(STATUS_LOG_LINES);
    lines[start..].to_vec()
}

fn last_non_paused_status(account: u32) -> Option<(String, String)> {
    for line in read_log(account).iter().rev() {
        let Some((_, rest)) = line.split_once("] ") else {
            continue;
        };
        let Some((state, objective)) = rest.split_once(": ") else {
            continue;
        };
        if state == "Paused" {
            continue;
        }
        return Some((state.to_owned(), objective.to_owned()));
    }
    None
}

fn update_stats(account: u32, config: &mut GatherConfig, change: impl FnOnce(&mut StatusConfig)) {
    config.merge_disk_status_runtime(account);
    change(&mut config.status);
    if let Err(error) = config.save_settings_status_runtime(account) {
        log_warn!(account, "could not save status stats: {error:#}");
    }
}

pub fn add_vicious_kill(account: u32, config: &mut GatherConfig) {
    update_stats(account, config, StatusConfig::add_vicious_kill);
}

pub fn add_boss_kill(account: u32, config: &mut GatherConfig) {
    update_stats(account, config, StatusConfig::add_boss_kill);
}

pub fn add_bug_kills(account: u32, config: &mut GatherConfig, count: i64) {
    update_stats(account, config, |status| status.add_bug_kills(count));
}

pub fn add_planter_collected(account: u32, config: &mut GatherConfig) {
    update_stats(account, config, StatusConfig::add_planter_collected);
}

fn save_runtime(account: u32, config: &GatherConfig) {
    if let Err(error) = config.save_settings_status_runtime(account) {
        log_warn!(account, "could not save status runtime: {error:#}");
    }
}

fn accumulate_intervals(config: &mut GatherConfig, now: i64) {
    if config.status.macro_start > 0 {
        let elapsed = now.saturating_sub(config.status.macro_start).max(0);
        config.status.total_runtime += elapsed;
        config.status.session_runtime += elapsed;
        config.status.macro_start = 0;
    }
    if config.status.gather_start > 0 {
        let elapsed = now.saturating_sub(config.status.gather_start).max(0);
        config.status.total_gather_time += elapsed;
        config.status.session_gather_time += elapsed;
        config.status.gather_start = 0;
    }
    if config.status.convert_start > 0 {
        let elapsed = now.saturating_sub(config.status.convert_start).max(0);
        config.status.total_convert_time += elapsed;
        config.status.session_convert_time += elapsed;
        config.status.convert_start = 0;
    }
}

/// Fresh Start (or Start after Stop) resets session stats like Natro.
pub fn helper_begin(config: &mut GatherConfig, reset_session: bool, gather_resumes: bool) {
    let account = config.account;
    let now = unix_now();
    config.merge_disk_status_runtime(account);
    if reset_session {
        config.status.reset_session();
        config.status.macro_start = now;
        config.status.gather_start = 0;
        config.status.convert_start = 0;
    } else {
        config.status.macro_start = now;
        config.status.gather_start = if gather_resumes { now } else { 0 };
        config.status.convert_start = 0;
    }
    save_runtime(account, config);
    let display = config.display.clone();
    let status = config.status.clone();
    if reset_session {
        record_status(account, &display, &status, "Begin", "Macro");
        record_status(account, &display, &status, "Begin", "Main Loop");
    } else if let Some((state, objective)) = last_non_paused_status(account) {
        record_status(account, &display, &status, &state, &objective);
    } else {
        record_status(account, &display, &status, "Begin", "Main Loop");
    }
}

pub fn helper_idle(config: &mut GatherConfig, stopped: bool) {
    let account = config.account;
    config.merge_disk_status_runtime(account);
    accumulate_intervals(config, unix_now());
    save_runtime(account, config);
    let display = config.display.clone();
    let status = config.status.clone();
    if stopped {
        record_status(account, &display, &status, "End", "Macro");
    } else {
        record_status(
            account,
            &display,
            &status,
            "Paused",
            "Press Pause to Continue",
        );
    }
}

pub fn helper_exit(config: &mut GatherConfig) {
    let account = config.account;
    config.merge_disk_status_runtime(account);
    accumulate_intervals(config, unix_now());
    save_runtime(account, config);
}

pub fn begin_gather(config: &mut GatherConfig) {
    let account = config.account;
    let now = unix_now();
    config.merge_disk_status_runtime(account);
    config.status.gather_start = now;
    save_runtime(account, config);
    let objective = format!(
        "{}\nLimit {} - {} - {} - {} {}",
        config.field.label(),
        config.until_mins,
        config.pattern.label(),
        config.pattern_options.size.label(),
        config.sprinkler_location.label(),
        config.sprinkler_distance,
    );
    let display = config.display.clone();
    let status = config.status.clone();
    record_status(account, &display, &status, "Gathering", &objective);
}

pub fn end_gather(config: &mut GatherConfig, reason: &str) {
    let account = config.account;
    let now = unix_now();
    config.merge_disk_status_runtime(account);
    let elapsed = if config.status.gather_start > 0 {
        let elapsed = now.saturating_sub(config.status.gather_start).max(0);
        config.status.total_gather_time += elapsed;
        config.status.session_gather_time += elapsed;
        config.status.gather_start = 0;
        save_runtime(account, config);
        elapsed
    } else {
        return;
    };
    let objective = format!(
        "Ended\nTime {} - {} - Return: {}",
        format_mmss(elapsed),
        reason,
        config.return_method.as_str()
    );
    let display = config.display.clone();
    let status = config.status.clone();
    record_status(account, &display, &status, "Gathering", &objective);
}

pub fn begin_convert(config: &mut GatherConfig) {
    let account = config.account;
    let now = unix_now();
    config.merge_disk_status_runtime(account);
    if config.status.convert_start > 0 {
        return;
    }
    config.status.convert_start = now;
    save_runtime(account, config);
    let display = config.display.clone();
    let status = config.status.clone();
    record_status(account, &display, &status, "Converting", "Backpack");
}

pub fn end_convert(config: &mut GatherConfig, finished: bool) {
    let account = config.account;
    let now = unix_now();
    config.merge_disk_status_runtime(account);
    let elapsed = if config.status.convert_start > 0 {
        let elapsed = now.saturating_sub(config.status.convert_start).max(0);
        config.status.total_convert_time += elapsed;
        config.status.session_convert_time += elapsed;
        config.status.convert_start = 0;
        save_runtime(account, config);
        elapsed
    } else {
        return;
    };
    let objective = if finished {
        format!("Backpack Emptied\nTime: {}", format_mmss(elapsed))
    } else {
        format!("Interrupted\nTime: {}", format_mmss(elapsed))
    };
    let display = config.display.clone();
    let status = config.status.clone();
    record_status(account, &display, &status, "Converting", &objective);
}

/// Append one status line and deliver it to Discord on a worker thread.
pub fn record_status(
    account: u32,
    display: &str,
    config: &StatusConfig,
    state: &str,
    objective: &str,
) {
    let now = unix_now();
    let line = format_log_line(now, state, objective);
    append_log_line(account, &line);
    let wants_night = config.night_announcement_check
        && !config.night_announcement_webhook.trim().is_empty()
        && state == "Detected"
        && objective == "Night";
    if config.discord_check || wants_night {
        let config = config.clone();
        let display = display.to_owned();
        let state = state.to_owned();
        let objective = objective.to_owned();
        thread::spawn(move || {
            deliver_status(account, &config, &display, &state, &objective, now);
        });
    }
}

pub fn validate_webhook(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let rest = raw
        .strip_prefix("https://discord.com/api/webhooks/")
        .or_else(|| raw.strip_prefix("https://discordapp.com/api/webhooks/"))
        .or_else(|| raw.strip_prefix("https://canary.discord.com/api/webhooks/"))
        .or_else(|| raw.strip_prefix("https://ptb.discord.com/api/webhooks/"))
        .or_else(|| raw.strip_prefix("https://canary.discordapp.com/api/webhooks/"))
        .or_else(|| raw.strip_prefix("https://ptb.discordapp.com/api/webhooks/"))?;
    let (id, token) = rest.split_once('/')?;
    if id.is_empty() || !id.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    if token.is_empty()
        || !token
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return None;
    }
    Some(raw.to_owned())
}

pub fn validate_bot_token(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if (50..=83).contains(&raw.len())
        && raw
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        Some(raw.to_owned())
    } else {
        None
    }
}

pub fn validate_channel_id(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if (17..=20).contains(&raw.len()) && raw.chars().all(|ch| ch.is_ascii_digit()) {
        Some(raw.to_owned())
    } else {
        None
    }
}

pub fn validate_discord_uid(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let digits = raw.strip_prefix('&').unwrap_or(raw);
    if (17..=20).contains(&digits.len()) && digits.chars().all(|ch| ch.is_ascii_digit()) {
        Some(raw.to_owned())
    } else {
        None
    }
}

pub fn validate_ping_id(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let digits = raw.strip_prefix('&').unwrap_or(raw);
    if digits.chars().all(|ch| ch.is_ascii_digit()) {
        Some(raw.to_owned())
    } else {
        None
    }
}

pub fn validate_night_name(raw: &str) -> Option<String> {
    (!raw.contains('\\')).then(|| raw.to_owned())
}

fn color_for(state: &str, objective: &str) -> i64 {
    let state_string = format!("{state}: {objective}");
    let lower = state_string.to_ascii_lowercase();
    if matches!(
        state,
        "Disconnected" | "You Died" | "Failed" | "Error" | "Aborting" | "Missing" | "Canceling"
    ) || objective.contains("Phantom")
        || objective.contains("No Balloon Convert")
    {
        COLOR_RED
    } else if objective.contains("Tunnel Bear")
        || objective.contains("King Beetle")
        || objective.contains("Vicious Bee")
        || objective.contains("Snail")
        || objective.contains("Crab")
        || objective.contains("Mondo")
        || objective.contains("Commando")
    {
        COLOR_PURPLE
    } else if objective.contains("Planter") || matches!(state, "Placing" | "Collecting" | "Holding")
    {
        COLOR_BLUE
    } else if matches!(state, "Interrupted" | "Reporting" | "Warning") {
        COLOR_YELLOW
    } else if state == "Gathering" {
        COLOR_GATHERING
    } else if state == "Converting" {
        COLOR_CONVERTING
    } else if matches!(
        state,
        "Boosted" | "Looting" | "Keeping" | "Claimed" | "Completed" | "Collected" | "Obtained"
    ) || lower.contains("confirmed")
        || lower.contains("found")
    {
        COLOR_GREEN
    } else if state == "Starting" {
        COLOR_ORANGE
    } else if matches!(
        state,
        "Startup" | "GUI" | "Detected" | "Closing" | "Begin" | "End"
    ) {
        COLOR_WHITE
    } else {
        COLOR_DEFAULT
    }
}

fn discord_color(config: &StatusConfig, state: &str, objective: &str) -> i64 {
    if config.webhook_easter_egg {
        let index = EASTER_EGG_INDEX.fetch_add(1, Ordering::Relaxed) % EASTER_EGG_COLORS.len();
        EASTER_EGG_COLORS[index]
    } else {
        color_for(state, objective)
    }
}

fn status_ping(config: &StatusConfig, state: &str, objective: &str) -> String {
    if !config.critical_check || config.discord_uid.is_empty() {
        return String::new();
    }
    let state_string = format!("{state}: {objective}");
    let ping = (config.critical_error_ping_check && state == "Error")
        || (config.disconnect_ping_check && state_string.contains("Disconnected"))
        || (config.game_frozen_ping_check
            && state == "Resetting"
            && objective
                .strip_prefix("Character ")
                .and_then(|value| value.parse::<i32>().ok())
                .is_some_and(|value| value % 10 == 5))
        || (config.phantom_ping_check && state_string.contains("Phantom"))
        || (config.unexpected_death_ping_check && state == "You Died")
        || (config.emergency_balloon_ping_check && state_string.contains("No Balloon Convert"))
        || (config.planter_ss_check && state == "Holding" && state_string.contains("Planter"))
        || (state == "Obtained" && state_string.contains("Amulet"));
    if ping {
        format!("<@{}>", config.discord_uid)
    } else {
        String::new()
    }
}

fn wants_screenshot(config: &StatusConfig, state: &str, objective: &str, ping: &str) -> bool {
    if !config.ss_check {
        return false;
    }
    let state_string = format!("{state}: {objective}");
    (config.critical_ss_check && !ping.is_empty())
        || (config.amulet_ss_check && state_string.contains("Amulet"))
        || (config.machine_ss_check && state == "Collected")
        || (config.balloon_ss_check && state_string == "Converting: Balloon")
        || (config.vicious_ss_check && state_string.contains("Completed: Vicious Bee"))
        || (config.death_ss_check && state == "You Died")
        || (state == "Detected" && state_string.contains("Night"))
        || (config.planter_ss_check
            && matches!(state, "Detected" | "Screenshot" | "Holding")
            && state_string.contains("Planter"))
        || (config.honey_ss_check && state_string.contains("Reporting: Daily Honey LB"))
        || (config.ss_debugging
            && (matches!(state, "Placing" | "Collecting" | "Failed")
                || state_string.contains("Next Quest Step")))
        || (state == "Gathering" && !objective.contains("Ended") && config.honey_update_ss_check)
        || (state == "Converting" && objective == "Backpack" && config.honey_update_ss_check)
}

fn json_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn escape_message(raw: &str) -> String {
    raw.replace('\t', "  ").replace('\r', "")
}

fn status_payload_json(
    config: &StatusConfig,
    state: &str,
    objective: &str,
    now: i64,
    with_screenshot: bool,
) -> (String, String, i64) {
    let state_string = format!("{state}: {objective}");
    let color = discord_color(config, state, objective);
    let content = status_ping(config, state, objective);
    let (hour, minute, second) = local_hms(now);
    let raw = format!(" {state_string}");
    let description = escape_message(&format!("[{hour}:{minute}:{second}]{raw}"));
    let mut embed = format!(
        "{{\"description\":{},\"color\":{}",
        json_string(&description),
        color
    );
    if with_screenshot {
        embed.push_str(",\"image\":{\"url\":\"attachment://ss.png\"}");
    }
    embed.push('}');
    let payload = format!(
        "{{\"content\":{},\"embeds\":[{}]}}",
        json_string(&content),
        embed
    );
    (payload, content, color)
}

fn night_payload_json(config: &StatusConfig, now: i64) -> String {
    let server_name = if config.night_announcement_name.is_empty() {
        "Server".to_owned()
    } else {
        format!("{}'s Server", config.night_announcement_name)
    };
    let link = config.priv_server.trim();
    let author_url = if link.is_empty() {
        String::new()
    } else {
        format!(",\"url\":{}", json_string(link))
    };
    let description = if link.is_empty() {
        "A Vicious Bee **may** be found in this server!".to_owned()
    } else {
        format!("A Vicious Bee **may** be found in [this server]({link})!")
    };
    let content = if config.night_announcement_ping_id.is_empty() {
        String::new()
    } else {
        format!(
            "\"content\":{},",
            json_string(&format!("<@{}>", config.night_announcement_ping_id))
        )
    };
    format!(
        "{{{content}\"embeds\":[{{\"author\":{{\"name\":{},\"icon_url\":\"attachment://moon.png\"{author_url}}},\"description\":{},\"color\":0,\"timestamp\":{}}}]}}",
        json_string(&format!("Night Detected in {server_name}")),
        json_string(&description),
        json_string(&utc_timestamp(now)),
    )
}

fn curl_post(url: &str, headers: &[String], content_type: &str, body: &[u8]) -> Result<()> {
    let mut command = Command::new("curl");
    command.args(["-fsS", "--max-time", "30", "-X", "POST"]);
    command
        .arg("-H")
        .arg(format!("Content-Type: {content_type}"));
    for header in headers {
        command.arg("-H").arg(header);
    }
    command
        .arg(url)
        .args(["--data-binary", "@-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(body)?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(anyhow!(
            "curl exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

fn multipart_body(boundary: &str, payload: &str, filename: &str, bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n",
    );
    body.extend_from_slice(payload.as_bytes());
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"files[0]\"; filename=\"{filename}\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

fn capture_png(display: &str) -> Option<Vec<u8>> {
    if display.is_empty() {
        return None;
    }
    let output = Command::new("grim")
        .args(["-t", "png", "-"])
        .env("WAYLAND_DISPLAY", display)
        .output()
        .ok()?;
    (output.status.success() && !output.stdout.is_empty()).then_some(output.stdout)
}

fn discord_target(config: &StatusConfig, report_channel: bool) -> Option<(String, Vec<String>)> {
    match config.discord_mode {
        DiscordMode::Webhook => {
            let webhook = config.webhook.trim();
            if webhook.is_empty() {
                return None;
            }
            let url = if webhook.contains('?') {
                webhook.to_owned()
            } else {
                format!("{webhook}?wait=true")
            };
            Some((url, Vec::new()))
        }
        DiscordMode::Bot => {
            let token = config.bot_token.trim();
            if token.is_empty() {
                return None;
            }
            let channel = if report_channel {
                if config.report_channel_id.len() >= 17 {
                    config.report_channel_id.trim()
                } else {
                    config.main_channel_id.trim()
                }
            } else if config.main_channel_check {
                config.main_channel_id.trim()
            } else {
                return None;
            };
            if channel.is_empty() {
                return None;
            }
            let url = format!("https://discord.com/api/v10/channels/{channel}/messages");
            Some((
                url,
                vec![
                    format!("Authorization: Bot {token}"),
                    "User-Agent: DiscordBot (Beecro, 0.1.0)".to_owned(),
                ],
            ))
        }
    }
}

fn deliver_status(
    account: u32,
    config: &StatusConfig,
    display: &str,
    state: &str,
    objective: &str,
    now: i64,
) {
    let state_string = format!("{state}: {objective}");
    if config.discord_check {
        let report_channel = config.honey_ss_check
            && state == "Reporting"
            && objective.starts_with("Daily Honey LB");
        if let Some((url, headers)) = discord_target(config, report_channel) {
            let ping = status_ping(config, state, objective);
            let screenshot = wants_screenshot(config, state, objective, &ping)
                .then(|| capture_png(display))
                .flatten();
            let (payload, _, _) =
                status_payload_json(config, state, objective, now, screenshot.is_some());
            let result = if let Some(png) = screenshot.as_deref() {
                let boundary = "----beecro-status-boundary";
                let body = multipart_body(boundary, &payload, "ss.png", png);
                curl_post(
                    &url,
                    &headers,
                    &format!("multipart/form-data; boundary={boundary}"),
                    &body,
                )
            } else {
                curl_post(&url, &headers, "application/json", payload.as_bytes())
            };
            if let Err(error) = result {
                log_warn!(account, "Discord status send failed: {error:#}");
            }
        }
    }
    if config.night_announcement_check
        && state_string == "Detected: Night"
        && !config.night_announcement_webhook.trim().is_empty()
        && let Some((url, headers)) = discord_target_for_webhook(&config.night_announcement_webhook)
    {
        let payload = night_payload_json(config, now);
        let boundary = "----beecro-night-boundary";
        let body = multipart_body(boundary, &payload, "moon.png", MOON_PNG);
        if let Err(error) = curl_post(
            &url,
            &headers,
            &format!("multipart/form-data; boundary={boundary}"),
            &body,
        ) {
            log_warn!(account, "Night announcement send failed: {error:#}");
        }
    }
}

fn discord_target_for_webhook(webhook: &str) -> Option<(String, Vec<String>)> {
    let webhook = webhook.trim();
    if webhook.is_empty() {
        return None;
    }
    let url = if webhook.contains('?') {
        webhook.to_owned()
    } else {
        format!("{webhook}?wait=true")
    };
    Some((url, Vec::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_config_round_trips_all_fields() {
        let mut config = StatusConfig {
            log_reverse: true,
            total_runtime: 123,
            session_runtime: 45,
            total_gather_time: 67,
            session_gather_time: 89,
            total_convert_time: 10,
            session_convert_time: 11,
            total_vicious_kills: 2,
            session_vicious_kills: 1,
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
            discord_mode: DiscordMode::Bot,
            discord_check: true,
            webhook: "https://discord.com/api/webhooks/1/a?wait=true;x=y".to_owned(),
            bot_token: "abc.DEF_123".to_owned(),
            main_channel_check: false,
            main_channel_id: "123456789012345678".to_owned(),
            report_channel_check: false,
            report_channel_id: "123456789012345679".to_owned(),
            webhook_easter_egg: true,
            ss_check: true,
            ss_debugging: true,
            critical_ss_check: false,
            amulet_ss_check: false,
            machine_ss_check: false,
            balloon_ss_check: false,
            vicious_ss_check: false,
            death_ss_check: false,
            planter_ss_check: false,
            honey_ss_check: true,
            honey_update_ss_check: false,
            critical_check: true,
            discord_uid: "&123456789012345678".to_owned(),
            discord_uid_commands: "&123456789012345679".to_owned(),
            critical_error_ping_check: false,
            disconnect_ping_check: false,
            game_frozen_ping_check: false,
            phantom_ping_check: false,
            unexpected_death_ping_check: true,
            emergency_balloon_ping_check: true,
            command_prefix: "!!".to_owned(),
            night_announcement_check: true,
            night_announcement_name: "Test".to_owned(),
            night_announcement_ping_id: "&123456789012345678".to_owned(),
            night_announcement_webhook: "https://discord.com/api/webhooks/2/token".to_owned(),
            priv_server: "https://roblox.com/games/1537690962/?privateServerLinkCode=x".to_owned(),
            macro_start: 1000,
            gather_start: 1001,
            convert_start: 1002,
        };
        let decoded = StatusConfig::decode(&config.encode()).unwrap();
        assert_eq!(decoded, config);
        config.log_reverse = false;
        assert_eq!(StatusConfig::decode("").unwrap(), StatusConfig::default());
        assert!(StatusConfig::decode("v=2").is_err());
        assert!(StatusConfig::decode("bogus=1").is_err());
    }

    #[test]
    fn stats_format_active_deltas_and_reset() {
        let mut config = StatusConfig {
            total_runtime: 3600,
            session_runtime: 10,
            total_gather_time: 60,
            total_bug_kills: 3,
            session_bug_kills: 1,
            total_boss_kills: 2,
            session_boss_kills: 2,
            total_vicious_kills: 4,
            session_vicious_kills: 4,
            total_planters_collected: 5,
            session_planters_collected: 5,
            macro_start: 1000,
            gather_start: 1010,
            convert_start: 1020,
            ..StatusConfig::default()
        };
        let (total, session) = config.stats_strings(1030);
        assert!(total.starts_with("Runtime: 01:00:30\nGather: 00:01:20\nConvert: 00:00:10\n"));
        assert!(total.contains("ViciousKills=4\nBossKills=2\nBugKills=3\nPlantersCollected=5\nQuestsComplete=0\nDisconnects=0"));
        assert!(session.starts_with("Runtime: 00:00:40\nGather: 00:00:20\nConvert: 00:00:10\n"));
        assert!(session.contains("ViciousKills=4\nBossKills=2\nBugKills=1\nPlantersCollected=5"));

        config.reset_total();
        assert_eq!(config.total_runtime, 0);
        assert_eq!(config.total_bug_kills, 0);
        assert_eq!(config.session_bug_kills, 1);
        assert_eq!(config.macro_start, 1000);

        config.reset_session();
        assert_eq!(config.session_runtime, 0);
        assert_eq!(config.total_runtime, 0);
    }

    #[test]
    fn log_lines_match_natro_first_line_format() {
        let line = format_log_line(0, "Gathering", "Sunflower\nLimit 20");
        assert!(line.starts_with('['));
        assert!(line.ends_with("] Gathering: Sunflower"));
        assert!(!line.contains('\n'));

        let (payload, content, color) =
            status_payload_json(&StatusConfig::default(), "Error", "boom\nline2", 0, false);
        assert!(payload.contains("\"color\":15085139"));
        assert!(payload.contains("Error: boom\\nline2"));
        assert_eq!(content, "");
        assert_eq!(color, COLOR_RED);
    }

    #[test]
    fn discord_validation_matches_natro() {
        assert_eq!(
            validate_webhook("https://discord.com/api/webhooks/123/abc-DEF_1").as_deref(),
            Some("https://discord.com/api/webhooks/123/abc-DEF_1")
        );
        assert!(validate_webhook("https://example.com/api/webhooks/123/abc").is_none());
        assert!(validate_webhook("https://discord.com/api/webhooks/abc/def").is_none());
        let token = "a".repeat(60);
        assert_eq!(validate_bot_token(&token).as_deref(), Some(token.as_str()));
        assert!(validate_bot_token("short").is_none());
        assert!(validate_channel_id("123456789012345678").is_some());
        assert!(validate_channel_id("123").is_none());
        assert!(validate_discord_uid("&123456789012345678").is_some());
        assert!(validate_discord_uid("123").is_none());
        assert!(validate_ping_id("").is_some());
        assert!(validate_ping_id("&123").is_some());
        assert!(validate_ping_id("abc").is_none());
        assert!(validate_night_name("ok").is_some());
        assert!(validate_night_name("bad\\name").is_none());
    }

    #[test]
    fn payload_colors_pings_and_night_announcement() {
        let mut config = StatusConfig {
            critical_check: true,
            discord_uid: "123456789012345678".to_owned(),
            ..StatusConfig::default()
        };
        let (payload, content, color) = status_payload_json(&config, "Error", "failed", 0, false);
        assert_eq!(content, "<@123456789012345678>");
        assert_eq!(color, COLOR_RED);
        assert!(payload.contains("\"content\":\"<@123456789012345678>\""));

        config.night_announcement_name = "Alice".to_owned();
        config.night_announcement_ping_id = "&987654321098765432".to_owned();
        config.priv_server = "https://example.test/server".to_owned();
        let payload = night_payload_json(&config, 0);
        assert!(payload.contains("Night Detected in Alice's Server"));
        assert!(payload.contains("https://example.test/server"));
        assert!(payload.contains("\"content\":\"<@&987654321098765432>\""));
        assert!(payload.contains("\"color\":0"));
        config.night_announcement_ping_id.clear();
        let payload = night_payload_json(&config, 0);
        assert!(payload.starts_with("{\"embeds\":"));
        config.night_announcement_ping_id = "&987654321098765432".to_owned();
    }

    #[test]
    fn multipart_body_contains_payload_and_file() {
        let body = multipart_body("b", "{}", "ss.png", &[1, 2, 3]);
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("name=\"payload_json\""));
        assert!(text.contains("filename=\"ss.png\""));
        assert!(text.contains("Content-Type: image/png"));
        assert!(body.windows(3).any(|window| window == [1, 2, 3]));
        assert!(body.ends_with(b"--b--\r\n"));
    }
}
