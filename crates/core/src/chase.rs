//! Confirmation chase list: DXCC entities, modes and bands worked but never confirmed for
//! DXCC (LoTW, a paper card or credit already granted), and the best way to ask for each.
//!
//! Two passes, so a big log stays quick: a [`ChaseTally`] sees the award facts of every QSO
//! and picks the few that could fill a gap; [`finish`] then reads only those QSOs' fields.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::adif::Fields;
use crate::awards::{deleted_dxcc, in_column, Award, AwardQso, COLUMNS};

/// The columns a confirmation can add to: Mixed, the mode awards, the DXCC Challenge bands and
/// the 2 m band award. (60 m and 70 cm count toward neither.)
const CHASE_COLS: &[&str] = &["mixed", "cw", "phone", "digital", "160m", "80m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m", "2m"];
const FIVE_BANDS: &[&str] = &["80m", "40m", "20m", "15m", "10m"];
/// Entities per band that 5BDXCC needs.
const FIVE_BAND_NEED: usize = 100;
/// QSOs offered per missing column: the newest ones.
const PER_COLUMN: usize = 4;

/// One QSO that could confirm something missing.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Candidate {
    pub id: i64,
    pub call: String,
    /// "YYYY-MM-DD", UTC.
    pub date: String,
    pub band: String,
    pub mode: String,
    /// The missing columns this QSO's confirmation would fill.
    pub fills: Vec<String>,
    pub ask: Ask,
    /// What has already been sent or asked for, in words.
    pub sent: Vec<String>,
    /// Services that have matched the QSO but don't count for DXCC ("eQSL", "QRZ", "Club Log").
    pub matched: Vec<String>,
    pub qsl_via: String,
    pub card_sent: bool,
    pub oqrs: bool,
}

