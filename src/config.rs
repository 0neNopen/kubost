use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotchShape {
    #[default]
    Attached,
    Floating,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceMaterial {
    #[default]
    Obsidian,
    LiquidGlass,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocationMode {
    #[default]
    Auto,
    Manual,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrayerMethod {
    #[default]
    Kemenag,
    Mwl,
    Isna,
}
pub const REMINDERS: [u32; 4] = [0, 5, 10, 15];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub notch_shape: NotchShape,
    pub material: SurfaceMaterial,
    pub location_mode: LocationMode,
    pub manual_city: String,
    pub manual_lat: f64,
    pub manual_lon: f64,
    pub manual_timezone: String,
    pub weather_enabled: bool,
    pub weather_effects: bool,
    pub prayer_enabled: bool,
    pub prayer_method: PrayerMethod,
    pub prayer_reminder_mins: u32,
    pub shrink_on_maximized: bool,
    pub show_synced_lyrics: bool,
    pub online_album_art: bool,
    pub idle_delay_secs: u32,
    pub scale_percent: u32,
    pub hide_in_fullscreen: bool,
    pub dynamic_album_color: bool,
    pub hover_delay_ms: u32,
    pub power_animations: bool,
    pub persist_shelf: bool,
    pub usb_alerts: bool,
    pub caps_alerts: bool,
    pub bluetooth_alerts: bool,
    pub agent_monitor: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            notch_shape: NotchShape::Attached,
            material: SurfaceMaterial::Obsidian,
            location_mode: LocationMode::Auto,
            manual_city: "Surakarta".into(),
            manual_lat: -7.5755,
            manual_lon: 110.8243,
            manual_timezone: "Asia/Jakarta".into(),
            weather_enabled: true,
            weather_effects: true,
            prayer_enabled: true,
            prayer_method: PrayerMethod::Kemenag,
            prayer_reminder_mins: 10,
            shrink_on_maximized: true,
            show_synced_lyrics: false,
            online_album_art: true,
            idle_delay_secs: 10,
            scale_percent: 100,
            hide_in_fullscreen: true,
            dynamic_album_color: true,
            hover_delay_ms: 120,
            power_animations: true,
            persist_shelf: true,
            usb_alerts: true,
            caps_alerts: true,
            bluetooth_alerts: true,
            agent_monitor: true,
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
        if !REMINDERS.contains(&cfg.prayer_reminder_mins) {
            cfg.prayer_reminder_mins = 10;
        }
        if !(-90.0..=90.0).contains(&cfg.manual_lat)
            || !(-180.0..=180.0).contains(&cfg.manual_lon)
            || cfg.manual_city.trim().is_empty()
        {
            let d = Self::default();
            cfg.manual_city = d.manual_city;
            cfg.manual_lat = d.manual_lat;
            cfg.manual_lon = d.manual_lon;
            cfg.manual_timezone = d.manual_timezone;
        }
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
            shrink_on_maximized: false,
            show_synced_lyrics: true,
            online_album_art: false,
            idle_delay_secs: 30,
            scale_percent: 130,
            hide_in_fullscreen: false,
            dynamic_album_color: false,
            hover_delay_ms: 220,
            power_animations: false,
            persist_shelf: false,
            usb_alerts: false,
            caps_alerts: false,
            bluetooth_alerts: false,
            agent_monitor: false,
            notch_shape: NotchShape::Floating,
            material: SurfaceMaterial::LiquidGlass,
            location_mode: LocationMode::Manual,
            manual_city: "Tokyo".into(),
            manual_lat: 35.68,
            manual_lon: 139.69,
            manual_timezone: "Asia/Tokyo".into(),
            weather_enabled: false,
            weather_effects: false,
            prayer_enabled: false,
            prayer_method: PrayerMethod::Mwl,
            prayer_reminder_mins: 5,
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
    fn retired_style_is_ignored_without_resetting_preferences() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        for value in ["prism", "Orbit", "Silk", "minimal", "unknown"] {
            fs::write(
                &path,
                format!("idle_style='{value}'\nscale_percent=115\nshow_synced_lyrics=true"),
            )
            .unwrap();
            let cfg = Config::load(tmp.path());
            assert_eq!(cfg.scale_percent, 115);
            assert!(cfg.show_synced_lyrics && cfg.shrink_on_maximized && cfg.online_album_art);
            cfg.save(tmp.path()).unwrap();
            assert!(!fs::read_to_string(&path).unwrap().contains("idle_style"));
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
