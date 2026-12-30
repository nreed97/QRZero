//! QRZero's local HTTP API and embedded web UI.
//!
//! The desktop app starts this server on 127.0.0.1 and points its window at
//! it; it can also run on its own (`qrzero-server`) and be used from a
//! browser. Every /api request must carry the session token.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use qrzero_core::adif::Fields;
use qrzero_core::awards::{Award, AwardHint, AwardQso, AwardTable, Counts, CtyFacts, Tally};
use qrzero_core::model::*;
use qrzero_core::hamqth::{HamqthClient, DEFAULT_ENDPOINT as HAMQTH_ENDPOINT};
use qrzero_core::qrz::{QrzClient, DEFAULT_ENDPOINT};
use qrzero_core::store::Sort;
use qrzero_core::{secrets, Error, Store};
use serde::{Deserialize, Serialize};
use serde_json::json;

mod backups;
mod chase;
mod clock;
mod label;
mod cluster;
mod notify;
mod openings;
mod propagation;
mod qsl;
mod startup;
mod station;
mod udp_out;
mod contests;
mod updates;
mod dxped;
mod mostwanted;
mod pota;
mod psk;
mod watch;

pub use qsl::Endpoints as QslEndpoints;
use cluster::{Cluster, ClusterConfig};
use qsl::{Qsl, QslConfig, SecretsUpdate};
use station::{cty_facts, Active, Hub, Integrations};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(rust_embed::Embed)]
#[folder = "../../ui/dist"]
struct UiAssets;

pub struct Config {
    pub data_dir: PathBuf,
    pub addr: SocketAddr,
    /// Session token; a random one is generated when None.
    pub token: Option<String>,
    /// QRZ XML endpoint (overridable for tests).
    pub qrz_endpoint: String,
    /// HamQTH XML endpoint (overridable for tests).
    pub hamqth_endpoint: String,
    /// Credential store namespace for saved passwords.
    pub secret_service: String,
    /// Download the country file when it's missing or old.
    pub update_cty: bool,
    /// QRZ Logbook and Club Log endpoints (overridable for tests).
    /// QSL service URLs (tests point these at local stand-ins).
    pub qsl_endpoints: QslEndpoints,
    /// N0NBH's solar data feed (tests point this at a stand-in).
    pub propagation_url: String,
    /// NG3K's DXpedition calendar (tests point this at a stand-in).
    pub dxped_url: String,
    /// WA7BNM's contest calendar feed (tests point this at a stand-in).
    pub contests_url: String,
    /// Club Log's Most Wanted list (tests point this at a stand-in).
    pub mostwanted_url: String,
    /// The POTA activator spot list (tests point this at a stand-in).
    pub pota_url: String,
    /// GitHub releases list for the update check (tests point this at a stand-in).
    pub updates_url: String,
    /// Start the programs listed under Settings, Startup programs.
    pub launch_apps: bool,
}

impl Config {
    pub fn local(data_dir: PathBuf) -> Self {
        Config {
            data_dir,
            addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            token: None,
            qrz_endpoint: DEFAULT_ENDPOINT.to_string(),
            hamqth_endpoint: HAMQTH_ENDPOINT.to_string(),
            secret_service: "QRZero".to_string(),
            update_cty: true,
            qsl_endpoints: QslEndpoints::default(),
            propagation_url: propagation::DEFAULT_URL.to_string(),
            dxped_url: dxped::DEFAULT_URL.to_string(),
            contests_url: contests::DEFAULT_URL.to_string(),
            mostwanted_url: mostwanted::DEFAULT_URL.to_string(),
            pota_url: pota::DEFAULT_URL.to_string(),
            updates_url: updates::DEFAULT_URL.to_string(),
            launch_apps: true,
        }
    }
}

pub struct Running {
    pub addr: SocketAddr,
    pub token: String,
    pub handle: tokio::task::JoinHandle<()>,
}

impl Running {
    /// URL that opens the UI already signed in.
    pub fn url(&self) -> String {
        format!("http://{}/?token={}", self.addr, self.token)
    }
}

struct AppState {
    store: Arc<Mutex<Store>>,
    qrz: tokio::sync::Mutex<Option<QrzClient>>,
    qrz_endpoint: String,
    hamqth: tokio::sync::Mutex<Option<HamqthClient>>,
    hamqth_endpoint: String,
    secret_service: String,
    token: String,
    data_dir: PathBuf,
    hub: Arc<Hub>,
    cluster: Arc<Cluster>,
    psk: Arc<psk::Psk>,
    openings: Arc<openings::Openings>,
    qsl: Arc<Qsl>,
    propagation: Arc<propagation::Propagation>,
    startup: Arc<startup::Startup>,
    /// Award tables, statistics and club awards by request, with the QSO version they were counted at.
    award_cache: AwardCache,
    /// What happened to a restore staged before this start.
    last_restore: Option<backups::RestoreResult>,
}

type AwardCache = Arc<Mutex<std::collections::HashMap<String, (i64, Arc<dyn std::any::Any + Send + Sync>)>>>;

/// Returns the result cached under `key` if no QSO has changed since, else counts it with
/// `compute` and keeps it (dropping results from older versions).
fn cached_count<T: Send + Sync + 'static>(cache: &AwardCache, st: &Store, key: String, compute: impl FnOnce() -> qrzero_core::Result<T>) -> qrzero_core::Result<Arc<T>> {
    let version = st.qso_version()?;
    if let Some(t) = cache.lock().unwrap_or_else(|p| p.into_inner()).get(&key).filter(|(v, _)| *v == version).and_then(|(_, t)| t.clone().downcast::<T>().ok()) {
        return Ok(t);
    }
    let table = Arc::new(compute()?);
    let mut c = cache.lock().unwrap_or_else(|p| p.into_inner());
    c.retain(|_, (v, _)| *v == version);
    c.insert(key, (version, table.clone()));
    Ok(table)
}

type Shared = Arc<AppState>;

/// Default data folder: %APPDATA%\QRZero on Windows, the platform equivalent elsewhere.
/// Where backups of the log in `data_dir` are kept (the default or the user's choice).
pub fn backup_dir(data_dir: &std::path::Path) -> PathBuf {
    qrzero_core::backup::backup_dir(data_dir)
}

pub fn default_data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("QRZero")
}

/// Opens the database (creating a first log if there is none) and starts serving.
pub async fn start(cfg: Config) -> anyhow::Result<Running> {
    std::fs::create_dir_all(&cfg.data_dir)?;
    let (store, last_restore) = backups::open_store(&cfg.data_dir)?;
    if store.list_logs()?.is_empty() {
        store.create_log("My log")?;
    }
    let backup_settings = backups::load_settings(&store)?;
    let dir = cfg.data_dir.clone();
    tokio::task::spawn_blocking(move || backups::auto_backup(&dir, backup_settings));
    let token = cfg.token.unwrap_or_else(random_token);
    let store = Arc::new(Mutex::new(store));
    let hub = Hub::new(store.clone(), cfg.data_dir.clone());
    hub.start(cfg.update_cty);
    hub.dxped.set_url(cfg.dxped_url);
    hub.contests.set_url(cfg.contests_url);
    hub.mostwanted.set_url(cfg.mostwanted_url);
    hub.pota.set_url(cfg.pota_url);
    hub.updates.set_url(cfg.updates_url);
    if cfg.update_cty {
        updates::spawn(&hub);
        // Keeps the DXpedition calendar fresh in the background (weak, so it never holds the database open).
        let weak = Arc::downgrade(&hub);
        tokio::spawn(async move {
            loop {
                let Some(hub) = weak.upgrade() else { break };
                let wait = dxped::refresh(&hub, false).await.min(contests::refresh(&hub, false).await).min(mostwanted::refresh(&hub).await);
                drop(hub);
                tokio::time::sleep(wait).await;
            }
        });
    }
    let cluster = Cluster::new(&hub);
    let psk = psk::Psk::new(&hub);
    let openings = openings::Openings::new(&hub);
    hub.notify.set_token(secrets::get(&store.lock().unwrap_or_else(|p| p.into_inner()), &cfg.secret_service, notify::TOKEN_SECRET).ok().flatten());
    let qsl = Qsl::new(store.clone(), hub.clone(), cfg.secret_service.clone(), cfg.data_dir.clone(), cfg.qsl_endpoints);
    qsl.start();
    let startup = startup::Startup::new();
    if cfg.launch_apps {
        startup.launch_all(saved_startup_apps(&hub));
    }
    if let Ok(Some(raw)) = store.lock().unwrap_or_else(|p| p.into_inner()).get_setting("pref.modes") {
        apply_mode_list(&raw);
    }
    let state = Arc::new(AppState {
        store,
        hub,
        startup,
        cluster,
        psk,
        openings,
        qsl,
        propagation: propagation::Propagation::new(cfg.propagation_url),
        qrz: tokio::sync::Mutex::new(None),
        qrz_endpoint: cfg.qrz_endpoint,
        hamqth: tokio::sync::Mutex::new(None),
        hamqth_endpoint: cfg.hamqth_endpoint,
        secret_service: cfg.secret_service,
        token: token.clone(),
        data_dir: cfg.data_dir,
        award_cache: AwardCache::default(),
        last_restore,
    });
    // QSOs logged by WSJT-X, JTDX or N1MM are looked up on QRZ in the background.
    let (lookup_tx, mut lookup_rx) = tokio::sync::mpsc::unbounded_channel::<(i64, i64, String)>();
    state.hub.set_auto_lookup(lookup_tx);
    // Weak, so this task doesn't keep the database open after the server stops (Windows can't then replace the file on restore).
    let weak = Arc::downgrade(&state);
    tokio::spawn(async move {
        while let Some((log_id, id, call)) = lookup_rx.recv().await {
            let Some(s2) = weak.upgrade() else { break };
            match lookup_into_qso(&s2, id, &call).await {
                Ok(filled) if !filled.is_empty() => {
                    s2.hub.emit(json!({"type": "qso_logged", "log_id": log_id, "call": "", "source": "QRZ", "added": false}));
                }
                Ok(_) => {}
                Err(e) => tracing::info!("QRZ lookup for auto-logged {call}: {e}"),
            }
        }
    });
    let listener = tokio::net::TcpListener::bind(cfg.addr).await?;
    let addr = listener.local_addr()?;
    let app = router(state, cfg.addr.ip().is_loopback());
    let handle = tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("server stopped: {e}");
        }
    });
    Ok(Running { addr, token, handle })
}