/// How to ask for a confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    /// The QSO has not gone to LoTW.
    Upload,
    Oqrs,
    /// They upload to LoTW, and have since the QSO, so it did not match.
    Check,
    /// A card, to the manager or route their QSL note names.
    Card,
    /// Their log is on Club Log, which may offer OQRS.
    MaybeOqrs,
    /// Nothing in the log says.
    Unknown,
    /// They use LoTW but have not uploaded since the QSO.
    Wait,
    /// Already asked: a card is out or queued, or OQRS is requested.
    Asked,
    /// Their QSL note says they do not QSL.
    NoQsl,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Ask {
    pub route: Route,
    /// Short, for the table: "OQRS", "Card via K1ABC".
    pub how: String,
    /// Why, in a sentence.
    pub why: String,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Entity {
    pub dxcc: u32,
    pub name: String,
    pub deleted: bool,
    /// Not confirmed on any band or mode: confirming it adds to the DXCC total.
    pub new_entity: bool,
    /// Mode awards it is missing from ("cw", "phone", "digital").
    pub modes: Vec<String>,
    /// Bands it is missing on.
    pub bands: Vec<String>,
    /// Best first.
    pub candidates: Vec<Candidate>,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct ChaseList {
    /// Most helpful first.
    pub entities: Vec<Entity>,
    pub new_entities: usize,
    pub mode_slots: usize,
    pub band_slots: usize,
    /// 5BDXCC bands still short of 100 confirmed, with the count.
    pub five_short: BTreeMap<String, usize>,
    /// Date ("YYYY-MM-DD") of the LoTW user list used, if one has been downloaded.
    pub lotw_users_date: Option<String>,
}

/// Columns of [`COLUMNS`] as bits.
fn bit(column: &str) -> u32 {
    COLUMNS.iter().position(|c| *c == column).map_or(0, |i| 1 << i)
}

struct Open {
    id: i64,
    dxcc: u32,
    time_on: i64,
    cols: u32,
}

#[derive(Default)]
pub struct ChaseTally {
    /// Per entity: columns worked and columns confirmed.
    entities: HashMap<u32, (u32, u32)>,
    open: Vec<Open>,
}

/// What the first pass found: the gaps, and the QSOs worth reading in full.
pub struct Gaps {
    missing: HashMap<u32, u32>,
    confirmed: HashMap<u32, u32>,
    picked: Vec<Open>,
}

impl ChaseTally {
    pub fn add(&mut self, q: &AwardQso) {
        let Some(dxcc) = q.dxcc.filter(|&d| d != 0) else { return };
        let cols = CHASE_COLS.iter().filter(|c| in_column(q, c)).fold(0, |m, c| m | bit(c));
        let credited = q.credit & (1 << Award::Dxcc as usize) != 0;
        // Granted DXCC credit means ARRL already holds the confirmation: nothing left to ask for.
        let confirmed = if q.lotw || q.paper || credited { cols } else { 0 };
        let e = self.entities.entry(dxcc).or_default();
        e.0 |= cols;
        e.1 |= confirmed;
        if confirmed != cols {
            self.open.push(Open { id: q.id, dxcc, time_on: q.time_on, cols });
        }
    }

    /// `asked` are the QSOs already asked about (card or OQRS): any that would fill a gap are
    /// always kept, however old, so nothing gets asked for twice.
    pub fn gaps(self, asked: &HashSet<i64>) -> Gaps {
        let missing: HashMap<u32, u32> = self.entities.iter().map(|(d, (w, c))| (*d, w & !c)).filter(|(_, m)| *m != 0).collect();
        let mut open = self.open;
        open.sort_by_key(|o| std::cmp::Reverse((o.time_on, o.id)));
        let mut taken: HashMap<(u32, usize), usize> = HashMap::new();
        open.retain(|o| {
            let want = missing.get(&o.dxcc).copied().unwrap_or(0) & o.cols;
            let mut keep = want != 0 && asked.contains(&o.id);
            for col in (0..COLUMNS.len()).filter(|i| want >> i & 1 == 1) {
                let n = taken.entry((o.dxcc, col)).or_default();
                if *n < PER_COLUMN {
                    *n += 1;
                    keep = true;
                }
            }
            keep
        });
        let confirmed = self.entities.into_iter().map(|(d, (_, c))| (d, c)).collect();
        Gaps { missing, confirmed, picked: open }
    }
}

impl Gaps {
    /// The QSOs [`Gaps::finish`] needs the fields of.
    pub fn ids(&self) -> Vec<i64> {
        self.picked.iter().map(|o| o.id).collect()
    }

    /// The calls of those QSOs' stations are looked up in `lotw_users` (call to the date of
    /// their last upload, "YYYY-MM-DD"). `names` gives entity names by DXCC number.
    pub fn finish(self, fields: &HashMap<i64, Fields>, names: &BTreeMap<u32, String>, lotw_users: &HashMap<String, String>) -> ChaseList {
        let mut five_short = BTreeMap::new();
        for band in FIVE_BANDS {
            let n = self.confirmed.values().filter(|c| **c & bit(band) != 0).count();
            if n < FIVE_BAND_NEED {
                five_short.insert(band.to_string(), n);
            }
        }
        let mut candidates: HashMap<u32, Vec<Candidate>> = HashMap::new();
        for o in &self.picked {
            let Some(f) = fields.get(&o.id) else { continue };
            let missing = self.missing.get(&o.dxcc).copied().unwrap_or(0);
            let fills = CHASE_COLS.iter().filter(|c| missing & o.cols & bit(c) != 0).map(|c| c.to_string()).collect();
            candidates.entry(o.dxcc).or_default().push(candidate(o.id, f, fills, lotw_users));
        }

        let mut list = ChaseList { five_short, ..Default::default() };
        for (dxcc, mut cands) in candidates {
            let missing = self.missing[&dxcc];
            let has = |c: &&&str| missing & bit(c) != 0;
            let new_entity = missing & bit("mixed") != 0;
            let modes: Vec<String> = CHASE_COLS[1..4].iter().filter(has).map(|c| c.to_string()).collect();
            let bands: Vec<String> = CHASE_COLS[4..].iter().filter(has).map(|c| c.to_string()).collect();
            // Easiest to ask first, then the one that fills most, then matched elsewhere
            // (so the call and time are right), then the newest (they arrive newest first).
            cands.sort_by_key(|c| (c.ask.route, std::cmp::Reverse(c.fills.len()), c.matched.is_empty()));
            list.new_entities += usize::from(new_entity);
            list.mode_slots += modes.len();
            list.band_slots += bands.len();
            let gone = (!names.contains_key(&dxcc)).then(|| deleted_dxcc(dxcc)).flatten();
            let name = gone.map(str::to_string).or_else(|| names.get(&dxcc).cloned()).unwrap_or_else(|| format!("DXCC {dxcc}"));
            list.entities.push(Entity { dxcc, name, deleted: gone.is_some(), new_entity, modes, bands, candidates: cands });
        }
        let weight = |e: &Entity| e.bands.len() + e.modes.len() + e.bands.iter().filter(|b| list.five_short.contains_key(*b)).count();
        list.entities.sort_by(|a, b| {
            (!a.new_entity, a.modes.is_empty())
                .cmp(&(!b.new_entity, b.modes.is_empty()))
                .then_with(|| weight(b).cmp(&weight(a)))
                .then_with(|| a.name.cmp(&b.name))
        });
        list
    }
}

fn day(d: &str) -> String {
    match (d.get(..4), d.get(4..6), d.get(6..8)) {
        (Some(y), Some(m), Some(dd)) => format!("{y}-{m}-{dd}"),
        _ => d.to_string(),
    }
}

fn candidate(id: i64, f: &Fields, fills: Vec<String>, lotw_users: &HashMap<String, String>) -> Candidate {
    let get = |k: &str| f.get(k).map(|v| v.trim()).unwrap_or("");
    let yes = |k: &str| matches!(get(k), "Y" | "V");
    let call = get("CALL").to_ascii_uppercase();
    let date = day(get("QSO_DATE"));
    let on = |k: &str| if get(k).is_empty() { String::new() } else { format!(" {}", day(get(k))) };

    let mut sent = Vec::new();
    if yes("LOTW_QSL_SENT") {
        sent.push(format!("LoTW uploaded{}", on("LOTW_QSLSDATE")));
    }
    let card_sent = yes("QSL_SENT");
    let queued = get("QSL_SENT") == "Q";
    if card_sent {
        let via = match get("QSL_SENT_VIA") {
            "B" => " via bureau",
            "D" => " direct",
            _ => "",
        };
        sent.push(format!("Card sent{via}{}", on("QSLSDATE")));
    } else if queued {
        sent.push("Card in the queue".to_string());
    }
    let oqrs = get("APP_QRZERO_OQRS") == "Y";
    if oqrs {
        sent.push(format!("OQRS requested{}", on("APP_QRZERO_OQRSDATE")));
    }

    let matched: Vec<String> = [("EQSL_QSL_RCVD", "eQSL"), ("QRZCOM_QSO_DOWNLOAD_STATUS", "QRZ"), ("APP_QRZERO_CLUBLOG_RCVD", "Club Log")]
        .iter()
        .filter(|(k, _)| yes(k))
        .map(|(_, n)| n.to_string())
        .collect();

    let qsl_via = get("QSL_VIA").to_string();
    let lotw_sent = yes("LOTW_QSL_SENT");
    let ask = if card_sent || queued || oqrs {
        let how = if queued && !card_sent && !oqrs { "Send the queued card" } else { "Wait for the reply" };
        ask(Route::Asked, how, "Already asked for, see the Sent column.")
    } else {
        how_to_ask(&call, &date, lotw_sent, &qsl_via, matched.iter().any(|m| m == "Club Log"), lotw_users)
    };
    Candidate {
        id,
        date,
        band: get("BAND").to_ascii_lowercase(),
        mode: if get("SUBMODE").is_empty() { get("MODE") } else { get("SUBMODE") }.to_ascii_uppercase(),
        fills,
        ask,
        sent,
        matched,
        qsl_via,
        card_sent: card_sent || queued,
        oqrs,
        call,
    }
}

fn ask(route: Route, how: &str, why: &str) -> Ask {
    Ask { route, how: how.to_string(), why: why.to_string() }
}

/// What a QSL note ("LOTW, Direct", "via K1ABC", "no bureau") clearly says.
#[derive(Debug, Default, PartialEq)]
struct Note {
    oqrs: bool,
    lotw: bool,
    direct: bool,
    bureau: bool,
    no_cards: bool,
    manager: Option<String>,
}

fn is_call(s: &str) -> bool {
    (3..=10).contains(&s.len())
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'/')
        && s.bytes().any(|c| c.is_ascii_digit())
        // A call ends in a letter (a portable suffix too, save for an area number).
        && s.bytes().last().is_some_and(|c| c.is_ascii_alphabetic())
        && s.bytes().filter(u8::is_ascii_alphabetic).count() >= 2
}

fn read_note(text: &str, call: &str) -> Note {
    let upper = text.to_ascii_uppercase();
    let words: Vec<&str> = upper.split(|c: char| !c.is_ascii_alphanumeric() && c != '/').filter(|w| !w.is_empty()).collect();
    let mut n = Note::default();
    for (i, w) in words.iter().enumerate() {
        let back = |n: usize| i.checked_sub(n).map_or("", |j| words[j]);
        let before = back(1);
        // "NO BUREAU", and also "NO VIA BUREAU".
        let no = |w: &str| matches!(w, "NO" | "NOT" | "NON");
        let negated = no(before) || (before == "VIA" && no(back(2)));
        match *w {
            "OQRS" => n.oqrs |= !negated,
            "LOTW" => n.lotw |= !negated,
            "DIRECT" => n.direct |= !negated,
            "BUREAU" | "BURO" => n.bureau |= !negated,
            "QSL" | "QSLS" | "CARDS" | "CARD" | "PAPER" => n.no_cards |= negated,
            _ => {}
        }
        if (before == "VIA" || words.len() == 1) && is_call(w) && *w != call {
            n.manager = Some(w.to_string());
        }
    }
    n
}

fn how_to_ask(call: &str, date: &str, lotw_sent: bool, qsl_via: &str, clublog: bool, lotw_users: &HashMap<String, String>) -> Ask {
    if !lotw_sent {
        return ask(Route::Upload, "Upload to LoTW", "This QSO hasn't gone to LoTW yet.");
    }
    let note = read_note(qsl_via, call);
    if note.oqrs {
        return ask(Route::Oqrs, "OQRS", "Their QSL note mentions OQRS.");
    }
    // The card their note names, if it names one.
    let card = match (&note.manager, note.direct, note.bureau) {
        (Some(m), _, _) => Some(format!("Card via {m}")),
        (None, true, true) => Some("Card, direct or bureau".to_string()),
        (None, true, false) => Some("Card direct".to_string()),
        (None, false, true) => Some("Card via bureau".to_string()),
        _ => None,
    };
    let last = lotw_users.get(call);
    if let Some(last) = last {
        if last.as_str() > date {
            let other = card.as_ref().map_or_else(|| "send a card".to_string(), |c| c.replacen("Card", "card", 1));
            return ask(
                Route::Check,
                &format!("Check details, or {other}"),
                &format!("They have uploaded to LoTW since (last {last}), but this QSO isn't confirmed here. Check the call, time, band and mode. If LoTW's website already shows it confirmed, your download missed it."),
            );
        }
    }
    if let Some(card) = card {
        let why = if note.manager.is_some() { "Their QSL note names a manager." } else { "Their QSL note says so." };
        return ask(Route::Card, &card, why);
    }
    if note.no_cards {
        return ask(Route::NoQsl, "They may not QSL", "Their QSL note says no cards or no QSL. Read it before sending one.");
    }
    if let Some(last) = last {
        return ask(Route::Wait, "Wait for LoTW", &format!("They use LoTW but haven't uploaded since this QSO (last {last})."));
    }
    if note.lotw {
        return ask(Route::Wait, "Wait for LoTW", "Their QSL note says LoTW.");
    }
    if clublog {
        return ask(Route::MaybeOqrs, "Look for OQRS on Club Log", "Their log on Club Log has this QSO. Not every station offers OQRS.");
    }
    ask(Route::Unknown, "Not known", "Nothing in the log says how they QSL. Their QRZ.com page may.")
}

/// Reads ARRL's LoTW user activity list ("CALL,YYYY-MM-DD,HH:MM:SS" lines), keeping the calls
/// in `wanted`.
pub fn lotw_users(csv: &str, wanted: &HashSet<String>) -> HashMap<String, String> {
    csv.lines()
        .filter_map(|l| {
            let mut parts = l.split(',');
            let (call, date) = (parts.next()?, parts.next()?);
            wanted.contains(call).then(|| (call.to_string(), date.trim().to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(pairs: &[(&str, &str)]) -> Fields {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn run(qsos: &[(i64, &[(&str, &str)])], users: &[(&str, &str)]) -> ChaseList {
        let mut tally = ChaseTally::default();
        let mut all = HashMap::new();
        for (id, pairs) in qsos {
            let f = fields(pairs);
            let mut q = AwardQso::from_fields(&f, |_| Default::default());
            q.id = *id;
            tally.add(&q);
            all.insert(*id, f);
        }
        let asked = all.iter().filter(|(_, f)| f.contains_key("QSL_SENT")).map(|(id, _)| *id).collect();
        let users = users.iter().map(|(c, d)| (c.to_string(), d.to_string())).collect();
        tally.gaps(&asked).finish(&all, &BTreeMap::from([(1, "One".to_string()), (2, "Two".to_string()), (3, "Three".to_string())]), &users)
    }

    #[test]
    fn ranks_new_entities_then_modes_then_bands() {
        let list = run(
            &[
                // Entity 1: confirmed on 20 m CW, worked on 40 m and 15 m CW.
                (1, &[("CALL", "A1A"), ("DXCC", "1"), ("BAND", "20m"), ("MODE", "CW"), ("LOTW_QSL_RCVD", "Y")]),
                (2, &[("CALL", "A1A"), ("DXCC", "1"), ("BAND", "40m"), ("MODE", "CW")]),
                (3, &[("CALL", "A1A"), ("DXCC", "1"), ("BAND", "15m"), ("MODE", "CW")]),
                // Entity 2: confirmed, but not on phone.
                (4, &[("CALL", "B1B"), ("DXCC", "2"), ("BAND", "20m"), ("MODE", "CW"), ("QSL_RCVD", "Y")]),
                (5, &[("CALL", "B1B"), ("DXCC", "2"), ("BAND", "20m"), ("MODE", "SSB")]),
                // Entity 3: eQSL only, which doesn't count for DXCC.
                (6, &[("CALL", "C1C"), ("DXCC", "3"), ("BAND", "20m"), ("MODE", "FT8"), ("EQSL_QSL_RCVD", "Y")]),
            ],
            &[],
        );
        let order: Vec<u32> = list.entities.iter().map(|e| e.dxcc).collect();
        assert_eq!(order, [3, 2, 1]);
        assert!(list.entities[0].new_entity);
        assert_eq!(list.entities[0].candidates[0].matched, ["eQSL"]);
        assert_eq!(list.entities[1].modes, ["phone"]);
        assert!(list.entities[1].bands.is_empty());
        assert_eq!(list.entities[2].bands, ["40m", "15m"]);
        assert_eq!((list.new_entities, list.mode_slots, list.band_slots), (1, 2, 3));
        assert_eq!(list.five_short["20m"], 2);
    }

    #[test]
    fn granted_credit_counts_as_confirmed() {
        let list = run(&[(1, &[("CALL", "A1A"), ("DXCC", "1"), ("BAND", "20m"), ("MODE", "CW"), ("CREDIT_GRANTED", "DXCC")])], &[]);
        assert!(list.entities.is_empty());
    }

    #[test]
    fn keeps_a_few_qsos_per_missing_slot() {
        let qsos: Vec<Vec<(&str, &str)>> = (0..20).map(|_| vec![("CALL", "A1A"), ("DXCC", "1"), ("BAND", "20m"), ("MODE", "CW")]).collect();
        let qsos: Vec<(i64, &[(&str, &str)])> = qsos.iter().enumerate().map(|(i, q)| (i as i64, q.as_slice())).collect();
        assert_eq!(run(&qsos, &[]).entities[0].candidates.len(), PER_COLUMN);
        // A card already out on the oldest of them is still shown.
        let mut asked = qsos.clone();
        let old: &[(&str, &str)] = &[("CALL", "A1A"), ("DXCC", "1"), ("BAND", "20m"), ("MODE", "CW"), ("QSL_SENT", "Y")];
        asked[0] = (0, old);
        let list = run(&asked, &[]);
        assert_eq!(list.entities[0].candidates.len(), PER_COLUMN + 1);
        assert!(list.entities[0].candidates.iter().any(|c| c.id == 0 && c.card_sent));
    }

    fn route(extra: &[(&str, &str)], users: &[(&str, &str)]) -> (Route, String) {
        let mut q = vec![("CALL", "A1A"), ("DXCC", "1"), ("BAND", "20m"), ("MODE", "CW"), ("QSO_DATE", "20240501"), ("LOTW_QSL_SENT", "Y")];
        q.retain(|(k, _)| !extra.iter().any(|(e, _)| e == k));
        q.extend_from_slice(extra);
        let list = run(&[(1, &q)], users);
        let a = &list.entities[0].candidates[0].ask;
        (a.route, a.how.clone())
    }

    #[test]
    fn says_how_to_ask() {
        assert_eq!(route(&[("LOTW_QSL_SENT", "N")], &[]).0, Route::Upload);
        assert_eq!(route(&[], &[]).0, Route::Unknown);
        assert_eq!(route(&[("QSL_SENT", "Y")], &[]).0, Route::Asked);
        assert_eq!(route(&[("QSL_SENT", "Q")], &[]), (Route::Asked, "Send the queued card".into()));
        assert_eq!(route(&[("APP_QRZERO_OQRS", "Y")], &[]).0, Route::Asked);
        assert_eq!(route(&[("QSL_VIA", "LoTW, Club Log OQRS")], &[]).0, Route::Oqrs);
        assert_eq!(route(&[("QSL_VIA", "via K1ABC")], &[]).1, "Card via K1ABC");
        assert_eq!(route(&[("QSL_VIA", "K1ABC")], &[]).1, "Card via K1ABC");
        assert_eq!(route(&[("QSL_VIA", "Direct only, no bureau")], &[]).1, "Card direct");
        assert_eq!(route(&[("QSL_VIA", "Direct only. No via bureau")], &[]).1, "Card direct");
        assert_eq!(route(&[("QSL_VIA", "no QSL")], &[]).0, Route::NoQsl);
        assert_eq!(route(&[("QSL_VIA", "LOTW")], &[]).0, Route::Wait);
        assert_eq!(route(&[("APP_QRZERO_CLUBLOG_RCVD", "Y")], &[]).0, Route::MaybeOqrs);
        assert_eq!(route(&[], &[("A1A", "2024-01-01")]).0, Route::Wait);
        assert_eq!(route(&[], &[("A1A", "2025-01-01")]).0, Route::Check);
        assert_eq!(route(&[("QSL_VIA", "via K1ABC")], &[("A1A", "2025-01-01")]).1, "Check details, or card via K1ABC");
    }

    #[test]
    fn reads_the_lotw_user_list() {
        let wanted = HashSet::from(["1A0C".to_string(), "N0NE".to_string()]);
        let users = lotw_users("1A0C,2016-04-23,20:15:52\nK1ABC,2024-01-01,00:00:00\n", &wanted);
        assert_eq!(users.len(), 1);
        assert_eq!(users["1A0C"], "2016-04-23");
    }
}
