// Retakes the screenshots in README.md (docs/screenshots) from the real app, in dark mode, with a made-up log.
//
//   cd ui && npm run build && cd .. && cargo build -p qrzero-server   (the server embeds the built UI)
//   curl -o /tmp/cty.csv https://www.country-files.com/cty/cty.csv
//   node scripts/readme-screenshots.mjs /tmp/cty.csv [name ...]       (from the repo root)
//
// It starts a throwaway server on its own data folder with a demo log, a fake DX cluster, fake WSJT-X
// decodes and a fake rotator. Feeds that come from the internet (contests, DXpeditions, propagation,
// POTA, PSK Reporter, Most Wanted, the update check, LoTW) are answered with sample data. Names after the
// country file limit which pictures are written. It uses UDP port 2237, so close QRZero first.
import { createRequire } from "node:module";
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import net from "node:net";
import dgram from "node:dgram";

const root = resolve(import.meta.dirname, "..");
const require = createRequire(join(root, "ui", "package.json"));
const { chromium } = require("playwright");

const [ctyFile, ...only] = process.argv.slice(2);
if (!ctyFile) throw new Error("usage: node scripts/readme-screenshots.mjs cty.csv [name ...]");
const CTY = readFileSync(ctyFile, "utf8");
const out = join(root, "docs", "screenshots");
const work = mkdtempSync(join(tmpdir(), "qrzero-shots-"));
const PORT = 8198, CLUSTER_PORT = 7398, ROTOR_PORT = 4598;
const base = `http://127.0.0.1:${PORT}`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const want = (name) => !only.length || only.includes(name);

// ---- a fake DX cluster (telnet) ---------------------------------------------------------------------------
const clusterSockets = new Set();
const cluster = net.createServer((s) => {
  clusterSockets.add(s);
  s.on("close", () => clusterSockets.delete(s));
  s.on("error", () => {});
  s.write("Welcome to the demo cluster\r\nlogin: ");
  let buf = "";
  s.on("data", (d) => {
    buf += d;
    if (buf.includes("\n") && !s.greeted) {
      s.greeted = true;
      s.write("N0CALL de DEMO-1 >\r\n");
    }
  });
});
const spotLine = (spotter, khz, call, comment) => {
  const t = new Date().toISOString().slice(11, 16).replace(":", "") + "Z";
  return `DX de ${spotter}:`.padEnd(15) + khz.toFixed(1).padStart(9) + "  " + call.padEnd(12) + comment.padEnd(30) + t + "\r\n";
};
const spot = (spotter, khz, call, comment) => { for (const s of clusterSockets) s.write(spotLine(spotter, khz, call, comment)); };

// ---- WSJT-X datagrams (as in ui/e2e/smoke.spec.ts) --------------------------------------------------------
const qstr = (s) => { const b = Buffer.from(s, "utf8"); const l = Buffer.alloc(4); l.writeUInt32BE(b.length); return Buffer.concat([l, b]); };
const u32 = (n) => { const b = Buffer.alloc(4); b.writeUInt32BE(n); return b; };
const i32 = (n) => { const b = Buffer.alloc(4); b.writeInt32BE(n); return b; };
const bools = (...v) => Buffer.from(v.map(Number));
function wsjtx(kind, fields) {
  const head = Buffer.alloc(12);
  head.writeUInt32BE(0xadbccbda, 0); head.writeUInt32BE(2, 4); head.writeUInt32BE(kind, 8);
  return Buffer.concat([head, qstr("WSJT-X"), ...fields]);
}
function status() {
  const freq = Buffer.alloc(8); freq.writeBigUInt64BE(14_074_000n);
  return wsjtx(1, [freq, qstr("FT8"), qstr(""), qstr(""), qstr("FT8"), bools(false, false, true), u32(1500), u32(1500), qstr("N0CALL"), qstr("EN34"), qstr("")]);
}
function decode(timeMs, snr, message, hz = 1000) {
  const dt = Buffer.alloc(8); dt.writeDoubleBE(0.1);
  return wsjtx(2, [bools(true), u32(timeMs), i32(snr), dt, u32(hz), qstr("~"), qstr(message), bools(false, false)]);
}
const sock = dgram.createSocket("udp4");
const send = (p) => new Promise((ok, err) => sock.send(p, 2237, "127.0.0.1", (e) => (e ? err(e) : ok())));
const msOfDay = () => { const d = new Date(); return ((d.getUTCHours() * 60 + d.getUTCMinutes()) * 60 + d.getUTCSeconds()) * 1000; };

// ---- the demo log -----------------------------------------------------------------------------------------
let seed = 73;
const rnd = () => (seed = (seed * 48271) % 2147483647) / 2147483647;
const pick = (a) => a[Math.floor(rnd() * a.length)];
const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const sfx = (n) => Array.from({ length: n }, () => LETTERS[Math.floor(rnd() * 26)]).join("");

