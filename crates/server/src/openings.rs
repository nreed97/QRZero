//! Band opening alerts: a heads-up when receivers near the user start hearing a chosen part of
//! the world on a chosen band, from PSK Reporter's MQTT feed.
//!
//! Off by default. While on, it subscribes only to the chosen bands as heard in the grid squares
//! around the station, so the server does the filtering. Reports are kept in memory for the
//! window only, and nothing is written to the log.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use qrzero_core::band::band_for_freq;
use qrzero_core::stats::distance_km;
use qrzero_radio::pskreporter::{self, PskEvent, PskHandle, Report};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, Notify};
use tokio::task::JoinHandle;

use crate::notify::Message;
use crate::station::Hub;
use crate::udp_out::grid_latlon;

const SETTING_KEY: &str = "openings";
const CONTINENTS: [(&str, &str); 6] = [("AF", "Africa"), ("AS", "Asia"), ("EU", "Europe"), ("NA", "North America"), ("OC", "Oceania"), ("SA", "South America")];
const MAX_RULES: usize = 12;
/// Reports kept at most per rule.
const MAX_HEARD: usize = 2000;
/// Stations named in one alert.
const MAX_NAMED: usize = 6;
/// Openings remembered for the Settings page.
const MAX_RECENT: usize = 10;
/// Stations closer than this are local signals, not an opening.
const LOCAL_KM: f64 = 500.0;
/// The window over which the traffic figure is counted, in seconds.
const TRAFFIC_SECS: i64 = 5 * 60;

/// One thing to watch: a band, and a continent or (when `prefix` is set) a country.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub band: String,
    /// `AF`, `AS`, `EU`, `NA`, `OC` or `SA`.
    pub continent: String,
    /// A callsign prefix naming a country, such as `JA`; used instead of the continent.
    pub prefix: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpeningsConfig {
    pub enabled: bool,
    pub rules: Vec<Rule>,
    /// Listen around this grid square; empty uses the active location's.
    pub grid: String,
    /// Rings of squares around the home square: 0, 1 or 2.
    pub reach: u8,
    /// Different stations that must be heard from the area...
    pub stations: u32,
    /// ...by at least this many different receivers...
    pub receivers: u32,
    /// ...within this many minutes.
    pub minutes: u32,
    /// An area must have been below the threshold this long before it alerts again, in minutes.
    pub quiet_min: u32,
    pub popup: bool,
    pub sound: bool,
    pub host: String,
    pub port: u16,
}

impl Default for OpeningsConfig {
    fn default() -> Self {
        OpeningsConfig {
            enabled: false,
            rules: Vec::new(),
            grid: String::new(),
            reach: 1,
            stations: 3,
            receivers: 2,
            minutes: 15,
            quiet_min: 60,
            popup: true,
            sound: true,
            host: pskreporter::DEFAULT_HOST.into(),
            port: pskreporter::DEFAULT_PORT,
        }
    }
}

/// An alert that was raised.
#[derive(Clone, Debug, Serialize)]
pub struct Opening {
    pub at: i64,
    pub band: String,
    pub area: String,
    pub stations: u32,
    pub receivers: u32,
    pub heard: Vec<HeardStation>,
}

#[derive(Clone, Debug, Serialize)]
pub struct HeardStation {
    pub call: String,
    pub country: String,
    pub freq_hz: u64,
    pub mode: String,
}

struct Heard {
    time: i64,
    station: HeardStation,
    receiver: String,
}

#[derive(Default)]
struct Watched {
    rule: Rule,
    heard: VecDeque<Heard>,
    /// When the threshold was last met.
    last_met: Option<i64>,
}

impl Watched {
    fn prune(&mut self, cutoff: i64) {
        self.heard.retain(|h| h.time >= cutoff);
    }

    /// Different stations and different receivers in the window.
    fn counts(&self) -> (u32, u32) {
        let mut s: Vec<&str> = self.heard.iter().map(|h| h.station.call.as_str()).collect();
        let mut r: Vec<&str> = self.heard.iter().map(|h| h.receiver.as_str()).collect();
        s.sort_unstable();
        s.dedup();
        r.sort_unstable();
        r.dedup();
        (s.len() as u32, r.len() as u32)
    }

