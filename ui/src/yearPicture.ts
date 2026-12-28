// The year-in-review picture: one image of a year's statistics, drawn on a canvas so it can
// be saved or copied as a PNG.

import { geoEquirectangular, geoGraticule10, geoPath } from "d3-geo";
import { land, borders } from "./mapData";
import type { LogStats } from "./types";

export const PICTURE_W = 1600;
export const PICTURE_H = 1380;

const PAD = 40;
const INNER = PICTURE_W - PAD * 2;
const MAP_TOP = 290;
const MAP_H = 608;
/** The map leaves out the far south and north, where there is next to nobody to work. */
const LAT_TOP = 84;
const LAT_BOTTOM = -60;
const FONT = 'system-ui, -apple-system, "Segoe UI", Roboto, sans-serif';

/** The app's current theme colours. */
function palette() {
  const css = getComputedStyle(document.documentElement);
  const v = (name: string) => css.getPropertyValue(name).trim();
  return {
    bg: v("--bg"), panel: v("--panel"), line: v("--line"), text: v("--text"), muted: v("--muted"),
    accent: v("--accent"), sea: v("--sea"), land: v("--land"), border: v("--border-line"), mark: v("--new"),
  };
}

const num = (n: number) => n.toLocaleString("en-US");
const day = (t: number) => new Date(t * 1000).toLocaleDateString("en-US", { month: "short", day: "numeric", timeZone: "UTC" });

/** Draws the picture for `year`. `filters` names the band and mode filters, empty for none. */
export function drawYearPicture(canvas: HTMLCanvasElement, stats: LogStats, year: string, filters: string) {
  canvas.width = PICTURE_W;
  canvas.height = PICTURE_H;
  const g = canvas.getContext("2d")!;
  const c = palette();

  const text = (s: string, x: number, y: number, size: number, color = c.text, weight = 400, align: CanvasTextAlign = "left", max?: number) => {
    g.font = `${weight} ${size}px ${FONT}`;
    g.fillStyle = color;
    g.textAlign = align;
    if (max !== undefined && g.measureText(s).width > max) {
      // A little smaller first, then cut short.
      for (let small = size - 1; small >= size * 0.8 && g.measureText(s).width > max; small--) g.font = `${weight} ${small}px ${FONT}`;
    }
    if (max !== undefined && g.measureText(s).width > max) {
      while (s && g.measureText(`${s}…`).width > max) s = s.slice(0, -1);
      s = `${s}…`;
    }
    g.fillText(s, x, y);
  };
  const box = (x: number, y: number, w: number, h: number) => {
    g.fillStyle = c.panel;
    g.fillRect(x, y, w, h);
    g.strokeStyle = c.line;
    g.lineWidth = 1;
    g.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);
  };

  g.fillStyle = c.bg;
  g.fillRect(0, 0, PICTURE_W, PICTURE_H);
  g.textBaseline = "alphabetic";

  // Heading. A call used only a handful of times (a guest operator, a typo) is left off.
  const calls = stats.station_calls.filter((s, i) => i === 0 || s.qsos >= stats.total_qsos / 100).slice(0, 3).map((s) => s.name).join(" / ");
  text(calls || "My log", PAD, 100, 76, c.text, 700, "left", 1000);
  text(`${year} in review`, PICTURE_W - PAD, 100, 54, c.accent, 600, "right");
  if (filters) text(filters, PICTURE_W - PAD, 134, 24, c.muted, 400, "right");

  // Headline numbers.
  const tiles: [number, string][] = [
    [stats.total_qsos, "QSOs"],
    [stats.unique_calls, "callsigns"],
    [stats.entities_worked, "DXCC entities"],
    [stats.new_entities.length, "new entities"],
    [stats.continents.length, "continents"],
    [stats.active_days, "days on the air"],
  ];
  const gap = 16;
  const tileW = (INNER - gap * (tiles.length - 1)) / tiles.length;
  tiles.forEach(([n, label], i) => {
    const x = PAD + i * (tileW + gap);
    box(x, 150, tileW, 120);
    text(num(n), x + tileW / 2, 217, 56, label === "new entities" ? c.mark : c.text, 700, "center");
    text(label, x + tileW / 2, 253, 24, c.muted, 400, "center");
  });

  drawMap(g, stats, c);
  text("Worked", PAD + 38, MAP_TOP + MAP_H - 18, 20, c.text);
  dot(g, PAD + 24, MAP_TOP + MAP_H - 25, 6, c.accent);
  if (stats.new_entities.length) {
    dot(g, PAD + 134, MAP_TOP + MAP_H - 25, 6, c.mark);
    text("New entity", PAD + 148, MAP_TOP + MAP_H - 18, 20, c.text);
  }

  // Three boxes: new entities, best DX, bands and modes.
  const top = MAP_TOP + MAP_H + 20;
  const h = PICTURE_H - top - 56;
  const w = (INNER - gap * 2) / 3;
  const head = (title: string, i: number) => {
    const x = PAD + i * (w + gap);
    box(x, top, w, h);
    text(title, x + 18, top + 36, 26, c.text, 700);
    return x + 18;
  };
  const inner = w - 36;
  const row = (i: number) => top + 72 + i * 31;
  const rows = 11;

  let x = head("New DXCC entities", 0);
  const fresh = stats.new_entities;
  if (!fresh.length) text("None this year", x, row(0), 22, c.muted);
  // Two columns once one is not enough; what doesn't fit is counted.
  const two = fresh.length > rows;
  const room = two ? rows * 2 : rows;
  const shown = fresh.length > room ? fresh.slice(0, room - 1) : fresh;
  const colW = two ? (inner - 16) / 2 : inner;
  shown.forEach((e, i) => text(e.name, x + Math.floor(i / rows) * (colW + 16), row(i % rows), 21, c.text, 400, "left", colW));
  if (fresh.length > shown.length) text(`and ${fresh.length - shown.length} more`, x + colW + 16, row(rows - 1), 21, c.muted);

  x = head("Best DX", 1);
  if (!stats.best_dx.length) text("No distances: QSOs need your grid square", x, row(0), 21, c.muted, 400, "left", inner);
  stats.best_dx.forEach((d, i) => {
    const y = top + 74 + i * 66;
    text(d.call, x, y, 26, c.text, 700, "left", inner - 200);
    text(`${num(Math.round(d.km))} km / ${num(Math.round(d.km / 1.609344))} mi`, x + inner, y, 21, c.accent, 600, "right");
    text([d.name, d.band, d.mode, day(d.time_on)].filter(Boolean).join(" · "), x, y + 26, 19, c.muted, 400, "left", inner);
  });

  x = head("QSOs by band", 2);
  const bands = stats.bands;
  const most = Math.max(1, ...bands.map((b) => b.qsos));
  const step = Math.min(30, (h - 120) / Math.max(1, bands.length));
  bands.forEach((b, i) => {
    const y = top + 70 + i * step;
    const size = Math.min(20, step - 2);
    text(b.band, x, y, size);
    g.fillStyle = c.accent;
    const full = inner - 150;
    g.fillRect(x + 70, y - size * 0.75, Math.max(2, (full * b.qsos) / most), size * 0.75);
    text(num(b.qsos), x + inner, y, size, c.text, 400, "right");
  });
  const groups = ["CW", "Phone", "Digital"]
    .map((name) => [name, stats.modes.filter((m) => m.group === name).reduce((sum, m) => sum + m.qsos, 0)] as const)
    .filter(([, n]) => n > 0)
    .map(([name, n]) => `${name} ${num(n)}`)
    .join("   ");
  text(groups, x, top + h - 20, 22, c.text, 600, "left", inner);

  const confirmed = stats.entities_confirmed;
  text(`${num(confirmed)} of the year's ${num(stats.entities_worked)} entities confirmed by LoTW or paper`, PAD, PICTURE_H - 20, 20, c.muted);
  text("Made with QRZero · qrzero.app", PICTURE_W - PAD, PICTURE_H - 20, 20, c.muted, 400, "right");
}

