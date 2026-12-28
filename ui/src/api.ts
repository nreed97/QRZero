import type { ChaseList, Spot, LogStats, StatsFilter, UpdateInfo, ContestList, DxpedList, MostWanted, DxpedPlanned, PropagationReport, PotaList, PskConfig, PskView, DirListing, OpeningsConfig, OpeningsView } from "./types";
import type { ClubAwards, Goals, BestTime, Marathon, NtfyConfig, NtfyView, QslQueue, QslService, QslDownload, AwardHint, SlotGrid, AwardKind, AwardTable, ClusterConfig, ClusterSnapshot, QslConfig, QslOverview, QslRun, QslSecrets, CtyStatus, Equipment, Fields, FtxConfigure, FtxDecode, FtxInstance, IntegrationStatus, Integrations, ImportReport, Location, Log, LookupResult, Note, Qso, QsoFilter, RunStatus, Settings, StartupApp, StationCallsign, UdpConnection, WatchEntry, WatchHit, CtyEntityInfo } from "./types";

// The session token arrives once in the URL (?token=...) and is kept for this tab.
function sessionToken(): string {
  const url = new URL(window.location.href);
  const fromUrl = url.searchParams.get("token");
  if (fromUrl) {
    try { sessionStorage.setItem("qrzero.token", fromUrl); } catch { /* storage unavailable */ }
    url.searchParams.delete("token");
    window.history.replaceState(null, "", url.toString());
    return fromUrl;
  }
  try { return sessionStorage.getItem("qrzero.token") ?? ""; } catch { return ""; }
}

const token = sessionToken();

export class ApiError extends Error {}

export async function request(method: string, path: string, body?: unknown, raw?: BodyInit): Promise<Response> {
  const headers: Record<string, string> = { "x-qrzero-token": token };
  let payload: BodyInit | undefined = raw;
  if (body !== undefined) {
    headers["content-type"] = "application/json";
    payload = JSON.stringify(body);
  }
  const resp = await fetch(`/api${path}`, { method, headers, body: payload });
  if (!resp.ok) {
    let msg = `${resp.status} ${resp.statusText}`;
    try { msg = (await resp.json()).error ?? msg; } catch { /* not JSON */ }
    throw new ApiError(msg);
  }
  return resp;
}

async function json<T>(method: string, path: string, body?: unknown): Promise<T> {
  return (await request(method, path, body)).json();
}

