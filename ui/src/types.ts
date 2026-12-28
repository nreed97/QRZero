export type Fields = Record<string, string>;

export interface Log { id: number; name: string; qso_count: number }
export interface StationCallsign { id: number; log_id: number; callsign: string; is_default: boolean; archived: boolean }
export interface Location { id: number; log_id: number; name: string; is_default: boolean; fields: Fields }
export interface Qso { id: number; log_id: number; location_id: number | null; fields: Fields }

export interface QsoFilter {
  call?: string;
  /** Exact call, plus portable forms of its base call (DL1ABC finds DL1ABC/P). */
  exact_call?: string;
  bands?: string[];
  modes?: string[];
  from?: number;
  to?: number;
  station_callsigns?: string[];
  location_ids?: number[];
  dxcc?: number;
  fields?: Fields;
  ids?: number[];
}

export interface WorkedBefore {
  call_count: number;
  recent: Qso[];
  call_slots: [string, string][];
  dxcc: number | null;
  dxcc_count: number;
  dxcc_bands: string[];
  dxcc_modes: string[];
}

export interface Entity { name: string; prefix: string; dxcc: number | null; cont: string; cq: number; itu: number; lat: number; lon: number }

export interface LookupResult {
  /** The call looked up, uppercase. */
  call: string;
  worked: WorkedBefore;
  entity: Entity | null;
  station: Fields | null;
  source: string | null;
  error: string | null;
  /** The operator's station note for the base call. */
  note: string | null;
}

export interface ImportReport {
  imported: number;
  duplicates: number;
  rejected: number;
  added_callsigns: string[];
  messages: string[];
}

export interface Settings {
  qrz_enabled: boolean;
  qrz_username: string;
  qrz_password_set: boolean;
  hamqth_enabled: boolean;
  hamqth_username: string;
  hamqth_password_set: boolean;
  /** Services to try, best first: "qrz", "hamqth". */
  lookup_order: string[];
  /** Look a call up by itself when it's typed into the QSO panel. */
  lookup_on_entry: boolean;
}

/** What a lookup service is called, and the settings that belong to it. */
export const LOOKUP_SERVICES = [
  { id: "qrz", name: "QRZ.com", enabled: "qrz_enabled", username: "qrz_username", passwordSet: "qrz_password_set" },
  { id: "hamqth", name: "HamQTH", enabled: "hamqth_enabled", username: "hamqth_username", passwordSet: "hamqth_password_set" },
] as const;

export type EquipmentKind = "rig" | "antenna" | "amplifier" | "rotator" | "other";
export interface Equipment { id: number; location_id: number; kind: EquipmentKind; name: string; fields: Fields; sort: number }

/** A frequency source the entry panel can follow: a controlled rig, a WSJT-X instance or an N1MM radio. */
export interface Radio {
  key: string;
  name: string;
  source: "rig" | "wsjtx" | "n1mm";
  can_tune: boolean;
  connected: boolean;
  freq_hz: number;
  mode: string;
  rig_mode: string;
  data: boolean;
  tx: boolean;
  /** In split: receiving on freq_hz, transmitting on tx_freq_hz. */
  split: boolean;
  tx_freq_hz: number;
  error: string | null;
}

export interface Needed { new_call: boolean; new_call_band: boolean; new_dxcc: boolean; new_band: boolean; new_mode: boolean; new_grid?: boolean }

export interface FtxDecode {
  seq: number;
  instance: string;
  time: string;
  snr: number;
  dt: number;
  df: number;
  mode: string;
  message: string;
  call: string | null;
  to: string | null;
  grid: string | null;
  cq: boolean;
  cq_target: string | null;
  to_me: boolean;
  band: string | null;
  freq_hz: number;
  entity: Entity | null;
  needed: Needed | null;
  /** A DX Marathon country or zone not yet worked this year, while Marathon alerts are on. */
  marathon?: Spot["marathon"];
  low_confidence: boolean;
  /** Short label of the instance it came from, e.g. "Slice A · WSJT-X". */
  source: string;
  slice: string | null;
  /** 0..7, stable per instance: picks the --src-N colour. */
  color_index: number;
  /** Id of the watch list entry this station matches. */
  watched?: number | null;
  /** Our own transmission that period, not a decode: message is what was sent, df the Tx offset. */
  tx?: boolean;
}