const entities = new Map(CTY.split(";").map((l) => l.trim()).filter(Boolean).map((l) => {
  const [prefix, name, dxcc, cont, cqz, ituz, lat, lon] = l.split(",");
  return [prefix.replace("*", ""), { name, dxcc, cont, cqz, ituz, lat: +lat, lon: -lon }];
}));
const grid = (lat, lon) => {
  const x = (lon + 180 + 360) % 360, y = Math.min(179.9, Math.max(0, lat + 90));
  return LETTERS[Math.floor(x / 20)] + LETTERS[Math.floor(y / 10)] + Math.floor((x % 20) / 2) + Math.floor(y % 10);
};
// prefix in the country file, call prefix to make, how often.
const PREFIXES = [["K", "K", 90], ["K", "W", 60], ["K", "N", 40], ["DL", "DL", 45], ["G", "G", 30], ["JA", "JA", 40], ["I", "I", 30], ["F", "F", 25], ["EA", "EA", 25], ["SP", "SP", 22], ["OK", "OK", 18], ["OH", "OH", 15], ["SM", "SM", 14], ["PA", "PA", 14], ["ON", "ON", 10], ["OE", "OE", 9], ["HB", "HB", 9], ["OZ", "OZ", 9], ["LA", "LA", 8], ["UA", "UA", 14], ["VE", "VE", 20], ["PY", "PY", 14], ["LU", "LU", 9], ["VK", "VK", 9], ["ZL", "ZL", 6], ["ZS", "ZS", 5], ["9A", "9A", 7], ["YO", "YO", 7], ["S5", "S5", 6], ["HA", "HA", 6], ["LZ", "LZ", 6], ["UR", "UR", 8], ["LY", "LY", 4], ["ES", "ES", 3], ["CT", "CT", 4], ["EI", "EI", 3], ["GM", "GM", 4], ["EA8", "EA8", 4], ["CN", "CN", 2], ["4X", "4X", 3], ["A6", "A6", 2], ["VU", "VU", 3], ["HS", "HS", 2], ["DU", "DU", 3], ["YB", "YB", 4], ["BY", "BY", 4], ["HL", "HL", 4], ["XE", "XE", 4], ["CM", "CO", 3], ["KP4", "KP4", 3], ["KH6", "KH6", 3], ["KL", "KL7", 2], ["YV", "YV", 2], ["CE", "CE", 2], ["HK", "HK", 2], ["TF", "TF", 1], ["P4", "P4", 1], ["FO", "FO5", 1], ["3B8", "3B8", 1], ["5Z", "5Z4", 1], ["VP9", "VP9", 1], ["PJ2", "PJ2", 1], ["JW", "JW", 1], ["FK", "FK8", 1], ["9M2", "9M2", 1], ["UA9", "UA9", 4]];
const BAG = PREFIXES.flatMap((p) => Array(p[2]).fill(p));
const BANDS = [["160m", 1.82], ["80m", 3.52], ["40m", 7.02], ["30m", 10.11], ["20m", 14.02], ["17m", 18.08], ["15m", 21.02], ["12m", 24.9], ["10m", 28.02], ["6m", 50.09]];
const BAND_BAG = [0, 1, 1, 2, 2, 2, 2, 3, 3, 4, 4, 4, 4, 4, 5, 5, 6, 6, 6, 7, 8, 8, 9];
const NAMES = ["Bob", "Klaus", "Taro", "Pedro", "Tom", "Ian", "Dave", "Luc", "Marco", "Matti", "Carlos", "Diego", "Johan", "Ivan", "Hans", "Piotr", "Jan", "Ivo", "Dan", "Ann", "Eva", "Jim"];
const STATES = ["MN", "WI", "IA", "IL", "TX", "CA", "NY", "FL", "WA", "OR", "CO", "AZ", "OH", "MI", "PA", "VA", "NC", "GA", "TN", "MO", "KS", "NE", "SD", "ND", "MT", "ID", "UT", "NV", "NM", "OK", "AR", "LA", "MS", "AL", "SC", "KY", "IN", "WV", "MD", "DE", "NJ", "CT", "RI", "MA", "VT", "NH", "ME", "WY"];
const DAY = 86_400_000;
const NOW = Date.now();
const stamp = (t) => { const s = new Date(t).toISOString(); return [s.slice(0, 10).replace(/-/g, ""), s.slice(11, 16).replace(":", "")]; };
const adif = (o) => Object.entries(o).filter(([, v]) => v !== "" && v !== undefined).map(([k, v]) => `<${k}:${Buffer.byteLength(String(v))}>${v}`).join("") + "<EOR>\n";

function qso(call, key, when, bandIndex, mode, extra = {}) {
  const e = entities.get(key);
  const [band, mhz] = BANDS[bandIndex];
  const [d, t] = stamp(when);
  const us = key === "K";
  const lat = us ? 30 + rnd() * 17 : e.lat + rnd() * 4 - 2;
  const lon = us ? -122 + rnd() * 48 : e.lon + rnd() * 6 - 3;
  const freq = mode === "FT8" ? [1.84, 3.573, 7.074, 10.136, 14.074, 18.1, 21.074, 24.915, 28.074, 50.313][bandIndex] : mhz + (mode === "SSB" ? 0.18 : 0) + rnd() * 0.03;
  const rst = mode === "CW" || mode === "RTTY" ? "599" : mode === "FT8" ? "-10" : "59";
  return {
    CALL: call, QSO_DATE: d, TIME_ON: t, BAND: band, FREQ: freq.toFixed(4), MODE: mode, RST_SENT: rst, RST_RCVD: rst,
    NAME: pick(NAMES), GRIDSQUARE: grid(lat, lon), COUNTRY: e.name, DXCC: e.dxcc, CONT: e.cont, CQZ: e.cqz, ITUZ: e.ituz,
    STATE: us ? pick(STATES) : "", ...extra,
  };
}

