use anyhow::{Context, Result};
use engine_core::{EngineConfig, InputMethod, ToneRule};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppPolicy {
    #[default]
    Off,
    Bilingual,
    Vietnamese,
}

impl AppPolicy {
    pub fn is_active(self) -> bool {
        !matches!(self, AppPolicy::Off)
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub default_policy: AppPolicy,
    pub input_method: InputMethod,
    pub tone_rule: ToneRule,
    pub bilingual_auto_restore: bool,
    #[serde(default = "default_true")]
    pub auto_restore_st_words: bool,
    #[serde(default = "default_true")]
    pub flip_key_rshift: bool,
    #[serde(default = "default_true")]
    pub fix_autocomplete: bool,
    /// Register the global `Alt+Z` / `Ctrl+Alt+Z` hotkeys (takes effect on restart).
    #[serde(default = "default_true")]
    pub hotkeys_enabled: bool,
    #[serde(default)]
    pub ui_dark_mode: Option<bool>,
    #[serde(default)]
    pub always_vietnamese: Vec<String>,
    #[serde(default)]
    pub always_english: Vec<String>,
    pub auto_apps: Vec<String>,
    pub excluded_apps: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_policy: AppPolicy::Off,
            input_method: InputMethod::SimpleTelex,
            tone_rule: ToneRule::Modern,
            bilingual_auto_restore: true,
            auto_restore_st_words: true,
            flip_key_rshift: true,
            fix_autocomplete: true,
            hotkeys_enabled: true,
            ui_dark_mode: None,
            always_vietnamese: Vec::new(),
            always_english: Vec::new(),
            auto_apps: vec![
                "chrome.exe".to_string(),
                "msedge.exe".to_string(),
                "firefox.exe".to_string(),
                "brave.exe".to_string(),
                "opera.exe".to_string(),
                "zalo.exe".to_string(),
                "discord.exe".to_string(),
                "telegram.exe".to_string(),
                "slack.exe".to_string(),
                "winword.exe".to_string(),
                "excel.exe".to_string(),
                "powerpnt.exe".to_string(),
                "notepad.exe".to_string(),
                "notion.exe".to_string(),
                "obsidian.exe".to_string(),
            ],
            excluded_apps: Vec::new(),
        }
    }
}

impl Config {
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("leak-key").join("config.toml")
    }

    pub fn load_or_create() -> Result<Self> {
        Self::load_or_create_at(&Self::config_path())
    }

    pub fn load_or_create_at(path: &PathBuf) -> Result<Self> {
        if !path.exists() {
            let cfg = Self::default();
            cfg.save_to(path)?;
            return Ok(cfg);
        }
        match Self::load_from(path) {
            Ok(cfg) => Ok(cfg),
            Err(err) => {
                // Never lose a hand-edited file: keep a copy before falling back to defaults,
                // so a later save cannot silently destroy it.
                let backup = Self::backup_path(path);
                let _ = fs::copy(path, &backup);
                eprintln!("leak-key: {err:#}; using defaults, original kept at {}", backup.display());
                Ok(Self::default())
            }
        }
    }

    pub fn backup_path(path: &std::path::Path) -> PathBuf {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".bak");
        path.with_file_name(name)
    }

    pub fn load_from(path: &PathBuf) -> Result<Self> {
        let raw = fs::read_to_string(path)
            .with_context(|| format!("Failed to read config at {}", path.display()))?;
        let mut cfg: Config = toml::from_str(&raw)
            .with_context(|| format!("Failed to parse config at {}", path.display()))?;
        cfg.normalize();
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path();
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &PathBuf) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create dir {}", parent.display()))?;
        }
        let mut cloned = self.clone();
        cloned.normalize();
        let body = toml::to_string_pretty(&cloned)?;
        let header = "# leak-key v0.1 configuration\n\
                      # default_policy: \"off\" (0ms games/unknown apps), \"bilingual\", or \"vietnamese\"\n\
                      # input_method: \"simple_telex\", \"telex\", or \"vni\"\n\
                      # tone_rule: \"modern\" (hòa, thủy) or \"classic\" (hoà, thuỷ)\n\n";
        // Write to a sibling temp file and rename over the target, so a crash or power loss
        // mid-write cannot leave a truncated config.toml.
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, format!("{header}{body}"))
            .with_context(|| format!("Failed to write config to {}", tmp.display()))?;
        fs::rename(&tmp, path).with_context(|| {
            let _ = fs::remove_file(&tmp);
            format!("Failed to replace config at {}", path.display())
        })?;
        Ok(())
    }

    pub fn normalize(&mut self) {
        normalize_list(&mut self.auto_apps);
        normalize_list(&mut self.excluded_apps);
        normalize_list(&mut self.always_vietnamese);
        normalize_list(&mut self.always_english);
    }

    pub fn policy_for(&self, exe_name: &str) -> AppPolicy {
        let lower = exe_name.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return self.default_policy;
        }
        match self.default_policy {
            AppPolicy::Off => {
                if self.auto_apps.iter().any(|a| a == &lower) {
                    AppPolicy::Bilingual
                } else {
                    AppPolicy::Off
                }
            }
            AppPolicy::Bilingual | AppPolicy::Vietnamese => {
                if self.excluded_apps.iter().any(|a| a == &lower) {
                    AppPolicy::Off
                } else {
                    self.default_policy
                }
            }
        }
    }

    /// Adds or removes `exe_name` in `auto_apps` (or `excluded_apps` if default is active).
    /// Returns `true` if the app is now enabled for Vietnamese/Bilingual typing.
    pub fn toggle_app(&mut self, exe_name: &str) -> bool {
        let lower = exe_name.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return false;
        }
        match self.default_policy {
            AppPolicy::Off => {
                if let Some(pos) = self.auto_apps.iter().position(|a| a == &lower) {
                    self.auto_apps.remove(pos);
                    false
                } else {
                    self.auto_apps.push(lower);
                    self.normalize();
                    true
                }
            }
            AppPolicy::Bilingual | AppPolicy::Vietnamese => {
                if let Some(pos) = self.excluded_apps.iter().position(|a| a == &lower) {
                    self.excluded_apps.remove(pos);
                    true
                } else {
                    self.excluded_apps.push(lower);
                    self.normalize();
                    false
                }
            }
        }
    }

    pub fn to_engine_config(&self, policy: AppPolicy) -> EngineConfig {
        let bilingual_auto_restore = match policy {
            AppPolicy::Off => false,
            AppPolicy::Bilingual => self.bilingual_auto_restore,
            AppPolicy::Vietnamese => false,
        };
        EngineConfig {
            method: self.input_method,
            tone_rule: self.tone_rule,
            bilingual_auto_restore,
            auto_restore_st_words: self.auto_restore_st_words,
            always_vietnamese: self.always_vietnamese.clone(),
            always_english: self.always_english.clone(),
        }
    }
}

