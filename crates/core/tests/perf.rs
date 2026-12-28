//! Large-log speed check. Run with:
//! `cargo test --release -p qrzero-core --test perf -- --ignored --nocapture`

use std::time::Instant;

use qrzero_core::model::*;
use qrzero_core::store::Sort;
use qrzero_core::Store;

const QSOS: usize = 200_000;

fn synthetic_adif(n: usize) -> String {
    let bands = [("160m", "1.830"), ("80m", "3.530"), ("40m", "7.030"), ("20m", "14.030"), ("15m", "21.030"), ("10m", "28.030")];
    let modes = ["CW", "SSB", "FT8", "RTTY"];
    let mut out = String::from("synthetic<EOH>\n");
    for i in 0..n {
        let call = format!("K{}{}{}", i % 10, (b'A' + (i / 10 % 26) as u8) as char, i / 260);
        let (band, freq) = bands[i % bands.len()];
        let mode = modes[i % modes.len()];
        let day = 1 + (i / 1440) % 28;
        let month = 1 + (i / (1440 * 28)) % 12;
        let year = 2000 + i / (1440 * 28 * 12);
        let date = format!("{year}{month:02}{day:02}");
        let time = format!("{:02}{:02}", (i / 60) % 24, i % 60);
        for (k, v) in [("CALL", call.as_str()), ("QSO_DATE", &date), ("TIME_ON", &time), ("BAND", band), ("FREQ", freq), ("MODE", mode), ("RST_SENT", "599"), ("RST_RCVD", "599"), ("NAME", "Operator Name"), ("COMMENT", "synthetic test QSO"), ("STATION_CALLSIGN", "N0CALL"), ("STATE", ["OH", "MI", "CT", "TX", "CA"][i % 5])] {
            out.push_str(&format!("<{k}:{}>{v} ", v.len()));
        }
        out.push_str("<EOR>\n");
    }
    out
}