export const api = {
  token: () => token,
  hasToken: () => token !== "",
  info: () => json<{ version: string; data_dir: string }>("GET", "/info"),

  logs: () => json<Log[]>("GET", "/logs"),
  createLog: (name: string) => json<Log>("POST", "/logs", { name }),
  renameLog: (id: number, name: string) => json<null>("PUT", `/logs/${id}`, { name }),
  deleteLog: (id: number) => json<null>("DELETE", `/logs/${id}`),

  callsigns: (logId: number) => json<StationCallsign[]>("GET", `/logs/${logId}/callsigns`),
  addCallsign: (logId: number, callsign: string) => json<StationCallsign>("POST", `/logs/${logId}/callsigns`, { callsign }),
  deleteCallsign: (id: number) => json<null>("DELETE", `/callsigns/${id}`),
  archiveCallsign: (id: number, archived: boolean) => json<null>("POST", `/callsigns/${id}/archive`, { archived }),
  defaultCallsign: (id: number) => json<null>("POST", `/callsigns/${id}/default`),

  locations: (logId: number) => json<Location[]>("GET", `/logs/${logId}/locations`),
  createLocation: (logId: number, name: string, fields: Fields) => json<Location>("POST", `/logs/${logId}/locations`, { name, fields }),
  updateLocation: (id: number, name: string, fields: Fields) => json<Location>("PUT", `/locations/${id}`, { name, fields }),
  deleteLocation: (id: number) => json<null>("DELETE", `/locations/${id}`),
  defaultLocation: (id: number) => json<null>("POST", `/locations/${id}/default`),

  logQso: (logId: number, locationId: number | null, fields: Fields) =>
    json<Qso>("POST", `/logs/${logId}/qsos`, { location_id: locationId, fields }),
  updateQso: (id: number, locationId: number | null, fields: Fields) =>
    json<Qso>("PUT", `/qsos/${id}`, { location_id: locationId, fields }),
  deleteQsos: (ids: number[]) => json<number>("POST", "/qsos/delete", { ids }),
  markQsos: (ids: number[], fields: Fields) => json<number>("POST", "/qsos/mark", { ids, fields }),
  labelPrinters: () => json<string[]>("GET", "/label/printers"),
  labelPrint: async (printer: string, tape: number, width: number, rows: number, bits: Uint8Array) =>
    (await request("POST", `/label/print?${new URLSearchParams({ printer, tape: String(tape), width: String(width), rows: String(rows) })}`, undefined, bits as BodyInit)).json() as Promise<number>,
  /** Looks the QSOs up on the lookup services and fills in their blank fields. */
  lookupQsos: (ids: number[]) => json<{ updated: number; errors: string[] }>("POST", "/qsos/lookup", { ids }),
  /** Sends the QSOs out through the "QSO logged" UDP connections. */
  sendQsos: (ids: number[]) => json<number>("POST", "/qsos/send", { ids }),
  award: (logId: number, award: AwardKind, o: { calls: string[]; lotw: boolean; paper: boolean; eqsl: boolean; unworked: boolean; verified?: boolean }) => {
    const q = new URLSearchParams({ calls: o.calls.join(","), lotw: String(o.lotw), paper: String(o.paper), eqsl: String(o.eqsl), unworked: String(o.unworked), verified: String(!!o.verified) });
    return json<AwardTable>("GET", `/logs/${logId}/awards/${award}?${q}`);
  },
  /** The log's statistics as plain text, counted now. */
  stats: (logId: number, f: StatsFilter) => json<LogStats>("GET", `/logs/${logId}/stats?${new URLSearchParams({ ...f })}`),
  clubAwards: (logId: number, o: { calls: string[]; region: "na_eu" | "other"; cwtTagged: boolean }) => {
    const q = new URLSearchParams({ calls: o.calls.join(","), region: o.region, cwt_tagged: String(o.cwtTagged) });
    return json<ClubAwards>("GET", `/logs/${logId}/club-awards?${q}`);
  },
  /** ntfy push alerts: settings, whether a token is saved, and how the last send went. */
  alerts: () => json<NtfyView>("GET", "/alerts"),
  /** `token`: undefined keeps the saved one, "" removes it. */
  putAlerts: (config: NtfyConfig, token?: string) => json<NtfyView>("PUT", "/alerts", { config, token }),
  testAlerts: () => json<NtfyView>("POST", "/alerts/test"),
  /** What cluster spots are flagged for. */
  goals: () => json<Goals>("GET", "/award-goals"),
  putGoals: (g: Goals) => json<Goals>("PUT", "/award-goals", g),
  /** DXCC entities, modes and bands worked but not confirmed, and how to ask. */
  chase: (logId: number, calls: string[]) => json<ChaseList>("GET", `/logs/${logId}/chase?${new URLSearchParams({ calls: calls.join(",") })}`),
  chaseLotwUsers: () => json<void>("POST", "/chase/lotw-users"),
  /** CQ DX Marathon countries and zones worked in one year (the current one when `year` is absent). */
  marathon: (logId: number, o: { calls: string[]; year?: number; mode?: string }) => {
    const q = new URLSearchParams({ calls: o.calls.join(",") });
    if (o.mode) q.set("mode", o.mode);
    if (o.year) q.set("year", String(o.year));
    return json<Marathon>("GET", `/logs/${logId}/marathon?${q}`);
  },
  /** The bands and hours at which the log has reached a country or its part of the world. */
  bestTime: (logId: number, o: { dxcc: number; grid: string; radius: string; mode: string; month: string }) => {
    const q = new URLSearchParams({ dxcc: String(o.dxcc), grid: o.grid, mode: o.mode });
    if (o.radius) q.set("radius", o.radius);
    if (o.month) q.set("month", o.month);
    return json<BestTime>("GET", `/logs/${logId}/best-time?${q}`);
  },
  /** Sets the CWT points added by hand for a year (0 removes them). */
  putCwtExtra: (logId: number, year: number, points: number) => json<Record<string, number>>("PUT", `/logs/${logId}/cwt-extra`, { year, points }),
  awardHints: (logId: number, o: { call: string; band: string; mode: string; state: string; cqz: string; dxcc: string; grid?: string; iota?: string; cnty?: string; lotw: boolean; paper: boolean; eqsl: boolean }) => {
    const q = new URLSearchParams(Object.entries(o).map(([k, v]) => [k, String(v)]));
    return json<AwardHint[]>("GET", `/logs/${logId}/award-hints?${q}`);
  },
  dxccSlots: (logId: number, o: { dxcc: string; lotw: boolean; paper: boolean; eqsl: boolean }) => {
    const q = new URLSearchParams(Object.entries(o).map(([k, v]) => [k, String(v)]));
    return json<SlotGrid>("GET", `/logs/${logId}/dxcc-slots?${q}`);
  },
  /** Sets and clears optional fields on every QSO matching the filter, all or nothing. `dryRun` only counts. */
  bulkEdit: (logId: number, filter: QsoFilter, set: Fields, clear: string[], dryRun = false) =>
    json<number>("POST", `/logs/${logId}/qsos/bulk`, { filter, set, clear, dry_run: dryRun }),
  /** Moves every QSO matching the filter into another log, or a new one named `new_log`. */
  moveQsos: (logId: number, filter: QsoFilter, target: { log_id: number } | { new_log: string }) =>
    json<number>("POST", `/logs/${logId}/qsos/move`, { filter, ...target }),
  paperQueue: (logId: number) => json<Qso[]>("GET", `/logs/${logId}/paper-queue`),
  search: (logId: number, filter: QsoFilter, offset: number, limit: number, sort = "newest") =>
    json<{ total: number; rows: Qso[] }>("POST", `/logs/${logId}/qsos/search`, { filter, offset, limit, sort }),
  /** Just the ids of a row range, for selecting rows the grid has not loaded. */
  searchIds: (logId: number, filter: QsoFilter, offset: number, limit: number, sort = "newest") =>
    json<number[]>("POST", `/logs/${logId}/qsos/search-ids`, { filter, offset, limit, sort }),
  /**
   * Looks a call up. `fill` is for the Fill button and the editor: it also asks the next
   * service for anything the first one left blank, which costs a second request.
   */
  lookup: (logId: number, call: string, fill = false) =>
    json<LookupResult>("GET", `/logs/${logId}/lookup/${encodeURIComponent(call)}${fill ? "?fill=true" : ""}`),
  notes: (logId: number, q: string, offset: number, limit: number) =>
    json<{ total: number; rows: Note[] }>("GET", `/logs/${logId}/notes?${new URLSearchParams({ q, offset: String(offset), limit: String(limit) })}`),
  note: (logId: number, call: string) => json<Note | null>("GET", `/logs/${logId}/notes/${encodeURIComponent(call)}`),
  setNote: (logId: number, call: string, text: string) => json<Note | null>("PUT", `/logs/${logId}/notes/${encodeURIComponent(call)}`, { text }),
  deleteNote: (logId: number, call: string) => json<boolean>("DELETE", `/logs/${logId}/notes/${encodeURIComponent(call)}`),

  importAdif: async (logId: number, file: Blob, opts: Record<string, string>) => {
    const q = new URLSearchParams(opts).toString();
    return (await request("POST", `/logs/${logId}/import?${q}`, undefined, file)).json() as Promise<ImportReport>;
  },
  exportAdif: async (logId: number, filter: QsoFilter, profile: "standard" | "full") => {
    const resp = await request("POST", `/logs/${logId}/export`, { filter, profile });
    return { text: await resp.text(), count: Number(resp.headers.get("x-qso-count") ?? 0) };
  },

  exportToFile: (logId: number, filter: QsoFilter, profile: "standard" | "full", dir: string, name: string) =>
    json<{ path: string; count: number }>("POST", `/logs/${logId}/export-file`, { filter, profile, dir, name }),
  listDirs: (path: string) =>
    json<DirListing>("GET", `/fs/dirs?path=${encodeURIComponent(path)}`),

  equipment: (logId: number) => json<Equipment[]>("GET", `/logs/${logId}/equipment`),
  createEquipment: (locationId: number, kind: string, name: string, fields: Fields) =>
    json<Equipment>("POST", `/locations/${locationId}/equipment`, { kind, name, fields }),
  updateEquipment: (id: number, e: { location_id: number; kind: string; name: string; fields: Fields }) =>
    json<Equipment>("PUT", `/equipment/${id}`, e),
  moveEquipment: (id: number, delta: number) => json<null>("POST", `/equipment/${id}/move`, { delta }),
  deleteEquipment: (id: number) => json<null>("DELETE", `/equipment/${id}`),

  getPref: <T>(key: string) => json<T | null>("GET", `/prefs/${key}`),
  /** keepalive lets the save finish while the window is closing. */
  setPref: (key: string, value: unknown, keepalive = false) =>
    keepalive
      ? fetch(`/api/prefs/${key}`, { method: "PUT", keepalive, headers: { "x-qrzero-token": token, "content-type": "application/json" }, body: JSON.stringify(value) }).then(() => null)
      : json<null>("PUT", `/prefs/${key}`, value),

  settings: () => json<Settings>("GET", "/settings"),
  saveSettings: (s: {
    qrz_enabled?: boolean; qrz_username?: string; qrz_password?: string;
    hamqth_enabled?: boolean; hamqth_username?: string; hamqth_password?: string;
    lookup_order?: string[]; lookup_on_entry?: boolean;
  }) => json<Settings>("PUT", "/settings", s),
  testQrz: () => json<{ ok: boolean }>("POST", "/settings/qrz/test"),
  testHamqth: () => json<{ ok: boolean }>("POST", "/settings/hamqth/test"),

  setActive: (logId: number, locationId: number | null, stationCallsign: string) =>
    json<null>("POST", "/station/active", { log_id: logId, location_id: locationId, station_callsign: stationCallsign }),
  /** `split`: { tx_freq_hz } transmits there with split on; { split: false } turns split off. */
  tune: (key: string, freqHz?: number, mode?: string, split?: { tx_freq_hz?: number; split?: boolean }) =>
    json<null>("POST", "/radios/tune", { key, freq_hz: freqHz, mode, ...split }),
  integrations: () => json<{ config: Integrations; status: IntegrationStatus }>("GET", "/integrations"),
  saveIntegrations: (c: Integrations) => json<{ config: Integrations; status: IntegrationStatus }>("PUT", "/integrations", c),
  udpConnections: () => json<{ connections: UdpConnection[]; status: Record<string, RunStatus> }>("GET", "/udp-connections"),
  saveUdpConnections: (c: UdpConnection[]) => json<{ connections: UdpConnection[]; status: Record<string, RunStatus> }>("PUT", "/udp-connections", c),
  testUdpConnection: (c: UdpConnection) => json<{ sent: string }>("POST", "/udp-connections/test", c),
  startupApps: () => json<{ apps: StartupApp[]; status: Record<string, RunStatus> }>("GET", "/startup-apps"),
  saveStartupApps: (a: StartupApp[]) => json<{ apps: StartupApp[]; status: Record<string, RunStatus> }>("PUT", "/startup-apps", a),
  launchStartupApp: (a: StartupApp) => json<RunStatus>("POST", "/startup-apps/launch", a),
  ftx: () => json<{ instances: FtxInstance[]; decodes: FtxDecode[] }>("GET", "/ftx"),
  ftxReply: (seq: number) => json<null>("POST", "/ftx/reply", { seq }),
  ftxHalt: (instance: string, auto_only: boolean) => json<null>("POST", "/ftx/halt", { instance, auto_only }),
  ftxFreeText: (instance: string, text: string, send: boolean) => json<null>("POST", "/ftx/free-text", { instance, text, send }),
  ftxConfigure: (instance: string, c: FtxConfigure) => json<null>("POST", "/ftx/configure", { instance, ...c }),
  ftxReplay: (instance: string) => json<null>("POST", "/ftx/replay", { instance }),
  ftxClear: (instance: string, window: 0 | 1 | 2) => json<null>("POST", "/ftx/clear", { instance, window }),
  ftxSwitchConfiguration: (instance: string, name: string) => json<null>("POST", "/ftx/switch-configuration", { instance, name }),
  rotate: (azimuth: number) => json<null>("POST", "/rotator", { azimuth }),
  rotatorStop: () => json<null>("POST", "/rotator/stop"),
  cty: () => json<CtyStatus>("GET", "/cty"),
  updateCty: () => json<CtyStatus>("POST", "/cty/update"),
  ctyEntities: () => json<CtyEntityInfo[]>("GET", "/cty/entities"),
  watch: () => json<WatchEntry[]>("GET", "/watch"),
  saveWatch: (entries: WatchEntry[]) => json<WatchEntry[]>("PUT", "/watch", entries),
  updates: () => json<UpdateInfo>("GET", "/updates"),
  setUpdates: (enabled: boolean) => json<UpdateInfo>("PUT", "/updates", { enabled }),
  contests: () => json<ContestList>("GET", "/contests"),
  refreshContests: () => json<ContestList>("POST", "/contests/refresh"),
  mostWanted: () => json<MostWanted>("GET", "/mostwanted"),
  dxpeditions: () => json<DxpedList>("GET", "/dxpeditions"),
  refreshDxpeditions: () => json<DxpedList>("POST", "/dxpeditions/refresh"),
  saveDxpeditions: (list: DxpedPlanned[]) => json<DxpedList>("PUT", "/dxpeditions", list),
  pota: (force = false) => json<PotaList>("GET", force ? "/pota?force=1" : "/pota"),
  psk: () => json<PskView>("GET", "/psk"),
  savePsk: (c: PskConfig) => json<PskView>("PUT", "/psk", c),
  /** Band opening alerts: settings, connection state and what is heard now. */
  openings: () => json<OpeningsView>("GET", "/openings"),
  putOpenings: (c: OpeningsConfig) => json<OpeningsView>("PUT", "/openings", c),
  watchHits: () => json<WatchHit[]>("GET", "/watch/hits"),
  installCty: async (file: Blob) => (await request("POST", "/cty", undefined, file)).json() as Promise<CtyStatus>,

  cluster: () => json<ClusterSnapshot>("GET", "/cluster"),
  saveCluster: (c: ClusterConfig) => json<ClusterSnapshot>("PUT", "/cluster", c),
  clusterMine: () => json<Spot[]>("GET", "/cluster/mine"),
  clusterConnect: (connect: boolean) => json<null>("POST", "/cluster/connect", { connect }),
  clusterSend: (line: string) => json<null>("POST", "/cluster/send", { line }),
  clusterSpot: (b: { call: string; freq_khz: number; comment: string; qso_utc: number }) => json<{ line: string }>("POST", "/cluster/spot", b),
  qsl: () => json<QslOverview>("GET", "/qsl"),
  saveQsl: (config: QslConfig, secrets: QslSecrets) => json<QslOverview>("PUT", "/qsl", { config, secrets }),
  testQrzLogbook: (callsign: string) => json<{ callsign: string }>("POST", "/qsl/qrz/test", { callsign }),
  qslUpload: (service: QslService, location = "") => json<QslRun>("POST", `/qsl/upload/${service}`, { location }),
  qslClublogLotwConfirmed: () => json<QslRun>("POST", "/qsl/clublog/lotw-confirmed"),
  qslTargets: () => json<QslService[]>("GET", "/qsl/targets"),
  qslUploadQsos: (service: QslService, ids: number[]) => json<QslRun>("POST", `/qsl/upload/${service}/qsos`, { ids }),
  qslQueue: (service: QslService, from: string, to: string) => json<QslQueue>("GET", `/qsl/queue/${service}?from=${from}&to=${to}`),
  qslQueueUpload: (service: QslService, from: string, to: string, location = "") => json<QslRun>("POST", `/qsl/queue/${service}/upload`, { from, to, location }),
  qslQueueRemove: (service: QslService, ids: number[]) => json<{ removed: number }>("POST", `/qsl/queue/${service}/remove`, { ids }),
  qslDownload: (service: QslService | "lotw-credit") => json<QslDownload>("POST", `/qsl/download/${service}`),
  propagation: (refresh = false) => json<PropagationReport>("GET", `/propagation${refresh ? "?refresh=true" : ""}`),
};