fn random_token() -> String {
    use rand::Rng;
    let bytes: [u8; 24] = rand::rng().random();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn router(state: Shared, loopback_only: bool) -> Router {
    let api = Router::new()
        .route("/info", get(info))
        .route("/logs", get(list_logs).post(create_log))
        .route("/logs/{id}", put(rename_log).delete(delete_log))
        .route("/logs/{id}/callsigns", get(list_callsigns).post(add_callsign))
        .route("/callsigns/{id}", axum::routing::delete(delete_callsign))
        .route("/callsigns/{id}/default", post(default_callsign))
        .route("/callsigns/{id}/archive", post(archive_callsign))
        .route("/logs/{id}/locations", get(list_locations).post(create_location))
        .route("/locations/{id}", put(update_location).delete(delete_location))
        .route("/locations/{id}/default", post(default_location))
        .route("/logs/{id}/qsos", post(insert_qso))
        .route("/logs/{id}/qsos/search", post(search_qsos))
        .route("/logs/{id}/qsos/search-ids", post(search_qso_ids))
        .route("/qsos/{id}", get(get_qso).put(update_qso))
        .route("/qsos/delete", post(delete_qsos))
        .route("/qsos/mark", post(mark_qsos))
        .route("/logs/{id}/qsos/bulk", post(bulk_edit_qsos))
        .route("/logs/{id}/qsos/move", post(move_qsos))
        .route("/label/printers", get(label_printers))
        .route("/label/print", post(label_print))
        .route("/qsos/lookup", post(lookup_qsos))
        .route("/qsos/send", post(send_qsos))
        .route("/logs/{id}/paper-queue", get(paper_queue))
        .route("/logs/{id}/awards/{award}", get(award))
        .route("/logs/{id}/club-awards", get(club_awards))
        .route("/logs/{id}/chase", get(chase::list))
        .route("/chase/lotw-users", post(chase::fetch_lotw_users))
        .route("/logs/{id}/marathon", get(marathon))
        .route("/logs/{id}/stats", get(log_stats))
        .route("/logs/{id}/best-time", get(best_time))
        .route("/logs/{id}/cwt-extra", put(put_cwt_extra))
        .route("/logs/{id}/lookup/{call}", get(lookup))
        .route("/logs/{id}/award-hints", get(award_hints))
        .route("/logs/{id}/replies", get(list_replies).post(add_reply))
        .route("/logs/{id}/replies/{call}", axum::routing::put(put_reply).delete(delete_reply))
        .route("/logs/{id}/dxcc-slots", get(dxcc_slots))
        .route("/logs/{id}/notes", get(list_notes))
        .route("/logs/{id}/notes/{call}", get(get_note).put(put_note).delete(delete_note))
        .route(
            "/logs/{id}/import",
            post(import).layer(DefaultBodyLimit::max(512 * 1024 * 1024)),
        )
        .route("/logs/{id}/export", post(export))
        .route("/logs/{id}/export-file", post(export_file))
        .route("/fs/dirs", get(fs_dirs))
        .route("/logs/{id}/equipment", get(list_equipment))
        .route("/locations/{id}/equipment", post(create_equipment))
        .route("/equipment/{id}", put(update_equipment).delete(delete_equipment))
        .route("/equipment/{id}/move", post(move_equipment))
        .route("/prefs/{key}", get(get_pref).put(put_pref))
        .route("/settings", get(get_settings).put(put_settings))
        .route("/settings/qrz/test", post(test_qrz))
        .route("/settings/hamqth/test", post(test_hamqth))
        .route("/events", get(events))
        .route("/station/active", post(set_active))
        .route("/radios/tune", post(tune))
        .route("/integrations", get(get_integrations).put(put_integrations))
        .route("/udp-connections", get(udp_get).put(udp_put))
        .route("/udp-connections/test", post(udp_test))
        .route("/startup-apps", get(startup_get).put(startup_put))
        .route("/startup-apps/launch", post(startup_launch))
        .route("/ftx", get(ftx))
        .route("/ftx/reply", post(ftx_reply))
        .route("/ftx/halt", post(ftx_halt))
        .route("/ftx/free-text", post(ftx_free_text))
        .route("/ftx/configure", post(ftx_configure))
        .route("/ftx/replay", post(ftx_replay))
        .route("/ftx/clear", post(ftx_clear))
        .route("/ftx/switch-configuration", post(ftx_switch_configuration))
        .route("/rotator", post(rotate))
        .route("/rotator/stop", post(rotator_stop))
        .route("/cty", get(cty_status).post(cty_install))
        .route("/cty/update", post(cty_update))
        .route("/cty/entities", get(cty_entities))
        .route("/watch", get(watch_get).put(watch_put))
        .route("/watch/hits", get(watch_hits))
        .route("/dxpeditions", get(dxped_get).put(dxped_put))
        .route("/dxpeditions/refresh", post(dxped_refresh))
        .route("/pota", get(pota_get))
        .route("/psk", get(psk_get).put(psk_put))
        .route("/openings", get(openings_get).put(openings_put))
        .route("/mostwanted", get(mostwanted_get))
        .route("/mostwanted/refresh", post(mostwanted_refresh))
        .route("/updates", get(updates_get).put(updates_put))
        .route("/contests", get(contests_get))
        .route("/contests/refresh", post(contests_refresh))
        .route("/cluster", get(cluster_get).put(cluster_put))
        .route("/award-goals", get(goals_get).put(goals_put))
        .route("/alerts", get(alerts_get).put(alerts_put))
        .route("/alerts/test", post(alerts_test))
        .route("/cluster/mine", get(cluster_mine))
        .route("/cluster/connect", post(cluster_connect))
        .route("/cluster/send", post(cluster_send))
        .route("/cluster/spot", post(cluster_spot))
        .route("/qsl", get(qsl_get).put(qsl_put))
        .route("/propagation", get(propagation_get))
        .route("/qsl/qrz/test", post(qsl_test_qrz))
        .route("/qsl/upload/{service}", post(qsl_upload))
        .route("/qsl/upload/{service}/qsos", post(qsl_upload_qsos))
        .route("/qsl/clublog/lotw-confirmed", post(qsl_clublog_lotw_confirmed))
        .route("/qsl/targets", get(qsl_targets))
        .route("/qsl/queue/{service}", get(qsl_queue))
        .route("/qsl/queue/{service}/upload", post(qsl_queue_upload))
        .route("/qsl/queue/{service}/remove", post(qsl_queue_remove))
        .route("/qsl/download/{service}", post(qsl_download))
        .merge(backups::routes())
        .layer(middleware::from_fn_with_state(state.clone(), require_token))
        .with_state(state);
    let mut app = Router::new().nest("/api", api).fallback(static_file).layer(middleware::from_fn(security_headers));
    if loopback_only {
        app = app.layer(middleware::from_fn(require_local_host));
    }
    app
}

/// The UI loads only its own files and talks only to this server (every outside service is called by the server, not the page), so a
/// script injected into the page can't run or send anything elsewhere. Inline styles stay allowed because the UI sets style attributes.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// Headers that keep the UI from being framed, sniffed or leaking its address (the first load carries the token in the URL).
async fn security_headers(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let h = resp.headers_mut();
    h.insert("x-content-type-options", "nosniff".parse().unwrap());
    h.insert("x-frame-options", "DENY".parse().unwrap());
    h.insert("content-security-policy", CONTENT_SECURITY_POLICY.parse().unwrap());
    h.insert("referrer-policy", "no-referrer".parse().unwrap());
    resp
}

/// When bound to this computer only, refuse requests that name another host, so a web page can't reach the
/// server through a DNS name it controls that points at 127.0.0.1 (DNS rebinding).
async fn require_local_host(req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    let name = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    };
    if name.eq_ignore_ascii_case("localhost") || name.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
        next.run(req).await
    } else {
        (StatusCode::FORBIDDEN, "QRZero only answers requests for localhost").into_response()
    }
}