function demoLog() {
  const list = [];
  const calls = [];
  for (let i = 0; i < 1400; i++) {
    let call, key;
    if (calls.length && rnd() < 0.18) [call, key] = pick(calls);
    else {
      const [k, p] = pick(BAG);
      key = k;
      call = p + (/\d$/.test(p) ? "" : String(Math.floor(rnd() * 10))) + sfx(2 + Math.floor(rnd() * 2));
      calls.push([call, key]);
    }
    const age = Math.floor(rnd() ** 1.4 * 2400 * DAY) + DAY;
    const when = NOW - age;
    const mode = pick(["CW", "CW", "CW", "CW", "SSB", "SSB", "FT8", "FT8", "FT8", "RTTY"]);
    const extra = {};
    const r = rnd();
    if (r < 0.42) Object.assign(extra, { LOTW_QSL_SENT: "Y", LOTW_QSL_RCVD: "Y" });
    else if (r < 0.6) extra.LOTW_QSL_SENT = "Y";
    if (rnd() < 0.08) Object.assign(extra, { QSL_RCVD: "Y", QSL_SENT: "Y" });
    if (mode === "CW") {
      // Club members keep their number from one QSO to the next.
      const n = [...call].reduce((a, c) => a * 31 + c.charCodeAt(0), 7) >>> 0;
      if (n % 3 === 0) extra.SKCC = String(1000 + (n % 28000)) + ["", "", "", "C", "T", "S"][n % 6];
      if (n % 4 === 0) extra.CWOPS = String(1 + (n % 3200));
      if (n % 7 === 0) extra.NAQCC = String(100 + (n % 11000));
      if (n % 9 === 0) extra.FISTS = String(100 + (n % 19000));
    }
    list.push(qso(call, key, when, pick(BAND_BAG), mode, extra));
  }
  // CWT hours with ten or more contacts, so there are medals to show.
  for (let week = 1; week <= 9; week++) {
    const t = new Date(NOW - week * 7 * DAY);
    t.setUTCDate(t.getUTCDate() - ((t.getUTCDay() + 4) % 7));
    t.setUTCHours(13, 0, 0, 0);
    for (let i = 0; i < 12; i++) {
      const n = 100 + week * 40 + i;
      list.push(qso(`K${i % 10}${sfx(3)}`, "K", t.getTime() + i * 4 * 60_000, i % 2 ? 2 : 4, "CW", { CWOPS: String(n), CONTEST_ID: "CWOPS-CWT" }));
    }
  }
  // Some rarer entities for this year's Marathon.
  [["3B8", "3B8MRU"], ["KH6", "KH6YX"], ["ZS", "ZS1BZ"], ["FO", "FO5EH"], ["UA", "UA6SRP"], ["9A", "9A7YDX"], ["5H", "5H3MK"], ["HS", "HS8SFQ"], ["DU", "DU8FAY"], ["P4", "P40LZ"]]
    .forEach(([k, c], i) => list.push(qso(c, k, NOW - (i + 2) * 17 * DAY, 4 + (i % 3), ["CW", "SSB", "FT8"][i % 3])));
  // The station shown in the QSO panel.
  [[330, 4, "CW", "Y"], [240, 2, "CW", "Y"], [140, 6, "SSB", "Y"], [62, 3, "CW", ""], [3, 3, "CW", ""]].forEach(([ago, b, m, c]) =>
    list.push(qso("OH2XYZ", "OH", NOW - ago * DAY, b, m, { NAME: "Martti", ...(c ? { LOTW_QSL_RCVD: "Y", LOTW_QSL_SENT: "Y" } : {}) })));
  return list.sort((a, b) => (a.QSO_DATE + a.TIME_ON).localeCompare(b.QSO_DATE + b.TIME_ON)).map(adif).join("");
}

// ---- a fake rotator (rotctld) ------------------------------------------------------------------------------
const rotor = net.createServer((s) => {
  s.on("error", () => {});
  s.on("data", (d) => { for (const line of String(d).split("\n")) if (/^\+?\\?(p|get_pos)/.test(line.trim())) s.write("41.000000\n0.000000\n"); else if (line.trim()) s.write("RPRT 0\n"); });
});