/** A Configure request to WSJT-X; anything left out stays as it is. */
export interface FtxConfigure {
  mode?: string;
  tr_period?: number;
  rx_df?: number;
  dx_call?: string;
  dx_grid?: string;
  /** Regenerate Tx1-Tx6, as Generate Std Msgs does. */
  generate_messages?: boolean;
}

export interface FtxInstance {
  id: string;
  dial_freq: number;
  band: string | null;
  mode: string;
  de_call: string;
  de_grid: string;
  dx_call: string;
  dx_grid: string;
  /** The report WSJT-X will send. */
  report: string;
  transmitting: boolean;
  tx_enabled: boolean;
  decoding: boolean;
  /** Being sent now, or next (empty from programs older than WSJT-X 2.1). */
  tx_message: string;
  rx_df: number;
  tx_df: number;
  /** The Tx watchdog has stopped transmitting. */
  tx_watchdog: boolean;
  /** Seconds this program's decodes are off by, when that is enough to hurt (positive: late). */
  clock_off: number | null;
  /** Seconds, 0 when not sent. */
  tr_period: number;
  sub_mode: string;
  fast_mode: boolean;
  special_op_mode: number;
  program: string;
  configuration_name: string;
  slice: string | null;
  rig_key: string | null;
  rig_name: string | null;
  source: string;
  color_index: number;
}

export interface Integrations {
  wsjtx_enabled: boolean;
  wsjtx_listen: string;
  wsjtx_multicast: string;
  wsjtx_forward: string[];
  wsjtx_auto_log: boolean;
  wsjtx_highlight: boolean;
  n1mm_enabled: boolean;
  n1mm_listen: string;
  n1mm_auto_log: boolean;
  /** Look up auto-logged QSOs and fill in what they left blank. */
  auto_log_lookup: boolean;
  rotator_enabled: boolean;
  /** "pst" (PstRotatorAz), "rotctld" (Hamlib) or "gs232" (Yaesu GS-232). */
  rotator_kind: string;
  rotator_addr: string;
  rotator_tcp: string;
  rotator_serial: string;
  rotator_baud: number;
  rotator_serve: boolean;
  rotator_serve_addr: string;
}

export interface IntegrationStatus { wsjtx: string | null; n1mm: string | null; rotator: string | null }
export interface CtyStatus { entities: number; age_days: number | null; file: string | null }

export interface Spot {
  seq: number;
  received: number;
  time: string;
  spotter: string;
  call: string;
  freq_hz: number;
  band: string | null;
  mode: string;
  comment: string;
  /** Where the DX listens when the comment says ("UP 5", "QSX 14.205"). */
  tx_freq_hz?: number | null;
  entity: Entity | null;
  /** Where the spotter is. */
  spotter_entity?: Entity | null;
  needed: Needed | null;
  /** The award goals the spot meets (Settings, Awards); null until the log's awards are counted. */
  goals?: GoalHit[] | null;
  /** A DX Marathon country or zone not yet worked this year, while Marathon alerts are on. */
  marathon?: { country: boolean; zone: boolean } | null;
  /** Id of the watch list entry this station matches. */
  watched?: number | null;
}