async fn require_token(State(s): State<Shared>, req: Request, next: Next) -> Response {
    let ok = req
        .headers()
        .get("x-qrzero-token")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| constant_time_eq(t.as_bytes(), s.token.as_bytes()));
    if ok {
        next.run(req).await
    } else {
        (StatusCode::UNAUTHORIZED, Json(json!({"error": "missing or wrong session token"}))).into_response()
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn static_file(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let (file, path) = match UiAssets::get(path) {
        Some(f) if !path.is_empty() => (f, path),
        _ => match UiAssets::get("index.html") {
            Some(f) => (f, "index.html"),
            None => return StatusCode::NOT_FOUND.into_response(),
        },
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    (
        [(header::CONTENT_TYPE, mime.as_ref().to_string()), (header::CACHE_CONTROL, cache.to_string())],
        Body::from(file.data.into_owned()),
    )
        .into_response()
}

// ---- errors ------------------------------------------------------------

struct ApiError(StatusCode, String);

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        let code = match e {
            Error::NotFound(_) => StatusCode::NOT_FOUND,
            Error::Invalid(_) => StatusCode::BAD_REQUEST,
            Error::Lookup(_) => StatusCode::BAD_GATEWAY,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        ApiError(code, e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

/// Runs a database call off the async threads.
async fn db<T, F>(s: &Shared, f: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(&mut Store) -> qrzero_core::Result<T> + Send + 'static,
{
    let store = s.store.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = store.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut guard)
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(ApiError::from)
}

/// Like `db`, for long whole-log reads: runs on its own connection so it doesn't hold up the main
/// one (see `Hub::with_reader`).
async fn dbr<T, F>(s: &Shared, f: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(&mut Store) -> qrzero_core::Result<T> + Send + 'static,
{
    let hub = s.hub.clone();
    tokio::task::spawn_blocking(move || hub.with_reader(f))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(ApiError::from)
}

// ---- handlers ----------------------------------------------------------

async fn info(State(s): State<Shared>) -> Json<serde_json::Value> {
    Json(json!({ "version": VERSION, "data_dir": s.data_dir.display().to_string() }))
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

async fn list_logs(State(s): State<Shared>) -> ApiResult<Vec<Log>> {
    db(&s, |st| st.list_logs()).await.map(Json)
}

async fn create_log(State(s): State<Shared>, Json(b): Json<NameBody>) -> ApiResult<Log> {
    db(&s, move |st| st.create_log(&b.name)).await.map(Json)
}

async fn rename_log(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<NameBody>) -> ApiResult<()> {
    db(&s, move |st| st.rename_log(id, &b.name)).await.map(Json)
}

async fn delete_log(State(s): State<Shared>, Path(id): Path<i64>) -> ApiResult<()> {
    db(&s, move |st| {
        if st.list_logs()?.len() <= 1 {
            return Err(Error::Invalid("you can't delete the only log".into()));
        }
        st.delete_log(id)
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct CallsignBody {
    callsign: String,
}

async fn list_callsigns(State(s): State<Shared>, Path(id): Path<i64>) -> ApiResult<Vec<StationCallsign>> {
    db(&s, move |st| st.list_callsigns(id)).await.map(Json)
}

async fn add_callsign(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<CallsignBody>) -> ApiResult<StationCallsign> {
    db(&s, move |st| st.add_callsign(id, &b.callsign)).await.map(Json)
}

async fn delete_callsign(State(s): State<Shared>, Path(id): Path<i64>) -> ApiResult<()> {
    db(&s, move |st| st.delete_callsign(id)).await.map(Json)
}

#[derive(Deserialize)]
struct ArchiveBody {
    archived: bool,
}

async fn archive_callsign(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<ArchiveBody>) -> ApiResult<()> {
    db(&s, move |st| st.set_callsign_archived(id, b.archived)).await.map(Json)
}

async fn default_callsign(State(s): State<Shared>, Path(id): Path<i64>) -> ApiResult<()> {
    db(&s, move |st| st.set_default_callsign(id)).await.map(Json)
}

#[derive(Deserialize)]
struct LocationBody {
    name: String,
    #[serde(default)]
    fields: Fields,
}

async fn list_locations(State(s): State<Shared>, Path(_log): Path<i64>) -> ApiResult<Vec<Location>> {
    db(&s, move |st| st.list_locations()).await.map(Json)
}

async fn create_location(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<LocationBody>) -> ApiResult<Location> {
    db(&s, move |st| st.create_location(id, &b.name, &b.fields)).await.map(Json)
}

async fn update_location(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<LocationBody>) -> ApiResult<Location> {
    db(&s, move |st| st.update_location(id, &b.name, &b.fields)).await.map(Json)
}

async fn delete_location(State(s): State<Shared>, Path(id): Path<i64>) -> ApiResult<()> {
    db(&s, move |st| st.delete_location(id)).await.map(Json)
}

async fn default_location(State(s): State<Shared>, Path(id): Path<i64>) -> ApiResult<()> {
    db(&s, move |st| st.set_default_location(id)).await.map(Json)
}

#[derive(Deserialize)]
struct EquipmentBody {
    location_id: Option<i64>,
    kind: String,
    name: String,
    #[serde(default)]
    fields: Fields,
}

async fn list_equipment(State(s): State<Shared>, Path(_log): Path<i64>) -> ApiResult<Vec<Equipment>> {
    db(&s, move |st| st.list_equipment()).await.map(Json)
}

async fn create_equipment(State(s): State<Shared>, Path(loc): Path<i64>, Json(b): Json<EquipmentBody>) -> ApiResult<Equipment> {
    let e = db(&s, move |st| st.create_equipment(loc, &b.kind, &b.name, &b.fields)).await?;
    s.hub.reload_rigs();
    Ok(Json(e))
}

async fn update_equipment(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<EquipmentBody>) -> ApiResult<Equipment> {
    let e = db(&s, move |st| {
        let loc = match b.location_id {
            Some(l) => l,
            None => st.get_equipment(id)?.location_id,
        };
        st.update_equipment(id, loc, &b.kind, &b.name, &b.fields)
    })
    .await?;
    s.hub.reload_rigs();
    Ok(Json(e))
}

async fn delete_equipment(State(s): State<Shared>, Path(id): Path<i64>) -> ApiResult<()> {
    db(&s, move |st| st.delete_equipment(id)).await?;
    s.hub.reload_rigs();
    Ok(Json(()))
}

#[derive(Deserialize)]
struct MoveBody {
    delta: i64,
}

async fn move_equipment(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<MoveBody>) -> ApiResult<()> {
    db(&s, move |st| st.move_equipment(id, b.delta)).await.map(Json)
}

/// UI preferences (entry field layout, grid columns, ...) stored as JSON in
/// the database so they survive reinstalls and follow the log file.
fn pref_key(key: &str) -> Result<String, ApiError> {
    if key.is_empty() || key.len() > 64 || !key.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "bad preference name".into()));
    }
    Ok(format!("pref.{key}"))
}

async fn get_pref(State(s): State<Shared>, Path(key): Path<String>) -> ApiResult<serde_json::Value> {
    let key = pref_key(&key)?;
    let raw = db(&s, move |st| st.get_setting(&key)).await?;
    Ok(Json(raw.and_then(|r| serde_json::from_str(&r).ok()).unwrap_or(serde_json::Value::Null)))
}

/// The user's mode list (preference "modes"): tells the awards which column each mode counts in.
/// Each entry is `{label, mode, submode?, group: "cw" | "phone" | "digital"}`.
fn apply_mode_list(raw: &str) {
    let list: Vec<serde_json::Value> = serde_json::from_str(raw).unwrap_or_default();
    let mut groups: Vec<(String, &'static str)> = Vec::new();
    for e in &list {
        let text = |k: &str| e.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|v| !v.is_empty());
        let group = match e.get("group").and_then(|v| v.as_str()) {
            Some("cw") => "CW",
            Some("phone") => "PHONE",
            Some("digital") => "DIGITAL",
            _ => continue,
        };
        // A QSO's mode is its SUBMODE when it has one, else its MODE.
        let name = text("submode").or_else(|| text("mode")).or_else(|| text("label"));
        for n in [text("label"), name].into_iter().flatten() {
            if !groups.iter().any(|(g, _)| g.eq_ignore_ascii_case(n)) {
                groups.push((n.to_string(), group));
            }
        }
    }
    qrzero_core::awards::set_mode_groups(groups);
}

async fn put_pref(State(s): State<Shared>, Path(key): Path<String>, Json(v): Json<serde_json::Value>) -> ApiResult<()> {
    let key = pref_key(&key)?;
    let modes = (key == "pref.modes").then(|| v.to_string());
    db(&s, move |st| if v.is_null() { st.delete_setting(&key) } else { st.set_setting(&key, &v.to_string()) }).await?;
    if let Some(raw) = modes {
        apply_mode_list(&raw);
        // Counts made with the old groups are stale.
        s.award_cache.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }
    Ok(Json(()))
}

#[derive(Deserialize)]
struct QsoBody {
    location_id: Option<i64>,
    fields: Fields,
}

async fn insert_qso(State(s): State<Shared>, Path(id): Path<i64>, Json(mut b): Json<QsoBody>) -> ApiResult<Qso> {
    s.hub.fill_from_cty(&mut b.fields);
    let qso = db(&s, move |st| st.insert_qso(id, b.location_id, &b.fields)).await?;
    s.hub.note_qso(id, &qso.fields);
    s.hub.send_qso(&qso.fields, qso.id);
    s.hub.emit(json!({"type": "qso_saved", "log_id": id}));
    Ok(Json(qso))
}

async fn get_qso(State(s): State<Shared>, Path(id): Path<i64>) -> ApiResult<Qso> {
    db(&s, move |st| st.get_qso(id)).await.map(Json)
}

async fn update_qso(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<QsoBody>) -> ApiResult<Qso> {
    let qso = db(&s, move |st| st.update_qso(id, b.location_id, &b.fields)).await?;
    s.hub.rebuild_worked();
    s.hub.emit(json!({"type": "qso_saved", "log_id": qso.log_id}));
    Ok(Json(qso))
}

#[derive(Deserialize)]
struct IdsBody {
    ids: Vec<i64>,
}

/// Printers installed on this PC (Windows), for the label printer picker.
async fn label_printers() -> ApiResult<Vec<String>> {
    Ok(Json(tokio::task::spawn_blocking(label::printers).await.unwrap_or_default()))
}

#[derive(Deserialize)]
struct LabelQuery {
    printer: String,
    /// Tape width in mm (29, 38, 50, 54 or 62).
    tape: u8,
    /// Dots across the label.
    width: usize,
    /// Rows (dots along the tape) in each label.
    rows: usize,
}

/// Prints labels straight to a Brother QL printer. The body is the labels' 1-bit rows (MSB first, 1 = black), one
/// label after another, each `rows` rows tall.
async fn label_print(Query(q): Query<LabelQuery>, body: Bytes) -> ApiResult<usize> {
    let bad = |m: &str| ApiError(StatusCode::BAD_REQUEST, m.to_string());
    if q.printer.trim().is_empty() {
        return Err(bad("Pick the label printer first."));
    }
    let page = q.width.div_ceil(8) * q.rows;
    if page == 0 || body.is_empty() || !body.len().is_multiple_of(page) {
        return Err(bad("The label data doesn't match its size."));
    }
    let pages: Vec<&[u8]> = body.chunks(page).collect();
    let data = label::raster(q.tape, q.width, &pages).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    let printer = q.printer;
    tokio::task::spawn_blocking(move || label::send(&printer, &data))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e))?;
    Ok(Json(pages.len()))
}

#[derive(Deserialize)]
struct MarkBody {
    ids: Vec<i64>,
    fields: Fields,
}

/// Sets QSL fields on several QSOs at once (paper QSL queue, sent, received).
async fn mark_qsos(State(s): State<Shared>, Json(b): Json<MarkBody>) -> ApiResult<usize> {
    let n = b.ids.len();
    db(&s, move |st| st.mark_qsos(&b.ids, &b.fields)).await?;
    s.hub.refresh_awards();
    s.hub.emit(json!({"type": "qso_logged", "log_id": null, "call": "", "source": "mark", "added": false}));
    Ok(Json(n))
}

#[derive(Deserialize)]
struct BulkBody {
    filter: QsoFilter,
    #[serde(default)]
    set: Fields,
    #[serde(default)]
    clear: Vec<String>,
    /// Only count the QSOs that would be edited.
    #[serde(default)]
    dry_run: bool,
}

/// Sets or clears optional fields on every QSO matching a filter, all or nothing.
async fn bulk_edit_qsos(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<BulkBody>) -> ApiResult<usize> {
    let dry = b.dry_run;
    let n = db(&s, move |st| st.bulk_edit(id, &b.filter, &b.set, &b.clear, b.dry_run)).await?;
    if !dry && n > 0 {
        s.hub.refresh_awards();
        s.hub.emit(json!({"type": "qso_logged", "log_id": null, "call": "", "source": "bulk", "added": false}));
    }
    Ok(Json(n))
}

#[derive(Deserialize)]
struct MoveQsosBody {
    filter: QsoFilter,
    /// Existing log to move into; when absent, a log named `new_log` is created.
    log_id: Option<i64>,
    new_log: Option<String>,
}

/// Moves the QSOs matching a filter into another log (or a new one), all or nothing.
async fn move_qsos(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<MoveQsosBody>) -> ApiResult<usize> {
    let n = db(&s, move |st| {
        let target = match (b.log_id, b.new_log.as_deref().map(str::trim).filter(|n| !n.is_empty())) {
            (Some(t), _) => t,
            (None, Some(name)) => st.create_log(name)?.id,
            (None, None) => return Err(qrzero_core::Error::Invalid("choose a log".into())),
        };
        st.move_qsos(id, &b.filter, target)
    })
    .await?;
    if n > 0 {
        s.hub.refresh_awards();
        s.hub.emit(json!({"type": "qso_logged", "log_id": null, "call": "", "source": "bulk", "added": false}));
    }
    Ok(Json(n))
}

#[derive(Deserialize)]
struct AwardQuery {
    /// Comma-separated station callsigns; empty means all.
    #[serde(default)]
    calls: String,
    #[serde(default)]
    lotw: bool,
    #[serde(default)]
    paper: bool,
    #[serde(default)]
    eqsl: bool,
    #[serde(default)]
    unworked: bool,
    /// Show QSOs LoTW granted award credit for as verified.
    #[serde(default)]
    verified: bool,
}

async fn award(State(s): State<Shared>, Path((id, award)): Path<(i64, Award)>, Query(q): Query<AwardQuery>) -> ApiResult<AwardTable> {
    let cty = s.hub.cty();
    let mut names = std::collections::BTreeMap::new();
    if let (Award::Dxcc, Some(cty)) = (award, &cty) {
        for e in cty.entities() {
            if let Some(d) = e.dxcc {
                names.entry(d.to_string()).or_insert_with(|| e.name.clone());
            }
        }
    }
    let calls: Vec<String> = q.calls.split(',').map(|c| c.trim().to_ascii_uppercase()).filter(|c| !c.is_empty()).collect();
    let counts = Counts { lotw: q.lotw, paper: q.paper, eqsl: q.eqsl };
    // Counting a big log takes a moment, so keep the last few tables until a QSO changes.
    let key = format!("{id}|{award:?}|{}|{}{}{}{}|{}|{}", calls.join(","), q.lotw, q.paper, q.eqsl, q.verified, q.unworked, cty.as_ref().map_or(0, |c| c.len()));
    let cache = s.award_cache.clone();
    let table = dbr(&s, move |st| {
        cached_count(&cache, st, key, || {
            let mut tally = Tally::new(award, counts, names).with_verified(q.verified);
            let resolve = |c: &str| cty_facts(cty.as_deref(), c);
            st.for_each_award_qso(id, &calls, resolve, |qso| tally.add(qso))?;
            Ok(tally.finish(q.unworked))
        })
    })
    .await?;
    Ok(Json(table.as_ref().clone()))
}

#[derive(Deserialize)]
struct StatsQuery {
    /// Comma-separated station callsigns; empty means all.
    #[serde(default)]
    calls: String,
    /// First and last day counted ("YYYY-MM-DD", UTC, both included); empty means no limit.
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
    /// One band, as stored ("20m"); empty means all.
    #[serde(default)]
    band: String,
    /// "cw", "phone" or "digital"; empty or "mixed" counts every mode.
    #[serde(default)]
    mode: String,
}

/// The statistics plus the choices for the filters (which are not themselves filtered).
#[derive(serde::Serialize)]
struct StatsReply {
    #[serde(flatten)]
    stats: qrzero_core::stats::Stats,
    /// Years with QSOs, newest first.
    years_available: Vec<i32>,
    /// Bands with QSOs, longest wavelength first.
    bands_available: Vec<String>,
}

/// The log's statistics, counted when asked for (nothing runs in the background).
async fn log_stats(State(s): State<Shared>, Path(id): Path<i64>, Query(q): Query<StatsQuery>) -> ApiResult<StatsReply> {
    use qrzero_core::stats::{EntityInfo, StatsFilter, StatsTally};
    let cty = s.hub.cty();
    let calls: Vec<String> = q.calls.split(',').map(|c| c.trim().to_ascii_uppercase()).filter(|c| !c.is_empty()).collect();
    let day = |t: &str, end: bool| {
        let d = chrono::NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok()?;
        Some(d.and_hms_opt(0, 0, 0)?.and_utc().timestamp() + if end { 86_400 } else { 0 })
    };
    let mut filter = StatsFilter {
        from: day(&q.from, false).unwrap_or(i64::MIN),
        to: day(&q.to, true).unwrap_or(i64::MAX),
        band: Some(q.band.trim().to_string()).filter(|b| !b.is_empty()),
        group: match q.mode.to_ascii_lowercase().as_str() {
            "cw" => Some("CW"),
            "phone" => Some("PHONE"),
            "digital" => Some("DIGITAL"),
            _ => None,
        },
    };
    let entities: std::collections::BTreeMap<u32, EntityInfo> = cty
        .as_ref()
        .map(|c| {
            c.entities()
                .iter()
                .filter_map(|e| e.dxcc.map(|d| (d, EntityInfo { name: e.name.clone(), cont: e.cont.clone(), lat: e.lat, lon: e.lon })))
                .collect()
        })
        .unwrap_or_default();
    let label = format!(
        "{} · {} · {}",
        match (q.from.trim(), q.to.trim()) {
            ("", "") => "All dates".to_string(),
            (f, "") => format!("From {f}"),
            ("", t) => format!("Up to {t}"),
            (f, t) if f == t => f.to_string(),
            (f, t) => format!("{f} to {t}"),
        },
        filter.band.clone().unwrap_or_else(|| "all bands".into()),
        match filter.group {
            Some("CW") => "CW",
            Some("PHONE") => "Phone",
            Some(_) => "Digital",
            None => "all modes",
        },
    );
    // The mode groups are the user's own (Settings > Modes), so they are part of the key.
    let key = format!("stats|{id}|{}|{}|{}|{:?}|{}|{}", calls.join(","), filter.from, filter.to, filter.band, filter.group.unwrap_or(""), cty.as_ref().map_or(0, |c| c.len()));
    let cache = s.award_cache.clone();
    let calls2 = calls.clone();
    let (stats, range, bands) = dbr(&s, move |st| {
        let stats = cached_count(&cache, st, key, || {
            let mut tally = StatsTally::new(entities, &filter);
            let band = filter.band.take();
            let filter = StatsFilter { band, ..filter };
            st.for_each_stats_qso(id, &calls2, &filter, |c| cty_facts(cty.as_deref(), c).dxcc, |qso| tally.add(qso))?;
            Ok(tally.finish(&label))
        })?;
        Ok((stats, st.qso_time_range(id, &calls2)?, st.used_bands(id, &calls2)?))
    })
    .await?;
    let year_of = |t: i64| chrono::DateTime::from_timestamp(t, 0).map_or(1970, |d| chrono::Datelike::year(&d));
    let years_available = range.map(|(a, b)| (year_of(a)..=year_of(b)).rev().collect()).unwrap_or_default();
    let mut bands_available = bands;
    let rank = |b: &str| qrzero_core::band::BANDS.iter().position(|x| x.0.eq_ignore_ascii_case(b)).unwrap_or(usize::MAX);
    bands_available.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.cmp(b)));
    Ok(Json(StatsReply { stats: stats.as_ref().clone(), years_available, bands_available }))
}

#[derive(Deserialize)]
struct BestTimeQuery {
    /// The DXCC entity to reach.
    dxcc: u32,
    /// The operator's grid square; empty when the location has none.
    #[serde(default)]
    grid: String,
    /// How far around the country to count, km (0: the country alone); absent for automatic.
    radius: Option<f64>,
    /// "cw", "phone" or "digital"; empty or "mixed" counts every mode.
    #[serde(default)]
    mode: String,
    /// Count only this month (1 to 12) and the ones either side, of any year; absent for all.
    month: Option<u32>,
}

/// On which bands and hours the log has reached a country or its part of the world.
async fn best_time(State(s): State<Shared>, Path(id): Path<i64>, Query(q): Query<BestTimeQuery>) -> ApiResult<qrzero_core::besttime::BestTime> {
    use qrzero_core::besttime::{BestTally, Place};
    let cty = s.hub.cty();
    let mut places = std::collections::BTreeMap::new();
    // The first of each code is the DXCC entity itself; the WAE-only areas share its code.
    for e in cty.iter().flat_map(|c| c.entities()) {
        if let Some(d) = e.dxcc {
            places.entry(d).or_insert_with(|| Place { name: e.name.clone(), lat: e.lat, lon: e.lon });
        }
    }
    let radius = q.radius.filter(|r| r.is_finite() && *r >= 0.0);
    let Some(mut tally) = BestTally::new(q.dxcc, places, &q.grid, radius) else {
        return Err(ApiError(StatusCode::BAD_REQUEST, "that country isn't in the country file (is it loaded?)".into()));
    };
    let group = match q.mode.to_ascii_lowercase().as_str() {
        "cw" => Some("CW"),
        "phone" => Some("PHONE"),
        "digital" => Some("DIGITAL"),
        _ => None,
    };
    let months: Vec<u32> = q.month.filter(|m| (1..=12).contains(m)).map(|m| vec![(m + 10) % 12 + 1, m, m % 12 + 1]).unwrap_or_default();
    let out = dbr(&s, move |st| {
        st.for_each_best_time_qso(id, group, &months, |c| cty_facts(cty.as_deref(), c).dxcc, |qso| tally.add(qso))?;
        Ok(tally.finish())
    })
    .await?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct MarathonQuery {
    /// Comma-separated station callsigns; empty means all.
    #[serde(default)]
    calls: String,
    /// The calendar year; the current one when absent.
    year: Option<i32>,
    /// "cw", "phone" or "digital" to count only that mode group, or "classic" for CW and SSB;
    /// empty or "mixed" counts every mode.
    #[serde(default)]
    mode: String,
}

/// CQ DX Marathon progress for one year: countries and zones worked, counted when asked for.
async fn marathon(State(s): State<Shared>, Path(id): Path<i64>, Query(q): Query<MarathonQuery>) -> ApiResult<qrzero_core::marathon::Marathon> {
    use qrzero_core::marathon;
    let cty = s.hub.cty();
    let calls: Vec<String> = q.calls.split(',').map(|c| c.trim().to_ascii_uppercase()).filter(|c| !c.is_empty()).collect();
    let this_year = chrono::Datelike::year(&chrono::Utc::now());
    let year = q.year.unwrap_or(this_year);
    let group = match q.mode.to_ascii_lowercase().as_str() {
        "cw" => Some("CW"),
        "phone" => Some("PHONE"),
        "digital" => Some("DIGITAL"),
        _ => None,
    };
    let classic = q.mode.eq_ignore_ascii_case("classic");
    let out = dbr(&s, move |st| {
        let year_of = |t: i64| chrono::DateTime::from_timestamp(t, 0).map_or(this_year, |d| chrono::Datelike::year(&d));
        let mut years: Vec<i32> = match st.qso_time_range(id, &calls)? {
            Some((first, last)) => (year_of(first)..=year_of(last).max(this_year)).rev().collect(),
            None => vec![this_year],
        };
        if !years.contains(&year) {
            years.push(year);
            years.sort_unstable_by(|a, b| b.cmp(a));
        }
        let mut tally = marathon::MarathonTally::default();
        let cty = cty.as_deref();
        st.for_each_qso_between(id, &calls, marathon::year_start(year), marathon::year_start(year + 1), |q| {
            let this = q.mode.and_then(qrzero_core::awards::mode_group);
            if !marathon::eligible(q.call, q.band, q.prop_mode) || group.is_some_and(|g| this != Some(g)) || classic && !q.mode.is_some_and(marathon::classic) {
                return;
            }
            tally.add(q.id, q.call, q.time_on, this, marathon::country(cty, q.call, q.dxcc), marathon::zone(cty, q.call, q.cqz));
        })?;
        Ok(tally.finish(year, years))
    })
    .await?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct ClubQuery {
    /// Comma-separated station callsigns; empty means all.
    #[serde(default)]
    calls: String,
    #[serde(default)]
    region: qrzero_core::cwclubs::Region,
    /// Count only QSOs whose CONTEST_ID names a CWops test.
    #[serde(default)]
    cwt_tagged: bool,
}

/// SKCC, CWops, CWT medal, NAQCC and FISTS progress, counted from the CW QSOs with club numbers.
async fn club_awards(State(s): State<Shared>, Path(id): Path<i64>, Query(q): Query<ClubQuery>) -> ApiResult<qrzero_core::cwclubs::ClubAwards> {
    let cty = s.hub.cty();
    let calls: Vec<String> = q.calls.split(',').map(|c| c.trim().to_ascii_uppercase()).filter(|c| !c.is_empty()).collect();
    let opts = qrzero_core::cwclubs::CwtOptions { region: q.region, tagged_only: q.cwt_tagged };
    let cache = s.award_cache.clone();
    let out = dbr(&s, move |st| {
        // The hand-added CWT points live in settings, not in QSOs, so they are part of the key.
        let extra = load_cwt_extra(st, id);
        let key = format!("clubs|{id}|{}|{:?}|{}|{}|{extra:?}", calls.join(","), q.region, q.cwt_tagged, cty.as_ref().map_or(0, |c| c.len()));
        cached_count(&cache, st, key, || {
            let mut tally = qrzero_core::cwclubs::ClubTally::default();
            tally.set_cwt_extra(extra);
            let my_dxcc = |c: &str| cty_facts(cty.as_deref(), c).dxcc;
            st.for_each_club_qso(id, &calls, my_dxcc, |qso| tally.add(qso))?;
            Ok(tally.finish(opts))
        })
    })
    .await?;
    Ok(Json(out.as_ref().clone()))
}

/// CWT points added by hand for a log, by year.
fn load_cwt_extra(st: &Store, log_id: i64) -> std::collections::BTreeMap<i32, usize> {
    st.get_setting(&format!("cwt_extra.{log_id}"))
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

#[derive(Deserialize)]
struct CwtExtraBody {
    year: i32,
    /// Points earned outside this log; 0 removes the year's entry.
    points: usize,
}

/// Sets the CWT points added by hand for one year, and returns them all.
async fn put_cwt_extra(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<CwtExtraBody>) -> ApiResult<std::collections::BTreeMap<i32, usize>> {
    if !(2000..=2100).contains(&b.year) || b.points > 1000 {
        return Err(ApiError(StatusCode::BAD_REQUEST, "year or points out of range".into()));
    }
    let all = db(&s, move |st| {
        let mut all = load_cwt_extra(st, id);
        if b.points == 0 {
            all.remove(&b.year);
        } else {
            all.insert(b.year, b.points);
        }
        st.set_setting(&format!("cwt_extra.{id}"), &serde_json::to_string(&all).unwrap_or_default())?;
        Ok(all)
    })
    .await?;
    Ok(Json(all))
}

#[derive(Deserialize)]
struct HintQuery {
    call: String,
    #[serde(default)]
    band: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    state: String,
    /// CQ zone and DXCC entity; taken from the country file when missing.
    cqz: Option<String>,
    dxcc: Option<String>,
    /// Grid square, IOTA reference and county ("ST,Name") of the station, when known.
    grid: Option<String>,
    iota: Option<String>,
    cnty: Option<String>,
    #[serde(default)]
    lotw: bool,
    #[serde(default)]
    paper: bool,
    #[serde(default)]
    eqsl: bool,
}

/// What a QSO with a station on a band and mode would add to each award.
async fn award_hints(State(s): State<Shared>, Path(log_id): Path<i64>, Query(q): Query<HintQuery>) -> ApiResult<Vec<AwardHint>> {
    let mut fields = Fields::new();
    for (k, v) in [("CALL", &q.call), ("BAND", &q.band), ("MODE", &q.mode), ("STATE", &q.state)] {
        fields.insert(k.into(), v.clone());
    }
    for (k, v) in [("CQZ", &q.cqz), ("DXCC", &q.dxcc), ("GRIDSQUARE", &q.grid), ("IOTA", &q.iota), ("CNTY", &q.cnty)] {
        if let Some(v) = v.as_ref().filter(|v| !v.trim().is_empty()) {
            fields.insert(k.into(), v.clone());
        }
    }
    // The same country-file facts a logged QSO would get.
    s.hub.fill_from_cty(&mut fields);
    let qso = AwardQso::from_fields(&fields, |_| CtyFacts::default());
    let counts = Counts { lotw: q.lotw, paper: q.paper, eqsl: q.eqsl };
    let hub = s.hub.clone();
    let mut hints = tokio::task::spawn_blocking(move || hub.award_hints(log_id, &qso, counts))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(ApiError::from)?;
    if let Some(cty) = s.hub.cty() {
        for h in hints.iter_mut().filter(|h| h.award == Award::Dxcc) {
            if let Some(e) = cty.entities().iter().find(|e| e.dxcc.is_some_and(|d| d.to_string() == h.key)) {
                h.name = e.name.clone();
            }
        }
    }
    Ok(Json(hints))
}

#[derive(Deserialize)]
struct SlotsQuery {
    dxcc: u32,
    #[serde(default)]
    lotw: bool,
    #[serde(default)]
    paper: bool,
    #[serde(default)]
    eqsl: bool,
}

/// Band-by-mode slots worked, confirmed or needed for one DXCC entity.
async fn dxcc_slots(State(s): State<Shared>, Path(log_id): Path<i64>, Query(q): Query<SlotsQuery>) -> ApiResult<qrzero_core::awards::SlotGrid> {
    let counts = Counts { lotw: q.lotw, paper: q.paper, eqsl: q.eqsl };
    let hub = s.hub.clone();
    let grid = tokio::task::spawn_blocking(move || hub.dxcc_slots(log_id, q.dxcc, counts))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(ApiError::from)?;
    Ok(Json(grid))
}

async fn paper_queue(State(s): State<Shared>, Path(id): Path<i64>) -> ApiResult<Vec<Qso>> {
    Ok(Json(db(&s, move |st| st.paper_queue(id)).await?))
}

/// Fields a callsign lookup may fill in on a logged QSO: never the call, the operator's own
/// MY_ fields, or anything the QSO already has.
fn fill_blanks(fields: &mut Fields, station: &Fields) -> Vec<String> {
    let mut filled = Vec::new();
    for (k, v) in station {
        // The mailing address is shown on request (paper QSL queue), never copied into every QSO.
        // Nor are the station's QSL habits: they are about the station today, not this QSO.
        let habit = matches!(k.as_str(), "QRZ_BUREAU" | "QRZ_DIRECT" | "QRZ_LOTW" | "QRZ_EQSL" | "QRZ_MQSL");
        if k == "CALL" || k == "QRZ_ADDRESS" || habit || k.starts_with("MY_") || v.trim().is_empty() {
            continue;
        }
        if fields.get(k).is_none_or(|old| old.trim().is_empty()) {
            fields.insert(k.clone(), v.clone());
            filled.push(k.clone());
        }
    }
    filled
}

/// Said when no lookup service is set up; `lookup_qsos` stops the whole run on it.
const LOOKUPS_OFF: &str = "Callsign lookups are off: add a QRZ or HamQTH login in Settings";

/// Looks up a logged QSO's call and fills in its blank fields. Returns the fields filled.
async fn lookup_into_qso(s: &Shared, id: i64, call: &str) -> Result<Vec<String>, String> {
    let Some((station, _)) = qrz_lookup(s, call, Reach::TopUp).await? else {
        let settings = db(s, |st| load_settings(st)).await.map_err(|e| e.1)?;
        let qrz_on = settings.qrz_enabled && !settings.qrz_username.is_empty();
        let hamqth_on = settings.hamqth_enabled && !settings.hamqth_username.is_empty();
        if !qrz_on && !hamqth_on {
            return Err(LOOKUPS_OFF.into());
        }
        // Every service answered and none knew the call. One that couldn't be asked comes
        // back as an Err above, worded "couldn't ask …", so the two never read alike.
        return Err("no lookup service knows this call".into());
    };
    let filled = db(s, move |st| {
        let qso = st.get_qso(id)?;
        let mut fields = qso.fields.clone();
        let filled = fill_blanks(&mut fields, &station);
        if !filled.is_empty() {
            st.update_qso(id, qso.location_id, &fields)?;
        }
        Ok(filled)
    })
    .await
    .map_err(|e| e.1)?;
    if !filled.is_empty() {
        s.hub.rebuild_worked();
    }
    Ok(filled)
}

#[derive(Serialize)]
struct LookupQsosResult {
    /// QSOs that gained at least one field.
    updated: usize,
    /// One line per QSO that couldn't be looked up.
    errors: Vec<String>,
}

/// Looks up the chosen QSOs and fills in what they're missing.
async fn lookup_qsos(State(s): State<Shared>, Json(b): Json<IdsBody>) -> ApiResult<LookupQsosResult> {
    let mut out = LookupQsosResult { updated: 0, errors: Vec::new() };
    for id in b.ids {
        let qso = db(&s, move |st| st.get_qso(id)).await?;
        let call = qso.fields.get("CALL").cloned().unwrap_or_default();
        match lookup_into_qso(&s, id, &call).await {
            Ok(f) if !f.is_empty() => out.updated += 1,
            Ok(_) => {}
            Err(e) => {
                let off = e == LOOKUPS_OFF;
                out.errors.push(if off { e } else { format!("{call}: {e}") });
                if off {
                    break;
                }
            }
        }
    }
    if out.updated > 0 {
        s.hub.emit(json!({"type": "qso_logged", "log_id": null, "call": "", "source": "QRZ", "added": false}));
    }
    Ok(Json(out))
}

/// Sends the chosen QSOs out through the user's "QSO logged" UDP connections, as if just logged.
async fn send_qsos(State(s): State<Shared>, Json(b): Json<IdsBody>) -> ApiResult<usize> {
    if !s.hub.udp.wants(udp_out::Event::QsoLogged) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "No UDP connection is set up for QSO logged. Add one in Settings, UDP connections.".into()));
    }
    let ids = b.ids;
    let qsos = db(&s, move |st| ids.iter().map(|&id| st.get_qso(id)).collect::<Result<Vec<_>, _>>()).await?;
    for q in &qsos {
        s.hub.send_qso(&q.fields, q.id);
    }
    Ok(Json(qsos.len()))
}

async fn delete_qsos(State(s): State<Shared>, Json(b): Json<IdsBody>) -> ApiResult<usize> {
    let n = db(&s, move |st| st.delete_qsos(&b.ids)).await?;
    s.hub.rebuild_worked();
    Ok(Json(n))
}

#[derive(Deserialize)]
struct SearchBody {
    #[serde(default)]
    filter: QsoFilter,
    #[serde(default)]
    sort: Sort,
    #[serde(default)]
    offset: i64,
    #[serde(default = "default_limit")]
    limit: i64,
}

fn default_limit() -> i64 {
    200
}

#[derive(Serialize)]
struct SearchResult {
    total: i64,
    rows: Vec<Qso>,
}

async fn search_qsos(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<SearchBody>) -> ApiResult<SearchResult> {
    db(&s, move |st| st.search(id, &b.filter, b.sort, b.offset, b.limit))
        .await
        .map(|(total, rows)| Json(SearchResult { total, rows }))
}

async fn search_qso_ids(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<SearchBody>) -> ApiResult<Vec<i64>> {
    db(&s, move |st| st.search_ids(id, &b.filter, b.sort, b.offset, b.limit)).await.map(Json)
}

#[derive(Serialize)]
struct LookupResult {
    /// The call looked up, uppercase.
    call: String,
    worked: WorkedBefore,
    /// The DXCC entity from the country file.
    entity: Option<qrzero_core::cty::Entity>,
    /// Station details from the lookup service, as ADIF fields.
    station: Option<Fields>,
    source: Option<String>,
    error: Option<String>,
    /// The operator's station note for the (base) call.
    note: Option<String>,
}

#[derive(Deserialize)]
struct LookupQuery {
    /// The operator pressed Fill, so it's worth asking the next service for what the first
    /// one left blank. Left out by the lookups QRZero starts by itself.
    #[serde(default)]
    fill: bool,
}

async fn lookup(State(s): State<Shared>, Path((log_id, call)): Path<(i64, String)>, Query(q): Query<LookupQuery>) -> ApiResult<LookupResult> {
    let call = call.trim().to_ascii_uppercase();
    let call_for_udp = call.clone();
    let mut result = LookupResult { call: call.clone(), worked: WorkedBefore::default(), entity: s.hub.entity(&call), station: None, source: None, error: None, note: None };
    match qrz_lookup(&s, &call, if q.fill { Reach::TopUp } else { Reach::First }).await {
        Ok(Some((fields, source))) => {
            result.station = Some(fields);
            result.source = Some(source);
        }
        Ok(None) => {}
        Err(e) => result.error = Some(e),
    }
    let dxcc = result
        .station
        .as_ref()
        .and_then(|f| f.get("DXCC"))
        .and_then(|d| d.parse().ok())
        .or_else(|| result.entity.as_ref().and_then(|e| e.dxcc).map(i64::from));
    let (worked, note) = db(&s, move |st| {
        let note = if qrzero_core::store::base_call(&call).is_empty() { None } else { st.get_note(log_id, &call)? };
        Ok((st.worked_before(log_id, &call, dxcc)?, note.map(|n| n.text)))
    })
    .await?;
    result.worked = worked;
    result.note = note;
    if s.hub.udp.wants(udp_out::Event::Lookup) {
        let (hub, station, entity, call) = (s.hub.clone(), result.station.clone(), result.entity.clone(), call_for_udp);
        tokio::task::spawn_blocking(move || hub.send_lookup(&call, station.as_ref(), entity.as_ref()));
    }
    Ok(Json(result))
}

#[derive(Serialize)]
struct ReplyRow {
    #[serde(flatten)]
    entry: ReplyEntry,
    /// The newest QSOs with this station, to see what the card is about.
    qsos: Vec<Qso>,
}

/// The reply list, each entry with up to 8 of its newest QSOs (indexed exact-call search).
async fn list_replies(State(s): State<Shared>, Path(log_id): Path<i64>) -> ApiResult<Vec<ReplyRow>> {
    db(&s, move |st| {
        st.list_replies(log_id)?
            .into_iter()
            .map(|entry| {
                let filter = QsoFilter { exact_call: Some(entry.call.clone()), ..Default::default() };
                let (_, qsos) = st.search(log_id, &filter, Sort::Newest, 0, 8)?;
                Ok(ReplyRow { entry, qsos })
            })
            .collect()
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct ReplyAdd {
    call: String,
}

/// Puts a call on the list, leaving an existing entry (and its note) alone.
async fn add_reply(State(s): State<Shared>, Path(log_id): Path<i64>, Json(b): Json<ReplyAdd>) -> ApiResult<bool> {
    db(&s, move |st| st.add_reply_if_new(log_id, &b.call)).await.map(|_| Json(true))
}

#[derive(Deserialize)]
struct ReplyBody {
    received: String,
    note: String,
}

async fn put_reply(State(s): State<Shared>, Path((log_id, call)): Path<(i64, String)>, Json(b): Json<ReplyBody>) -> ApiResult<bool> {
    db(&s, move |st| st.save_reply(log_id, &call, &b.received, &b.note)).await.map(|_| Json(true))
}

async fn delete_reply(State(s): State<Shared>, Path((log_id, call)): Path<(i64, String)>) -> ApiResult<bool> {
    db(&s, move |st| st.delete_reply(log_id, &call)).await.map(Json)
}

#[derive(Deserialize)]
struct NotesQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    offset: i64,
    limit: Option<i64>,
}

#[derive(Serialize)]
struct NotesPage {
    total: i64,
    rows: Vec<Note>,
}

async fn list_notes(State(s): State<Shared>, Path(log_id): Path<i64>, Query(q): Query<NotesQuery>) -> ApiResult<NotesPage> {
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    db(&s, move |st| st.list_notes(log_id, &q.q, q.offset, limit))
        .await
        .map(|(total, rows)| Json(NotesPage { total, rows }))
}

async fn get_note(State(s): State<Shared>, Path((log_id, call)): Path<(i64, String)>) -> ApiResult<Option<Note>> {
    db(&s, move |st| st.get_note(log_id, &call)).await.map(Json)
}

#[derive(Deserialize)]
struct NoteBody {
    text: String,
}

/// Saves a note; blank text deletes it and answers null.
async fn put_note(State(s): State<Shared>, Path((log_id, call)): Path<(i64, String)>, Json(b): Json<NoteBody>) -> ApiResult<Option<Note>> {
    db(&s, move |st| st.set_note(log_id, &call, &b.text)).await.map(Json)
}

async fn delete_note(State(s): State<Shared>, Path((log_id, call)): Path<(i64, String)>) -> ApiResult<bool> {
    db(&s, move |st| st.delete_note(log_id, &call)).await.map(Json)
}

/// A lookup service's display name, for the "where this came from" line.
fn service_name(id: &str) -> &'static str {
    match id {
        "hamqth" => "HamQTH",
        _ => "QRZ",
    }
}

/// Asks one service, falling back to the home call for a portable or prefixed call
/// (EA8/G4ABC, W1AW/P). Ok(None) when the service isn't set up or doesn't know the call.
async fn ask_service(s: &Shared, id: &str, call: &str) -> Result<Option<Fields>, String> {
    // The home call inside a portable or prefixed call, tried when the full call is unknown.
    let base = call.contains('/').then(|| call.split('/').max_by_key(|p| p.len()).unwrap_or(call).to_string());
    if id == "hamqth" {
        let Some(mut guard) = hamqth_client(s).await? else {
            return Ok(None);
        };
        let client = guard.as_mut().expect("client present");
        let mut found = client.lookup(call).await.map_err(|e| login_hint(e.to_string()))?;
        if let (None, Some(b)) = (&found, &base) {
            found = client.lookup(b).await.map_err(|e| login_hint(e.to_string()))?;
        }
        return Ok(found);
    }
    let Some(mut guard) = qrz_client(s).await? else {
        return Ok(None);
    };
    let client = guard.as_mut().expect("client present");
    let mut found = client.lookup(call).await.map_err(|e| login_hint(e.to_string()))?;
    if let (None, Some(b)) = (&found, &base) {
        found = client.lookup(b).await.map_err(|e| login_hint(e.to_string()))?;
    }
    Ok(found)
}

/// How much of the chain to use.
#[derive(Clone, Copy, PartialEq)]
enum Reach {
    /// Stop at the first service that knows the call. Used for the lookups QRZero starts
    /// by itself, so typing a call costs one request.
    First,
    /// Carry on down the order, taking only fields the earlier answer left blank. Used when
    /// the operator asks to fill a QSO in, where a complete answer is worth a second request.
    TopUp,
}

/// Callsign lookup: asks each service the user has turned on, in their order, until one
/// knows the call. With `Reach::TopUp` the services after it are asked too, and anything
/// they know that the first left blank is added.
///
/// A service that errors doesn't stop the next being asked. When nobody could answer, the
/// error is reported, worded so an unreachable service doesn't read as an unknown call.
///
/// Nothing is kept between lookups. One operator at one radio works the same station
/// rarely, and the QSO panel already skips a call it has just looked up.
///
/// Ok(None) when every service is off, or none of them knows the call.
async fn qrz_lookup(s: &Shared, call: &str, reach: Reach) -> Result<Option<(Fields, String)>, String> {
    let settings = db(s, |st| load_settings(st)).await.map_err(|e| e.1)?;
    let mut answer: Option<(Fields, Vec<&'static str>)> = None;
    let mut failed: Vec<String> = Vec::new();
    for id in &settings.lookup_order {
        let on = match id.as_str() {
            "hamqth" => settings.hamqth_enabled && !settings.hamqth_username.is_empty(),
            _ => settings.qrz_enabled && !settings.qrz_username.is_empty(),
        };
        if !on || (answer.is_some() && reach == Reach::First) {
            continue;
        }
        match ask_service(s, id, call).await {
            Ok(Some(f)) => match &mut answer {
                // The first service to know the call sets the record.
                None => answer = Some((f, vec![service_name(id)])),
                // A later one only adds what is still missing.
                Some((have, from)) => {
                    let mut added = false;
                    for (k, v) in f {
                        if v.trim().is_empty() {
                            continue;
                        }
                        if have.get(&k).is_none_or(|old| old.trim().is_empty()) {
                            have.insert(k, v);
                            added = true;
                        }
                    }
                    if added {
                        from.push(service_name(id));
                    }
                }
            },
            // This one doesn't know the call: try the next service.
            Ok(None) => {}
            // Down, refusing the login or timing out: remember why, but still try the next.
            Err(e) => {
                tracing::info!("{} lookup for {call}: {e}", service_name(id));
                failed.push(format!("{}: {e}", service_name(id)));
            }
        }
    }
    if let Some((fields, from)) = answer {
        return Ok(Some((fields, from.join(" + "))));
    }
    match failed.is_empty() {
        // Every service that was asked answered, and none of them knew the call.
        true => Ok(None),
        // Nobody could answer, and at least one couldn't be asked properly: say which.
        false => Err(format!("couldn't ask {}", failed.join("; "))),
    }
}

/// Points the user at the settings page when QRZ refused the login.
fn login_hint(msg: String) -> String {
    if msg.to_lowercase().contains("password") {
        format!("{msg}. Check your login in Settings > Callsign lookup.")
    } else {
        msg
    }
}

/// Returns the QRZ client, creating it from settings, or None when lookups are disabled.
async fn qrz_client(s: &Shared) -> Result<Option<tokio::sync::MutexGuard<'_, Option<QrzClient>>>, String> {
    let settings = db(s, |st| load_settings(st)).await.map_err(|e| e.1)?;
    if !settings.qrz_enabled || settings.qrz_username.is_empty() {
        return Ok(None);
    }
    let svc = s.secret_service.clone();
    let password = db(s, move |st| secrets::get(st, &svc, "qrz")).await.map_err(|e| e.1)?.unwrap_or_default();
    if password.is_empty() {
        return Err("QRZ password is not set".into());
    }
    let mut guard = s.qrz.lock().await;
    let stale = guard
        .as_ref()
        .is_none_or(|c| !c.same_credentials(&settings.qrz_username, &password));
    if stale {
        *guard = Some(QrzClient::new(&s.qrz_endpoint, &settings.qrz_username, &password));
    }
    Ok(Some(guard))
}

/// Returns the HamQTH client, creating it from settings, or None when it isn't set up.
async fn hamqth_client(s: &Shared) -> Result<Option<tokio::sync::MutexGuard<'_, Option<HamqthClient>>>, String> {
    let settings = db(s, |st| load_settings(st)).await.map_err(|e| e.1)?;
    if !settings.hamqth_enabled || settings.hamqth_username.is_empty() {
        return Ok(None);
    }
    let svc = s.secret_service.clone();
    let password = db(s, move |st| secrets::get(st, &svc, "hamqth")).await.map_err(|e| e.1)?.unwrap_or_default();
    if password.is_empty() {
        return Err("HamQTH password is not set".into());
    }
    let mut guard = s.hamqth.lock().await;
    let stale = guard
        .as_ref()
        .is_none_or(|c| !c.same_credentials(&settings.hamqth_username, &password));
    if stale {
        *guard = Some(HamqthClient::new(&s.hamqth_endpoint, &settings.hamqth_username, &password));
    }
    Ok(Some(guard))
}

#[derive(Deserialize)]
struct ImportQuery {
    location_id: Option<i64>,
    #[serde(default)]
    apply_location: ApplyLocation,
    #[serde(default)]
    skip_duplicates: bool,
    #[serde(default)]
    add_station_callsigns: bool,
    /// Back up the log first; nothing is imported if that fails.
    #[serde(default)]
    backup: bool,
}

async fn import(State(s): State<Shared>, Path(id): Path<i64>, Query(q): Query<ImportQuery>, body: Bytes) -> ApiResult<ImportReport> {
    let opts = ImportOptions {
        location_id: q.location_id,
        apply_location: q.apply_location,
        skip_duplicates: q.skip_duplicates,
        add_station_callsigns: q.add_station_callsigns,
    };
    // Parse before taking the store lock, so a big file doesn't hold it while it is only being read.
    let file = tokio::task::spawn_blocking(move || qrzero_core::adif::parse(&body))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let backup = if q.backup { Some(backups::before_import(&s).await?) } else { None };
    let mut report = db(&s, move |st| st.import_parsed(id, &file, &opts)).await?;
    s.hub.rebuild_worked();
    if let Some(name) = backup {
        report.messages.insert(0, format!("The log was backed up first, as {name}."));
    }
    Ok(Json(report))
}

#[derive(Deserialize)]
struct ExportBody {
    #[serde(default)]
    filter: QsoFilter,
    #[serde(default)]
    profile: ExportProfile,
}

async fn export(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<ExportBody>) -> Result<Response, ApiError> {
    // The file is written in pieces as it is read, so a very large log never sits in memory whole.
    let filter = b.filter.clone();
    let count = dbr(&s, move |st| st.count_matching(id, &filter)).await?;
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<axum::body::Bytes, std::io::Error>>(4);
    let hub = s.hub.clone();
    tokio::task::spawn_blocking(move || {
        let err_tx = tx.clone();
        let res = hub.with_reader(|st| {
            st.export_adif_chunks(id, &b.filter, b.profile, VERSION, &mut |chunk| tx.blocking_send(Ok(axum::body::Bytes::copy_from_slice(chunk.as_bytes()))).is_ok())
        });
        if let Err(e) = res {
            let _ = err_tx.blocking_send(Err(std::io::Error::other(e.to_string())));
        }
    });
    let stream = futures_util::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|item| (item, rx)) });
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, "text/plain; charset=utf-8".parse().unwrap());
    headers.insert("x-qso-count", count.into());
    Ok((headers, axum::body::Body::from_stream(stream)).into_response())
}