// ---- sample answers for the feeds that come from the internet -----------------------------------------------
const nowS = Math.floor(NOW / 1000);
const ent = (key) => { const e = entities.get(key); return { name: e.name, prefix: key, cont: e.cont, dxcc: +e.dxcc, lat: e.lat, lon: e.lon }; };
const need = (o = {}) => ({ new_call: true, new_call_band: true, new_dxcc: false, new_band: false, new_mode: false, ...o });
const worked = need({ new_call: false, new_call_band: false });
const iso = (days) => new Date(NOW + days * DAY).toISOString().slice(0, 10);
const dx = (call, from, to, key, n, note = "") => ({
  id: 0, manual: false, call, start: iso(from), end: iso(to), note, active: from <= 0, entity: entities.get(key).name, prefix: key, dxcc: +entities.get(key).dxcc,
  need: { new_dxcc: false, bands: [], modes: [], unknown: false, ...n }, needed: true, spot: null,
});
const contest = (title, from, hours, modes) => ({ title, start: nowS + from * 3600, end: nowS + (from + hours) * 3600, active: from <= 0, modes, link: "https://www.contestcalendar.com/", when: "" });
const pota = (id, call, khz, band, mode, ref, park, location, needed, age, parkWorked = false) => ({
  id, time: nowS - age, call, freq_hz: khz * 1000, band, mode, reference: ref, park, location, grid: "EN34", spotter: call.replace(/.$/, "X"), comment: "", entity: ent(location.startsWith("VE") ? "VE" : "K"), needed, park_worked: parkWorked, worked_today: false,
});
const psk = (call, key, khz, tune, band, mode, age, receivers, best, needed) => ({
  call, band, mode, freq_hz: khz * 1000, tune_hz: tune * 1000, first: nowS - age - 900, last: nowS - age, reports: receivers * 3, receivers,
  best_snr: best, last_snr: best - 4, last_receiver: pick(["K9ABC", "N4XYZ", "W0DEF", "VE3GHI"]), last_receiver_grid: pick(["EN52", "EM73", "EN35", "FN03"]), grid: grid(entities.get(key).lat, entities.get(key).lon), entity: ent(key), needed,
});
const bandsOf = () => [["80m-40m", "day", "Fair"], ["30m-20m", "day", "Good"], ["17m-15m", "day", "Good"], ["12m-10m", "day", "Fair"], ["80m-40m", "night", "Good"], ["30m-20m", "night", "Fair"], ["17m-15m", "night", "Poor"], ["12m-10m", "night", "Poor"]].map(([name, time, condition]) => ({ name, time, condition }));
function feeds() {
  return {
    "**/api/updates": { enabled: true, current: "1.3.2", update: null },
    "**/api/mostwanted": { ranks: { [entities.get("BS7").dxcc]: 9, [entities.get("3Y/b").dxcc]: 14, [entities.get("VK0H").dxcc]: 22, [entities.get("FT/w").dxcc]: 17, [entities.get("P5").dxcc]: 1, [entities.get("ZL9").dxcc]: 45 }, fetched_at: nowS, error: null },
    "**/api/dxpeditions": { items: [dx("VK0HM", -6, 8, "VK0H", { new_dxcc: true }), dx("FT5WW", -2, 20, "FT/w", { new_dxcc: true }), dx("FO5QS/P", -1, 12, "FO", { bands: ["160m", "80m", "17m"] }), dx("3Y0K", 12, 28, "3Y/b", { new_dxcc: true }), dx("PJ2T", 20, 27, "PJ2", { bands: ["160m", "12m"], modes: ["Digital"] })], fetched_at: nowS, error: null, url: "https://www.ng3k.com/Misc/adxo.html" },
    "**/api/contests": { items: [contest("RAC Winter Contest", -5, 24, ["CW", "PHONE"]), contest("YOTA Contest", -1, 12, ["CW", "PHONE"]), contest("CWops Test (CWT)", 30, 1, ["CW"]), contest("AGB New Year Snowball", 90, 3, ["CW", "PHONE", "DIGITAL"]), contest("SARTG New Year RTTY Contest", 100, 3, ["DIGITAL"]), contest("ARRL RTTY Roundup", 160, 30, ["DIGITAL"]), contest("North American QSO Party, CW", 320, 12, ["CW"])], fetched_at: nowS, error: null, url: "https://www.contestcalendar.com/" },
    "**/api/propagation*": { data: { source: "N0NBH", updated: "", updated_utc: new Date(NOW).toISOString(), values: { solarflux: "152", sunspots: "96", aindex: "6", kindex: "2", xray: "B7.1", solarwind: "412.0", magneticfield: "3.1", geomagfield: "QUIET", signalnoise: "S1-S2", muf: "24.8" }, bands: bandsOf(), vhf: [{ name: "vhf-aurora", location: "northern_hemi", condition: "Band Closed" }, { name: "E-Skip", location: "europe_6m", condition: "Band Closed" }] }, fetched_at: new Date(NOW).toISOString(), error: null },
    "**/api/pota*": { fetched_at: nowS, error: null, spots: [pota(8, "K4SWL", 14044, "20m", "CW", "US-3378", "Pisgah National Forest", "US-NC", need({ new_call: false }), 40), pota(7, "N9MM", 7032, "40m", "CW", "US-4238", "Kettle Moraine State Forest", "US-WI", need(), 120), pota(6, "W1ABC", 14244, "20m", "SSB", "US-0001", "Acadia National Park", "US-ME", worked, 200, true), pota(5, "VE3XYZ", 14074, "20m", "FT8", "CA-0369", "Algonquin Provincial Park", "VE-ON", need({ new_band: true }), 310), pota(4, "KD0PQ", 10116, "30m", "CW", "US-2525", "Itasca State Park", "US-MN", worked, 420, true), pota(3, "WA7LNW", 18085, "17m", "CW", "US-0075", "Zion National Park", "US-UT", need(), 600), pota(2, "K8RAT", 7190, "40m", "SSB", "US-0020", "Cuyahoga Valley National Park", "US-OH", need(), 780)] },
    "**/api/psk": { config: { enabled: true, calls: ["VK0HM", "FT5WW", "FO5QS/P"], minutes: 30, host: "mqtt.pskreporter.info", port: 1883 }, state: "connected to mqtt.pskreporter.info", connected: true, spots: [psk("VK0HM", "VK0H", 14075.6, 14074, "20m", "FT8", 25, 14, -3, need({ new_dxcc: true })), psk("FT5WW", "FT/w", 18102.1, 18100, "17m", "FT8", 80, 9, -8, need({ new_dxcc: true })), psk("FO5QS/P", "FO", 10106.0, 10106.0, "30m", "CW", 210, 4, 18, need({ new_band: true })), psk("VK0HM", "VK0H", 10106.5, 10106.5, "30m", "CW", 640, 3, 12, need({ new_dxcc: true })), psk("FT5WW", "FT/w", 24916.3, 24915, "12m", "FT8", 1100, 2, -17, need({ new_dxcc: true }))] },
  };
}