    /// The latest report of each station, newest first.
    fn latest(&self) -> Vec<HeardStation> {
        let mut by_time: Vec<&Heard> = self.heard.iter().collect();
        by_time.sort_by_key(|h| std::cmp::Reverse(h.time));
        let mut out: Vec<HeardStation> = Vec::new();
        for h in by_time {
            if out.len() < MAX_NAMED && !out.iter().any(|s| s.call == h.station.call) {
                out.push(h.station.clone());
            }
        }
        out
    }
}

#[derive(Default)]
struct Inner {
    config: OpeningsConfig,
    task: Option<JoinHandle<()>>,
    watched: Vec<Watched>,
    state: String,
    connected: bool,
    /// The home square in use.
    grid: String,
    /// When each report of the last few minutes arrived.
    traffic: VecDeque<i64>,
    recent: VecDeque<Opening>,
}

pub struct Openings {
    hub: Weak<Hub>,
    inner: Mutex<Inner>,
    wake: Arc<Notify>,
}

/// The home square and the squares `reach` rings around it.
fn squares(grid: &str, reach: u8) -> Vec<String> {
    let g: Vec<u8> = grid.to_ascii_uppercase().bytes().take(4).collect();
    if grid_latlon(grid).is_none() {
        return Vec::new();
    }
    // Squares counted east from 180°W and north from the South Pole.
    let x = i32::from(g[0] - b'A') * 10 + i32::from(g[2] - b'0');
    let y = i32::from(g[1] - b'A') * 10 + i32::from(g[3] - b'0');
    let reach = i32::from(reach);
    let mut out = Vec::new();
    for dy in -reach..=reach {
        let ny = y + dy;
        if !(0..180).contains(&ny) {
            continue;
        }
        for dx in -reach..=reach {
            let nx = (x + dx).rem_euclid(180);
            let chars = [b'A' + (nx / 10) as u8, b'A' + (ny / 10) as u8, b'0' + (nx % 10) as u8, b'0' + (ny % 10) as u8];
            out.push(chars.iter().map(|&c| c as char).collect());
        }
    }
    out
}

fn valid_band(band: &str) -> bool {
    matches!(band, "160m" | "80m" | "60m" | "40m" | "30m" | "20m" | "17m" | "15m" | "12m" | "10m" | "6m" | "4m" | "2m" | "70cm")
}

fn clean(mut c: OpeningsConfig) -> Result<OpeningsConfig, String> {
    let mut rules: Vec<Rule> = Vec::new();
    for mut r in c.rules {
        r.band = r.band.trim().to_ascii_lowercase();
        r.continent = r.continent.trim().to_ascii_uppercase();
        r.prefix = r.prefix.trim().to_ascii_uppercase();
        if !valid_band(&r.band) {
            return Err("choose a band for each line".into());
        }
        if !r.prefix.is_empty() {
            if r.prefix.len() > 8 || !r.prefix.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '/') {
                return Err(format!("{} doesn't look like a prefix", r.prefix));
            }
            r.continent.clear();
        } else if !CONTINENTS.iter().any(|(code, _)| *code == r.continent) {
            return Err("choose a continent, or enter a country prefix".into());
        }
        if !rules.contains(&r) {
            rules.push(r);
        }
    }
    if rules.len() > MAX_RULES {
        return Err(format!("watch at most {MAX_RULES} band and area lines"));
    }
    c.rules = rules;
    c.grid = c.grid.trim().to_ascii_uppercase();
    if !c.grid.is_empty() && grid_latlon(&c.grid).is_none() {
        return Err(format!("{} isn't a grid square (like EM29)", c.grid));
    }
    c.reach = c.reach.min(2);
    c.stations = c.stations.clamp(1, 50);
    c.receivers = c.receivers.clamp(1, 20);
    c.minutes = c.minutes.clamp(5, 60);
    c.quiet_min = c.quiet_min.clamp(10, 24 * 60);
    c.host = c.host.trim().to_string();
    if c.host.is_empty() {
        c.host = pskreporter::DEFAULT_HOST.into();
    }
    if c.port == 0 {
        c.port = pskreporter::DEFAULT_PORT;
    }
    Ok(c)
}

