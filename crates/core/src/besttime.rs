//! "Best time to try": on which bands and at which UTC hours the log has reached a country, or
//! the part of the world around it. Pure logic, no database; the store feeds one [`BestQso`] per
//! QSO.
//!
//! Cells count the days a band was open at that hour rather than QSOs, so one contest weekend
//! doesn't outweigh years of ordinary operating.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use crate::stats::{distance_km, grid_center};

/// The bands shown, longest first. Ones the log has nothing on are still listed, so a gap is
/// visible; 60 m only when it has something.
const BANDS: [&str; 11] = ["160m", "80m", "60m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m"];

/// QSOs made from further than this from the home grid say nothing about propagation from home.
const HOME_KM: f64 = 1000.0;
/// The distances "auto" widens to, in turn, until it has [`ENOUGH`] QSOs.
const STEPS: [f64; 4] = [0.0, 1000.0, 2000.0, 3000.0];
const ENOUGH: usize = 50;
/// How many calls a cell names, newest first.
const CELL_CALLS: usize = 5;

/// One QSO's facts.
#[derive(Clone, Debug, Default)]
pub struct BestQso {
    pub call: String,
    /// Unix seconds, UTC.
    pub time_on: i64,
    pub dxcc: Option<u32>,
    pub band: String,
    /// GRIDSQUARE (the other station) and MY_GRIDSQUARE.
    pub grid: String,
    pub my_grid: String,
}

/// An entity's name and where it is (degrees north and east).
#[derive(Clone, Debug, Default)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Cell {
    /// Distinct days with a QSO on this band in this hour.
    pub days: usize,
    pub qsos: usize,
    pub calls: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BandHours {
    pub band: String,
    /// 24 cells, 00 to 23 UTC.
    pub hours: Vec<Cell>,
}

