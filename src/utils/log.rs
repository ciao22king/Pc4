//! In-memory ring-buffer logger so the UI Log Panel can display live emulator logs.

use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::LazyLock;

const MAX_LOG_ENTRIES: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
    Debug,
}

impl LogLevel {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERR",
            Self::Debug => "DBG",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: LogLevel,
    pub target: String,
    pub message: String,
}

static LOG_BUFFER: LazyLock<Mutex<VecDeque<LogEntry>>> =
    LazyLock::new(|| Mutex::new(VecDeque::with_capacity(MAX_LOG_ENTRIES)));

pub fn push_log(level: LogLevel, target: &str, message: impl Into<String>) {
    let mut buf = LOG_BUFFER.lock();
    if buf.len() >= MAX_LOG_ENTRIES {
        buf.pop_front();
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let h = (secs / 3600) % 24;
    let m = (secs / 60) % 60;
    let s = secs % 60;
    buf.push_back(LogEntry {
        timestamp: format!("{:02}:{:02}:{:02}", h, m, s),
        level,
        target: target.to_string(),
        message: message.into(),
    });
}

pub fn get_logs() -> Vec<LogEntry> {
    LOG_BUFFER.lock().iter().cloned().collect()
}

pub fn clear_logs() {
    LOG_BUFFER.lock().clear();
}
