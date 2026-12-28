//! Judges from the time offsets (DT) on a WSJT-X's decodes whether its computer's clock is far
//! enough out to hurt FT8 / FT4.
//!
//! DT is when a signal arrived by the receiving computer's clock, so what every station has in
//! common is this end: its clock, or a delay in the audio from the radio. The median over
//! different stations is used, so a few stations with bad clocks of their own change nothing.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Only stations heard this recently are counted.
const WINDOW: Duration = Duration::from_secs(120);
/// Stations needed before warning.
const WARN_STATIONS: usize = 6;
/// Stations needed to take the warning back.
const CLEAR_STATIONS: usize = 3;

/// The median offset, in seconds, worth warning about. Other modes are not judged.
fn limit(mode: &str) -> Option<f64> {
    match mode {
        "FT8" => Some(1.0),
        "FT4" => Some(0.5),
        _ => None,
    }
}

/// What one WSJT-X / JTDX has heard lately.
#[derive(Debug, Default)]
pub struct ClockWatch {
    mode: String,
    /// Each station's latest DT, and when it arrived.
    heard: HashMap<String, (Instant, f64)>,
    /// The period in which the median first went over the limit.
    over_since: Option<u32>,
    off: Option<f64>,
}

impl ClockWatch {
    /// Takes one decode and returns the offset to warn about, if any: seconds to a tenth,
    /// positive when signals arrive late. `period` is the decode's time, ms since midnight UTC.
    pub fn add(&mut self, mode: &str, call: &str, period: u32, dt: f64, now: Instant) -> Option<f64> {
        if mode != self.mode {
            *self = Self { mode: mode.to_string(), ..Self::default() };
        }
        let limit = limit(mode)?;
        self.heard.retain(|_, (at, _)| now.saturating_duration_since(*at) < WINDOW);
        self.heard.insert(call.to_string(), (now, dt));
        let mut all: Vec<f64> = self.heard.values().map(|(_, dt)| *dt).collect();
        all.sort_by(f64::total_cmp);
        let n = all.len();
        let median = (all[(n - 1) / 2] + all[n / 2]) / 2.0;
        let shown = (median * 10.0).round() / 10.0;
        if self.off.is_some() {
            // Some slack below the limit, so a value near it doesn't come and go.
            if n >= CLEAR_STATIONS {
                if median.abs() < limit * 0.7 {
                    self.off = None;
                    self.over_since = None;
                } else {
                    self.off = Some(shown);
                }
            }
        } else if n >= WARN_STATIONS && median.abs() >= limit {
            // Wait for a second period: one period can be off because the computer was busy.
            if *self.over_since.get_or_insert(period) != period {
                self.off = Some(shown);
            }
        } else {
            self.over_since = None;
        }
        self.off
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One period of decodes, a station for each DT; the last answer.
    fn period(w: &mut ClockWatch, mode: &str, n: u32, dts: &[f64], now: Instant) -> Option<f64> {
        let mut off = None;
        for (i, dt) in dts.iter().enumerate() {
            off = w.add(mode, &format!("K{i}ABC"), n * 15_000, *dt, now);
        }
        off
    }

    #[test]
    fn warns_on_a_shared_offset_in_a_second_period() {
        let (mut w, now) = (ClockWatch::default(), Instant::now());
        let late = [1.2, 1.3, 1.1, 1.4, 1.2, 1.3];
        assert_eq!(period(&mut w, "FT8", 1, &late, now), None);
        assert_eq!(period(&mut w, "FT8", 2, &late, now), Some(1.3));
    }

    #[test]
    fn a_few_bad_stations_do_not_warn() {
        let (mut w, now) = (ClockWatch::default(), Instant::now());
        let dts = [0.1, 0.2, 2.4, 2.4, 0.3, 0.0, 0.2];
        for n in 1..5 {
            assert_eq!(period(&mut w, "FT8", n, &dts, now), None);
        }
        // Nor does one station decoded over and over.
        let mut w = ClockWatch::default();
        for n in 1..20 {
            assert_eq!(w.add("FT8", "K1ABC", n * 15_000, 2.0, now), None);
        }
    }

    #[test]
    fn clears_once_the_offset_is_gone() {
        let (mut w, now) = (ClockWatch::default(), Instant::now());
        let early = [-1.5; 6];
        period(&mut w, "FT8", 1, &early, now);
        assert_eq!(period(&mut w, "FT8", 2, &early, now), Some(-1.5));
        // Still close to the limit: kept, with the new figure.
        assert_eq!(period(&mut w, "FT8", 3, &[-0.8; 6], now), Some(-0.8));
        // Old decodes age out, so a few good ones are enough.
        let later = now + WINDOW;
        assert_eq!(w.add("FT8", "K1ABC", 0, 0.1, later), Some(-0.8));
        assert_eq!(period(&mut w, "FT8", 4, &[0.1; 3], later), None);
    }

    #[test]
    fn ft4_is_stricter_and_other_modes_are_not_judged() {
        let (mut w, now) = (ClockWatch::default(), Instant::now());
        period(&mut w, "FT4", 1, &[0.6; 6], now);
        assert_eq!(period(&mut w, "FT4", 2, &[0.6; 6], now), Some(0.6));
        for n in 1..4 {
            assert_eq!(period(&mut w, "JT65", n, &[2.0; 6], now), None);
        }
    }
}