/// A band's best three-hour stretch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Bet {
    pub band: String,
    /// First hour of the stretch and the hour it ends at (UTC, may wrap past midnight).
    pub from: u32,
    pub to: u32,
    pub days: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Near {
    pub name: String,
    pub qsos: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct BestTime {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// Kilometres from home, when the home grid is known.
    pub distance: Option<f64>,
    /// How far around the country the QSOs counted reach, km; 0 means the country alone.
    pub radius: f64,
    /// QSOs with the country itself, and all those counted.
    pub country_qsos: usize,
    pub qsos: usize,
    /// The entities the counted QSOs were with, most first.
    pub near: Vec<Near>,
    pub bands: Vec<BandHours>,
    /// Days on the air in each UTC hour (any station), to tell a closed band from an empty chair.
    pub on_air: Vec<usize>,
    pub bets: Vec<Bet>,
}

struct Hit {
    call: String,
    time_on: i64,
    dxcc: u32,
    band: usize,
    km: f64,
}

pub struct BestTally {
    target: u32,
    places: BTreeMap<u32, Place>,
    home: Option<(f64, f64)>,
    /// The widest radius that will be considered.
    reach: f64,
    /// A fixed radius asked for, else auto.
    area: Option<f64>,
    hits: Vec<Hit>,
    on_air: Vec<HashSet<i64>>,
}

fn hour_of(t: i64) -> usize {
    (t.rem_euclid(86_400) / 3600) as usize
}

impl BestTally {
    /// `None` when the country file doesn't place `target`.
    pub fn new(target: u32, places: BTreeMap<u32, Place>, home_grid: &str, area: Option<f64>) -> Option<Self> {
        let there = places.get(&target).map(|p| (p.lat, p.lon))?;
        let home = grid_center(home_grid);
        // Neighbours much nearer home than the country is say little about reaching it, so the
        // area stays within a share of the distance.
        let cap = home.map_or(STEPS[3], |h| (0.4 * distance_km(h, there)).clamp(500.0, STEPS[3]));
        let reach = area.unwrap_or(cap);
        Some(Self { target, places, home, reach, area, hits: Vec::new(), on_air: vec![HashSet::new(); 24] })
    }

    pub fn add(&mut self, q: &BestQso) {
        if let (Some(home), Some(mine)) = (self.home, grid_center(&q.my_grid)) {
            if distance_km(home, mine) > HOME_KM {
                return;
            }
        }
        self.on_air[hour_of(q.time_on)].insert(q.time_on.div_euclid(86_400));
        let Some(dxcc) = q.dxcc else { return };
        let Some(band) = BANDS.iter().position(|b| b.eq_ignore_ascii_case(&q.band)) else { return };
        let km = if dxcc == self.target {
            0.0
        } else {
            let Some(there) = self.places.get(&self.target) else { return };
            let Some(pos) = grid_center(&q.grid).or_else(|| self.places.get(&dxcc).map(|p| (p.lat, p.lon))) else { return };
            // Above zero, so a radius of 0 is the country alone.
            distance_km((there.lat, there.lon), pos).max(0.001)
        };
        if km <= self.reach {
            self.hits.push(Hit { call: q.call.clone(), time_on: q.time_on, dxcc, band, km });
        }
    }

    pub fn finish(mut self) -> BestTime {
        let radius = self.area.unwrap_or_else(|| {
            let mut radius = 0.0;
            for step in STEPS {
                radius = step.min(self.reach);
                if self.hits.iter().filter(|h| h.km <= radius).count() >= ENOUGH || step >= self.reach {
                    break;
                }
            }
            radius
        });
        self.hits.retain(|h| h.km <= radius);
        self.hits.sort_by_key(|h| std::cmp::Reverse(h.time_on));

        let mut cells = vec![vec![Cell::default(); 24]; BANDS.len()];
        let mut days: Vec<Vec<HashSet<i64>>> = vec![vec![HashSet::new(); 24]; BANDS.len()];
        let mut near: HashMap<u32, usize> = HashMap::new();
        for h in &self.hits {
            let hour = hour_of(h.time_on);
            days[h.band][hour].insert(h.time_on.div_euclid(86_400));
            let cell = &mut cells[h.band][hour];
            cell.qsos += 1;
            if cell.calls.len() < CELL_CALLS && !cell.calls.contains(&h.call) {
                cell.calls.push(h.call.clone());
            }
            *near.entry(h.dxcc).or_default() += 1;
        }
        for (row, d) in cells.iter_mut().zip(&days) {
            for (cell, d) in row.iter_mut().zip(d) {
                cell.days = d.len();
            }
        }

        let mut bets: Vec<Bet> = days
            .iter()
            .enumerate()
            .filter_map(|(b, hours)| {
                let (from, n, _) = (0..24)
                    .map(|from| {
                        let union: HashSet<&i64> = (0..3).flat_map(|i| &hours[(from + i) % 24]).collect();
                        (from, union.len(), hours[(from + 1) % 24].len())
                    })
                    // The most days; between equals, the stretch centred on the busier hour.
                    .max_by_key(|&(from, n, mid)| (n, mid, 24 - from))?;
                (n > 0).then(|| Bet { band: BANDS[b].into(), from: from as u32, to: ((from + 3) % 24) as u32, days: n })
            })
            .collect();
        bets.sort_by_key(|b| std::cmp::Reverse(b.days));
        bets.truncate(4);

        let name_of = |d: &u32| self.places.get(d).map_or_else(|| format!("DXCC {d}"), |p| p.name.clone());
        let country_qsos = near.get(&self.target).copied().unwrap_or(0);
        let mut near: Vec<Near> = near.iter().map(|(d, n)| Near { name: name_of(d), qsos: *n }).collect();
        near.sort_by(|a, b| b.qsos.cmp(&a.qsos).then_with(|| a.name.cmp(&b.name)));
        let place = self.places[&self.target].clone();
        BestTime {
            name: place.name,
            lat: place.lat,
            lon: place.lon,
            distance: self.home.map(|h| distance_km(h, (place.lat, place.lon))),
            radius,
            country_qsos,
            qsos: self.hits.len(),
            near,
            bands: BANDS
                .iter()
                .zip(cells)
                .filter(|(b, row)| **b != "60m" || row.iter().any(|c| c.qsos > 0))
                .map(|(b, hours)| BandHours { band: (*b).into(), hours })
                .collect(),
            on_air: self.on_air.iter().map(HashSet::len).collect(),
            bets,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JAPAN: u32 = 339;
    const KOREA: u32 = 137;
    const USA: u32 = 291;

    fn places() -> BTreeMap<u32, Place> {
        [(JAPAN, "Japan", 36.0, 138.0), (KOREA, "Korea", 36.5, 128.0), (USA, "USA", 40.0, -100.0)]
            .into_iter()
            .map(|(d, n, lat, lon)| (d, Place { name: n.into(), lat, lon }))
            .collect()
    }

    fn qso(call: &str, day: i64, hour: i64, dxcc: u32, band: &str) -> BestQso {
        BestQso { call: call.into(), time_on: day * 86_400 + hour * 3600, dxcc: Some(dxcc), band: band.into(), ..Default::default() }
    }

    #[test]
    fn counts_days_and_widens_to_neighbours() {
        let mut t = BestTally::new(JAPAN, places(), "EN26", None).unwrap();
        // Two QSOs on one day are one day; the neighbour widens the area; home-country QSOs stay out.
        t.add(&qso("HL1A", 10, 22, KOREA, "20m"));
        t.add(&qso("HL1B", 10, 22, KOREA, "20m"));
        t.add(&qso("HL1A", 11, 23, KOREA, "20m"));
        t.add(&qso("K1ABC", 11, 23, USA, "20m"));
        let r = t.finish();
        assert_eq!((r.country_qsos, r.qsos), (0, 3));
        assert!(r.radius >= 1000.0);
        let twenty = r.bands.iter().find(|b| b.band == "20m").unwrap();
        assert_eq!((twenty.hours[22].days, twenty.hours[22].qsos), (1, 2));
        assert_eq!(r.bets[0], Bet { band: "20m".into(), from: 21, to: 0, days: 2 });
        assert_eq!(r.on_air[23], 1);
        assert!(r.bands.iter().all(|b| b.band != "60m"));
    }

    #[test]
    fn country_alone_and_qsos_made_far_from_home() {
        let mut t = BestTally::new(JAPAN, places(), "EN26", Some(0.0)).unwrap();
        t.add(&qso("HL1A", 1, 1, KOREA, "20m"));
        t.add(&qso("JA1A", 1, 1, JAPAN, "15m"));
        // From California: not evidence about the path from Minnesota.
        t.add(&BestQso { my_grid: "CM97".into(), ..qso("JA1B", 2, 2, JAPAN, "15m") });
        let r = t.finish();
        assert_eq!((r.country_qsos, r.qsos), (1, 1));
        assert_eq!(r.on_air[2], 0);
    }

    #[test]
    fn unplaced_country() {
        assert!(BestTally::new(1, places(), "", None).is_none());
    }
}
