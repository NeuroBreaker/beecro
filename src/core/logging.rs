use std::{fmt::Arguments, io::Write};

pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

/// Account 0 is the application itself, before any account is known.
pub const APP: u32 = 0;

pub fn log(level: Level, account: u32, message: Arguments<'_>) {
    let line = format_line(&timestamp(), level, account, &message.to_string());
    let mut stderr = std::io::stderr().lock();
    let _ = stderr.write_all(line.as_bytes());
}

fn format_line(timestamp: &str, level: Level, account: u32, message: &str) -> String {
    let scope = if account == APP {
        "App".to_owned()
    } else {
        format!("Account {account}")
    };
    format!("{timestamp} [{}] [{scope}] {message}\n", level.label())
}

fn timestamp() -> String {
    // SAFETY: localtime_r only writes into `tm` and reads the time value.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return now.to_string();
        }
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    }
}

#[macro_export]
macro_rules! log_info {
    ($account:expr, $($arg:tt)*) => {
        $crate::core::logging::log(
            $crate::core::logging::Level::Info,
            $account,
            format_args!($($arg)*),
        )
    };
}

#[macro_export]
macro_rules! log_warn {
    ($account:expr, $($arg:tt)*) => {
        $crate::core::logging::log(
            $crate::core::logging::Level::Warn,
            $account,
            format_args!($($arg)*),
        )
    };
}

#[macro_export]
macro_rules! log_error {
    ($account:expr, $($arg:tt)*) => {
        $crate::core::logging::log(
            $crate::core::logging::Level::Error,
            $account,
            format_args!($($arg)*),
        )
    };
}

#[cfg(test)]
mod tests {
    use super::{Level, format_line};

    #[test]
    fn lines_include_timestamp_level_account_and_message() {
        assert_eq!(
            format_line("2026-12-25 01:02:03", Level::Info, 3, "hello"),
            "2026-12-25 01:02:03 [INFO] [Account 3] hello\n"
        );
        assert_eq!(
            format_line("2026-12-25 01:02:03", Level::Error, 0, "failed"),
            "2026-12-25 01:02:03 [ERROR] [App] failed\n"
        );
    }
}