/** One award cell a spot would fill: new, or worked but not confirmed. */
export interface GoalHit { award: AwardKind; key: string; column: string; status: "new" | "worked" }
/** Push alerts through ntfy. */
export interface NtfyConfig { enabled: boolean; server: string; topic: string; needed: boolean; level: number; watch: boolean; openings: boolean; priority: number; repeat_min: number }
export interface NtfyView { config: NtfyConfig; has_token: boolean; status: { at: number | null; sent: number; error: string | null } }
/** Band opening alerts: what to watch and how much it takes. */
export interface OpeningRule { band: string; continent: string; prefix: string }
export interface OpeningsConfig { enabled: boolean; rules: OpeningRule[]; grid: string; reach: number; stations: number; receivers: number; minutes: number; quiet_min: number; popup: boolean; sound: boolean; host: string; port: number }
export interface Opening { at: number; band: string; area: string; stations: number; receivers: number; heard: { call: string; country: string; freq_hz: number; mode: string }[] }
export interface OpeningsView { config: OpeningsConfig; state: string; connected: boolean; grid: string; reports_5min: number; rules: { band: string; area: string; stations: number; receivers: number; open: boolean }[]; recent: Opening[] }
/** What cluster spots are flagged for. */
export interface Goals { awards: AwardKind[]; new_bands: boolean; new_modes: boolean; unconfirmed: boolean; bands: string[]; modes: string[]; counts: { lotw: boolean; paper: boolean; eqsl: boolean }; marathon: boolean }

export interface ClusterNode { name: string; host: string; port: number; login: string; password: string; commands: string[] }
export interface ClusterConfig { nodes: ClusterNode[]; auto_connect: boolean; spot_max_minutes: number; spot_comment: string }
export interface ClusterSnapshot { home?: Entity | null; config: ClusterConfig; state: string; connected: boolean; spots: Spot[]; lines: string[] }

/** A QSO waiting to be sent to a service. */
export interface QueueRow { id: number; call: string; date: string; time: string; band: string; mode: string; station: string }
export interface QslQueue { total: number; rows: QueueRow[] }
export interface QslRun { at: number; running: boolean; uploaded: number; duplicates: number; rejected: string[]; error: string | null }
export interface QslLogLine { at: number; text: string }
export interface LotwMapping { callsign: string; location_id: number; station_location: string }
export interface QslConfig {
  qrz_live_delay_min: number;
  clublog_live_delay_min: number;
  eqsl_live_delay_min: number;
  qrz_enabled: boolean;
  qrz_since: string;
  qrz_calls: string[];
  clublog_enabled: boolean;
  clublog_since: string;
  clublog_email: string;
  clublog_calls: string[];
  tqsl_path: string;
  lotw_since: string;
  lotw: LotwMapping[];
  lotw_username: string;
  lotw_rcvd_since: string;
  eqsl_enabled: boolean;
  eqsl_since: string;
  eqsl_username: string;
  eqsl_nickname: string;
  eqsl_calls: string[];
  eqsl_rcvd_since: string;
  clublog_rcvd_since: string;
  confirm_daily: boolean;
  lotw_download_enabled: boolean;
  lotw_download_interval_min: number;
  lotw_use_log_qth: boolean;
}
export type QslService = "qrz" | "clublog" | "lotw" | "eqsl";
/** An award cell a download confirmed that its service had not confirmed before. */
export interface NewConfirm { award: AwardKind; key: string; name: string; column: string; before: { lotw: boolean; paper: boolean; eqsl: boolean } }
export interface QslDownload { at: number; running: boolean; received: number; confirmed: number; unmatched: string[]; unmatched_count: number; new_awards: NewConfirm[]; auto: boolean; error: string | null }
export interface QslOverview {
  config: QslConfig;
  secrets: { qrz_calls: string[]; clublog_password: boolean; lotw_password: boolean; eqsl_password: boolean };
  pending: { qrz: number; clublog: number; eqsl: number; lotw: { mapping: LotwMapping; pending: number }[] };
  runs: Partial<Record<QslService, QslRun>>;
  logs: Partial<Record<QslService, QslLogLine[]>>;
  downloads: Partial<Record<QslService | "lotw-credit", QslDownload>>;
  tqsl: { path: string | null; found: boolean; locations: string[] };
}
export interface QslSecrets { qrz_keys?: Record<string, string>; clublog_password?: string; lotw_password?: string; eqsl_password?: string }

