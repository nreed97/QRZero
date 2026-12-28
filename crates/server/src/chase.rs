//! The confirmation chase list, and ARRL's LoTW user list it reads (downloaded only when the
//! user asks for it, never on a timer).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;

use qrzero_core::chase::{lotw_users, ChaseList, ChaseTally};

use crate::{cached_count, cty_facts, dbr, ApiError, ApiResult, Shared};

pub const LOTW_USERS_URL: &str = "https://lotw.arrl.org/lotw-user-activity.csv";
const FILE: &str = "lotw-user-activity.csv";
/// The list is a few megabytes; anything far bigger isn't it.
const MAX_BYTES: usize = 40 * 1024 * 1024;

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE)
}

/// The day the list was downloaded, if it has been.
fn file_date(path: &Path) -> Option<String> {
    let t = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    Some(chrono::DateTime::<chrono::Utc>::from(t).format("%Y-%m-%d").to_string())
}

#[derive(Deserialize)]
pub(crate) struct ChaseQuery {
    /// Comma-separated station callsigns; empty means all.
    #[serde(default)]
    calls: String,
}

pub(crate) async fn list(State(s): State<Shared>, UrlPath(id): UrlPath<i64>, Query(q): Query<ChaseQuery>) -> ApiResult<ChaseList> {
    let cty = s.hub.cty();
    let mut names = BTreeMap::new();
    for e in cty.iter().flat_map(|c| c.entities()) {
        if let Some(d) = e.dxcc {
            names.entry(d).or_insert_with(|| e.name.clone());
        }
    }
    let calls: Vec<String> = q.calls.split(',').map(|c| c.trim().to_ascii_uppercase()).filter(|c| !c.is_empty()).collect();
    let path = file(&s.data_dir);
    let users_date = file_date(&path);
    let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let key = format!("{id}|chase|{}|{stamp:?}|{}", calls.join(","), cty.as_ref().map_or(0, |c| c.len()));
    let cache = s.award_cache.clone();
    let list = dbr(&s, move |st| {
        cached_count(&cache, st, key, || {
            let mut tally = ChaseTally::default();
            st.for_each_award_qso(id, &calls, |c| cty_facts(cty.as_deref(), c), |qso| tally.add(qso))?;
            let gaps = tally.gaps(&st.asked_qso_ids(id)?);
            let fields = st.fields_of(&gaps.ids())?;
            let wanted: HashSet<String> = fields.values().filter_map(|f| f.get("CALL")).map(|c| c.trim().to_ascii_uppercase()).collect();
            let users = users_date.as_ref().and_then(|_| std::fs::read_to_string(&path).ok()).map(|csv| lotw_users(&csv, &wanted));
            let mut list = gaps.finish(&fields, &names, &users.unwrap_or_default());
            list.lotw_users_date = users_date;
            Ok(list)
        })
    })
    .await?;
    Ok(Json(list.as_ref().clone()))
}

/// Downloads ARRL's LoTW user list into the data folder.
pub(crate) async fn fetch_lotw_users(State(s): State<Shared>) -> ApiResult<()> {
    let fail = |m: String| ApiError(StatusCode::BAD_GATEWAY, format!("Couldn't get the LoTW user list: {m}"));
    let http = reqwest::Client::builder()
        .user_agent(concat!("QRZero/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| fail(e.to_string()))?;
    let res = http.get(s.qsl.lotw_users_url()).send().await.and_then(|r| r.error_for_status());
    let mut res = res.map_err(|e| fail(e.without_url().to_string()))?;
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| fail(e.without_url().to_string()))? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BYTES {
            return Err(fail("the file is far too large".into()));
        }
    }
    // "CALL,YYYY-MM-DD,HH:MM:SS": anything else (an error page) must not replace a good list.
    let first = body.split(|b| *b == b'\n').next().unwrap_or_default();
    let looks_right = String::from_utf8_lossy(first).split(',').nth(1).is_some_and(|d| d.len() == 10 && d.as_bytes()[4] == b'-');
    if !looks_right {
        return Err(fail("the answer wasn't the list".into()));
    }
    let path = file(&s.data_dir);
    let part = path.with_extension("part");
    let write = async {
        tokio::fs::write(&part, &body).await?;
        tokio::fs::rename(&part, &path).await
    };
    write.await.map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(()))
}