#[derive(Deserialize)]
struct ExportFileBody {
    #[serde(default)]
    filter: QsoFilter,
    #[serde(default)]
    profile: ExportProfile,
    dir: String,
    name: String,
}

#[derive(Serialize)]
struct ExportFileDone {
    path: String,
    count: i64,
}

/// Writes the export straight to a folder on the machine running the server.
async fn export_file(State(s): State<Shared>, Path(id): Path<i64>, Json(b): Json<ExportFileBody>) -> Result<Json<ExportFileDone>, ApiError> {
    let name = b.name.trim().to_string();
    if name.is_empty() || name.contains(['/', '\\', ':']) || name == "." || name == ".." {
        return Err(ApiError(StatusCode::BAD_REQUEST, "The file name can't be empty or contain slashes.".into()));
    }
    let dir = std::path::PathBuf::from(b.dir.trim());
    if !dir.is_dir() {
        return Err(ApiError(StatusCode::BAD_REQUEST, format!("The folder {} doesn't exist.", dir.display())));
    }
    let path = dir.join(&name);
    let filter = b.filter.clone();
    let count = dbr(&s, move |st| st.count_matching(id, &filter)).await?;
    let hub = s.hub.clone();
    let out = path.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<(), String> {
        use std::io::Write;
        let mut f = std::io::BufWriter::new(std::fs::File::create(&out).map_err(|e| format!("Can't write {}: {e}", out.display()))?);
        let mut werr: Option<std::io::Error> = None;
        hub.with_reader(|st| {
            st.export_adif_chunks(id, &b.filter, b.profile, VERSION, &mut |chunk| match f.write_all(chunk.as_bytes()) {
                Ok(()) => true,
                Err(e) => {
                    werr = Some(e);
                    false
                }
            })
        })
        .map_err(|e| e.to_string())?;
        if let Some(e) = werr {
            return Err(format!("Can't write {}: {e}", out.display()));
        }
        f.flush().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    res.map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(ExportFileDone { path: path.display().to_string(), count: count as i64 }))
}