function dot(g: CanvasRenderingContext2D, x: number, y: number, r: number, fill: string) {
  g.beginPath();
  g.arc(x, y, r, 0, Math.PI * 2);
  g.fillStyle = fill;
  g.fill();
  g.strokeStyle = "#000";
  g.lineWidth = 0.75;
  g.stroke();
}

function drawMap(g: CanvasRenderingContext2D, stats: LogStats, c: ReturnType<typeof palette>) {
  const scale = INNER / (2 * Math.PI);
  const project = geoEquirectangular()
    .scale(scale)
    .translate([PICTURE_W / 2, MAP_TOP + (scale * LAT_TOP * Math.PI) / 180]);
  const mapH = Math.min(MAP_H, (scale * (LAT_TOP - LAT_BOTTOM) * Math.PI) / 180);
  const path = geoPath(project, g);
  g.save();
  g.beginPath();
  g.rect(PAD, MAP_TOP, INNER, mapH);
  g.clip();
  g.fillStyle = c.sea;
  g.fillRect(PAD, MAP_TOP, INNER, mapH);
  const trace = (shape: Parameters<typeof path>[0]) => {
    g.beginPath();
    path(shape);
  };
  trace(geoGraticule10());
  g.strokeStyle = c.line;
  g.lineWidth = 0.6;
  g.stroke();
  trace(land);
  g.fillStyle = c.land;
  g.fill();
  trace(borders);
  g.strokeStyle = c.border;
  g.lineWidth = 0.7;
  g.stroke();

  // The path to the farthest contact, along the great circle.
  const far = stats.best_dx[0];
  if (far) {
    trace({ type: "LineString", coordinates: [[far.my_lon, far.my_lat], [far.lon, far.lat]] });
    g.strokeStyle = c.accent;
    g.lineWidth = 2;
    g.setLineDash([7, 5]);
    g.stroke();
    g.setLineDash([]);
  }
  const at = (lon: number, lat: number, r: number, fill: string) => {
    const xy = project([lon, lat]);
    if (xy) dot(g, xy[0], xy[1], r, fill);
  };
  for (const p of stats.points) at(p.lon, p.lat, 2.5 + Math.min(6, Math.log2(p.qsos) * 0.8), c.accent);
  for (const e of stats.new_entities) if (e.lat || e.lon) at(e.lon, e.lat, 6, c.mark);
  g.restore();
  g.strokeStyle = c.line;
  g.lineWidth = 1;
  g.strokeRect(PAD + 0.5, MAP_TOP + 0.5, INNER - 1, mapH - 1);
}
