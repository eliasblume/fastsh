//! Optional, per-user preferences. Never load configuration from a command's workspace.
use serde::Deserialize;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Config {
    pub show_timings: bool,
    pub metric_labels: Vec<MetricLabel>,
    pub managed_daemons: Vec<ManagedDaemon>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            show_timings: true,
            metric_labels: Vec::new(),
            managed_daemons: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MetricLabel {
    pub prefix: Vec<String>,
    pub label: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ManagedDaemon {
    pub program: PathBuf,
    #[serde(default)]
    pub workers: Vec<PathBuf>,
}

impl ManagedDaemon {
    fn paths(&mut self) -> impl Iterator<Item = &mut PathBuf> {
        std::iter::once(&mut self.program).chain(&mut self.workers)
    }

    fn resolve(&mut self) -> bool {
        self.paths().all(|path| {
            let Ok(resolved) = crate::shell::fence::canonicalize_clean(path) else {
                return false;
            };
            *path = resolved;
            path.is_file()
        }) && !self.workers.contains(&self.program)
    }
}

impl Config {
    fn parse(bytes: &[u8]) -> anyhow::Result<Self> {
        let mut config: Self =
            serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))?;
        for rule in &config.metric_labels {
            // Only a fixed, short public label may reach the metrics ledger.
            anyhow::ensure!(
                (1..=20).contains(&rule.label.len())
                    && rule.label.as_bytes()[0].is_ascii_lowercase()
                    && rule.label.bytes().all(|b| b.is_ascii_lowercase()
                        || b.is_ascii_digit()
                        || matches!(b, b'-' | b'_' | b'.')),
                "invalid metric label"
            );
            anyhow::ensure!(
                !rule.prefix.is_empty()
                    && rule.prefix.iter().all(|s| !s.trim().is_empty()
                        && !s.contains(['/', '\\'])
                        && !s.chars().any(char::is_control)),
                "invalid metric prefix"
            );
        }
        for rule in &mut config.managed_daemons {
            anyhow::ensure!(
                rule.paths().all(|p| p.is_absolute()
                    && p.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                    && !p.to_string_lossy().contains(['*', '?'])),
                "expected absolute executable paths"
            );
        }
        // Stable ordering makes the first of two equally specific rules win.
        config
            .metric_labels
            .sort_by_key(|r| std::cmp::Reverse(r.prefix.len()));
        Ok(config)
    }

    fn load() -> anyhow::Result<Self> {
        let override_path = std::env::var_os("FASTSH_CONFIG");
        let path = if let Some(path) = &override_path {
            PathBuf::from(path)
        } else if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            PathBuf::from(local).join("fastsh").join("config.json")
        } else {
            return Ok(Self::default());
        };
        anyhow::ensure!(path.is_absolute(), "expected an absolute config path");
        let file = match std::fs::File::open(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound && override_path.is_none() => {
                return Ok(Self::default());
            }
            other => other?,
        };
        const LIMIT: u64 = 64 * 1024;
        let mut bytes = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut bytes)?;
        anyhow::ensure!(bytes.len() as u64 <= LIMIT, "config too large");
        Self::parse(&bytes)
    }
}

static CONFIG: OnceLock<Config> = OnceLock::new();

/// Read before starting the async runtime. Do not echo paths or user input to MCP clients.
pub(crate) fn init(allow_daemons: bool) {
    CONFIG.get_or_init(|| {
        let mut cfg = Config::load().unwrap_or_else(|_| {
            eprintln!("fastsh: cannot read or validate config.json, using defaults");
            Config::default()
        });
        if allow_daemons {
            cfg.managed_daemons.retain_mut(ManagedDaemon::resolve);
        } else {
            cfg.managed_daemons.clear();
        }
        cfg
    });
}

pub(crate) fn get() -> &'static Config {
    CONFIG.get_or_init(Config::default)
}

pub(crate) fn timing_prefix(ms: impl std::fmt::Display) -> String {
    if get().show_timings {
        format!("{ms}ms · ")
    } else {
        String::new()
    }
}

pub(crate) fn error_footer(ms: impl std::fmt::Display) -> String {
    format!("[{}error]", timing_prefix(ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_backwards_compatible() {
        let cfg = Config::parse(b"{}").unwrap();
        assert!(cfg.show_timings && cfg.metric_labels.is_empty() && cfg.managed_daemons.is_empty());
        assert!(
            !Config::parse(br#"{"show_timings":false}"#)
                .unwrap()
                .show_timings
        );
    }

    #[test]
    fn rejects_invalid_rules_and_unknown_options() {
        for value in [
            r#"{"show_timing":false}"#,
            r#"{"metric_labels":[{"prefix":[],"label":"check"}]}"#,
            r#"{"metric_labels":[{"prefix":["tool"],"label":"../private"}]}"#,
            r#"{"metric_labels":[{"prefix":["a/b"],"label":"check"}]}"#,
            r#"{"metric_labels":[{"prefix":[""],"label":"check"}]}"#,
            r#"{"managed_daemons":[{"program":"server.exe"}]}"#,
            r#"{"managed_daemons":[{"program":"C:/tools/*.exe"}]}"#,
            r#"{"managed_daemons":[{"program":"C:/tools/server.exe","workers":["worker.exe"]}]}"#,
        ] {
            assert!(Config::parse(value.as_bytes()).is_err());
        }
    }
}
