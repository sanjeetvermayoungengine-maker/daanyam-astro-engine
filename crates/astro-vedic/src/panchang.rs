//! Daily Panchang limbs from sidereal Sun/Moon longitudes and solar times.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Timelike, Utc};
use serde::{Deserialize, Serialize};

use astro_core::GeolocationInput;

use crate::sidereal::{sidereal_division, Nakshatra};

const YOGA_NAMES: [&str; 27] = [
    "Vishkumbha",
    "Preeti",
    "Ayushman",
    "Saubhagya",
    "Shobhana",
    "Atiganda",
    "Sukarma",
    "Dhriti",
    "Shoola",
    "Ganda",
    "Vriddhi",
    "Dhruva",
    "Vyaghata",
    "Harshana",
    "Vajra",
    "Siddhi",
    "Vyatipata",
    "Variyan",
    "Parigha",
    "Shiva",
    "Siddha",
    "Sadhya",
    "Shubha",
    "Shukla",
    "Brahma",
    "Indra",
    "Vaidhriti",
];

const KARANA_REPEATING: [&str; 7] =
    ["Bava", "Balava", "Kaulava", "Taitila", "Gara", "Vanija", "Vishti"];
const KARANA_FIXED: [&str; 4] = ["Kimstughna", "Shakuni", "Chatushpada", "Naga"];

const VARA_NAMES: [&str; 7] =
    ["Ravivara", "Somavara", "Mangalavara", "Budhavara", "Guruvara", "Shukravara", "Shanivara"];