#[derive(Deserialize)]
struct DirsQuery {
    #[serde(default)]
    path: String,
}

#[derive(Serialize)]
struct DirListing {
    path: String,
    parent: Option<String>,
    dirs: Vec<String>,
    /// Where exports go until the user picks another folder.
    default_dir: String,
    /// Standard folders (Documents, Desktop, ...) that exist, for the chooser's side list.
    places: Vec<Place>,
    /// Drive roots on Windows (`C:\`, `D:\`, ...); the file system root elsewhere.
    drives: Vec<Place>,
}

#[derive(Serialize)]
struct Place {
    name: String,
    path: String,
}

/// Whether a folder should stay out of the chooser: dot folders, and on Windows the hidden and
/// system ones (`$Recycle.Bin`, `System Volume Information`, `ProgramData`, ...).
fn hidden_dir(entry: &std::fs::DirEntry) -> bool {
    entry.file_name().to_string_lossy().starts_with('.') || hidden_attribute(entry)
}

#[cfg(windows)]
fn hidden_attribute(entry: &std::fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    entry.metadata().is_ok_and(|m| m.file_attributes() & (HIDDEN | SYSTEM) != 0)
}

#[cfg(not(windows))]
fn hidden_attribute(_entry: &std::fs::DirEntry) -> bool {
    false
}

