use config::{AppPolicy, Config};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::RwLock;

pub struct AppState {
    pub config: RwLock<Config>,
    pub config_path: Option<PathBuf>,
    pub current_exe: RwLock<String>,
    pub recent_apps: RwLock<Vec<String>>,
    pub session_overrides: RwLock<HashMap<String, AppPolicy>>,
    pub hook_active: AtomicBool,
    pub hook_thread_id: AtomicU32,
    pub tray_hwnd: RwLock<isize>,
    pub ui_hwnd: RwLock<isize>,
    pub ui_window_focused: AtomicBool,
    pub latency_count: AtomicU64,
    pub latency_total_ns: AtomicU64,
    pub latency_max_ns: AtomicU64,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        Self::with_config_path(config, None)
    }

    pub fn with_config_path(config: Config, config_path: Option<PathBuf>) -> Self {
        Self {
            config: RwLock::new(config),
            config_path,
            current_exe: RwLock::new(String::new()),
            recent_apps: RwLock::new(Vec::with_capacity(8)),
            session_overrides: RwLock::new(HashMap::new()),
            hook_active: AtomicBool::new(false),
            hook_thread_id: AtomicU32::new(0),
            tray_hwnd: RwLock::new(0),
            ui_hwnd: RwLock::new(0),
            ui_window_focused: AtomicBool::new(false),
            latency_count: AtomicU64::new(0),
            latency_total_ns: AtomicU64::new(0),
            latency_max_ns: AtomicU64::new(0),
        }
    }

    pub fn resolved_config_path(&self) -> PathBuf {
        self.config_path
            .clone()
            .unwrap_or_else(Config::config_path)
    }

    pub fn save_config(&self, cfg: &Config) -> anyhow::Result<()> {
        cfg.save_to(&self.resolved_config_path())
    }

    pub fn load_config(&self) -> anyhow::Result<Config> {
        let path = self.resolved_config_path();
        if !path.exists() {
            let cfg = Config::default();
            cfg.save_to(&path)?;
            return Ok(cfg);
        }
        Config::load_from(&path)
    }

    pub fn effective_policy(&self, exe: &str) -> AppPolicy {
        let lower = exe.trim().to_ascii_lowercase();
        if !lower.is_empty() {
            if let Ok(overrides) = self.session_overrides.read() {
                if let Some(&policy) = overrides.get(&lower) {
                    return policy;
                }
            }
        }
        if let Ok(cfg) = self.config.read() {
            cfg.policy_for(&lower)
        } else {
            AppPolicy::Off
        }
    }

    pub fn current_policy(&self) -> (String, AppPolicy) {
        let exe = self
            .current_exe
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();
        let policy = self.effective_policy(&exe);
        (exe, policy)
    }

    pub fn record_recent_app(&self, exe: &str) {
        let lower = exe.trim().to_ascii_lowercase();
        if lower.is_empty() || lower == "leak-key.exe" {
            return;
        }
        if let Ok(mut list) = self.recent_apps.write() {
            if let Some(pos) = list.iter().position(|x| x == &lower) {
                list.remove(pos);
            }
            list.insert(0, lower);
            if list.len() > 8 {
                list.truncate(8);
            }
        }
    }

    pub fn record_latency_ns(&self, ns: u64) {
        self.latency_count.fetch_add(1, Ordering::Relaxed);
        self.latency_total_ns.fetch_add(ns, Ordering::Relaxed);
        let mut prev = self.latency_max_ns.load(Ordering::Relaxed);
        while ns > prev {
            match self.latency_max_ns.compare_exchange_weak(
                prev,
                ns,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => prev = actual,
            }
        }
    }

    pub fn latency_stats(&self) -> (u64, f64, f64) {
        let count = self.latency_count.load(Ordering::Relaxed);
        let total_ns = self.latency_total_ns.load(Ordering::Relaxed);
        let max_ns = self.latency_max_ns.load(Ordering::Relaxed);
        let mean_us = if count == 0 {
            0.0
        } else {
            (total_ns as f64) / (count as f64) / 1000.0
        };
        let max_us = (max_ns as f64) / 1000.0;
        (count, mean_us, max_us)
    }
}
