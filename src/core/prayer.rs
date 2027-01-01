//! Solar angles in degrees. A day is the city's civil date counted from 1970-01-01.
use crate::config::PrayerMethod;
pub const NAMES: [&str; 5] = ["Subuh", "Dzuhur", "Ashar", "Maghrib", "Isya"];
#[derive(Clone, Debug, PartialEq)]
pub struct Prayer {
    pub today: [i32; 5],
    pub next: usize,
    pub tomorrow: bool,
    pub time: i32,
    pub remaining: i32,
    pub progress: f32,
    pub orb: f32,
    pub arrival: Option<usize>,
}
pub fn hhmm(minute: i32) -> String {
    let m = minute.rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}
pub fn countdown(mins: i32) -> String {
    if mins < 60 {
        format!("in {mins} min")
    } else {
        format!("in {} h {} min", mins / 60, mins % 60)
    }
}
pub fn schedule(
    day: i64,
    lat: f64,
    lon: f64,
    utc_minutes: i32,
    method: PrayerMethod,
) -> Option<[i32; 5]> {
    // Evaluate the equation of time close to local solar transit.
    let jd = 2440587.5 + day as f64 + 0.5 - lon / 360.;
    let d = jd - 2451545.;
    let g = (357.529 + 0.98560028 * d).to_radians();
    let mean = (280.459 + 0.98564736 * d).rem_euclid(360.);
    let lambda = (mean + 1.915 * g.sin() + 0.020 * (2. * g).sin()).to_radians();
    let epsilon = (23.439 - 0.00000036 * d).to_radians();
    let dec = (epsilon.sin() * lambda.sin()).asin();
    let ra = (epsilon.cos() * lambda.sin())
        .atan2(lambda.cos())
        .to_degrees();
    let equation = 4. * ((mean - ra + 180.).rem_euclid(360.) - 180.);
    let noon = 720. - 4. * lon - equation + utc_minutes as f64;
    let phi = lat.to_radians();
    let angle = |alt: f64| {
        ((alt.sin() - phi.sin() * dec.sin()) / (phi.cos() * dec.cos()))
            .acos()
            .to_degrees()
            * 4.
    };
    let (fajr, isha, buffer): (f64, f64, i32) = match method {
        PrayerMethod::Kemenag => (20., 18., 2),
        PrayerMethod::Mwl => (18., 17., 0),
        PrayerMethod::Isna => (15., 15., 0),
    };
    let asr = 1f64.atan2(1. + (phi - dec).abs().tan());
    let sunset = angle((-0.833f64).to_radians());
    if !sunset.is_finite() {
        return None;
    }
    // In summer at high latitudes, use an angle-proportional fraction of the
    // night when the sun never reaches the requested depression.
    let twilight = |degrees: f64| {
        let v = angle(-degrees.to_radians());
        if v.is_finite() {
            v
        } else {
            sunset + (1440. - 2. * sunset) * degrees / 60.
        }
    };
    let values = [
        noon - twilight(fajr),
        noon,
        noon + angle(asr),
        noon + sunset,
        noon + twilight(isha),
    ];
    if !values.iter().all(|v| v.is_finite()) {
        return None;
    }
    let minutes = values.map(|v| v.ceil() as i32 + buffer);
    minutes.windows(2).all(|p| p[0] < p[1]).then_some(minutes)
}
impl Prayer {
    pub fn at(
        day: i64,
        minute: i32,
        lat: f64,
        lon: f64,
        offset: i32,
        method: PrayerMethod,
    ) -> Option<Self> {
        let times = |day| schedule(day, lat, lon, offset, method);
        let today = times(day)?;
        let idx = today.partition_point(|t| *t <= minute);
        let tomorrow = idx == 5;
        let end = if tomorrow {
            1440 + times(day + 1)?[0]
        } else {
            today[idx]
        };
        let start = if idx == 0 {
            times(day - 1)?[4] - 1440
        } else {
            today[idx - 1]
        };
        let progress = ((minute - start) as f32 / (end - start).max(1) as f32).clamp(0., 1.);
        let orb = match idx {
            0 => 0.,
            5 => 1.,
            _ => (idx as f32 - 1. + progress) / 4.,
        };
        Some(Self {
            today,
            next: idx % 5,
            tomorrow,
            time: end.rem_euclid(1440),
            remaining: end - minute,
            progress,
            orb,
            arrival: today.iter().position(|m| *m == minute),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indonesian_solar_transit_and_order() {
        for (lat, lon) in [(-7.5755, 110.8243), (-6.2088, 106.8456)] {
            for day in [19723, 19883, 20007, 20088] {
                let t = schedule(day, lat, lon, 420, PrayerMethod::Kemenag).unwrap();
                assert!(t.windows(2).all(|w| w[0] < w[1]));
                assert!(
                    (225..310).contains(&t[0])
                        && (680..745).contains(&t[1])
                        && (1020..1120).contains(&t[3])
                );
                let other = schedule(day, lat, lon, 420, PrayerMethod::Isna).unwrap();
                assert!(t[0] < other[0] && t[4] > other[4]);
                assert_eq!(t[1] - other[1], 2);
            }
        }
    }
    #[test]
    fn next_day_progress_and_exact_arrival() {
        let at =
            |day, m| Prayer::at(day, m, -7.5755, 110.8243, 420, PrayerMethod::Kemenag).unwrap();
        let p = at(20000, 1247);
        assert!(p.tomorrow);
        assert_eq!(p.next, 0);
        assert_eq!(p.time, at(20001, 0).today[0]);
        assert_eq!(at(20000, p.today[2]).arrival, Some(2));
        assert_eq!(p.remaining, 1440 - 1247 + p.time);
        assert_eq!(at(20000, 1439).remaining, at(20001, 0).remaining + 1);
        for m in 0..1440 {
            let p = at(20000, m);
            assert!(
                (0.0..=1.).contains(&p.progress) && (0.0..=1.).contains(&p.orb) && p.remaining > 0
            )
        }
        assert_eq!(countdown(434), "in 7 h 14 min");
        assert_eq!(countdown(7), "in 7 min");
        assert_eq!(hhmm(1681), "04:01");
    }
}
