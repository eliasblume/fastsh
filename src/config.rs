//! Optional, per-user preferences. Never load configuration from a command's workspace.
use crate::shell::fence::{
    canonicalize_clean, path_starts_with_ci, raw_win32_trailing_dot_or_space_segment,
};
use serde::Deserialize;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf, Prefix};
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
    program: Executable,
    #[serde(default)]
    workers: Vec<Executable>,
    #[serde(default)]
    keep_on_exit_codes: Vec<u8>,
}

impl ManagedDaemon {
    // Explicit, per-server exceptions for normal command results (for example
    // failed tests). Never truncate Windows exception codes to their low byte.
    pub fn allows_exit(&self, code: i32) -> bool {
        code == 0 || u8::try_from(code).is_ok_and(|c| self.keep_on_exit_codes.contains(&c))
    }

    fn resolve(&mut self) -> bool {
        self.program.resolve()
            && self.workers.iter_mut().all(Executable::resolve)
            && !self.workers.contains(&self.program)
    }

    pub fn leader<'a>(&self, images: impl Iterator<Item = &'a Path>) -> Option<usize> {
        let mut leader = None;
        for (i, image) in images.enumerate() {
            if self.program.matches(image) {
                // Two different paths can now match the same daemon pattern.
                if leader.replace(i).is_some() {
                    return None;
                }
            } else if !self.workers.iter().any(|worker| worker.matches(image)) {
                return None;
            }
        }
        leader
    }
}

#[derive(Deserialize, PartialEq)]
#[serde(try_from = "String")]
enum Executable {
    Exact(PathBuf),
    Pattern {
        root: PathBuf,
        dirs: Vec<glob::Pattern>,
        tail: PathBuf,
    },
}

impl TryFrom<String> for Executable {
    type Error = &'static str;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        let path = Path::new(&raw);
        if !path.is_absolute()
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            || raw.contains('?')
            || path
                .file_name()
                .is_none_or(|name| name.as_encoded_bytes().contains(&b'*'))
        {
            return Err("expected an absolute path with a literal executable name");
        }
        if !raw.contains('*') {
            return Ok(Self::Exact(path.into()));
        }

        // Only vary directory names below a fixed local directory. Split off
        // the literal tail because it can resolve through package-manager links.
        let parts: Vec<_> = raw.split(['/', '\\']).collect();
        let first = parts.iter().position(|p| p.contains('*')).unwrap();
        let last = parts.iter().rposition(|p| p.contains('*')).unwrap();
        if !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
            || first < 2
            || raw[2..].contains(':')
            || raw_win32_trailing_dot_or_space_segment(&raw).is_some()
            || parts
                .iter()
                .any(|p| matches!(*p, "" | "." | "..") || p.matches('*').count() > 1)
        {
            return Err("expected one star per wildcard directory under a fixed local path");
        }
        let dirs = parts[first..=last]
            .iter()
            .map(|name| {
                let pattern = glob::Pattern::escape(name).replace("[*]", "*");
                glob::Pattern::new(&pattern).map_err(|_| "invalid directory pattern")
            })
            .collect::<Result<_, _>>()?;
        Ok(Self::Pattern {
            root: parts[..first].join("/").into(),
            dirs,
            tail: parts[last + 1..].join("/").into(),
        })
    }
}

impl Executable {
    fn resolve(&mut self) -> bool {
        let (path, directory) = match self {
            Self::Exact(path) => (path, false),
            Self::Pattern { root, .. } => (root, true),
        };
        let Ok(resolved) = canonicalize_clean(path) else {
            return false;
        };
        *path = resolved;
        if directory {
            path.is_dir()
        } else {
            path.is_file()
        }
    }

