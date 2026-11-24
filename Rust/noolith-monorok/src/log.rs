//! Quiet structured logging backed by `monorok::core::LogLevel` and `RUST_LOG`.
//!
//! Per `CLAUDE.md`, per-frame and per-object events go to `log_debug!` or
//! `log_trace!`; `log_info!` and `log_warn!` are reserved for what the player
//! needs to see.

use std::sync::OnceLock;

use monorok::core::LogLevel;

fn min_level() -> LogLevel {
    static MIN: OnceLock<LogLevel> = OnceLock::new();
    *MIN.get_or_init(|| {
        let raw = std::env::var("RUST_LOG").unwrap_or_default();
        let lower = raw.trim().to_ascii_lowercase();
        if lower.contains("trace") {
            LogLevel::Trace
        } else if lower.contains("debug") {
            LogLevel::Debug
        } else if lower.contains("warn") {
            LogLevel::Warn
        } else if lower.contains("error") {
            LogLevel::Error
        } else {
            LogLevel::Info
        }
    })
}

pub fn emit(level: LogLevel, message: &str) {
    if level < min_level() {
        return;
    }
    let prefix = match level {
        LogLevel::Trace => "TRACE",
        LogLevel::Debug => "DEBUG",
        LogLevel::Info => "INFO",
        LogLevel::Warn => "WARN",
        LogLevel::Error => "ERROR",
    };
    match level {
        LogLevel::Warn | LogLevel::Error => eprintln!("{prefix} {message}"),
        LogLevel::Trace | LogLevel::Debug | LogLevel::Info => println!("{prefix} {message}"),
    }
}

#[macro_export]
macro_rules! log_trace {
    ($($arg:tt)*) => {
        $crate::log::emit(::monorok::core::LogLevel::Trace, &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => {
        $crate::log::emit(::monorok::core::LogLevel::Debug, &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {
        $crate::log::emit(::monorok::core::LogLevel::Info, &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => {
        $crate::log::emit(::monorok::core::LogLevel::Warn, &format!($($arg)*))
    };
}