fn watched_from(rules: &[Rule], old: Vec<Watched>) -> Vec<Watched> {
    let mut old = old;
    rules
        .iter()
        .map(|r| match old.iter().position(|w| w.rule == *r) {
            Some(i) => old.swap_remove(i),
            None => Watched { rule: r.clone(), ..Watched::default() },
        })
        .collect()
}

/// "Asia", or the country's name for a prefix line.
fn area_name(hub: Option<&Hub>, r: &Rule) -> String {
    if r.prefix.is_empty() {
        CONTINENTS.iter().find(|(c, _)| *c == r.continent).map_or_else(|| r.continent.clone(), |(_, n)| (*n).to_string())
    } else {
        hub.and_then(|h| h.entity(&r.prefix)).map_or_else(|| r.prefix.clone(), |e| e.name)
    }
}

fn message(o: &Opening) -> Message {
    let mut body = format!("{} station{} heard near you by {} receiver{}", o.stations, plural(o.stations), o.receivers, plural(o.receivers));
    for s in &o.heard {
        body.push_str(&format!("\n{} {:.1} {} {}", s.call, s.freq_hz as f64 / 1000.0, s.mode, s.country));
    }
    Message { title: format!("{} open to {}", o.band, o.area), body, tags: "satellite" }
}

fn plural(n: u32) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// Where to connect and what to subscribe to.
type Wanted = (String, u16, Vec<String>);

