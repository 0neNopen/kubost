//! Native HTTPS lookups and expiring location/forecast snapshots. UI never waits for a lookup.
use super::{
    http::{encode, Client, Reply},
    media::send_event,
};
use crate::{
    config::{atomic_write, Config, LocationMode},
    core::{
        events::AppEvent,
        weather::{City, Weather, WeatherMood},
    },
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Sender},
        Arc,
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};
use windows::Win32::Foundation::HWND;
pub const HALF_HOUR: u64 = 1800;
const SIX_HOURS: u64 = 21600;
pub fn epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
// Resolve named time zones using Windows' built-in ICU data. This happens
// on the location worker, independent of whether weather is enabled.
fn zone_offset(zone: &str, seconds: u64) -> Option<i32> {
    use windows::Win32::Globalization::{
        ucal_close, ucal_get, ucal_open, ucal_setMillis, UCAL_DEFAULT, UCAL_DST_OFFSET,
        UCAL_ZONE_OFFSET, U_ZERO_ERROR,
    };
    if !zone.contains('/') || zone.len() > 128 {
        return None;
    }
    let name: Vec<_> = zone.encode_utf16().collect();
    let mut status = U_ZERO_ERROR;
    unsafe {
        let calendar = ucal_open(
            name.as_ptr(),
            name.len() as i32,
            windows::core::s!("en"),
            UCAL_DEFAULT,
            &mut status,
        );
        if calendar.is_null() {
            return None;
        }
        ucal_setMillis(calendar, seconds as f64 * 1000., &mut status);
        let base = ucal_get(calendar.cast(), UCAL_ZONE_OFFSET, &mut status);
        let seasonal = ucal_get(calendar.cast(), UCAL_DST_OFFSET, &mut status);
        ucal_close(calendar);
        (status.0 <= 0).then_some((base + seasonal) / 60000)
    }
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite())
}
fn city(v: &Value) -> Option<City> {
    let name = v.get("city").or_else(|| v.get("name"))?.as_str()?.trim();
    let lat = number(&v["latitude"])?;
    let lon = number(&v["longitude"])?;
    if name.is_empty()
        || name.len() > 160
        || name.chars().any(char::is_control)
        || !(-90.0..=90.).contains(&lat)
        || !(-180.0..=180.).contains(&lon)
    {
        return None;
    }
    let timezone = v["timezone"]
        .as_str()
        .or_else(|| v["timezone"]["id"].as_str())
        .unwrap_or("")
        .into();
    Some(City {
        name: name.into(),
        lat,
        lon,
        timezone,
    })
}
fn forecast(v: &Value) -> Option<Weather> {
    let c = &v["current"];
    let d = &v["daily"];
    let code = c["weather_code"].as_u64()?;
    let temp = |v: &Value| {
        number(v)
            .filter(|n| (-130.0..=100.).contains(n))
            .map(|n| n.round() as i16)
    };
    let offset = v["utc_offset_seconds"].as_i64()? / 60;
    if !(-720..=840).contains(&offset) {
        return None;
    }
    Some(Weather {
        code,
        mood: WeatherMood::from_wmo(code, c["is_day"].as_u64()? == 1)?,
        temp: temp(&c["temperature_2m"])?,
        feels: temp(&c["apparent_temperature"])?,
        high: temp(&d["temperature_2m_max"][0])?,
        low: temp(&d["temperature_2m_min"][0])?,
        offset: offset as i32,
    })
}
#[derive(Serialize, Deserialize)]
struct Cached<T> {
    at: u64,
    value: T,
}
fn read<T: serde::de::DeserializeOwned>(file: &Path) -> Option<Cached<T>> {
    if fs::metadata(file).ok()?.len() > 65536 {
        return None;
    }
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}
fn save<T: Serialize>(path: &Path, at: u64, value: T) {
    if let Ok(bytes) = serde_json::to_vec(&Cached { at, value }) {
        let _ = atomic_write(path, &bytes);
    }
}
fn fresh(at: u64, now: u64, ttl: u64) -> bool {
    now.checked_sub(at).is_some_and(|n| n < ttl)
}
#[derive(Default)]
struct Limits {
    loc: Option<u64>,
    sky: Option<(City, u64)>,
}
type Get<'a> = dyn FnMut(&str, &str) -> Option<Value> + 'a;
impl Limits {
    fn locate(&mut self, root: &Path, now: u64, force: bool, get: &mut Get) -> Option<City> {
        let path = root.join("location.json");
        let old = read::<City>(&path);
        if !force
            && (self.loc.is_some_and(|t| fresh(t, now, SIX_HOURS))
                || old.as_ref().is_some_and(|c| fresh(c.at, now, SIX_HOURS)))
        {
            return old.map(|c| c.value);
        }
        self.loc = Some(now);
        for (host, pathpart) in [("get.geojs.io", "/v1/ip/geo.json"), ("ipwho.is", "/")] {
            if let Some(c) = get(host, pathpart).as_ref().and_then(city) {
                save(&path, now, &c);
                return Some(c);
            }
        }
        old.map(|c| c.value)
    }
    fn weather(&mut self, root: &Path, now: u64, c: &City, get: &mut Get) -> Option<Weather> {
        let path = root.join("weather.json");
        let old = read::<(City, Weather)>(&path).filter(|v| v.value.0 == *c);
        if !self
            .sky
            .as_ref()
            .is_some_and(|(p, t)| p == c && fresh(*t, now, HALF_HOUR))
            && !old.as_ref().is_some_and(|v| fresh(v.at, now, HALF_HOUR))
        {
            self.sky = Some((c.clone(), now));
            let q=format!("/v1/forecast?latitude={:.5}&longitude={:.5}&current=temperature_2m,apparent_temperature,weather_code,is_day&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1",c.lat,c.lon);
            if let Some(w) = get("api.open-meteo.com", &q).as_ref().and_then(forecast) {
                save(&path, now, (c, w));
                return Some(w);
            }
        }
        old.map(|v| v.value.1)
    }
}
enum Job {
    Search(String),
    Update {
        generation: u64,
        manual: Option<City>,
        weather: bool,
        force: bool,
    },
}
pub struct SkyWorker {
    jobs: Option<Sender<Job>>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
    pub generation: u64,
    latest: Arc<AtomicU64>,
}
impl SkyWorker {
    pub fn start(root: PathBuf, tx: Sender<AppEvent>, hwnd: HWND) -> Self {
        let (jobs, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let target = hwnd.0 as usize;
        let latest = Arc::new(AtomicU64::new(0));
        let pending = latest.clone();
        let handle = thread::Builder::new()
            .name("sky".into())
            .spawn(move || {
                let mut client = Client::default();
                let mut limits = Limits::default();
                while let Ok(job) = rx.recv() {
                    if quit.load(Ordering::Acquire) {
                        break;
                    }
                    let running = || !quit.load(Ordering::Acquire);
                    let mut get = |host: &str, path: &str| match client.get(host, path, &running) {
                        Reply::Body(b) => serde_json::from_slice::<Value>(&b).ok(),
                        _ => None,
                    };
                    let event = match job {
                        Job::Search(s) => {
                            let mut results = vec![];
                            if let Some(v) = get(
                                "geocoding-api.open-meteo.com",
                                &format!("/v1/search?name={}&count=5", encode(&s)),
                            ) {
                                if let Some(items) = v["results"].as_array() {
                                    results.extend(items.iter().filter_map(city).take(5));
                                }
                            }
                            AppEvent::Cities(s, results)
                        }
                        Job::Update {
                            generation,
                            manual,
                            weather,
                            force,
                        } => {
                            if pending.load(Ordering::Acquire) != generation {
                                continue;
                            }
                            let now = epoch();
                            let city =
                                manual.or_else(|| limits.locate(&root, now, force, &mut get));
                            let offset = city.as_ref().and_then(|c| zone_offset(&c.timezone, now));
                            send_event(
                                &tx,
                                HWND(target as _),
                                AppEvent::Sky {
                                    generation,
                                    city: city.clone(),
                                    offset,
                                    weather: None,
                                },
                            );
                            if pending.load(Ordering::Acquire) != generation {
                                continue;
                            }
                            let weather = city
                                .as_ref()
                                .filter(|_| weather)
                                .and_then(|c| limits.weather(&root, now, c, &mut get));
                            AppEvent::Sky {
                                generation,
                                city,
                                weather,
                                offset,
                            }
                        }
                    };
                    send_event(&tx, HWND(target as _), event);
                }
            })
            .ok();
        Self {
            jobs: Some(jobs),
            stop,
            handle,
            generation: 0,
            latest,
        }
    }
    pub fn update(&mut self, cfg: &Config, force: bool) {
        self.generation += 1;
        self.latest.store(self.generation, Ordering::Release);
        if !cfg.weather_enabled && !cfg.prayer_enabled {
            return;
        }
        let manual = (cfg.location_mode == LocationMode::Manual).then(|| City::manual(cfg));
        let _ = self.jobs.as_ref().unwrap().send(Job::Update {
            generation: self.generation,
            manual,
            weather: cfg.weather_enabled,
            force,
        });
    }
    pub fn search(&self, s: String) {
        let _ = self.jobs.as_ref().unwrap().send(Job::Search(s));
    }
}
impl Drop for SkyWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.jobs.take();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn offline_zone_rules_include_dst_and_fractional_hours() {
        assert_eq!(zone_offset("Europe/London", 1704067200), Some(0));
        assert_eq!(zone_offset("Europe/London", 1719792000), Some(60));
        assert_eq!(zone_offset("Asia/Kathmandu", 1719792000), Some(345));
    }
    #[test]
    fn active_city_fallback_limits_and_cache() {
        let root = tempfile::tempdir().unwrap();
        let mut l = Limits::default();
        let c=l.locate(root.path(),1,false,&mut |host,_|if host=="ipwho.is"{Some(json!({"city":"Jakarta","latitude":"-6.2","longitude":106.8,"timezone":{"id":"Asia/Jakarta"}}))}else{None}).unwrap();
        assert_eq!(c.offset(), 420);
        assert_eq!(
            l.locate(root.path(), 21600, false, &mut |_, _| panic!()),
            Some(c.clone())
        );
        let mut n = 0;
        assert!(l
            .locate(root.path(), 21601, false, &mut |_, _| {
                n += 1;
                None
            })
            .is_some());
        assert_eq!(n, 2);
        let w=l.weather(root.path(),5,&c,&mut|_,_|Some(json!({"utc_offset_seconds":25200,"current":{"weather_code":63,"temperature_2m":26.4,"apparent_temperature":28,"is_day":1},"daily":{"temperature_2m_min":[24],"temperature_2m_max":[29]}}))).unwrap();
        assert_eq!(w.temp, 26);
        assert_eq!(w.mood, WeatherMood::Rain);
        assert_eq!(
            Limits::default().weather(root.path(), 1804, &c, &mut |_, _| panic!()),
            Some(w)
        );
        assert!(city(&json!({"name":"x","latitude":100,"longitude":2})).is_none());
    }
}