fn normalize_list(list: &mut Vec<String>) {
    for item in list.iter_mut() {
        *item = item.trim().to_ascii_lowercase();
    }
    list.retain(|s| !s.is_empty());
    list.sort();
    list.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_off_allowlist_works() {
        let cfg = Config::default();
        assert_eq!(cfg.policy_for("chrome.exe"), AppPolicy::Bilingual);
        assert_eq!(cfg.policy_for("Chrome.EXE"), AppPolicy::Bilingual);
        assert_eq!(cfg.policy_for("VALORANT-Win64-Shipping.exe"), AppPolicy::Off);
        assert_eq!(cfg.policy_for("cs2.exe"), AppPolicy::Off);
        assert_eq!(cfg.policy_for("WindowsTerminal.exe"), AppPolicy::Off);
    }

    #[test]
    fn broken_config_is_backed_up_not_lost() {
        let dir = std::env::temp_dir().join("leak_key_test_broken_cfg");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        fs::write(&path, "default_policy = [oops").unwrap();

        let loaded = Config::load_or_create_at(&path).unwrap();
        assert_eq!(loaded.default_policy, AppPolicy::Off);
        let backup = Config::backup_path(&path);
        assert_eq!(fs::read_to_string(&backup).unwrap(), "default_policy = [oops");

        // Saving afterwards must replace the file atomically and leave no temp file behind.
        Config::default().save_to(&path).unwrap();
        assert!(Config::load_from(&path).is_ok());
        assert!(!path.with_extension("toml.tmp").exists());
        assert_eq!(fs::read_to_string(&backup).unwrap(), "default_policy = [oops");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn toggle_app_and_roundtrip_toml() {
        let mut cfg = Config::default();
        assert!(!cfg.policy_for("code.exe").is_active());
        assert!(cfg.toggle_app("Code.exe"));
        assert!(cfg.policy_for("code.exe").is_active());
        assert!(!cfg.toggle_app("code.exe"));
        assert!(!cfg.policy_for("code.exe").is_active());

        let tmp = std::env::temp_dir().join("leak_key_test_config.toml");
        cfg.save_to(&tmp).unwrap();
        let loaded = Config::load_from(&tmp).unwrap();
        let _ = fs::remove_file(&tmp);

        assert_eq!(loaded.default_policy, AppPolicy::Off);
        assert_eq!(loaded.input_method, InputMethod::SimpleTelex);
        assert_eq!(loaded.policy_for("discord.exe"), AppPolicy::Bilingual);
    }
}