export type AwardKind = "dxcc" | "was" | "waz" | "wpx" | "wac" | "itu" | "vucc" | "iota" | "counties";
export type AwardStatus = "worked" | "confirmed" | "verified";
export type HintStatus = "new" | "worked" | "confirmed";
/** `deleted`: a deleted DXCC entity, which counts toward DXCC totals but not the Honor Roll. */
export interface AwardRow { key: string; name: string; cells: Record<string, AwardStatus>; deleted?: boolean }
export interface AwardColumn { key: string; worked: number; confirmed: number; verified: number }
/** WAS Triple Play: states confirmed through LoTW on each mode group since 2009, and on all three. */
export interface TriplePlay { cw: number; phone: number; digital: number; all: number }
/** The first QSO of a year with one DX Marathon country or zone. */
export interface BestTime {
  name: string;
  lat: number;
  lon: number;
  /** Kilometres from home. */
  distance: number | null;
  /** How far around the country the QSOs counted reach, km; 0: the country alone. */
  radius: number;
  country_qsos: number;
  qsos: number;
  near: { name: string; qsos: number }[];
  bands: { band: string; hours: { days: number; qsos: number; calls: string[] }[] }[];
  /** Days on the air in each UTC hour. */
  on_air: number[];
  bets: { band: string; from: number; to: number; days: number }[];
}

export interface MarathonHit { key: string; name: string; call: string; date: string; id: number; cw: boolean; phone: boolean; digital: boolean }
export interface Marathon { year: number; years: number[]; countries: MarathonHit[]; zones: MarathonHit[]; missing_zones: number[]; score: number }
export interface AwardTable { award: AwardKind; columns: AwardColumn[]; rows: AwardRow[]; total: number; triple_play?: TriplePlay }
/** One CWT hour: QSOs logged, different call-and-band contacts (what counts), QSOs just outside the hour. */
export interface CwtSession { date: string; hour: number; qsos: number; contacts: number; near: number; point: boolean }
export interface CwtYear { year: number; sessions: number; points: number; extra: number; medal: string; next: number; detail: CwtSession[] }
/** SKCC award with endorsement levels (Centurion, Tribune, Senator). */
export interface ClubLevel { key: string; name: string; rule: string; count: number; step: number; level: number; next: number; achieved: string | null; bands: Record<string, number>; note: string | null }
export interface ClubAwards {
  skcc: { members: number; awards: ClubLevel[] };
  cwops: {
    members: number;
    years: { year: number; aca: number; acma: number | null }[];
    cma_bands: Record<string, number>;
    cma_total: number;
    dxcc: number;
    dxcc_bands: Record<string, number>;
    was: number;
    was_bands: Record<string, number>;
  };
  naqcc: { members: number; awards: ClubLevel[] };
  fists: {
    members: number;
    points: number;
    home: number;
    abroad: number;
    unknown: number;
    tiers: { key: string; name: string; points_needed: number; earned: boolean; to_go: number; achieved: string | null }[];
    was: number;
    was_bands: Record<string, number>;
  };
  cwt: { per_point: number; thresholds: [number, number, number]; years: CwtYear[] };
}
/** What a QSO would add to one award: its row and the cells it falls in (mixed, mode group, band). */
export interface AwardHint { award: AwardKind; key: string; name: string; cells: { column: string; status: HintStatus }[] }

/** DXCC slots of one entity: per band (row), the status of CW, Phone and Digital. */
export interface SlotGrid { bands: string[]; cells: HintStatus[][] }

/** A DXCC slot clicked in the slots grid: Worked before lists every QSO in it, whatever the call. */
export interface SlotPick { dxcc: number; name: string; band: string; group: "CW" | "Phone" | "Digital" }

