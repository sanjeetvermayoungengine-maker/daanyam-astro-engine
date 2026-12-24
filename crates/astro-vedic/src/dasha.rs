use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{sidereal_division, Nakshatra};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DashaLord {
    Ketu,
    Venus,
    Sun,
    Moon,
    Mars,
    Rahu,
    Jupiter,
    Saturn,
    Mercury,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DashaPeriod {
    pub lord: DashaLord,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VimshottariDasha {
    pub maha: DashaPeriod,
    pub antar: DashaPeriod,
    pub pratyantar: DashaPeriod,
}

/// Full Vimshottari timeline for a chart.
///
/// Maha + Antar periods run from `birth_time` to the end of the ninth Mahadasha.
/// Pratyantars are returned only for the currently-active Antar (the one
/// containing `as_of`), keeping the payload small enough for a single HTTP
/// response without sacrificing user-visible precision.
///
/// Periods already running at birth start at `birth_time`; sub-periods that ended
/// before birth are left out, so the lists can hold fewer than 9 entries per parent.
///
/// Schema version: `dasha_v2`. The original `VimshottariDasha` snapshot
/// (`dasha_v1`) remains available via the `current` field on the API payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VimshottariTimeline {
    /// All 9 Mahadashas in chronological order. The first is the birth balance.
    pub mahadashas: Vec<DashaPeriod>,
    /// Every Antardasha from birth on (at most 81), in chronological order.
    pub antardashas: Vec<DashaPeriod>,
    /// The Pratyantars (at most 9) within the currently-active Antar.
    pub current_antar_pratyantars: Vec<DashaPeriod>,
}

const ORDER: [DashaLord; 9] = [
    DashaLord::Ketu,
    DashaLord::Venus,
    DashaLord::Sun,
    DashaLord::Moon,
    DashaLord::Mars,
    DashaLord::Rahu,
    DashaLord::Jupiter,
    DashaLord::Saturn,
    DashaLord::Mercury,
];

const YEARS: [f64; 9] = [7.0, 20.0, 6.0, 10.0, 7.0, 18.0, 16.0, 19.0, 17.0];
const CYCLE_YEARS: f64 = 120.0;
/// Mean Gregorian year (365.2425 days), the same year length daanyam.in uses.
const YEAR_MS: f64 = 365.2425 * 24.0 * 60.0 * 60.0 * 1000.0;
const NAKSHATRA_SPAN_DEG: f64 = 360.0 / 27.0;

/// A period in epoch milliseconds, clipped to start no earlier than birth.
/// `full_ms` is its classical unclipped length, which its sub-periods divide.
#[derive(Debug, Clone, Copy)]
struct Span {
    index: usize,
    start_ms: i64,
    end_ms: i64,
    full_ms: f64,
}

impl Span {
    fn contains(&self, instant_ms: i64) -> bool {
        self.start_ms <= instant_ms && instant_ms < self.end_ms
    }

    fn period(&self) -> DashaPeriod {
        DashaPeriod {
            lord: ORDER[self.index],
            start: datetime_from_ms(self.start_ms),
            end: datetime_from_ms(self.end_ms),
        }
    }

    /// Sub-periods, starting with this period's own lord.
    ///
    /// They are laid out from the period's classical start and cut to the part after
    /// birth. Restarting the sequence at birth would give wrong lords and dates.
    fn subdivide(&self) -> Vec<Span> {
        let classical_start_ms =
            self.start_ms as f64 - (self.full_ms - (self.end_ms - self.start_ms) as f64).max(0.0);
        let mut children = Vec::with_capacity(ORDER.len());
        let mut offset_ms = 0.0;
        let mut start_ms = self.start_ms;
        for step in 0..ORDER.len() {
            let index = (self.index + step) % ORDER.len();
            let full_ms = self.full_ms * YEARS[index] / CYCLE_YEARS;
            offset_ms += full_ms;
            let end_ms = if step == ORDER.len() - 1 {
                self.end_ms
            } else {
                ((classical_start_ms + offset_ms) as i64).clamp(self.start_ms, self.end_ms)
            };
            if end_ms > start_ms {
                children.push(Span { index, start_ms, end_ms, full_ms });
                start_ms = end_ms;
            }
        }
        children
    }
}

/// Mahadashas from birth on, without end. The first one is the birth balance: the
/// lord's years times the part of the nakshatra the Moon has still to travel.
fn mahadasha_spans(
    moon_sidereal_longitude_deg: f64,
    birth_time: DateTime<Utc>,
) -> impl Iterator<Item = Span> {
    let start_index =
        nakshatra_to_dasha_index(sidereal_division(moon_sidereal_longitude_deg).nakshatra);
    let nakshatras_travelled = moon_sidereal_longitude_deg.rem_euclid(360.0) / NAKSHATRA_SPAN_DEG;
    let balance = 1.0 - nakshatras_travelled.fract();
    let mut cursor_ms = birth_time.timestamp_millis() as f64;

    (0..).map(move |step: usize| {
        let index = (start_index + step) % ORDER.len();
        let full_ms = YEARS[index] * YEAR_MS;
        let start_ms = cursor_ms as i64;
        cursor_ms += if step == 0 { full_ms * balance } else { full_ms };
        Span { index, start_ms, end_ms: cursor_ms as i64, full_ms }
    })
}

/// The Maha, Antar and Pratyantar running at `as_of`. Instants before birth read as birth.
fn current_spans(
    moon_sidereal_longitude_deg: f64,
    birth_time: DateTime<Utc>,
    as_of: DateTime<Utc>,
) -> (Span, Span, Span) {
    let instant_ms = as_of.max(birth_time).timestamp_millis();
    let running = |spans: Vec<Span>| {
        spans
            .into_iter()
            .find(|span| span.contains(instant_ms))
            .expect("sub-periods must tile their parent period")
    };
    let maha = mahadasha_spans(moon_sidereal_longitude_deg, birth_time)
        .find(|span| span.contains(instant_ms))
        .expect("mahadashas repeat without end");
    let antar = running(maha.subdivide());
    let pratyantar = running(antar.subdivide());
    (maha, antar, pratyantar)
}

pub fn vimshottari_dasha(
    moon_sidereal_longitude_deg: f64,
    birth_time: DateTime<Utc>,
) -> VimshottariDasha {
    vimshottari_dasha_at(moon_sidereal_longitude_deg, birth_time, birth_time)
}

pub fn vimshottari_dasha_at(
    moon_sidereal_longitude_deg: f64,
    birth_time: DateTime<Utc>,
    as_of: DateTime<Utc>,
) -> VimshottariDasha {
    let (maha, antar, pratyantar) = current_spans(moon_sidereal_longitude_deg, birth_time, as_of);
    VimshottariDasha { maha: maha.period(), antar: antar.period(), pratyantar: pratyantar.period() }
}

/// Build the full Vimshottari timeline for a chart.
///
/// Returns:
///   - The current snapshot (Maha + Antar + Pratyantar at `as_of`).
///   - The full timeline (9 Mahas and their Antars from birth on, plus the
///     Pratyantars within the current Antar).
///
/// Both come from the same spans, so a current period is identical to its entry in
/// the timeline. An `as_of` after the ninth Maha continues into the next cycle and
/// has no entry there.
pub fn vimshottari_timeline(
    moon_sidereal_longitude_deg: f64,
    birth_time: DateTime<Utc>,
    as_of: DateTime<Utc>,
) -> (VimshottariDasha, VimshottariTimeline) {
    let mahas: Vec<Span> =
        mahadasha_spans(moon_sidereal_longitude_deg, birth_time).take(ORDER.len()).collect();
    let (maha, antar, pratyantar) = current_spans(moon_sidereal_longitude_deg, birth_time, as_of);
    let periods = |spans: Vec<Span>| spans.iter().map(Span::period).collect::<Vec<_>>();

    let timeline = VimshottariTimeline {
        antardashas: periods(mahas.iter().flat_map(Span::subdivide).collect()),
        mahadashas: periods(mahas),
        current_antar_pratyantars: periods(antar.subdivide()),
    };
    let current = VimshottariDasha {
        maha: maha.period(),
        antar: antar.period(),
        pratyantar: pratyantar.period(),
    };
    (current, timeline)
}

fn datetime_from_ms(ms: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(ms).expect("dasha instants stay within chrono's range")
}

fn nakshatra_to_dasha_index(nakshatra: Nakshatra) -> usize {
    match nakshatra {
        Nakshatra::Ashwini | Nakshatra::Magha | Nakshatra::Mula => 0,
        Nakshatra::Bharani | Nakshatra::PurvaPhalguni | Nakshatra::PurvaAshadha => 1,
        Nakshatra::Krittika | Nakshatra::UttaraPhalguni | Nakshatra::UttaraAshadha => 2,
        Nakshatra::Rohini | Nakshatra::Hasta | Nakshatra::Shravana => 3,
        Nakshatra::Mrigashira | Nakshatra::Chitra | Nakshatra::Dhanishta => 4,
        Nakshatra::Ardra | Nakshatra::Swati | Nakshatra::Shatabhisha => 5,
        Nakshatra::Punarvasu | Nakshatra::Vishakha | Nakshatra::PurvaBhadrapada => 6,
        Nakshatra::Pushya | Nakshatra::Anuradha | Nakshatra::UttaraBhadrapada => 7,
        Nakshatra::Ashlesha | Nakshatra::Jyeshtha | Nakshatra::Revati => 8,
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn computes_deterministic_vimshottari_sequence() {
        let birth_time = Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap();
        let dasha = vimshottari_dasha(15.0, birth_time);

        assert_eq!(dasha.maha.lord, DashaLord::Venus);
        // 12.5% through Bharani: 2.5 of Venus' 20 years are gone, still in Venus antar.
        assert_eq!(dasha.antar.lord, DashaLord::Venus);
        assert_eq!(dasha.maha.start, birth_time);
        let balance_ms = (dasha.maha.end - birth_time).num_milliseconds() as f64;
        assert!((balance_ms - 17.5 * YEAR_MS).abs() <= 1.0);
    }

    #[test]
    fn computes_current_dasha_for_as_of_instant() {
        let birth_time = Utc.with_ymd_and_hms(2000, 1, 1, 12, 0, 0).unwrap();
        let as_of = Utc.with_ymd_and_hms(2005, 1, 1, 12, 0, 0).unwrap();
        let dasha = vimshottari_dasha_at(99.586_412_769_677_72, birth_time, as_of);

        assert_eq!(dasha.maha.lord, DashaLord::Saturn);
        assert_eq!(dasha.antar.lord, DashaLord::Rahu);
        assert_eq!(dasha.pratyantar.lord, DashaLord::Rahu);
        assert!(dasha.maha.start <= as_of);
        assert!(dasha.maha.end > as_of);
    }

    #[test]
    fn timeline_has_nine_mahadashas_in_birth_order() {
        let birth_time = Utc.with_ymd_and_hms(2000, 1, 1, 12, 0, 0).unwrap();
        let as_of = Utc.with_ymd_and_hms(2005, 1, 1, 12, 0, 0).unwrap();
        let (_current, timeline) = vimshottari_timeline(99.586_412_769_677_72, birth_time, as_of);

        assert_eq!(timeline.mahadashas.len(), 9);
        // Mahas must be contiguous in time.
        for pair in timeline.mahadashas.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
        }
        // First Maha starts at birth.
        assert_eq!(timeline.mahadashas[0].start, birth_time);
        // The first Maha is a balance; the other eight have their full length.
        for maha in &timeline.mahadashas[1..] {
            let index = ORDER.iter().position(|lord| *lord == maha.lord).unwrap();
            let expected_ms = YEARS[index] * YEAR_MS;
            let actual_ms = (maha.end - maha.start).num_milliseconds() as f64;
            assert!((actual_ms - expected_ms).abs() <= 1.0);
        }
    }

    #[test]
    fn timeline_antars_tile_each_mahadasha() {
        let birth_time = Utc.with_ymd_and_hms(1990, 6, 15, 0, 0, 0).unwrap();
        let as_of = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let (_current, timeline) = vimshottari_timeline(180.0, birth_time, as_of);

        for (maha_index, maha) in timeline.mahadashas.iter().enumerate() {
            let block: Vec<_> = timeline
                .antardashas
                .iter()
                .filter(|antar| antar.start >= maha.start && antar.end <= maha.end)
                .collect();
            assert_eq!(block.first().unwrap().start, maha.start);
            assert_eq!(block.last().unwrap().end, maha.end);
            for pair in block.windows(2) {
                assert_eq!(pair[0].end, pair[1].start);
            }
            if maha_index > 0 {
                assert_eq!(block.len(), 9);
                // First Antar of a full Maha is ruled by the Maha lord itself.
                assert_eq!(block[0].lord, maha.lord);
            }
        }
        // 180 degrees is half way through Chitra (Mars): the first Antars are over.
        assert!(timeline.antardashas.len() < 81);
        assert_ne!(timeline.antardashas[0].lord, DashaLord::Mars);
    }

    #[test]
    fn timeline_pratyantars_cover_current_antar_exactly() {
        let birth_time = Utc.with_ymd_and_hms(1985, 9, 20, 5, 30, 0).unwrap();
        let as_of = Utc.with_ymd_and_hms(2026, 5, 11, 0, 0, 0).unwrap();
        let (current, timeline) = vimshottari_timeline(245.7, birth_time, as_of);

        assert_eq!(timeline.current_antar_pratyantars.len(), 9);
        // First Pratyantar is the Antar lord itself.
        assert_eq!(timeline.current_antar_pratyantars.first().unwrap().lord, current.antar.lord);
        // Pratyantars must tile the current Antar exactly.
        assert_eq!(timeline.current_antar_pratyantars.first().unwrap().start, current.antar.start);
        assert_eq!(timeline.current_antar_pratyantars.last().unwrap().end, current.antar.end);
        for pair in timeline.current_antar_pratyantars.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
        }
    }

    #[test]
    fn timeline_current_matches_snapshot() {
        // The (Maha, Antar) returned by the timeline's "current" must match
        // what vimshottari_dasha_at returns standalone for the same as_of.
        let birth_time = Utc.with_ymd_and_hms(2000, 1, 1, 12, 0, 0).unwrap();
        let as_of = Utc.with_ymd_and_hms(2005, 1, 1, 12, 0, 0).unwrap();
        let standalone = vimshottari_dasha_at(99.586_412_769_677_72, birth_time, as_of);
        let (current, timeline) = vimshottari_timeline(99.586_412_769_677_72, birth_time, as_of);
        assert_eq!(standalone, current);
        assert!(timeline.mahadashas.contains(&current.maha));
        assert!(timeline.antardashas.contains(&current.antar));
        assert!(timeline.current_antar_pratyantars.contains(&current.pratyantar));
    }

    /// Expected periods from daanyam.in's calculator (`calculateVimshottariDashaFromAstronomy`)
    /// for invented charts, read at 2026-11-16T06:30Z. delhi-1990 is also worked by hand in
    /// daanyam-webapp docs/specialist-guides/engine-dasha-issue.md. Regression for issue #6.
    #[test]
    fn matches_reference_charts() {
        type Expected = (DashaLord, &'static str, &'static str);
        let cases: [(f64, &str, [Expected; 3]); 4] = [
            (
                271.887_227_538_037_96,
                "1990-05-15T09:00:00Z",
                [
                    (DashaLord::Rahu, "2011-01-07T21:44:11.026Z", "2029-01-07T06:29:47.026Z"),
                    (DashaLord::Moon, "2026-06-20T21:39:19.426Z", "2027-12-20T18:23:07.426Z"),
                    (DashaLord::Rahu, "2026-09-06T12:23:31.726Z", "2026-11-27T16:42:05.926Z"),
                ],
            ),
            (
                62.409_248_796_726_02,
                "1985-11-02T00:40:00Z",
                [
                    (DashaLord::Saturn, "2022-01-26T15:25:11.966Z", "2041-01-26T05:59:59.966Z"),
                    (DashaLord::Mercury, "2025-01-29T09:55:42.566Z", "2027-10-09T12:35:38.366Z"),
                    (DashaLord::Rahu, "2026-08-01T07:37:00.221Z", "2026-12-26T18:48:59.591Z"),
                ],
            ),
            (
                235.935_159_527_864_58,
                "1998-01-24T18:15:00Z",
                [
                    (DashaLord::Venus, "2010-04-01T09:21:22.975Z", "2030-04-01T05:45:22.975Z"),
                    (DashaLord::Mercury, "2026-04-01T06:28:34.975Z", "2029-01-30T02:57:58.975Z"),
                    (DashaLord::Venus, "2026-10-25T05:46:27.775Z", "2027-04-15T17:11:21.775Z"),
                ],
            ),
            (
                306.612_953_659_908_44,
                "2001-07-09T13:05:00Z",
                [
                    (DashaLord::Jupiter, "2019-07-20T05:02:00.857Z", "2035-07-20T02:09:12.857Z"),
                    (DashaLord::Ketu, "2026-06-25T13:23:08.057Z", "2027-06-01T10:49:03.257Z"),
                    (DashaLord::Rahu, "2026-11-14T14:18:56.057Z", "2027-01-04T17:31:49.337Z"),
                ],
            ),
        ];
        let utc = |value: &str| value.parse::<DateTime<Utc>>().unwrap();
        let as_of = utc("2026-11-16T06:30:00Z");

        for (moon, birth, expected) in cases {
            let dasha = vimshottari_dasha_at(moon, utc(birth), as_of);
            for (period, (lord, start, end)) in
                [dasha.maha, dasha.antar, dasha.pratyantar].iter().zip(expected)
            {
                assert_eq!(period.lord, lord, "{birth}");
                assert!((period.start - utc(start)).num_milliseconds().abs() <= 1, "{birth}");
                assert!((period.end - utc(end)).num_milliseconds().abs() <= 1, "{birth}");
            }
        }
    }

    #[test]
    fn current_periods_nest_and_contain_as_of_for_any_moon_and_age() {
        let birth_time = Utc.with_ymd_and_hms(1950, 2, 28, 23, 59, 59).unwrap();
        for moon_step in 0..=1080 {
            // Includes every nakshatra boundary and the wrap at 360.
            let moon = f64::from(moon_step) / 3.0;
            // Up to 300 years: past the ninth Maha the sequence continues.
            for years in [0, 1, 7, 40, 99, 119, 121, 300] {
                let as_of = birth_time + chrono::Duration::days(years * 365);
                let dasha = vimshottari_dasha_at(moon, birth_time, as_of);
                for period in [&dasha.maha, &dasha.antar, &dasha.pratyantar] {
                    assert!(period.start <= as_of && as_of < period.end, "{moon} {years}");
                }
                assert!(dasha.maha.start <= dasha.antar.start && dasha.antar.end <= dasha.maha.end);
                assert!(dasha.antar.start <= dasha.pratyantar.start);
                assert!(dasha.pratyantar.end <= dasha.antar.end);
            }
        }
    }

    #[test]
    fn as_of_before_birth_reads_as_birth() {
        let birth_time = Utc.with_ymd_and_hms(2000, 1, 1, 12, 0, 0).unwrap();
        let earlier = birth_time - chrono::Duration::days(400);
        assert_eq!(
            vimshottari_dasha_at(50.0, birth_time, earlier),
            vimshottari_dasha(50.0, birth_time)
        );
    }
}