impl Openings {
    pub fn new(hub: &Arc<Hub>) -> Arc<Self> {
        let config: OpeningsConfig = hub.setting(SETTING_KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let watched = watched_from(&config.rules, Vec::new());
        let o = Arc::new(Openings { hub: Arc::downgrade(hub), inner: Mutex::new(Inner { config, watched, state: "off".into(), ..Inner::default() }), wake: Arc::new(Notify::new()) });
        o.apply();
        o
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts, stops or wakes the watcher to match the settings.
    fn apply(self: &Arc<Self>) {
        if tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        let mut inner = self.lock();
        if !inner.config.enabled {
            if let Some(t) = inner.task.take() {
                t.abort();
            }
            inner.watched.iter_mut().for_each(|w| (w.heard.clear(), w.last_met = None).0);
            inner.traffic.clear();
            (inner.state, inner.connected) = ("off".into(), false);
        } else if inner.task.is_none() {
            inner.task = Some(tokio::spawn(follow(Arc::downgrade(self), self.wake.clone())));
        }
        drop(inner);
        self.refresh();
        self.emit_changed();
    }

    /// Looks again at the settings and the active location.
    pub fn refresh(&self) {
        self.wake.notify_one();
    }

    pub fn save_config(self: &Arc<Self>, config: OpeningsConfig) -> Result<(), String> {
        let config = clean(config)?;
        let hub = self.hub.upgrade().ok_or("shutting down")?;
        hub.set_setting(SETTING_KEY, &serde_json::to_string(&config).map_err(|e| e.to_string())?)?;
        {
            let mut inner = self.lock();
            let old = std::mem::take(&mut inner.watched);
            inner.watched = watched_from(&config.rules, old);
            inner.config = config;
        }
        self.apply();
        Ok(())
    }

    pub fn view(&self) -> Value {
        let hub = self.hub.upgrade();
        let mut inner = self.lock();
        let now = chrono::Utc::now().timestamp();
        let cutoff = now - i64::from(inner.config.minutes) * 60;
        while inner.traffic.front().is_some_and(|&t| t < now - TRAFFIC_SECS) {
            inner.traffic.pop_front();
        }
        let (stations, receivers) = (inner.config.stations, inner.config.receivers);
        let rules: Vec<Value> = inner
            .watched
            .iter_mut()
            .map(|w| {
                w.prune(cutoff);
                let (s, r) = w.counts();
                json!({"band": w.rule.band, "area": area_name(hub.as_deref(), &w.rule), "stations": s, "receivers": r, "open": s >= stations && r >= receivers})
            })
            .collect();
        json!({
            "config": inner.config,
            "state": inner.state,
            "connected": inner.connected,
            "grid": inner.grid,
            "reports_5min": inner.traffic.len(),
            "rules": rules,
            "recent": inner.recent,
        })
    }

    fn emit_changed(&self) {
        if let Some(hub) = self.hub.upgrade() {
            hub.emit(json!({"type": "openings_changed"}));
        }
    }

    /// The subscriptions the settings and location call for, noting why there are none.
    fn wanted(&self) -> Option<Wanted> {
        let hub = self.hub.upgrade()?;
        let config = self.lock().config.clone();
        let grid = if config.grid.is_empty() {
            hub.active()
                .location_id
                .and_then(|id| hub.with_store(|st| st.get_location(id)).ok())
                .and_then(|l| l.fields.get("MY_GRIDSQUARE").cloned())
                .unwrap_or_default()
        } else {
            config.grid.clone()
        };
        let around = squares(grid.trim(), config.reach);
        let mut bands: Vec<&str> = config.rules.iter().map(|r| r.band.as_str()).collect();
        bands.sort_unstable();
        bands.dedup();
        let problem = if bands.is_empty() {
            Some("add a band and area to watch")
        } else if around.is_empty() {
            Some("no grid square: set one for your location, or enter one here")
        } else {
            None
        };
        let mut inner = self.lock();
        inner.grid = if around.is_empty() { String::new() } else { grid.trim().to_ascii_uppercase().chars().take(4).collect() };
        if let Some(p) = problem {
            (inner.state, inner.connected) = (p.into(), false);
            return None;
        }
        let topics = bands.iter().flat_map(|b| around.iter().map(move |g| pskreporter::topic_heard_in(b, g))).collect();
        Some((config.host, config.port, topics))
    }

    fn on_event(&self, e: PskEvent) {
        match e {
            PskEvent::Report(r) => self.on_report(r, chrono::Utc::now().timestamp()),
            other => {
                {
                    let mut inner = self.lock();
                    let host = inner.config.host.clone();
                    (inner.state, inner.connected) = match other {
                        PskEvent::Connected => (format!("connected to {host}"), true),
                        PskEvent::Disconnected { reason } => (format!("lost {host}: {reason}"), false),
                        _ => (format!("connecting to {host}"), false),
                    };
                }
                self.emit_changed();
            }
        }
    }

    /// Files one report under the lines it fits, and alerts for any that just reached the threshold.
    fn on_report(&self, r: Report, now: i64) {
        let Some(hub) = self.hub.upgrade() else { return };
        let Some(band) = band_for_freq(r.freq_hz as f64 / 1e6) else { return };
        let entity = hub.entity(&r.sender);
        // Each line's country, looked up before taking the lock.
        let rules: Vec<Rule> = {
            let mut inner = self.lock();
            inner.traffic.push_back(now);
            while inner.traffic.front().is_some_and(|&t| t < now - TRAFFIC_SECS) {
                inner.traffic.pop_front();
            }
            inner.watched.iter().map(|w| w.rule.clone()).collect()
        };
        let Some(entity) = entity else { return };
        let fits: Vec<Rule> = rules
            .into_iter()
            .filter(|rule| rule.band == band)
            .filter(|rule| if rule.prefix.is_empty() { rule.continent == entity.cont } else { hub.entity(&rule.prefix).is_some_and(|e| e.prefix == entity.prefix) })
            .collect();
        if fits.is_empty() {
            return;
        }
        let time = if r.time > 0 { r.time.min(now) } else { now };
        let mut raised = Vec::new();
        {
            let mut inner = self.lock();
            let c = inner.config.clone();
            let cutoff = now - i64::from(c.minutes) * 60;
            let local = grid_latlon(&inner.grid).zip(grid_latlon(&r.sender_grid)).is_some_and(|(a, b)| distance_km(a, b) < LOCAL_KM);
            if time < cutoff || local {
                return;
            }
            for w in inner.watched.iter_mut().filter(|w| fits.contains(&w.rule)) {
                w.prune(cutoff);
                if w.heard.len() >= MAX_HEARD {
                    w.heard.pop_front();
                }
                w.heard.push_back(Heard {
                    time,
                    station: HeardStation { call: r.sender.clone(), country: entity.name.clone(), freq_hz: r.freq_hz, mode: r.mode.clone() },
                    receiver: r.receiver.clone(),
                });
                let (stations, receivers) = w.counts();
                if stations < c.stations || receivers < c.receivers {
                    continue;
                }
                let new = w.last_met.is_none_or(|t| now - t > i64::from(c.quiet_min) * 60);
                w.last_met = Some(now);
                if new {
                    raised.push((w.rule.clone(), stations, receivers, w.latest()));
                }
            }
        }
        for (rule, stations, receivers, heard) in raised {
            let o = Opening { at: now, band: rule.band.clone(), area: area_name(Some(&hub), &rule), stations, receivers, heard };
            let (popup, sound) = {
                let mut inner = self.lock();
                inner.recent.push_front(o.clone());
                inner.recent.truncate(MAX_RECENT);
                (inner.config.popup, inner.config.sound)
            };
            hub.emit(json!({"type": "band_opening", "opening": o, "popup": popup, "sound": sound}));
            hub.notify.opening(message(&o));
            self.emit_changed();
        }
    }
}

/// Keeps one connection matching what is wanted, and feeds its events in.
async fn follow(openings: Weak<Openings>, wake: Arc<Notify>) {
    let mut current: Option<Wanted> = None;
    let mut feed: Option<(PskHandle, mpsc::Receiver<PskEvent>)> = None;
    // Catches a changed location grid, and keeps the Settings page's counts moving.
    let mut tick = tokio::time::interval(Duration::from_secs(30));
    loop {
        {
            let Some(o) = openings.upgrade() else { return };
            let want = o.wanted();
            if want != current || (want.is_some() && feed.is_none()) {
                feed = want.clone().map(|(host, port, topics)| pskreporter::connect_topics(host, port, topics));
                current = want;
                o.emit_changed();
            }
        }
        tokio::select! {
            e = async { match feed.as_mut() { Some((_, rx)) => rx.recv().await, None => std::future::pending().await } } => {
                let Some(o) = openings.upgrade() else { return };
                match e {
                    Some(e) => o.on_event(e),
                    None => feed = None,
                }
            }
            _ = wake.notified() => {}
            _ = tick.tick() => {
                let Some(o) = openings.upgrade() else { return };
                o.emit_changed();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_around_a_grid() {
        assert_eq!(squares("em29ab", 0), vec!["EM29"]);
        let ring = squares("EM29", 1);
        assert_eq!(ring.len(), 9);
        // North of EM29 is the next field's row 0, and east of it is EM39.
        assert!(ring.contains(&"EN20".to_string()) && ring.contains(&"EM39".to_string()) && ring.contains(&"EM18".to_string()), "{ring:?}");
        assert_eq!(squares("EM29", 2).len(), 25);
        // Across the date line.
        assert!(squares("AI00", 1).contains(&"RI90".to_string()));
        assert!(squares("", 1).is_empty() && squares("ZZ99", 1).is_empty());
    }

    #[test]
    fn settings_are_cleaned() {
        let rule = |band: &str, continent: &str, prefix: &str| Rule { band: band.into(), continent: continent.into(), prefix: prefix.into() };
        let c = clean(OpeningsConfig { rules: vec![rule("10M", "as", ""), rule("10m", "AS", ""), rule("6m", "EU", "ja")], grid: " em29 ".into(), ..Default::default() }).unwrap();
        assert_eq!(c.rules, vec![rule("10m", "AS", ""), rule("6m", "", "JA")]);
        assert_eq!(c.grid, "EM29");
        assert!(clean(OpeningsConfig { rules: vec![rule("11m", "AS", "")], ..Default::default() }).is_err());
        assert!(clean(OpeningsConfig { rules: vec![rule("10m", "XX", "")], ..Default::default() }).is_err());
        assert!(clean(OpeningsConfig { grid: "nowhere".into(), ..Default::default() }).is_err());
    }
}