fn places() -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    for (name, dir) in [("Desktop", dirs::desktop_dir()), ("Documents", dirs::document_dir()), ("Downloads", dirs::download_dir()), ("Home", dirs::home_dir())] {
        if let Some(d) = dir.filter(|d| d.is_dir()) {
            let path = d.display().to_string();
            if !out.iter().any(|p| p.path == path) {
                out.push(Place { name: name.into(), path });
            }
        }
    }
    out
}

#[cfg(windows)]
fn drives() -> Vec<Place> {
    // A: and B: are floppy letters; probing an empty one can stall.
    (b'C'..=b'Z')
        .map(|l| format!("{}:\\", l as char))
        .filter(|root| std::fs::metadata(root).is_ok())
        .map(|root| Place { name: format!("Drive ({})", &root[..2]), path: root })
        .collect()
}

#[cfg(not(windows))]
fn drives() -> Vec<Place> {
    vec![Place { name: "Computer (/)".into(), path: "/".into() }]
}

/// Folder names under a path, for the folder chooser. Empty path means the default folder.
async fn fs_dirs(Query(q): Query<DirsQuery>) -> Result<Json<DirListing>, ApiError> {
    let default_dir = dirs::document_dir().or_else(dirs::home_dir).unwrap_or_else(|| std::path::PathBuf::from("."));
    let default_str = default_dir.display().to_string();
    let mut typed = q.path.trim().to_string();
    // "D:" alone means the current folder on D: to Windows; the user means the drive root.
    if cfg!(windows) && typed.len() == 2 && typed.ends_with(':') {
        typed.push('\\');
    }
    let want = if typed.is_empty() { default_dir } else { std::path::PathBuf::from(typed) };
    let rd = std::fs::read_dir(&want).map_err(|e| ApiError(StatusCode::BAD_REQUEST, format!("Can't open {}: {e}", want.display())))?;
    let mut dirs: Vec<String> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter(|e| !hidden_dir(e))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    dirs.sort_by_key(|n| n.to_lowercase());
    Ok(Json(DirListing {
        path: want.display().to_string(),
        parent: want.parent().map(|p| p.display().to_string()).filter(|p| !p.is_empty()),
        dirs,
        default_dir: default_str,
        places: places(),
        drives: drives(),
    }))
}

#[derive(Serialize, Deserialize, Default)]
struct Settings {
    qrz_enabled: bool,
    qrz_username: String,
    #[serde(default)]
    qrz_password_set: bool,
    #[serde(default)]
    hamqth_enabled: bool,
    #[serde(default)]
    hamqth_username: String,
    #[serde(default)]
    hamqth_password_set: bool,
    /// Services to try, best first. Unknown or repeated names are ignored.
    #[serde(default)]
    lookup_order: Vec<String>,
    /// Look a call up by itself when it's typed into the QSO panel.
    #[serde(default)]
    lookup_on_entry: bool,
}

/// The lookup services, in the order they are tried when the setting says nothing.
const DEFAULT_ORDER: [&str; 2] = ["qrz", "hamqth"];

/// Reads the saved order, keeping only names we know and adding any that are missing,
/// so the list always names every service exactly once.
fn parse_order(saved: Option<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in saved.unwrap_or_default().split(',') {
        let name = name.trim().to_ascii_lowercase();
        if DEFAULT_ORDER.contains(&name.as_str()) && !out.contains(&name) {
            out.push(name);
        }
    }
    for name in DEFAULT_ORDER {
        if !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    }
    out
}

fn load_settings(st: &Store) -> qrzero_core::Result<Settings> {
    Ok(Settings {
        qrz_enabled: st.get_setting("qrz.enabled")?.as_deref() == Some("1"),
        qrz_username: st.get_setting("qrz.username")?.unwrap_or_default(),
        qrz_password_set: false,
        hamqth_enabled: st.get_setting("hamqth.enabled")?.as_deref() == Some("1"),
        hamqth_username: st.get_setting("hamqth.username")?.unwrap_or_default(),
        hamqth_password_set: false,
        lookup_order: parse_order(st.get_setting("lookup.order")?),
        // On unless it has been turned off, which is how QRZero behaved before the setting existed.
        lookup_on_entry: st.get_setting("lookup.on_entry")?.as_deref() != Some("0"),
    })
}