/** A station note, stored under the base call. Times are Unix seconds. */
export interface Note {
  call: string;
  text: string;
  created_at: number;
  updated_at: number;
}

export type WatchKind = "call" | "prefix" | "entity";
export interface WatchEntry { id: number; kind: WatchKind; value: string; name: string; bands: string[]; modes: string[]; note: string; enabled: boolean }
export interface WatchHit {
  seq: number;
  entry_id: number;
  label: string;
  note: string;
  call: string;
  freq_hz: number;
  band: string | null;
  mode: string;
  grid: string | null;
  country: string | null;
  source: "cluster" | "ftx";
  detail: string;
  time: number;
  last_seen: number;
}
export interface DxpedNeed { unknown: boolean; new_dxcc: boolean; bands: string[]; modes: string[] }
export interface DxpedSpot { call: string; freq_hz: number; band: string | null; mode: string; comment: string; grid: string | null; time: number }
export interface DxpedSquare { band: string; group: "CW" | "PHONE" | "DIGITAL"; worked: boolean; spot: DxpedSpot | null }
export interface DxpedItem {
  /** Only hand-added ones have an id. */
  id: number;
  manual: boolean;
  call: string;
  /** YYYY-MM-DD, empty for no date. */
  start: string;
  end: string;
  note: string;
  active: boolean;
  entity: string | null;
  prefix: string | null;
  dxcc: number | null;
  need: DxpedNeed;
  needed: boolean;
  spot: DxpedSpot | null;
  slots: DxpedSquare[];
}
export interface DxpedList { items: DxpedItem[]; fetched_at: number | null; error: string | null; url: string }
/** Club Log's Most Wanted: DXCC entity code to rank (1 is the most wanted). */
export interface MostWanted { ranks: Record<string, number>; fetched_at: number | null; error: string | null }
export interface DxpedPlanned { id: number; call: string; start: string; end: string; note: string }
export interface ContestItem {
  title: string;
  /** Unix seconds (UTC). */
  start: number;
  end: number;
  active: boolean;
  /** "CW", "PHONE" and/or "DIGITAL"; empty when the contest's name doesn't say. */
  modes: string[];
  link: string;
  /** The dates as the calendar words them. */
  when: string;
}
export interface ContestList { items: ContestItem[]; fetched_at: number | null; error: string | null; url: string }
export interface CtyEntityInfo { prefix: string; name: string; dxcc: number | null; cont: string }

/** N0NBH solar data as /api/propagation returns it. */
export interface SolarData {
  source: string;
  updated: string;
  updated_utc: string | null;
  /** Simple readings by the feed's element name ("solarflux", "kindex", ...). */
  values: Record<string, string>;
  bands: { name: string; time: string; condition: string }[];
  vhf: { name: string; location: string; condition: string }[];
}
export interface PropagationReport { data: SolarData | null; fetched_at: string | null; error: string | null }

export type UdpEvent = "qso_logged" | "radio" | "rotator" | "lookup" | "relay_wsjtx" | "relay_n1mm";
export type UdpFormat = "n1mm_radio" | "n1mm_contact" | "adif" | "json" | "pst" | "template";
export interface UdpConnection {
  id: number;
  name: string;
  enabled: boolean;
  host: string;
  port: number;
  event: UdpEvent;
  format: UdpFormat;
  template: string;
  /** Radio events: only this radio (by name); empty for all. */
  radio: string;
}
export interface RunStatus { ok: boolean; text: string }
export interface StartupApp { id: number; enabled: boolean; path: string; args: string; skip_if_running: boolean }

export interface UpdateInfo { enabled: boolean; current: string; update: { version: string; url: string } | null }

