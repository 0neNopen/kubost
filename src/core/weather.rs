use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeatherMood {
    ClearDay,
    ClearNight,
    Cloudy,
    Fog,
    Rain,
    Storm,
}
impl WeatherMood {
    pub fn from_wmo(code: u64, day: bool) -> Option<Self> {
        Some(match code {
            0 | 1 if day => Self::ClearDay,
            0 | 1 => Self::ClearNight,
            2 | 3 => Self::Cloudy,
            45 | 48 => Self::Fog,
            51..=67 | 71..=77 | 80..=86 => Self::Rain,
            95..=99 => Self::Storm,
            _ => return None,
        })
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::ClearDay => "Clear skies",
            Self::ClearNight => "Clear night",
            Self::Cloudy => "Cloudy",
            Self::Fog => "Fog",
            Self::Rain => "Precipitation",
            Self::Storm => "Thunderstorms",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    pub mood: WeatherMood,
    pub temp: i16,
    pub feels: i16,
    pub high: i16,
    pub low: i16,
    pub offset: i32,
    pub code: u64,
}
impl Weather {
    pub fn label(self) -> &'static str {
        match self.code {
            51..=57 => "Drizzle",
            61..=67 => "Rain",
            71..=77 | 85 | 86 => "Snow",
            80..=82 => "Rain showers",
            _ => self.mood.label(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct City {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub timezone: String,
}
pub const CITIES: [(&str, f64, f64, &str); 14] = [
    ("Surakarta", -7.5755, 110.8243, "Asia/Jakarta"),
    ("Jakarta", -6.2088, 106.8456, "Asia/Jakarta"),
    ("Yogyakarta", -7.7956, 110.3695, "Asia/Jakarta"),
    ("Bandung", -6.9175, 107.6191, "Asia/Jakarta"),
    ("Surabaya", -7.2575, 112.7521, "Asia/Jakarta"),
    ("Semarang", -6.9667, 110.4167, "Asia/Jakarta"),
    ("Medan", 3.5952, 98.6722, "Asia/Jakarta"),
    ("Makassar", -5.1477, 119.4327, "Asia/Makassar"),
    ("Denpasar", -8.65, 115.2167, "Asia/Makassar"),
    ("Bandar Lampung", -5.4292, 105.261, "Asia/Jakarta"),
    ("Singapore", 1.3521, 103.8198, "Asia/Singapore"),
    ("Kuala Lumpur", 3.139, 101.6869, "Asia/Kuala_Lumpur"),
    ("Tokyo", 35.6762, 139.6503, "Asia/Tokyo"),
    ("London", 51.5074, -0.1278, "Europe/London"),
];
impl City {
    pub fn curated(i: usize) -> Self {
        let (name, lat, lon, tz) = CITIES[i];
        Self {
            name: name.into(),
            lat,
            lon,
            timezone: tz.into(),
        }
    }
    pub fn manual(c: &crate::config::Config) -> Self {
        Self {
            name: c.manual_city.clone(),
            lat: c.manual_lat,
            lon: c.manual_lon,
            timezone: c.manual_timezone.clone(),
        }
    }
    pub fn select(&self, c: &mut crate::config::Config) {
        c.manual_city.clone_from(&self.name);
        c.manual_lat = self.lat;
        c.manual_lon = self.lon;
        c.manual_timezone.clone_from(&self.timezone);
    }
    pub fn offset(&self) -> i32 {
        match self.timezone.as_str() {
            "Asia/Jakarta" | "Asia/Pontianak" | "Asia/Bangkok" => 420,
            "Asia/Makassar" | "Asia/Kuala_Lumpur" | "Asia/Singapore" | "Asia/Shanghai" => 480,
            "Asia/Tokyo" | "Asia/Jayapura" | "Asia/Seoul" => 540,
            "Asia/Kolkata" => 330,
            "Europe/London" => 0,
            _ => (self.lon / 15.).round() as i32 * 60,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conditions() {
        use WeatherMood::*;
        for (c, d, m) in [
            (0, true, ClearDay),
            (1, false, ClearNight),
            (3, true, Cloudy),
            (45, true, Fog),
            (63, false, Rain),
            (95, false, Storm),
        ] {
            assert_eq!(WeatherMood::from_wmo(c, d), Some(m))
        }
        assert_eq!(WeatherMood::from_wmo(200, true), None);
    }
}