    fn matches(&self, image: &Path) -> bool {
        let (root, dirs, tail) = match self {
            Self::Exact(path) => return path == image,
            Self::Pattern { root, dirs, tail } => (root, dirs, tail),
        };
        if !image
            .file_name()
            .zip(tail.file_name())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
            || !path_starts_with_ci(image, root)
        {
            return false;
        }

        // Check the observed directories only. No tree walk at startup or on
        // each call. The full resolved executable must still be the job image.
        let mut actual = image.iter().skip(root.iter().count());
        let mut candidate = root.clone();
        let options = glob::MatchOptions {
            case_sensitive: false,
            ..glob::MatchOptions::new()
        };
        for pattern in dirs {
            let Some(name) = actual.next().and_then(|n| n.to_str()) else {
                return false;
            };
            if !pattern.matches_with(name, options) {
                return false;
            }
            candidate.push(name);
        }
        canonicalize_clean(&candidate.join(tail)).is_ok_and(|path| path == image)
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
    fn wildcard_daemons_match_observed_directories_and_only_listed_workers() {
        let dir = std::env::temp_dir().join(format!("fastsh-paths-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let root = canonicalize_clean(&dir).unwrap();
        let mut cfg = Config::parse(
            serde_json::json!({"managed_daemons":[{
                "program": root.join("*/[tools]/win-*/server.exe"),
                "workers": [root.join("v*/runtime.exe")]
            }]})
            .to_string()
            .as_bytes(),
        )
        .unwrap();
        let rule = &mut cfg.managed_daemons[0];
        assert!(rule.resolve());
        // Projects and runtime versions can appear after server startup.
        let touch = |name: &str| {
            let file = root.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, []).unwrap();
            canonicalize_clean(&file).unwrap()
        };
        let a = touch("alpha/[tools]/win-arm64/server.exe");
        let b = touch("beta/[tools]/win-x64/server.exe");
        let worker = touch("v1.2/runtime.exe");
        let newer = touch("V2/runtime.exe");
        let leader = |paths: &[&Path]| rule.leader(paths.iter().copied());
        assert_eq!(leader(&[&worker, &a]), Some(1));
        assert_eq!(leader(&[&b, &newer]), Some(0));
        assert_eq!(leader(&[&a, &b]), None);
        assert_eq!(leader(&[&worker]), None);
        assert_eq!(leader(&[&a, &touch("other/runtime.exe")]), None);
        assert_eq!(leader(&[&a, &touch("v1.2/unlisted.exe")]), None);
        for wrong in [
            "alpha/extra/[tools]/win-x64/server.exe",
            "alpha/t/win-arm64/server.exe",
            "alpha/[tools]/other/server.exe",
            "alpha/[tools]/win-arm64/server-copy.exe",
        ] {
            assert_eq!(leader(&[&touch(wrong)]), None, "{wrong}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn wildcard_rechecks_package_links_inside_the_matched_directory() {
        let dir = std::env::temp_dir().join(format!("fastsh-links-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let root = canonicalize_clean(&dir).unwrap();
        std::fs::create_dir_all(root.join("projects/app")).unwrap();
        let mut program =
            Executable::try_from(format!("{}/projects/*/tool/server.exe", root.display())).unwrap();
        assert!(program.resolve());
        let mut previous = None;
        for (target, allowed) in [
            (r"projects\app\store\v1", true),
            (r"projects\app\store\v2", true),
            ("outside", false),
        ] {
            std::fs::create_dir_all(root.join(target)).unwrap();
            let server = root.join(target).join("server.exe");
            std::fs::write(&server, []).unwrap();
            let link = r"projects\app\tool";
            let made = std::process::Command::new("cmd")
                .args(["/d", "/c", "mklink", "/J", link, target])
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(made.status.success());
            let image = canonicalize_clean(&server).unwrap();
            assert_eq!(program.matches(&image), allowed);
            if let Some(old) = previous.replace(image) {
                assert!(!program.matches(&old));
            }
            std::fs::remove_dir(root.join(link)).unwrap();
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn wildcard_paths_require_a_fixed_root_and_executable_name() {
        for path in [
            "*/server.exe",
            "C:/*/server.exe",
            "C:/tools/**/server.exe",
            "C:/tools/*/../server.exe",
            "C:/tools/*/.. /server.exe",
            "C:/tools/v?/server.exe",
            "C:/tools/*/serv*.exe",
            "C:/tools/*/server.cmd",
            "C:/tools/*/C:/server.exe",
            "//host/share/*/server.exe",
        ] {
            let json = serde_json::json!({"managed_daemons":[{
                "program":"C:/tools/server.exe","workers":[path]
            }]});
            assert!(
                Config::parse(json.to_string().as_bytes()).is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn daemon_exit_codes_are_opt_in_and_exact() {
        let cfg = Config::parse(
            br#"{"managed_daemons":[
            {"program":"C:/tools/one.exe"},
            {"program":"C:/tools/two.exe","keep_on_exit_codes":[1,7]}
        ]}"#,
        )
        .unwrap();
        let rules = &cfg.managed_daemons;
        assert!(rules[0].allows_exit(0));
        assert!(!rules[0].allows_exit(1));
        for code in [0, 1, 7] {
            assert!(rules[1].allows_exit(code));
        }
        for code in [2, 257, -1, i32::MIN + 1] {
            assert!(!rules[1].allows_exit(code));
        }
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
            r#"{"managed_daemons":[{"program":"C:/tools/server.exe","keep_on_exit_codes":[256]}]}"#,
            r#"{"managed_daemons":[{"program":"C:/tools/server.exe","keep_on_exit_codes":[-1]}]}"#,
            r#"{"managed_daemons":[{"program":"C:/tools/*.exe"}]}"#,
            r#"{"managed_daemons":[{"program":"C:/tools/server.exe","workers":["worker.exe"]}]}"#,
        ] {
            assert!(Config::parse(value.as_bytes()).is_err());
        }
    }
}