export interface LogStats {
  total_qsos: number;
  unique_calls: number;
  entities_worked: number;
  entities_confirmed: number;
  /** The summary as plain text, ready to copy. */
  text: string;
  /** Places worked, biggest first: a 4-character grid square, or an entity's middle when the QSO has no grid. */
  points: { lat: number; lon: number; qsos: number; label: string }[];
  active_days: number;
  /** For the year picture: entities first worked in the period (oldest first), the farthest contacts and the user's own calls. */
  new_entities: { name: string; call: string; time_on: number; confirmed: boolean; lat: number; lon: number }[];
  best_dx: { call: string; name: string; km: number; time_on: number; band: string; mode: string; lat: number; lon: number; my_lat: number; my_lon: number }[];
  station_calls: { name: string; qsos: number }[];
  bands: { band: string; qsos: number; entities: number }[];
  modes: { mode: string; group: string; qsos: number }[];
  continents: { cont: string; qsos: number; entities: number }[];
  /** Years and bands with QSOs; they don't change with the filters. */
  years_available: number[];
  bands_available: string[];
}

/** What the Statistics window counts. Dates are YYYY-MM-DD (UTC), both included; empty means no limit. */
export interface StatsFilter { from: string; to: string; band: string; mode: string }

/** One activator on the POTA spot list. */
export interface PotaSpot {
  id: number;
  /** Unix seconds. */
  time: number;
  call: string;
  freq_hz: number;
  band: string | null;
  mode: string;
  reference: string;
  park: string;
  location: string;
  grid: string | null;
  spotter: string;
  comment: string;
  entity: Entity | null;
  needed: Needed | null;
  /** The park is in the log already (any call, band or mode). */
  park_worked: boolean;
  /** This call from this park, band and mode is in the log since 0000z today. */
  worked_today: boolean;
}
/** The PSK Reporter feed settings: which transmitting stations to look for. */
export interface PskConfig { enabled: boolean; calls: string[]; minutes: number; host: string; port: number }
/** One station on one band and mode, from its PSK Reporter reception reports. */
export interface PskSpot {
  call: string;
  band: string | null;
  mode: string;
  freq_hz: number;
  /** Where a click tunes: the dial frequency for FT8 and the other digital modes. */
  tune_hz: number;
  /** Unix seconds of the first and latest report. */
  first: number;
  last: number;
  reports: number;
  receivers: number;
  best_snr: number | null;
  last_snr: number | null;
  last_receiver: string;
  last_receiver_grid: string;
  grid: string;
  entity: Entity | null;
  needed: Needed | null;
}
export interface PskView { config: PskConfig; state: string; connected: boolean; spots: PskSpot[] }
export interface PotaList { spots: PotaSpot[]; fetched_at: number | null; error: string | null }

export interface FolderPlace {
  name: string;
  path: string;
}

/** A folder's subfolders, from /fs/dirs, plus the places and drives the chooser offers. */
export interface DirListing {
  path: string;
  parent: string | null;
  dirs: string[];
  default_dir: string;
  places: FolderPlace[];
  drives: FolderPlace[];
}

/** How to ask for a confirmation (`qrzero_core::chase::Route`). */
export type ChaseRoute = "upload" | "oqrs" | "check" | "card" | "maybe_oqrs" | "unknown" | "wait" | "asked" | "no_qsl";

export interface ChaseCandidate {
  id: number;
  call: string;
  date: string;
  band: string;
  mode: string;
  fills: string[];
  ask: { route: ChaseRoute; how: string; why: string };
  sent: string[];
  matched: string[];
  qsl_via: string;
  card_sent: boolean;
  oqrs: boolean;
}

export interface ChaseEntity {
  dxcc: number;
  name: string;
  deleted: boolean;
  new_entity: boolean;
  modes: string[];
  bands: string[];
  candidates: ChaseCandidate[];
}

export interface ChaseList {
  entities: ChaseEntity[];
  new_entities: number;
  mode_slots: number;
  band_slots: number;
  five_short: Record<string, number>;
  lotw_users_date: string | null;
}