async fn get_settings(State(s): State<Shared>) -> ApiResult<Settings> {
    let svc = s.secret_service.clone();
    db(&s, move |st| {
        let mut out = load_settings(st)?;
        out.qrz_password_set = secrets::get(st, &svc, "qrz")?.is_some_and(|p| !p.is_empty());
        out.hamqth_password_set = secrets::get(st, &svc, "hamqth")?.is_some_and(|p| !p.is_empty());
        Ok(out)
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct SettingsUpdate {
    qrz_enabled: Option<bool>,
    qrz_username: Option<String>,
    /// Omit to keep the stored password; empty string clears it.
    qrz_password: Option<String>,
    hamqth_enabled: Option<bool>,
    hamqth_username: Option<String>,
    /// Omit to keep the stored password; empty string clears it.
    hamqth_password: Option<String>,
    lookup_order: Option<Vec<String>>,
    lookup_on_entry: Option<bool>,
}

async fn put_settings(State(s): State<Shared>, Json(b): Json<SettingsUpdate>) -> ApiResult<Settings> {
    let svc = s.secret_service.clone();
    db(&s, move |st| {
        if let Some(e) = b.qrz_enabled {
            st.set_setting("qrz.enabled", if e { "1" } else { "0" })?;
        }
        if let Some(u) = b.qrz_username {
            st.set_setting("qrz.username", u.trim())?;
        }
        if let Some(p) = b.qrz_password {
            secrets::set(st, &svc, "qrz", if p.is_empty() { None } else { Some(&p) })?;
        }
        if let Some(e) = b.hamqth_enabled {
            st.set_setting("hamqth.enabled", if e { "1" } else { "0" })?;
        }
        if let Some(u) = b.hamqth_username {
            st.set_setting("hamqth.username", u.trim())?;
        }
        if let Some(p) = b.hamqth_password {
            secrets::set(st, &svc, "hamqth", if p.is_empty() { None } else { Some(&p) })?;
        }
        if let Some(o) = b.lookup_order {
            st.set_setting("lookup.order", &parse_order(Some(o.join(","))).join(","))?;
        }
        if let Some(e) = b.lookup_on_entry {
            st.set_setting("lookup.on_entry", if e { "1" } else { "0" })?;
        }
        Ok(())
    })
    .await?;
    *s.qrz.lock().await = None;
    *s.hamqth.lock().await = None;
    get_settings(State(s)).await
}

async fn test_qrz(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    let settings = db(&s, |st| load_settings(st)).await?;
    let svc = s.secret_service.clone();
    let password = db(&s, move |st| secrets::get(st, &svc, "qrz")).await?.unwrap_or_default();
    let mut client = QrzClient::new(&s.qrz_endpoint, &settings.qrz_username, &password);
    client.test_login().await.map_err(ApiError::from)?;
    Ok(Json(json!({ "ok": true })))
}

async fn test_hamqth(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    let settings = db(&s, |st| load_settings(st)).await?;
    let svc = s.secret_service.clone();
    let password = db(&s, move |st| secrets::get(st, &svc, "hamqth")).await?.unwrap_or_default();
    let mut client = HamqthClient::new(&s.hamqth_endpoint, &settings.hamqth_username, &password);
    client.test_login().await.map_err(ApiError::from)?;
    Ok(Json(json!({ "ok": true })))
}

// ---- live station ------------------------------------------------------

/// Server-sent events: radio state, FTx decodes, QSOs logged by other programs.
async fn events(State(s): State<Shared>) -> axum::response::Sse<impl futures_util::Stream<Item = Result<axum::response::sse::Event, std::convert::Infallible>>> {
    use axum::response::sse::{Event, KeepAlive, Sse};
    use tokio::sync::broadcast::error::RecvError;
    let (snapshot, rx) = s.hub.subscribe();
    let first = futures_util::stream::iter(snapshot.into_iter().map(|e| Ok(Event::default().data(&*e))));
    let live = futures_util::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(e) => return Some((Ok(Event::default().data(&*e)), rx)),
                // A slow client skips what it missed rather than stalling everyone.
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    });
    Sse::new(futures_util::StreamExt::chain(first, live)).keep_alive(KeepAlive::default())
}

async fn set_active(State(s): State<Shared>, Json(b): Json<Active>) -> ApiResult<()> {
    s.hub.set_active(b);
    // Band openings listens around the active location's grid square.
    s.openings.refresh();
    Ok(Json(()))
}

#[derive(Deserialize)]
struct TuneBody {
    key: String,
    freq_hz: Option<u64>,
    mode: Option<String>,
    /// Transmit on this frequency and turn split on.
    tx_freq_hz: Option<u64>,
    /// `false` turns split off (ignored when `tx_freq_hz` is given).
    split: Option<bool>,
}

async fn tune(State(s): State<Shared>, Json(b): Json<TuneBody>) -> ApiResult<()> {
    let split = match (b.tx_freq_hz, b.split) {
        (Some(tx), _) => Some(Some(tx)),
        (None, Some(false)) => Some(None),
        _ => None,
    };
    s.hub.tune(&b.key, b.freq_hz, b.mode, split).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(()))
}

async fn get_integrations(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    let (cfg, status) = s.hub.integrations();
    Ok(Json(json!({ "config": cfg, "status": status })))
}

async fn put_integrations(State(s): State<Shared>, Json(cfg): Json<Integrations>) -> ApiResult<serde_json::Value> {
    s.hub.save_integrations(cfg)?;
    // Give the listeners a moment to bind so the status says whether it worked.
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    get_integrations(State(s)).await
}

// ---- UDP connections and startup programs ------------------------------------

async fn udp_get(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    Ok(Json(json!({ "connections": s.hub.udp.connections(), "status": s.hub.udp.status() })))
}

async fn udp_put(State(s): State<Shared>, Json(conns): Json<Vec<udp_out::UdpConnection>>) -> ApiResult<serde_json::Value> {
    let saved = s.hub.udp.set(conns);
    let text = serde_json::to_string(&saved).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    s.hub.set_setting(udp_out::SETTING_KEY, &text).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    // Relay addresses are looked up in the background; give that a moment for the status.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    udp_get(State(s)).await
}

/// Sends an example message on a connection (saved or not) and answers with what was sent.
async fn udp_test(State(s): State<Shared>, Json(conn): Json<udp_out::UdpConnection>) -> ApiResult<serde_json::Value> {
    let sent = s.hub.udp.test(&conn).await.map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(json!({ "sent": sent })))
}

fn saved_startup_apps(hub: &Hub) -> Vec<startup::StartupApp> {
    hub.setting(startup::SETTING_KEY).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

async fn startup_get(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    Ok(Json(json!({ "apps": saved_startup_apps(&s.hub), "status": s.startup.status() })))
}

async fn startup_put(State(s): State<Shared>, Json(apps): Json<Vec<startup::StartupApp>>) -> ApiResult<serde_json::Value> {
    let apps = startup::normalize(apps);
    let text = serde_json::to_string(&apps).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    s.hub.set_setting(startup::SETTING_KEY, &text).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    s.startup.forget_others(&apps);
    startup_get(State(s)).await
}

/// Starts one program now ("Launch now" in Settings).
async fn startup_launch(State(s): State<Shared>, Json(app): Json<startup::StartupApp>) -> ApiResult<startup::AppStatus> {
    let st = s.startup.clone();
    let status = tokio::task::spawn_blocking(move || st.launch_one(&app))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(status))
}

#[derive(Deserialize)]
struct FtxQuery {
    #[serde(default)]
    since: u64,
}

async fn ftx(State(s): State<Shared>, Query(q): Query<FtxQuery>) -> ApiResult<serde_json::Value> {
    Ok(Json(s.hub.ftx_snapshot(q.since)))
}

#[derive(Deserialize)]
struct SeqBody {
    seq: u64,
}

async fn ftx_reply(State(s): State<Shared>, Json(b): Json<SeqBody>) -> ApiResult<()> {
    s.hub.ftx_reply(b.seq).await.map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(()))
}

// Requests to one WSJT-X / JTDX instance, named by its id. They only work when "Accept UDP
// requests" is ticked in its Reporting settings.

fn ftx_err(e: String) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, e)
}

#[derive(Deserialize)]
struct FtxHaltBody {
    instance: String,
    /// Just untick Enable Tx, so the current transmission finishes.
    #[serde(default)]
    auto_only: bool,
}

async fn ftx_halt(State(s): State<Shared>, Json(b): Json<FtxHaltBody>) -> ApiResult<()> {
    s.hub.ftx_send(&b.instance, |i| qrzero_radio::wsjtx::encode_halt_tx(&i.id, b.auto_only)).await.map_err(ftx_err)?;
    Ok(Json(()))
}

#[derive(Deserialize)]
struct FtxFreeTextBody {
    instance: String,
    text: String,
    /// Send it next (as the Tx5 "Now" button would) rather than just setting it.
    #[serde(default)]
    send: bool,
}

async fn ftx_free_text(State(s): State<Shared>, Json(b): Json<FtxFreeTextBody>) -> ApiResult<()> {
    let text = b.text.trim().to_ascii_uppercase();
    s.hub.ftx_send(&b.instance, |i| qrzero_radio::wsjtx::encode_free_text(&i.id, &text, b.send)).await.map_err(ftx_err)?;
    Ok(Json(()))
}

#[derive(Deserialize)]
struct FtxConfigureBody {
    instance: String,
    mode: Option<String>,
    tr_period: Option<u32>,
    rx_df: Option<u32>,
    dx_call: Option<String>,
    dx_grid: Option<String>,
    #[serde(default)]
    generate_messages: bool,
}

async fn ftx_configure(State(s): State<Shared>, Json(b): Json<FtxConfigureBody>) -> ApiResult<()> {
    let up = |v: Option<String>| v.map(|v| v.trim().to_ascii_uppercase()).filter(|v| !v.is_empty());
    let mut c = qrzero_radio::wsjtx::Configure {
        mode: up(b.mode),
        tr_period: b.tr_period,
        rx_df: b.rx_df,
        dx_call: up(b.dx_call),
        dx_grid: b.dx_grid.map(|g| g.trim().to_string()).filter(|g| !g.is_empty()),
        generate_messages: b.generate_messages,
        ..Default::default()
    };
    s.hub
        .ftx_send(&b.instance, |i| {
            c.fast_mode = i.fast_mode;
            qrzero_radio::wsjtx::encode_configure(&i.id, &c)
        })
        .await
        .map_err(ftx_err)?;
    Ok(Json(()))
}

#[derive(Deserialize)]
struct FtxInstanceBody {
    instance: String,
}

async fn ftx_replay(State(s): State<Shared>, Json(b): Json<FtxInstanceBody>) -> ApiResult<()> {
    s.hub.ftx_send(&b.instance, |i| qrzero_radio::wsjtx::encode_replay(&i.id)).await.map_err(ftx_err)?;
    Ok(Json(()))
}

#[derive(Deserialize)]
struct FtxClearBody {
    instance: String,
    /// 0 Band Activity, 1 Rx Frequency, 2 both.
    #[serde(default = "both_windows")]
    window: u8,
}

fn both_windows() -> u8 {
    2
}

async fn ftx_clear(State(s): State<Shared>, Json(b): Json<FtxClearBody>) -> ApiResult<()> {
    if b.window > 2 {
        return Err(ftx_err("window is 0, 1 or 2".into()));
    }
    s.hub.ftx_clear(&b.instance, b.window).await.map_err(ftx_err)?;
    Ok(Json(()))
}

#[derive(Deserialize)]
struct FtxSwitchBody {
    instance: String,
    name: String,
}

async fn ftx_switch_configuration(State(s): State<Shared>, Json(b): Json<FtxSwitchBody>) -> ApiResult<()> {
    let name = b.name.trim().to_string();
    if name.is_empty() {
        return Err(ftx_err("name the configuration to switch to".into()));
    }
    s.hub.ftx_send(&b.instance, |i| qrzero_radio::wsjtx::encode_switch_configuration(&i.id, &name)).await.map_err(ftx_err)?;
    Ok(Json(()))
}

#[derive(Deserialize)]
struct RotateBody {
    azimuth: f64,
}

async fn rotate(State(s): State<Shared>, Json(b): Json<RotateBody>) -> ApiResult<()> {
    s.hub.rotate(b.azimuth).await.map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(()))
}

async fn rotator_stop(State(s): State<Shared>) -> ApiResult<()> {
    s.hub.rotator_stop().await;
    Ok(Json(()))
}

