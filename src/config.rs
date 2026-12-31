use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdleStyle {
    #[default]
    #[serde(alias = "Prism", alias = "eyes", alias = "Eyes")]
    Prism,
    #[serde(alias = "Orbit")]
    Orbit,
    #[serde(alias = "Silk", alias = "pulse", alias = "Pulse")]
    Silk,
    #[serde(alias = "Minimal")]
    Minimal,
}
impl IdleStyle {
    pub const ALL: [Self; 4] = [Self::Prism, Self::Orbit, Self::Silk, Self::Minimal];
    pub fn label(self) -> &'static str {
        match self {
            Self::Prism => "Prism",
            Self::Orbit => "Orbit",
            Self::Silk => "Silk",
            Self::Minimal => "Minimal",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub idle_style: IdleStyle,
    pub idle_delay_secs: u32,
    pub scale_percent: u32,
    pub hide_in_fullscreen: bool,
    pub dynamic_album_color: bool,
    pub hover_delay_ms: u32,
    pub power_animations: bool,
    pub persist_shelf: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            idle_style: IdleStyle::Prism,
            idle_delay_secs: 10,
            scale_percent: 100,
            hide_in_fullscreen: true,
            dynamic_album_color: true,
            hover_delay_ms: 120,
            power_animations: true,
            persist_shelf: true,
        }
    }
}
pub const HOVER_DELAYS: [u32; 3] = [80, 120, 220];
pub const DELAYS: [u32; 4] = [5, 10, 20, 30];
pub const SCALES: [u32; 4] = [90, 100, 115, 130];
impl Config {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("config.toml");
        if !path.exists() {
            let _ = Self::default().save(dir);
        }
        let mut cfg: Self = fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default();
        if !DELAYS.contains(&cfg.idle_delay_secs) {
            cfg.idle_delay_secs = 10
        }
        if !HOVER_DELAYS.contains(&cfg.hover_delay_ms) {
            cfg.hover_delay_ms = 120
        }
        if !SCALES.contains(&cfg.scale_percent) {
            cfg.scale_percent = 100
        }
        cfg
    }
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let value = toml::to_string_pretty(self).map_err(io::Error::other)?;
        atomic_write(&dir.join("config.toml"), value.as_bytes())
    }
    pub fn scale(&self) -> f32 {
        self.scale_percent as f32 / 100.
    }
}

pub fn directory() -> io::Result<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("kubost"))
        .ok_or_else(|| io::Error::other("Missing roaming profile directory"))
}
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let outcome = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = outcome.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_round_trip() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        assert_eq!(Config::load(dir), Config::default());
        let cfg = Config {
            idle_style: IdleStyle::Silk,
            idle_delay_secs: 30,
            scale_percent: 130,
            hide_in_fullscreen: false,
            dynamic_album_color: false,
            hover_delay_ms: 220,
            power_animations: false,
            persist_shelf: false,
        };
        cfg.save(dir).unwrap();
        assert_eq!(Config::load(dir), cfg);
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    }
    #[test]
    fn ignores_retired_percentage_and_validates_dwell_independently() {
        let temp = tempfile::tempdir().unwrap();
        for ms in [0, 80, 90, 120, 220, 221] {
            let file = temp.path().join("config.toml");
            fs::write(
                &file,
                format!("scale_percent=115\nhover_delay_ms={ms}\nshow_battery_percentage=true"),
            )
            .unwrap();
            let config = Config::load(temp.path());
            assert_eq!(config.scale_percent, 115);
            assert!(config.persist_shelf && config.power_animations);
            assert_eq!(
                config.hover_delay_ms,
                if HOVER_DELAYS.contains(&ms) { ms } else { 120 }
            );
            config.save(temp.path()).unwrap();
            assert!(!fs::read_to_string(file)
                .unwrap()
                .contains("show_battery_percentage"));
        }
    }
    #[test]
    fn aliases_preserve_preferences_and_save_canonical_names() {
        let temp = tempfile::tempdir().unwrap();
        for (previous, current) in [
            ("Eyes", IdleStyle::Prism),
            ("eyes", IdleStyle::Prism),
            ("pulse", IdleStyle::Silk),
            ("Pulse", IdleStyle::Silk),
            ("Minimal", IdleStyle::Minimal),
        ] {
            let cfg = Config {
                idle_style: current,
                idle_delay_secs: 20,
                scale_percent: 115,
                hide_in_fullscreen: false,
                dynamic_album_color: false,
                hover_delay_ms: 220,
                power_animations: false,
                persist_shelf: false,
            };
            let file = temp.path().join("config.toml");
            let key = current.label().to_ascii_lowercase();
            let canonical = toml::to_string_pretty(&cfg).unwrap();
            fs::write(&file, canonical.replace(&key, previous)).unwrap();
            let loaded = Config::load(temp.path());
            assert_eq!(loaded, cfg);
            loaded.save(temp.path()).unwrap();
            assert_eq!(fs::read_to_string(file).unwrap(), canonical);
        }
        for idle_style in IdleStyle::ALL {
            let cfg = Config {
                idle_style,
                ..Default::default()
            };
            cfg.save(temp.path()).unwrap();
            assert_eq!(Config::load(temp.path()), cfg);
        }
    }
    #[test]
    fn recovers_bad_values_without_overwriting_unreadable_input() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        for s in [
            "[broken",
            "scale_percent=999\nidle_delay_secs=0",
            "idle_style='???'",
        ] {
            fs::write(dir.join("config.toml"), s).unwrap();
            assert_eq!(Config::load(dir), Config::default());
            assert_eq!(fs::read_to_string(dir.join("config.toml")).unwrap(), s);
        }
    }
}
