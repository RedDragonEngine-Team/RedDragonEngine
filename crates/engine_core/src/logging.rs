//! Structured multi-sink logging system (Console, Ring-Buffer for Editor UI, File sink).

use chrono::{DateTime, Utc};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: DateTime<Utc>,
    pub level: LogLevel,
    pub category: String,
    pub message: String,
}

pub struct Logger {
    entries: RwLock<VecDeque<LogEntry>>,
    max_entries: usize,
    min_level: RwLock<LogLevel>,
    file_path: RwLock<Option<PathBuf>>,
    stdout_enabled: RwLock<bool>,
}

impl Logger {
    pub fn new(max_entries: usize) -> Arc<Self> {
        Arc::new(Self {
            entries: RwLock::new(VecDeque::with_capacity(max_entries)),
            max_entries,
            min_level: RwLock::new(LogLevel::Info),
            file_path: RwLock::new(None),
            stdout_enabled: RwLock::new(true),
        })
    }

    pub fn set_min_level(&self, level: LogLevel) {
        *self.min_level.write() = level;
    }

    pub fn set_stdout(&self, enabled: bool) {
        *self.stdout_enabled.write() = enabled;
    }

    pub fn set_log_file(&self, path: PathBuf) {
        *self.file_path.write() = Some(path);
    }

    pub fn log(&self, level: LogLevel, category: impl Into<String>, message: impl Into<String>) {
        if level < *self.min_level.read() {
            return;
        }
        let entry = LogEntry {
            timestamp: Utc::now(),
            level,
            category: category.into(),
            message: message.into(),
        };

        let line = format!(
            "[{}][{:?}][{}] {}",
            entry.timestamp.format("%H:%M:%S%.3f"),
            entry.level,
            entry.category,
            entry.message
        );

        if *self.stdout_enabled.read() {
            eprintln!("{}", line);
        }

        if let Some(path) = self.file_path.read().as_ref() {
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(file, "{}", line);
            }
        }

        let mut entries = self.entries.write();
        if entries.len() >= self.max_entries.max(1) {
            entries.pop_front();
        }
        entries.push_back(entry);
    }

    pub fn info(&self, cat: &str, msg: impl Into<String>) {
        self.log(LogLevel::Info, cat, msg);
    }
    pub fn warn(&self, cat: &str, msg: impl Into<String>) {
        self.log(LogLevel::Warn, cat, msg);
    }
    pub fn error(&self, cat: &str, msg: impl Into<String>) {
        self.log(LogLevel::Error, cat, msg);
    }
    pub fn debug(&self, cat: &str, msg: impl Into<String>) {
        self.log(LogLevel::Debug, cat, msg);
    }

    pub fn entries(&self) -> Vec<LogEntry> {
        self.entries.read().iter().cloned().collect()
    }

    pub fn filter(&self, min_level: LogLevel, category_substr: &str) -> Vec<LogEntry> {
        let q = category_substr.to_lowercase();
        self.entries
            .read()
            .iter()
            .filter(|e| {
                e.level >= min_level
                    && (q.is_empty()
                        || e.category.to_lowercase().contains(&q)
                        || e.message.to_lowercase().contains(&q))
            })
            .cloned()
            .collect()
    }

    pub fn clear(&self) {
        self.entries.write().clear();
    }
}