/// Rahu Kaal slot index (1–8) by weekday: Sun=0 … Sat=6.
const RAHU_KAAL_PART: [u8; 7] = [8, 2, 7, 5, 6, 4, 3];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PanchangTimeWindow {
    pub start_utc_rfc3339: String,
    pub end_utc_rfc3339: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PanchangDay {
    pub datetime_utc_rfc3339: String,
    pub tithi_num: u8,
    pub tithi_name: String,
    pub nakshatra: Nakshatra,
    pub nakshatra_pada: u8,
    pub yoga_index: u8,
    pub yoga_name: String,
    pub karana_name: String,
    pub vara_index: u8,
    pub vara_name: String,
    pub sunrise_utc_rfc3339: String,
    pub sunset_utc_rfc3339: String,
    pub solar_noon_utc_rfc3339: String,
    pub rahu_kaal: PanchangTimeWindow,
    pub abhijit_muhurat: PanchangTimeWindow,
    pub abhijit_valid: bool,
    pub moon_sidereal_longitude_deg: f64,
    pub sun_sidereal_longitude_deg: f64,
}

#[derive(Debug, Clone)]
pub struct SolarTimes {
    pub sunrise: DateTime<Utc>,
    pub sunset: DateTime<Utc>,
    pub solar_noon: DateTime<Utc>,
}

/// Compute Panchang for one instant using sidereal longitudes at that moment.
///
/// `civil_date` is the calendar day at the place. It selects the weekday and the day whose solar
/// times are returned, so neither depends on the time of day in `utc`.
pub fn compute_panchang_day(
    utc: DateTime<Utc>,
    civil_date: NaiveDate,
    geo: &GeolocationInput,
    moon_sidereal_longitude_deg: f64,
    sun_sidereal_longitude_deg: f64,
) -> PanchangDay {
    let solar = solar_times_for_date(civil_date, geo.latitude_deg, geo.longitude_deg);
    let tithi = tithi_from_longitudes(moon_sidereal_longitude_deg, sun_sidereal_longitude_deg);
    let division = sidereal_division(moon_sidereal_longitude_deg);
    let yoga = yoga_from_longitudes(moon_sidereal_longitude_deg, sun_sidereal_longitude_deg);
    let karana = karana_from_longitudes(moon_sidereal_longitude_deg, sun_sidereal_longitude_deg);
    let vara = vara_for_date(civil_date);
    let rahu = rahu_kaal(&solar, vara.index);
    let abhijit = abhijit_muhurat(&solar, vara.index);

    PanchangDay {
        datetime_utc_rfc3339: utc.to_rfc3339(),
        tithi_num: tithi.num,
        tithi_name: tithi.name,
        nakshatra: division.nakshatra,
        nakshatra_pada: division.pada.0,
        yoga_index: yoga.index,
        yoga_name: yoga.name,
        karana_name: karana,
        vara_index: vara.index,
        vara_name: vara.name,
        sunrise_utc_rfc3339: solar.sunrise.to_rfc3339(),
        sunset_utc_rfc3339: solar.sunset.to_rfc3339(),
        solar_noon_utc_rfc3339: solar.solar_noon.to_rfc3339(),
        rahu_kaal: rahu,
        abhijit_muhurat: abhijit.window,
        abhijit_valid: abhijit.valid,
        moon_sidereal_longitude_deg,
        sun_sidereal_longitude_deg,
    }
}

#[derive(Debug, Clone, PartialEq)]
struct TithiInfo {
    num: u8,
    name: String,
}

#[derive(Debug, Clone, PartialEq)]
struct YogaInfo {
    index: u8,
    name: String,
}

#[derive(Debug, Clone, PartialEq)]
struct VaraInfo {
    index: u8,
    name: String,
}

fn tithi_from_longitudes(moon_lon: f64, sun_lon: f64) -> TithiInfo {
    let mut diff = moon_lon - sun_lon;
    if diff < 0.0 {
        diff += 360.0;
    }
    let num = (diff / 12.0).floor() as u8 + 1;
    let num = num.clamp(1, 30);
    let name = match num {
        1 => "Pratipada",
        2 => "Dvitiya",
        3 => "Tritiya",
        4 => "Chaturthi",
        5 => "Panchami",
        6 => "Shashthi",
        7 => "Saptami",
        8 => "Ashtami",
        9 => "Navami",
        10 => "Dashami",
        11 => "Ekadashi",
        12 => "Dwadashi",
        13 => "Trayodashi",
        14 => "Chaturdashi",
        15 => "Purnima",
        16 => "Pratipada (Kr)",
        17 => "Dvitiya (Kr)",
        18 => "Tritiya (Kr)",
        19 => "Chaturthi (Kr)",
        20 => "Panchami (Kr)",
        21 => "Shashthi (Kr)",
        22 => "Saptami (Kr)",
        23 => "Ashtami (Kr)",
        24 => "Navami (Kr)",
        25 => "Dashami (Kr)",
        26 => "Ekadashi (Kr)",
        27 => "Dwadashi (Kr)",
        28 => "Trayodashi (Kr)",
        29 => "Chaturdashi (Kr)",
        _ => "Amavasya",
    }
    .to_string();
    TithiInfo { num, name }
}

fn yoga_from_longitudes(moon_lon: f64, sun_lon: f64) -> YogaInfo {
    let mut sum = moon_lon + sun_lon;
    if sum >= 360.0 {
        sum -= 360.0;
    }
    let index = (sum / (360.0 / 27.0)).floor() as u8;
    let index = index.min(26);
    YogaInfo { index, name: YOGA_NAMES[index as usize].to_string() }
}

/// A karana is half a tithi: 6 degrees of Moon-Sun separation, 60 in a lunar month.
fn karana_from_longitudes(moon_lon: f64, sun_lon: f64) -> String {
    let half_tithi = ((moon_lon - sun_lon).rem_euclid(360.0) / 6.0).floor() as usize;
    match half_tithi {
        0 => KARANA_FIXED[0],
        1..=56 => KARANA_REPEATING[(half_tithi - 1) % 7],
        _ => KARANA_FIXED[(half_tithi - 56).min(3)],
    }
    .to_string()
}

fn vara_for_date(date: NaiveDate) -> VaraInfo {
    let index = date.weekday().num_days_from_sunday() as u8;
    VaraInfo { index, name: VARA_NAMES[index as usize].to_string() }
}

/// Sunrise, sunset and solar noon for one calendar day at a place.
///
/// Uses the short solar-position series, which stays within about 3 minutes of the NOAA
/// algorithm between 1950 and 2050 at the latitudes tested (up to 51.5 degrees). The day count
/// must be a whole number: a fraction moves every result by that much.
pub fn solar_times_for_date(date: NaiveDate, lat: f64, lon: f64) -> SolarTimes {
    let j2000 = NaiveDate::from_ymd_opt(2000, 1, 1).expect("valid date");
    let n = (date - j2000).num_days() as f64;
    let j_star = n - lon / 360.0;
    let m = ((357.5291 + 0.98560028 * j_star) % 360.0 + 360.0) % 360.0;
    let c = 1.9148 * (m.to_radians()).sin()
        + 0.02 * (2.0 * m.to_radians()).sin()
        + 0.0003 * (3.0 * m.to_radians()).sin();
    let lambda = ((m + c + 180.0 + 102.9372) % 360.0 + 360.0) % 360.0;
    let transit =
        j_star + 0.0053 * (m.to_radians()).sin() - 0.0069 * (2.0 * lambda.to_radians()).sin();
    let sin_dec = (lambda.to_radians()).sin() * (23.4397_f64.to_radians()).sin();
    let cos_h = ((-0.833_f64.to_radians()).sin() - (lat.to_radians()).sin() * sin_dec)
        / ((lat.to_radians()).cos() * (sin_dec.asin()).cos());
    let h = cos_h.clamp(-1.0, 1.0).acos().to_degrees();

    SolarTimes {
        sunrise: j2000_days_to_utc(transit - h / 360.0),
        sunset: j2000_days_to_utc(transit + h / 360.0),
        solar_noon: j2000_days_to_utc(transit),
    }
}

/// Days since 2000-01-01T12:00:00Z, rounded to the nearest second.
fn j2000_days_to_utc(days: f64) -> DateTime<Utc> {
    let epoch = NaiveDate::from_ymd_opt(2000, 1, 1)
        .and_then(|date| date.and_hms_opt(12, 0, 0))
        .expect("valid epoch")
        .and_utc();
    epoch + Duration::seconds((days * 86_400.0).round() as i64)
}

struct AbhijitResult {
    window: PanchangTimeWindow,
    valid: bool,
}

fn rahu_kaal(solar: &SolarTimes, weekday: u8) -> PanchangTimeWindow {
    let day_ms = (solar.sunset - solar.sunrise).num_milliseconds() as f64;
    let part_ms = day_ms / 8.0;
    let part_index = RAHU_KAAL_PART[weekday as usize] as f64;
    let start = solar.sunrise + Duration::milliseconds(((part_index - 1.0) * part_ms) as i64);
    let end = solar.sunrise + Duration::milliseconds((part_index * part_ms) as i64);
    PanchangTimeWindow {
        start_utc_rfc3339: start.to_rfc3339(),
        end_utc_rfc3339: end.to_rfc3339(),
        label: format!("{} – {}", format_ist(start), format_ist(end)),
    }
}

fn abhijit_muhurat(solar: &SolarTimes, weekday: u8) -> AbhijitResult {
    let start = solar.solar_noon - Duration::minutes(24);
    let end = solar.solar_noon + Duration::minutes(24);
    AbhijitResult {
        window: PanchangTimeWindow {
            start_utc_rfc3339: start.to_rfc3339(),
            end_utc_rfc3339: end.to_rfc3339(),
            label: format!("{} – {}", format_ist(start), format_ist(end)),
        },
        valid: weekday != 3,
    }
}

fn format_ist(dt: DateTime<Utc>) -> String {
    let ist_offset = chrono::FixedOffset::east_opt(5 * 3600 + 30 * 60).expect("IST offset");
    let ist = dt.with_timezone(&ist_offset);
    let h = ist.hour();
    let m = ist.minute();
    let ampm = if h < 12 { "AM" } else { "PM" };
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    format!("{h12}:{m:02} {ampm}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tithi_first_day_when_moon_ahead_of_sun() {
        let t = tithi_from_longitudes(15.0, 0.0);
        assert_eq!(t.num, 2);
    }

    #[test]
    fn yoga_index_in_range() {
        let y = yoga_from_longitudes(100.0, 50.0);
        assert!(y.index < 27);
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).expect("valid date")
    }

    #[test]
    fn solar_times_match_noaa_reference() {
        // Expected values come from a separate implementation of the NOAA solar algorithm.
        let cases = [
            (
                date(2026, 12, 25),
                12.9716,
                77.5946,
                "2026-12-25T01:08:36Z",
                "2026-12-25T12:30:34Z",
                "2026-12-25T06:49:34Z",
            ),
            (
                date(2027, 6, 21),
                28.6139,
                77.209,
                "2027-06-20T23:53:51Z",
                "2027-06-21T13:51:57Z",
                "2027-06-21T06:52:53Z",
            ),
            (
                date(1990, 1, 1),
                12.9716,
                77.5946,
                "1990-01-01T01:11:42Z",
                "1990-01-01T12:34:27Z",
                "1990-01-01T06:53:03Z",
            ),
            (
                date(2027, 3, 20),
                51.5074,
                -0.1278,
                "2027-03-20T06:03:55Z",
                "2027-03-20T18:13:07Z",
                "2027-03-20T12:08:01Z",
            ),
            (
                date(2027, 12, 21),
                34.0522,
                -118.2437,
                "2027-12-21T14:54:34Z",
                "2027-12-22T00:47:37Z",
                "2027-12-21T19:51:05Z",
            ),
            (
                date(2027, 12, 21),
                -33.8688,
                151.2093,
                "2027-12-20T18:40:32Z",
                "2027-12-21T09:05:18Z",
                "2027-12-21T01:52:55Z",
            ),
        ];
        for (day, lat, lon, sunrise, sunset, noon) in cases {
            let solar = solar_times_for_date(day, lat, lon);
            for (got, want) in
                [(solar.sunrise, sunrise), (solar.sunset, sunset), (solar.solar_noon, noon)]
            {
                let want: DateTime<Utc> = want.parse().expect("reference time");
                let error = (got - want).num_seconds().abs();
                assert!(error <= 120, "{day} {lat},{lon}: got {got}, want {want}");
            }
        }
    }

    #[test]
    fn every_day_converts_without_panicking() {
        let geo =
            GeolocationInput { latitude_deg: 12.9716, longitude_deg: 77.5946, elevation_m: None };
        let mut previous: Option<SolarTimes> = None;
        for day in date(1900, 1, 1).iter_days().take_while(|d| *d < date(2100, 1, 1)) {
            let solar = solar_times_for_date(day, geo.latitude_deg, geo.longitude_deg);
            assert_eq!(solar.solar_noon.date_naive(), day);
            assert!(solar.sunrise < solar.solar_noon && solar.solar_noon < solar.sunset);
            if let Some(previous) = previous {
                let gap = (solar.solar_noon - previous.solar_noon).num_seconds();
                assert!((gap - 86_400).abs() < 60, "{day}: {gap}");
            }
            previous = Some(solar);
        }
    }

    #[test]
    fn karana_names_both_halves_of_each_tithi() {
        let karana = |separation: f64| karana_from_longitudes((350.0 + separation) % 360.0, 350.0);
        for (separation, name) in [
            (3.0, "Kimstughna"),    // tithi 1, first half
            (9.0, "Bava"),          // tithi 1, second half
            (15.0, "Balava"),       // tithi 2, first half
            (45.0, "Vishti"),       // tithi 4, second half
            (51.0, "Bava"),         // tithi 5, first half
            (339.0, "Vishti"),      // tithi 29, first half
            (345.0, "Shakuni"),     // tithi 29, second half
            (351.0, "Chatushpada"), // tithi 30, first half
            (357.0, "Naga"),        // tithi 30, second half
        ] {
            assert_eq!(karana(separation), name, "separation {separation}");
        }
    }
}