// ---- server and browser -----------------------------------------------------------------------------------
const server = spawn(join(root, "target", "debug", "qrzero-server"), ["--data-dir", join(work, "data"), "--bind", `127.0.0.1:${PORT}`, "--token", "demo"], { stdio: "ignore" });
const headers = { "x-qrzero-token": "demo" };
const api = async (method, path, body) => {
  const r = await fetch(`${base}/api${path}`, { method, headers: { ...headers, ...(body !== undefined ? { "content-type": "application/json" } : {}) }, body: body !== undefined ? JSON.stringify(body) : undefined });
  if (!r.ok) throw new Error(`${method} ${path}: ${r.status} ${await r.text()}`);
  return r.headers.get("content-type")?.includes("json") ? r.json() : null;
};
async function waitUp() {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${base}/`)).ok) return; } catch { /* not yet */ } await sleep(200); }
  throw new Error("server did not start");
}

const dark = { theme: "dark", fontSize: 13, dateFormat: "iso", localTime: false, freqUnit: "mhz", confirmDelete: true, soundOnLog: false, panelButtons: {}, rst: {} };
const tabs = (...panes) => ({ kind: "tabs", panes, active: panes[0] });
const split = (dir, sizes, ...children) => ({ kind: "split", dir, sizes, children });
const BOTTOM = ["log", "ftx", "cluster", "bandmap", "awards", "needed", "spottedme"];
const mainLayout = (bottom = "log", side = "lookup", right = "map") => ({
  root: split("col", [0.56, 0.44],
    split("row", [0.52, 0.24, 0.24],
      split("col", [0.6, 0.4], tabs("entry"), tabs("worked", "notes", "clubs")),
      { ...tabs("lookup", "watch", "dxped"), active: side },
      { ...tabs("map", "rotator", "propagation"), active: right }),
    { ...tabs(...BOTTOM), active: bottom }),
  popped: [], locked: false,
});

let browser;
/** A dark window of the given size and pane layout, ready to use. */
async function open(width, height, layout = mainLayout(), routes = {}) {
  const ctx = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 2, colorScheme: "dark" });
  await ctx.addInitScript(([d, ws]) => {
    localStorage.setItem("qrzero.display", JSON.stringify(d));
    if (ws) localStorage.setItem("qrzero.workspace", JSON.stringify({ ws }));
  }, [dark, layout]);
  for (const [url, json] of Object.entries({ ...feeds(), ...routes })) await ctx.route(url, (r) => (r.request().method() === "GET" ? r.fulfill({ json }) : r.continue()));
  const page = await ctx.newPage();
  await page.goto(`${base}/?token=demo`);
  await page.locator(".topbar").getByRole("button", { name: "Menu" }).waitFor();
  await page.locator(".ws-group").first().waitFor();
  await sleep(1200);
  return page;
}
const shoot = async (target, name) => { if (want(name)) { await target.screenshot({ path: join(out, `${name}.png`) }); console.log(name); } };
const menu = async (page, item) => {
  await page.locator(".topbar").getByRole("button", { name: "Menu" }).click();
  await page.locator(".topbar").getByRole("menuitem", { name: item }).click();
};
const group = (page, tab) => page.locator(".ws-group", { has: page.getByRole("tab", { name: tab, exact: true }) }).last();
const dialog = (page, name) => page.getByRole("dialog", { name });
const workCall = async (page, call) => {
  await page.getByTestId("call").fill(call);
  await page.getByTestId("call").press("Tab");
  await sleep(900);
};
/** A shot failing should not lose the others. */
const failed = [];
async function step(names, fn) {
  if (!names.split(" ").some(want)) return;
  try { await fn(); } catch (e) { failed.push(names); console.error(`FAILED ${names}: ${e.message.split("\n").slice(0, 4).join(" | ")}`); }
  for (const c of browser.contexts()) await c.close();
}

async function setup() {
  const page = await (await browser.newContext({ viewport: { width: 940, height: 640 }, deviceScaleFactor: 2, colorScheme: "dark" })).newPage();
  await page.goto(`${base}/?token=demo`);
  const wizard = dialog(page, "QRZero setup");
  const next = () => wizard.getByRole("button", { name: "Next" }).click();
  const skip = () => wizard.getByRole("button", { name: "Skip" }).click();
  await wizard.getByLabel("Callsign", { exact: true }).fill("n0call");
  await wizard.getByLabel(/Previous callsigns/).fill("n0old");
  await shoot(wizard, "wizard-1-callsign");
  await next();
  await skip();
  await wizard.getByRole("heading", { name: "Home location" }).waitFor();
  await wizard.getByLabel("Grid").fill("EN34");
  await shoot(wizard, "wizard-3-location");
  await next();
  await wizard.getByRole("heading", { name: "Equipment" }).waitFor();
  await wizard.getByLabel("Name", { exact: true }).fill("IC-7610");
  await wizard.getByLabel("Power W").fill("100");
  await wizard.getByRole("button", { name: "Add" }).click();
  await wizard.getByRole("cell", { name: "IC-7610" }).waitFor();
  await shoot(wizard, "wizard-4-equipment");
  await next();
  await wizard.getByRole("heading", { name: "Entry fields" }).waitFor();
  await wizard.getByLabel(/General \/ DX/).check();
  await shoot(wizard, "wizard-5-fields");
  await next();
  await skip();
  await skip();
  await wizard.getByRole("button", { name: "Start logging" }).click();
  await page.getByText("N0CALL · Home").waitFor();
  await page.context().close();

  const log = (await api("GET", "/logs"))[0].id;
  await fetch(`${base}/api/cty`, { method: "POST", headers, body: CTY });
  const loc = (await api("GET", `/logs/${log}/locations`))[0].id;
  const r = await fetch(`${base}/api/logs/${log}/import?location_id=${loc}`, { method: "POST", headers, body: new Blob([demoLog()]) });
  if (!r.ok) throw new Error("import failed: " + (await r.text()));
  for (const [kind, name, fields] of [["antenna", "Hex beam", { MODEL: "6-band hex beam", BANDS: "20m,17m,15m,12m,10m,6m" }], ["antenna", "Inverted-L", { MODEL: "Inverted L over radials", BANDS: "160m,80m,40m,30m" }], ["amplifier", "Linear 1 kW", { MODEL: "Solid-state 1 kW", POWER_W: "1000" }], ["rotator", "Rotator", { MODEL: "Yaesu-style controller" }]])
    await api("POST", `/locations/${loc}/equipment`, { kind, name, fields });
  await api("PUT", `/logs/${log}/notes/OH2XYZ`, { text: "Martti, runs a big CW station. QSL via bureau only. Promised a sked on 40m next autumn." });
  const cur = await api("GET", "/integrations");
  await api("PUT", "/integrations", { ...cur.config, rotator_enabled: true, rotator_kind: "rotctld", rotator_tcp: `127.0.0.1:${ROTOR_PORT}` });
  await api("PUT", "/watch", [
    { id: 0, kind: "entity", value: String(entities.get("VK0H").dxcc), name: entities.get("VK0H").name, bands: [], modes: [], note: "need it on any band", enabled: true },
    { id: 0, kind: "prefix", value: "VP8", name: "", bands: ["20m", "17m"], modes: ["CW"], note: "pileup splits up 5", enabled: true },
    { id: 0, kind: "call", value: "JT1AA", name: "", bands: [], modes: [], note: "", enabled: true },
  ]);
  await api("PUT", "/cluster", { nodes: [{ name: "DEMO-1", host: "127.0.0.1", port: CLUSTER_PORT, login: "N0CALL", password: "", commands: [] }], auto_connect: false, spot_max_minutes: 30, spot_comment: "" });
  await api("POST", "/cluster/connect", { connect: true });
  await sleep(1500);
  for (const s of [["DL8LAS-#", 14025.2, "N0CALL", "CW 28 dB 22 WPM CQ"], ["G4XYZ", 7012.0, "N0CALL", "tnx qso"], ["OH2BH", 14025.1, "N0CALL/P", ""], ["JA1ABC", 21027.6, "N0CALL", "loud"],
    ["W1XYZ", 14025.0, "VK0HM", "up 1 TNX QSL"], ["K3LR", 14195.0, "ZD7XX", "UP 5 big pileup"], ["DL2XYZ", 18073.5, "CE0YHF", "CW UP 1"], ["N2NT", 28025.0, "ZL9HR", "CW up 2"], ["K1TTT", 14022.0, "VP8XX", "CW up 5"],
    ["VE7XX", 14025.8, "FT5WW", "CW"], ["W9ZN", 14074.0, "JT1AA", "FT8 -12 dB"], ["KC1XX", 7005.0, "VK9DX", "CW"], ["W3LPL", 14012.0, "OH2XYZ", "CW 24 dB CQ"], ["N4ZZ", 14046.0, "PY0FF", "CW up 2"], ["K5ZD", 10108.0, "TF3ABC", "CW"]]) {
    spot(...s);
    await sleep(120);
  }
  await sleep(1500);
  return { log, loc };
}

async function decodes() {
  await send(status());
  const period = Math.floor(msOfDay() / 15000) * 15000;
  const groups = [
    [["-19", "CQ YB1AA OI33", 2298], ["-13", "CQ F5ABC JN18", 1125], ["-22", "CQ VK3ABC QF22", 1107], ["-16", "N0CALL EA8QQ KL28", 1214], ["-5", "CQ PY2XYZ GG66", 746], ["-20", "CQ JA2ABC PM84", 1909]],
    [["-7", "CQ W7ABC DN26", 1985], ["-8", "CQ HB9ABC JN47", 1723], ["-17", "N0CALL ZS6QQ -12", 610], ["-14", "CQ OK1ZZ JN89", 2520], ["-6", "CQ DX T33Z RI39", 1279], ["-9", "CQ CE0YHF DG52", 749]],
    [["-3", "CQ A61AB LL75", 1480], ["-9", "CQ EA8AB IL18", 880], ["-14", "N0CALL ZS6ABC R-10", 1210], ["-6", "CQ SP5ABC KO02", 2210], ["-17", "CQ TF3ABC HP94", 1650], ["-11", "CQ 9A2AB JN85", 1030]],
  ];
  for (const [i, g] of groups.entries()) for (const [snr, m, hz] of g) await send(decode(period - (groups.length - 1 - i) * 15000, +snr, m, hz));
  await sleep(600);
}

async function shots({ log }) {
  await step("main-window station-panel worked-before map", async () => {
    let page = await open(1600, 1000);
    await workCall(page, "OH2XYZ");
    await shoot(page, "main-window");
    await shoot(group(page, "Station"), "station-panel");
    await shoot(group(page, "Worked before"), "worked-before");
    // The map needs a station: pick one through the shared entry form.
    page = await open(1600, 900, { root: split("row", [0.3, 0.7], tabs("entry"), tabs("map")), popped: [], locked: false });
    await workCall(page, "VK3ABC");
    await shoot(group(page, "Map"), "map");
  });
  await step("station-new-dxcc", async () => {
    const page = await open(1600, 1000);
    await workCall(page, "FT5WW");
    await shoot(group(page, "Station"), "station-new-dxcc");
  });
  await step("notes", async () => {
    const page = await open(900, 700, { root: split("col", [0.5, 0.5], tabs("entry"), tabs("notes")), popped: [], locked: false });
    await workCall(page, "OH2XYZ");
    await shoot(group(page, "Notes"), "notes");
  });
  await step("update-notice", async () => {
    const page = await open(1600, 700, mainLayout(), { "**/api/updates": { enabled: true, current: "1.3.2", update: { version: "1.4.0", url: "https://github.com/nreed97/QRZero/releases" } } });
    // The notice waits a while after start before asking; this asks now.
    await page.evaluate(() => window.dispatchEvent(new Event("qrzero-updates-changed")));
    await page.locator(".update-notice").waitFor();
    await shoot(page.locator(".topbar"), "update-notice");
  });
  await step("rotator propagation", async () => {
    let page = await open(1600, 1000, mainLayout("log", "lookup", "rotator"));
    await workCall(page, "OH2XYZ");
    await sleep(1500);
    await shoot(group(page, "Rotator"), "rotator");
    page = await open(1600, 1400, mainLayout("log", "lookup", "propagation"));
    await workCall(page, "JA1XYZ");
    await shoot(group(page, "Propagation"), "propagation");
  });
  await step("spotted-me cluster needed-now band-map contests", async () => {
    for (const [pane, tab, name, h] of [["spottedme", "Spotted me", "spotted-me", 240], ["cluster", "Cluster", "cluster", 420], ["needed", "Needed now", "needed-now", 420], ["bandmap", "Band map", "band-map", 620], ["contests", "Contests", "contests", 360]]) {
      const page = await open(1400, h, { root: tabs(pane), popped: [], locked: false });
      if (name === "band-map") { await page.locator(".ws-body select").first().selectOption("20m"); await sleep(500); }
      await shoot(group(page, tab), name);
    }
  });
  await step("watch-list dxpeditions pota-spots psk-reporter", async () => {
    for (const [pane, tab, name, w, h] of [["watch", "Watch list", "watch-list", 1100, 440], ["dxped", "DXpeditions", "dxpeditions", 900, 300], ["pota", "POTA spots", "pota-spots", 1400, 320], ["psk", "PSK Reporter", "psk-reporter", 1400, 260]]) {
      const page = await open(w, h, { root: tabs(pane), popped: [], locked: false });
      await shoot(group(page, tab), name);
    }
  });
  await step("ftx-monitor ftx-callboxes ftx-alerts", async () => {
    const page = await open(1200, 620, { root: tabs("ftx"), popped: [], locked: false });
    await decodes();
    const ftx = group(page, "FTx monitor");
    await shoot(ftx, "ftx-monitor");
    const options = async () => { const b = ftx.getByRole("button", { name: "Options" }); if ((await b.getAttribute("aria-expanded")) !== "true") await b.click(); };
    await options();
    await ftx.getByLabel("Call boxes").check();
    await page.keyboard.press("Escape");
    await page.setViewportSize({ width: 1200, height: 340 });
    await shoot(ftx, "ftx-callboxes");
    await page.setViewportSize({ width: 900, height: 800 });
    await options();
    await ftx.getByRole("menuitem", { name: "Alerts and filters…" }).click();
    await shoot(dialog(page, "FTx alerts and filters"), "ftx-alerts");
    await options().catch(() => {});
  });
  await step("awards awards-marathon awards-skcc awards-cwops awards-naqcc awards-fists", async () => {
    const page = await open(1600, 620, { root: tabs("awards"), popped: [], locked: false });
    const g = group(page, "Awards");
    for (const [button, name] of [["DXCC", "awards"], ["Marathon", "awards-marathon"], ["SKCC", "awards-skcc"], ["CWops", "awards-cwops"], ["NAQCC", "awards-naqcc"], ["FISTS", "awards-fists"]]) {
      await g.getByRole("button", { name: button, exact: true }).click();
      await sleep(900);
      await shoot(g, name);
    }
  });
  await step("log-menu qso-editor layout-menu", async () => {
    let page = await open(1400, 560, { root: tabs("log"), popped: [], locked: false });
    const row = page.locator(".grid-row").nth(3);
    await row.click({ button: "right", position: { x: 500, y: 8 } });
    await shoot(page, "log-menu");
    await page.keyboard.press("Escape");
    const popup = page.waitForEvent("popup");
    await row.dblclick();
    const editor = await popup;
    await editor.setViewportSize({ width: 640, height: 780 });
    await editor.getByLabel("Call", { exact: true }).waitFor();
    await sleep(800);
    await shoot(editor, "qso-editor");
    await editor.close();
    page = await open(1400, 820);
    await page.getByRole("button", { name: /^Layout/ }).click();
    const box = await page.getByRole("menu").boundingBox();
    if (want("layout-menu")) { await page.screenshot({ path: join(out, "layout-menu.png"), clip: { x: Math.max(0, box.x - 120), y: 0, width: Math.min(box.width + 140, 1400 - Math.max(0, box.x - 120)), height: Math.min(820, box.y + box.height + 12) } }); console.log("layout-menu"); }
  });
  await step("import export help help-search", async () => {
    const page = await open(1600, 1000);
    await menu(page, "Import ADIF…");
    await shoot(page.getByRole("dialog"), "import");
    await page.keyboard.press("Escape");
    await page.locator(".grid-row").first().click();
    await menu(page, "Export ADIF…");
    await page.getByLabel("Folder").fill("C:\\Users\\N0CALL\\Documents");
    await page.getByText(/QSOs? will be exported/).waitFor();
    await shoot(page.getByRole("dialog"), "export");
    await page.keyboard.press("Escape");
    await page.keyboard.press("F1");
    await sleep(800);
    await shoot(page, "help");
    await page.getByPlaceholder(/Search the guide/i).fill("needed");
    await sleep(500);
    await shoot(page, "help-search");
  });
  await step("statistics statistics-map", async () => {
    const page = await open(1400, 900);
    await menu(page, "Statistics…");
    const d = dialog(page, "Statistics");
    await d.getByLabel("Statistics summary").waitFor();
    await sleep(800);
    await shoot(d, "statistics");
    await d.getByRole("tab", { name: "Map" }).click();
    await sleep(800);
    await shoot(d, "statistics-map");
  });
  await step("settings-general settings-backups settings-keyboard settings-equipment settings-awards settings-modes settings-radios settings-udp settings-cluster settings-alerts settings-search settings-entry-fields entry-cw-clubs", async () => {
    const page = await open(1100, 740);
    await menu(page, "Settings…");
    const d = page.getByRole("dialog").first();
    for (const [section, name] of [["General", "settings-general"], ["Backups", "settings-backups"], ["Keyboard", "settings-keyboard"], ["Equipment", "settings-equipment"], ["Awards", "settings-awards"], ["Modes", "settings-modes"], ["Radios and programs", "settings-radios"], ["UDP connections", "settings-udp"], ["DX cluster", "settings-cluster"], ["Alerts", "settings-alerts"]]) {
      await d.getByRole("button", { name: section, exact: true }).click();
      await sleep(700);
      // The demo's own temporary folder would look odd in the picture.
      if (name === "settings-backups") await page.evaluate((w) => { for (const i of document.querySelectorAll("input")) if (i.value.startsWith(w)) i.value = "C:\\Users\\N0CALL\\AppData\\Roaming\\QRZero\\backups"; }, work);
      await shoot(d, name);
    }
    await d.getByRole("button", { name: "General", exact: true }).click();
    await page.getByLabel("Search settings").fill("alert");
    await shoot(d, "settings-search");
    await page.getByLabel("Search settings").fill("");
    await d.getByRole("button", { name: "Entry fields", exact: true }).click();
    await d.getByRole("button", { name: "CW", exact: true }).click();
    page.on("dialog", (q) => void q.accept());
    await d.getByRole("button", { name: "Set up fields for CW" }).click();
    await d.getByRole("button", { name: "CW clubs", exact: true }).click();
    await sleep(500);
    await shoot(d, "settings-entry-fields");
    await d.getByRole("button", { name: "Close", exact: true }).click();
    await page.setViewportSize({ width: 1800, height: 740 });
    await workCall(page, "7L6OSO");
    await page.getByLabel("SKCC").fill("7748S");
    await shoot(group(page, "New QSO"), "entry-cw-clubs");
    // Put the general layout back for the pictures that follow.
    await menu(page, "Settings…");
    await d.getByRole("button", { name: "Entry fields", exact: true }).click();
    await d.getByRole("button", { name: "CW *" }).click();
    await d.getByRole("button", { name: "Use the main layout" }).click();
    await sleep(800);
  });
  await step("spot-dialog", async () => {
    const [d, t] = stamp(Date.now() - 60_000);
    await api("POST", `/logs/${log}/qsos`, { location_id: null, fields: { CALL: "VK0HM", QSO_DATE: d, TIME_ON: t, BAND: "20m", MODE: "CW", FREQ: "14.0252" } });
    const page = await open(1400, 700, { root: tabs("log"), popped: [], locked: false });
    await page.locator(".grid-row", { hasText: "VK0HM" }).first().click({ button: "right" });
    await page.getByRole("menuitem", { name: /Spot .* to the cluster/ }).click();
    await page.getByRole("dialog").getByLabel("Comment").fill("CW up 1, good signal");
    await shoot(page.getByRole("dialog"), "spot-dialog");
  });
  await step("qsl-online qsl-paper qsl-lotw-new", async () => {
    const found = await api("POST", `/logs/${log}/qsos/search`, { filter: {}, limit: 60 });
    await api("POST", "/qsos/mark", { ids: found.rows.slice(0, 36).map((r) => r.id), fields: { QSL_SENT: "Q" } });
    let page = await open(1200, 900);
    await menu(page, /^QSL Queue/);
    await dialog(page, "QSL").locator(".paper-queue tbody tr").first().waitFor();
    await sleep(800);
    await shoot(dialog(page, "QSL"), "qsl-paper");
    await page.keyboard.press("Escape");
    await menu(page, /^QSL:/);
    await dialog(page, "QSL").getByRole("button", { name: "QRZ Logbook" }).click();
    await sleep(500);
    await shoot(dialog(page, "QSL"), "qsl-online");
    const overview = await api("GET", "/qsl");
    const gained = (award, name, column) => ({ award, key: name, name, column, before: { lotw: false, paper: false, eqsl: false } });
    overview.downloads = { lotw: { at: nowS, running: false, received: 9, confirmed: 9, unmatched: [], unmatched_count: 0, auto: false, error: null, new_awards: [gained("dxcc", "Canary Islands", "40m"), gained("dxcc", "Namibia", "80m"), gained("was", "New Jersey", "15m"), gained("waz", "Zone 33", "40m"), gained("waz", "Zone 38", "80m"), gained("wpx", "2E5", "20m"), gained("wpx", "EA8", "40m"), gained("wac", "Africa", "80m"), gained("itu", "Zone 36", "40m")] } };
    page = await open(1200, 900, mainLayout(), { "**/api/qsl": overview });
    await menu(page, /^QSL:/);
    await dialog(page, "QSL").getByRole("button", { name: "LoTW", exact: true }).click();
    await sleep(800);
    await shoot(dialog(page, "QSL"), "qsl-lotw-new");
  });
}

try {
  cluster.listen(CLUSTER_PORT, "127.0.0.1");
  rotor.listen(ROTOR_PORT, "127.0.0.1");
  await waitUp();
  browser = await chromium.launch({ executablePath: process.env.PW_CHROMIUM });
  const demo = await setup();
  await shots(demo);
  await browser.close();
} finally {
  server.kill();
  cluster.close();
  rotor.close();
  for (const s of clusterSockets) s.destroy();
  sock.close();
  rmSync(work, { recursive: true, force: true });
}
if (failed.length) { console.error("failed:", failed.join("; ")); process.exit(1); }
process.exit(0);