#[test]
#[ignore]
fn large_log_speed() {
    let dir = tempfile::tempdir().unwrap();
    let path = std::env::var("QRZERO_PERF_DB").map(Into::into).unwrap_or_else(|_| dir.path().join("perf.db"));
    let _ = std::fs::remove_file(&path);
    let mut st = Store::open(&path).unwrap();
    let log = st.create_log("Perf").unwrap().id;
    let adi = synthetic_adif(QSOS);

    let t = Instant::now();
    let r = st.import_adif(log, adi.as_bytes(), &ImportOptions { skip_duplicates: true, ..Default::default() }).unwrap();
    println!("import {} QSOs ({} MB): {:?}", r.imported, adi.len() / 1_000_000, t.elapsed());
    assert_eq!(r.imported, QSOS);

    let timed = |label: &str, f: &dyn Fn() -> i64| {
        let t = Instant::now();
        let n = f();
        let e = t.elapsed();
        println!("{label}: {n} rows in {e:?}");
        e
    };
    timed("first query after import", &|| st.search(log, &QsoFilter::default(), Sort::Newest, 0, 200).unwrap().0);
    let page = timed("newest page of 200", &|| st.search(log, &QsoFilter::default(), Sort::Newest, 0, 200).unwrap().0);
    let call = timed("call prefix K5Q", &|| st.search(log, &QsoFilter { call: Some("K5Q".into()), ..Default::default() }, Sort::Newest, 0, 200).unwrap().0);
    let exact = timed("exact call K5Q100 with portable forms", &|| st.search(log, &QsoFilter { exact_call: Some("K5Q100".into()), ..Default::default() }, Sort::Newest, 0, 10_000).unwrap().0);
    let exact_pfx = timed("exact call EA8/K5Q100", &|| st.search(log, &QsoFilter { exact_call: Some("EA8/K5Q100".into()), ..Default::default() }, Sort::Newest, 0, 10_000).unwrap().0);
    let band = timed("20m CW", &|| st.search(log, &QsoFilter { bands: vec!["20m".into()], modes: vec!["CW".into()], ..Default::default() }, Sort::Newest, 0, 200).unwrap().0);
    let band_only = timed("all 20m", &|| st.search(log, &QsoFilter { bands: vec!["20m".into()], ..Default::default() }, Sort::Newest, 0, 200).unwrap().0);
    let by_call = timed("sort by call, page from the middle", &|| st.search(log, &QsoFilter::default(), Sort::Call, (QSOS / 2) as i64, 200).unwrap().0);
    let by_state = timed("field filter STATE=OH", &|| st.search(log, &QsoFilter { fields: [("STATE".to_string(), "OH".to_string())].into(), ..Default::default() }, Sort::Newest, 0, 200).unwrap().0);
    let wb = timed("worked before", &|| st.worked_before(log, "K5Q100", Some(291)).unwrap().call_count);
    let calls = vec!["N0CALL".to_string()];
    let pending = timed("QSOs waiting for QRZ", &|| st.count_pending(log, "QRZCOM_QSO_UPLOAD_STATUS", &calls, None, 0).unwrap());
    let batch = timed("next QRZ upload batch", &|| st.pending_uploads(log, "QRZCOM_QSO_UPLOAD_STATUS", &calls, None, 0, 50).unwrap().len() as i64);
    // A month, as the DXpedition scorecards read it, and the whole log (an entry with no dates).
    let slot_qsos = |since: Option<i64>, until: Option<i64>| {
        let mut n = 0;
        st.for_each_slot_qso(log, since, until, |_, _, _, _| n += 1).unwrap();
        n
    };
    let (first, last) = st.qso_time_range(log, &[]).unwrap().unwrap();
    let month = timed("scorecard QSOs, one month", &|| slot_qsos(Some(last - 30 * 86_400), Some(last + 1)));
    let all = timed("scorecard QSOs, whole log", &|| slot_qsos(None, None));
    assert!(first < last && month.as_millis() < 100 && all.as_millis() < 500, "scorecards too slow: {month:?}, {all:?}");
    let t = Instant::now();
    let mut tally = qrzero_core::awards::Tally::new(qrzero_core::awards::Award::Dxcc, Default::default(), Default::default());
    st.for_each_award_qso(log, &[], |c| qrzero_core::awards::CtyFacts { dxcc: Some(c.len() as u32), ..Default::default() }, |q| tally.add(q)).unwrap();
    let rows = tally.finish(false).rows.len();
    let award = t.elapsed();
    println!("DXCC award table ({rows} rows): {award:?}");
    assert!(award.as_millis() < 1000, "the awards tab should open quickly");
    // The chase list, with every QSO unconfirmed: the worst case for picking candidates.
    let t = Instant::now();
    let mut chase = qrzero_core::chase::ChaseTally::default();
    st.for_each_award_qso(log, &[], |c| qrzero_core::awards::CtyFacts { dxcc: Some((c.len() + c.as_bytes()[1] as usize * 3) as u32), ..Default::default() }, |q| chase.add(q)).unwrap();
    let gaps = chase.gaps(&st.asked_qso_ids(log).unwrap());
    let fields = st.fields_of(&gaps.ids()).unwrap();
    let list = gaps.finish(&fields, &Default::default(), &Default::default());
    let took = t.elapsed();
    println!("chase list ({} entities, {} QSOs read): {took:?}", list.entities.len(), fields.len());
    assert!(took.as_millis() < 1500, "the chase list should open quickly: {took:?}");
    let t = Instant::now();
    let filter = qrzero_core::stats::StatsFilter::default();
    let mut stats = qrzero_core::stats::StatsTally::new(Default::default(), &filter);
    st.for_each_stats_qso(log, &[], &filter, |c| Some(c.len() as u32), |q| stats.add(q)).unwrap();
    let stats = stats.finish("");
    let took = t.elapsed();
    println!("statistics over {} QSOs ({} entities): {took:?}", stats.total_qsos, stats.entities_worked);
    assert!(took.as_millis() < 1000, "the statistics window should open quickly");
    let t = Instant::now();
    let places = [(291, "A", 40.0, -100.0), (6, "B", 36.0, 138.0)].into_iter().map(|(d, n, lat, lon)| (d, qrzero_core::besttime::Place { name: n.into(), lat, lon })).collect();
    let mut best = qrzero_core::besttime::BestTally::new(6, places, "EN26", None).unwrap();
    st.for_each_best_time_qso(log, None, &[], |c| Some(c.len() as u32), |q| best.add(q)).unwrap();
    let best = best.finish();
    let took = t.elapsed();
    println!("best time to try ({} QSOs counted): {took:?}", best.qsos);
    assert!(took.as_millis() < 1000, "the best-time window should open quickly");
    let t = Instant::now();
    let idx = st.worked_index(log, |c| Some(c.len() as u32)).unwrap();
    println!("worked index of {} calls: {:?}", idx.len(), t.elapsed());
    assert!(t.elapsed().as_millis() < 2000, "worked index is built in the background, but shouldn't take long");
    let t = Instant::now();
    let (_, mut awards) = st.award_index(log, |c| qrzero_core::awards::CtyFacts { dxcc: Some(c.len() as u32), ..Default::default() }).unwrap();
    println!("award index of {} QSOs: {:?}", awards.len(), t.elapsed());
    assert!(t.elapsed().as_millis() < 1000, "the award index is recounted after edits, so it must stay quick");
    let t = Instant::now();
    let probe = qrzero_core::awards::AwardQso {
        call: "W8XYZ".into(),
        band: Some("20m".into()),
        mode: Some("CW".into()),
        dxcc: Some(5),
        state: Some("OH".into()),
        cq_zone: Some(4),
        ..Default::default()
    };
    let mut hints = 0;
    for _ in 0..1000 {
        hints += awards.hints(&probe, Default::default()).len();
        awards.add(&probe);
    }
    let per = t.elapsed() / 1000;
    println!("award hints plus one QSO added ({hints} hints over 1000 rounds): {per:?} each");
    assert!(per.as_millis() < 5, "award hints run on every call entered: {per:?}");
    let t = Instant::now();
    let mut bytes = 0;
    let n = st.export_adif_chunks(log, &QsoFilter::default(), ExportProfile::Full, "perf", &mut |c| { bytes += c.len(); true }).unwrap();
    println!("export {n} QSOs ({} MB, streamed): {:?}", bytes / 1_000_000, t.elapsed());

    for i in 0..5_000 {
        st.set_note(log, &format!("K{}{}{}", i % 10, (b'A' + (i / 10 % 26) as u8) as char, i / 260), "a station note\nsecond line").unwrap();
    }
    timed("first note query", &|| st.list_notes(log, "", 0, 1).unwrap().0);
    let note = timed("station note for EA8/K5Q1/P", &|| st.get_note(log, "EA8/K5Q1/P").unwrap().map_or(0, |_| 1));
    let notes = timed("notes list, newest 200", &|| st.list_notes(log, "", 0, 200).unwrap().0);
    let notes_q = timed("notes matching 5Q", &|| st.list_notes(log, "5Q", 0, 200).unwrap().0);
    for e in [note, notes, notes_q] {
        assert!(e.as_millis() < 100, "notes query too slow: {e:?}");
    }
    for e in [by_call, by_state] {
        assert!(e.as_millis() < 500, "sort or field filter too slow: {e:?}");
    }
    for e in [page, call, exact, exact_pfx, band, band_only, wb, pending, batch] {
        assert!(e.as_millis() < 100, "interactive query too slow: {e:?}");
    }
}