async fn cty_status(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    Ok(Json(s.hub.cty_status()))
}

/// Installs a country file the user picked (when the download isn't possible).
async fn cty_install(State(s): State<Shared>, body: Bytes) -> ApiResult<serde_json::Value> {
    let text = String::from_utf8_lossy(&body).into_owned();
    s.hub.install_cty(&text).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))?;
    s.hub.rebuild_worked();
    Ok(Json(s.hub.cty_status()))
}

async fn cty_update(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    s.hub
        .update_cty()
        .await
        .map_err(|e| ApiError(StatusCode::BAD_GATEWAY, format!("couldn't download the country file: {e}")))?;
    s.hub.rebuild_worked();
    Ok(Json(s.hub.cty_status()))
}

/// Every entity in the country file, by name, for pickers.
async fn cty_entities(State(s): State<Shared>) -> ApiResult<Vec<serde_json::Value>> {
    let mut list: Vec<_> = s.hub.cty().map_or_else(Vec::new, |db| {
        db.entities().iter().map(|e| json!({"prefix": e.prefix, "name": e.name, "dxcc": e.dxcc, "cont": e.cont})).collect()
    });
    list.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Ok(Json(list))
}

// ---- watch list ------------------------------------------------------------

async fn watch_get(State(s): State<Shared>) -> ApiResult<Vec<watch::WatchEntry>> {
    Ok(Json(s.hub.watch.entries()))
}

async fn watch_put(State(s): State<Shared>, Json(entries): Json<Vec<watch::WatchEntry>>) -> ApiResult<Vec<watch::WatchEntry>> {
    let saved = s.hub.watch.set_entries(entries);
    let text = serde_json::to_string(&saved).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    s.hub.set_setting(watch::SETTING_KEY, &text).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(saved))
}

/// Off the async threads: the scorecards read the log.
async fn dxped_view(s: &Shared) -> ApiResult<serde_json::Value> {
    let hub = s.hub.clone();
    tokio::task::spawn_blocking(move || hub.dxped.view(&hub, chrono::Utc::now().date_naive()))
        .await
        .map(Json)
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[derive(Deserialize)]
struct UpdatesBody {
    enabled: bool,
}

async fn updates_get(State(s): State<Shared>) -> Json<serde_json::Value> {
    Json(s.hub.updates.view(updates::enabled(&s.hub)))
}

/// Turns the check on or off; turning it on checks right away.
async fn updates_put(State(s): State<Shared>, Json(b): Json<UpdatesBody>) -> ApiResult<serde_json::Value> {
    updates::set_enabled(&s.hub, b.enabled).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if b.enabled {
        updates::check(&s.hub).await;
    }
    Ok(Json(s.hub.updates.view(b.enabled)))
}

fn contests_view(s: &Shared) -> serde_json::Value {
    s.hub.contests.view(chrono::Utc::now().timestamp())
}

async fn contests_get(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    Ok(Json(contests_view(&s)))
}

async fn contests_refresh(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    contests::refresh(&s.hub, true).await;
    Ok(Json(contests_view(&s)))
}

async fn dxped_get(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    dxped_view(&s).await
}

/// Replaces the hand-added list.
async fn dxped_put(State(s): State<Shared>, Json(list): Json<Vec<dxped::Planned>>) -> ApiResult<serde_json::Value> {
    dxped::save_manual(&s.hub, list).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    dxped_view(&s).await
}

async fn pota_get(State(s): State<Shared>, Query(q): Query<std::collections::HashMap<String, String>>) -> Json<serde_json::Value> {
    s.hub.pota.refresh(q.contains_key("force")).await;
    Json(s.hub.pota.view(&s.hub))
}

async fn mostwanted_get(State(s): State<Shared>) -> Json<serde_json::Value> {
    Json(s.hub.mostwanted.view())
}

async fn mostwanted_refresh(State(s): State<Shared>) -> Json<serde_json::Value> {
    mostwanted::refresh(&s.hub).await;
    Json(s.hub.mostwanted.view())
}

async fn dxped_refresh(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    dxped::refresh(&s.hub, true).await;
    dxped_view(&s).await
}

async fn watch_hits(State(s): State<Shared>) -> ApiResult<Vec<watch::WatchHit>> {
    Ok(Json(s.hub.watch.hits(chrono::Utc::now().timestamp())))
}

// ---- PSK Reporter feed ----------------------------------------------------

async fn psk_get(State(s): State<Shared>) -> Json<serde_json::Value> {
    Json(s.psk.view())
}

async fn openings_get(State(s): State<Shared>) -> Json<serde_json::Value> {
    Json(s.openings.view())
}

async fn openings_put(State(s): State<Shared>, Json(cfg): Json<openings::OpeningsConfig>) -> ApiResult<serde_json::Value> {
    s.openings.save_config(cfg).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(s.openings.view()))
}

async fn psk_put(State(s): State<Shared>, Json(cfg): Json<psk::PskConfig>) -> ApiResult<serde_json::Value> {
    s.psk.save_config(cfg).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(s.psk.view()))
}

// ---- cluster -------------------------------------------------------------

async fn cluster_get(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    Ok(Json(s.cluster.snapshot()))
}

async fn cluster_mine(State(s): State<Shared>) -> ApiResult<Vec<cluster::SpotInfo>> {
    Ok(Json(s.cluster.mine()))
}

async fn cluster_put(State(s): State<Shared>, Json(cfg): Json<ClusterConfig>) -> ApiResult<serde_json::Value> {
    s.cluster.save_config(cfg).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(s.cluster.snapshot()))
}

#[derive(Serialize)]
struct AlertsView {
    config: notify::NtfyConfig,
    has_token: bool,
    status: notify::NtfyStatus,
}

fn alerts_view(s: &Shared) -> AlertsView {
    AlertsView { config: s.hub.notify.config(), has_token: s.hub.notify.has_token(), status: s.hub.notify.status() }
}

async fn alerts_get(State(s): State<Shared>) -> ApiResult<AlertsView> {
    Ok(Json(alerts_view(&s)))
}

#[derive(Deserialize)]
struct AlertsBody {
    config: notify::NtfyConfig,
    /// A new access token; empty removes it, absent keeps it.
    token: Option<String>,
}

/// Saves the ntfy settings (the token goes to the system's password store).
async fn alerts_put(State(s): State<Shared>, Json(b): Json<AlertsBody>) -> ApiResult<AlertsView> {
    let text = serde_json::to_string(&b.config).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))?;
    let (svc, token) = (s.secret_service.clone(), b.token.clone());
    db(&s, move |st| {
        st.set_setting(notify::SETTING_KEY, &text)?;
        if let Some(t) = &token {
            secrets::set(st, &svc, notify::TOKEN_SECRET, Some(t.trim()).filter(|t| !t.is_empty()))?;
        }
        Ok(())
    })
    .await?;
    s.hub.notify.set_config(b.config);
    if let Some(t) = b.token {
        s.hub.notify.set_token(Some(t));
    }
    Ok(Json(alerts_view(&s)))
}

/// Sends a test message now and says how it went.
async fn alerts_test(State(s): State<Shared>) -> ApiResult<AlertsView> {
    let msg = notify::Message { title: "QRZero test".into(), body: "Alerts from QRZero will arrive like this.".into(), tags: "white_check_mark" };
    if let Err(e) = s.hub.notify.post(&msg).await {
        return Err(ApiError(StatusCode::BAD_GATEWAY, e));
    }
    Ok(Json(alerts_view(&s)))
}

async fn goals_get(State(s): State<Shared>) -> ApiResult<qrzero_core::awards::Goals> {
    Ok(Json(s.hub.goals()))
}

/// Saves what spots are flagged for, then flags the kept spots again.
async fn goals_put(State(s): State<Shared>, Json(goals): Json<qrzero_core::awards::Goals>) -> ApiResult<qrzero_core::awards::Goals> {
    let (hub, cluster) = (s.hub.clone(), s.cluster.clone());
    tokio::task::spawn_blocking(move || {
        hub.set_goals(goals)?;
        cluster.reflag();
        Ok::<_, String>(hub.goals())
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map(Json)
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))
}

#[derive(Deserialize)]
struct ConnectBody {
    connect: bool,
}

async fn cluster_connect(State(s): State<Shared>, Json(b): Json<ConnectBody>) -> ApiResult<()> {
    if b.connect {
        s.cluster.connect();
    } else {
        s.cluster.disconnect();
    }
    Ok(Json(()))
}

#[derive(Deserialize)]
struct LineBody {
    line: String,
}

async fn cluster_send(State(s): State<Shared>, Json(b): Json<LineBody>) -> ApiResult<()> {
    s.cluster.send(&b.line).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(()))
}

#[derive(Deserialize)]
struct SpotBody {
    call: String,
    freq_khz: f64,
    #[serde(default)]
    comment: String,
    /// When the QSO was made, Unix seconds.
    qso_utc: i64,
}

async fn cluster_spot(State(s): State<Shared>, Json(b): Json<SpotBody>) -> ApiResult<serde_json::Value> {
    let line = s.cluster.spot(&b.call, b.freq_khz, &b.comment, b.qso_utc).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(serde_json::json!({ "line": line })))
}

// ---- QSL services ----------------------------------------------------------

#[derive(Deserialize)]
struct PropagationQuery {
    #[serde(default)]
    refresh: bool,
}

async fn propagation_get(State(s): State<Shared>, Query(q): Query<PropagationQuery>) -> ApiResult<serde_json::Value> {
    Ok(Json(s.propagation.get(q.refresh).await))
}

async fn qsl_get(State(s): State<Shared>) -> ApiResult<serde_json::Value> {
    let q = s.qsl.clone();
    let v = tokio::task::spawn_blocking(move || q.overview())
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(v))
}

#[derive(Deserialize)]
struct QslBody {
    config: QslConfig,
    #[serde(default)]
    secrets: SecretsUpdate,
}

async fn qsl_put(State(s): State<Shared>, Json(b): Json<QslBody>) -> ApiResult<serde_json::Value> {
    s.qsl.save(b.config, b.secrets).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    qsl_get(State(s)).await
}

async fn qsl_test_qrz(State(s): State<Shared>, Json(b): Json<CallsignBody>) -> ApiResult<serde_json::Value> {
    let call = s.qsl.test_qrz(&b.callsign).await.map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e))?;
    Ok(Json(json!({ "callsign": call })))
}

async fn qsl_download(State(s): State<Shared>, Path(service): Path<String>) -> ApiResult<qsl::Download> {
    Ok(Json(s.qsl.download(&service, false).await))
}

/// A date range, YYYY-MM-DD; a blank start is the start of the log, a blank end has no end.
#[derive(Deserialize)]
struct RangeBody {
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
    #[serde(default)]
    location: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct LotwBody {
    location: Option<String>,
}

/// The QSOs a service would be sent for a date range, up to 2000 of them.
async fn qsl_queue(State(s): State<Shared>, Path(service): Path<String>, Query(q): Query<RangeBody>) -> ApiResult<qsl::Queue> {
    let v = s.qsl.queue(&service, &q.from, &q.to, 2000).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(v))
}

async fn qsl_queue_upload(State(s): State<Shared>, Path(service): Path<String>, Json(b): Json<RangeBody>) -> ApiResult<qsl::Run> {
    Ok(Json(s.qsl.upload_range(&service, &b.from, &b.to, b.location.as_deref()).await))
}

async fn qsl_queue_remove(State(s): State<Shared>, Path(service): Path<String>, Json(b): Json<IdsBody>) -> ApiResult<serde_json::Value> {
    let n = s.qsl.unqueue(&service, &b.ids).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e))?;
    Ok(Json(serde_json::json!({ "removed": n })))
}

async fn qsl_targets(State(s): State<Shared>) -> Json<Vec<&'static str>> {
    Json(s.qsl.targets())
}

/// Sends the QSOs LoTW has confirmed to Club Log.
async fn qsl_clublog_lotw_confirmed(State(s): State<Shared>) -> Json<qsl::Run> {
    Json(s.qsl.upload_lotw_confirmed_to_clublog().await)
}

/// Uploads the QSOs picked in the log to one service.
async fn qsl_upload_qsos(State(s): State<Shared>, Path(service): Path<String>, Json(b): Json<IdsBody>) -> ApiResult<qsl::Run> {
    Ok(Json(s.qsl.upload_ids(&service, &b.ids).await))
}

async fn qsl_upload(State(s): State<Shared>, Path(service): Path<String>, body: axum::body::Bytes) -> ApiResult<qsl::Run> {
    let run = match service.as_str() {
        "lotw" => s.qsl.upload_lotw(None, serde_json::from_slice::<LotwBody>(&body).ok().and_then(|b| b.location).as_deref()).await,
        other => s.qsl.upload(other).await,
    };
    Ok(Json(run))
}
