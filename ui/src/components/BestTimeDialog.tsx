import { useEffect, useState } from "react";
import { api } from "../api";
import { fmtDistance, gridToLatLon, type LatLon } from "../geo";
import { fmtUtc, greylineOverlap, sunTimes } from "../sun";
import type { BestTime, CtyEntityInfo } from "../types";
import Modal from "./Modal";
import "./BestTimeDialog.css";

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const HOURS = Array.from({ length: 24 }, (_, h) => h);
const KM_PER_MI = 1.609344;

const two = (h: number) => String(h).padStart(2, "0");
const label = (e: CtyEntityInfo) => `${e.name} (${e.prefix})`;

/** The entity typed: its listed label, else its prefix, else the start of its name. */
function match(list: CtyEntityInfo[], text: string): CtyEntityInfo | undefined {
  const t = text.trim().toLowerCase();
  if (!t) return undefined;
  return (
    list.find((e) => label(e).toLowerCase() === t) ??
    list.find((e) => e.prefix.toLowerCase() === t) ??
    list.find((e) => e.name.toLowerCase().startsWith(t))
  );
}

/** How the sun stands at a place in each UTC hour: up, down, or rising or setting (the grey line). */
function sunStrip(date: Date, pos: LatLon): ("day" | "night" | "grey")[] {
  const t = sunTimes(date, pos);
  const minute = (d: Date) => (((d.getTime() / 6e4) % 1440) + 1440) % 1440;
  return HOURS.map((h) => {
    if (!t.rise || !t.set) return t.polar === "day" ? "day" : "night";
    const rise = minute(t.rise), set = minute(t.set), mid = h * 60 + 30;
    // An hour within half an hour of sunrise or sunset, allowing for midnight.
    const near = (m: number) => Math.min(Math.abs(mid - m), 1440 - Math.abs(mid - m)) <= 45;
    if (near(rise) || near(set)) return "grey";
    return (rise < set ? mid > rise && mid < set : mid > rise || mid < set) ? "day" : "night";
  });
}

const times = (date: Date, pos: LatLon) => {
  const t = sunTimes(date, pos);
  return t.rise && t.set ? `sunrise ${fmtUtc(t.rise)}, sunset ${fmtUtc(t.set)}` : t.polar === "day" ? "sun up all day" : "no sunrise";
};

/** Best time to try a country: the bands and UTC hours at which the log has reached it or its part of the world. */
export default function BestTimeDialog({ logId, grid, units, dxcc, onClose }: { logId: number; grid: string; units: "km" | "mi"; dxcc: number; onClose: () => void }) {
  const [list, setList] = useState<CtyEntityInfo[] | null>(null);
  const [text, setText] = useState("");
  const [target, setTarget] = useState(dxcc);
  const [area, setArea] = useState("");
  const [month, setMonth] = useState("");
  const [mode, setMode] = useState("mixed");
  const [data, setData] = useState<BestTime | null>(null);
  const [err, setErr] = useState("");

  useEffect(() => {
    api.ctyEntities().then(
      (all) => {
        // One entry per DXCC code: the WAE-only areas share their parent's.
        const seen = new Set<number>();
        const byCode = all.filter((e) => e.dxcc !== null && !seen.has(e.dxcc) && seen.add(e.dxcc));
        setList(byCode);
        const first = byCode.find((e) => e.dxcc === dxcc);
        if (first) setText(label(first));
      },
      (e) => setErr(e.message),
    );
  }, [dxcc]);

  useEffect(() => {
    if (!target) return;
    let live = true;
    setErr("");
    const radius = area === "" ? "" : String(Math.round(Number(area) * (units === "mi" ? KM_PER_MI : 1)));
    api
      .bestTime(logId, { dxcc: target, grid, radius, mode, month })
      .then((d) => live && setData(d))
      .catch((e) => live && (setData(null), setErr(e.message)));
    return () => {
      live = false;
    };
  }, [logId, grid, units, target, area, mode, month]);

  const type = (value: string) => {
    setText(value);
    // Choosing from the list fills the whole label: go straight away.
    const hit = list?.find((e) => label(e) === value);
    if (hit?.dxcc) setTarget(hit.dxcc);
  };
  const submit = () => {
    const hit = list && match(list, text);
    if (hit?.dxcc) {
      setText(label(hit));
      setTarget(hit.dxcc);
      setErr("");
    } else if (text.trim()) setErr(`No country matches "${text.trim()}".`);
  };

  // The sun on the date it is now, or the middle of the month chosen.
  const now = new Date();
  const date = month ? new Date(Date.UTC(now.getUTCFullYear(), Number(month) - 1, 15)) : now;
  const home = gridToLatLon(grid);
  const there = data ? { lat: data.lat, lon: data.lon } : null;
  const overlap = home && there ? greylineOverlap(date, home, there) : [];
  const top = data ? Math.max(1, ...data.bands.flatMap((b) => b.hours.map((c) => c.days))) : 1;
  const busiest = data ? Math.max(1, ...data.on_air) : 1;
  const heat = (n: number, max: number) => (n ? { background: `color-mix(in srgb, var(--accent) ${Math.round(20 + 80 * Math.sqrt(n / max))}%, var(--panel-2))` } : undefined);
  const nowHour = now.getUTCHours();

  const sunRow = (who: string, pos: LatLon) => (
    <tr className="bt-sun">
      <th scope="row">{who}</th>
      {sunStrip(date, pos).map((s, h) => (
        <td key={h} className={s} title={`${two(h)}Z, ${who.toLowerCase()}: ${s === "grey" ? "grey line" : s === "day" ? "daylight" : "dark"}`} />
      ))}
    </tr>
  );

  return (
    <Modal title="Best time to try" onClose={onClose} wide>
      <div className="stats-filters">
        <form onSubmit={(e) => (e.preventDefault(), submit())}>
          <input list="bt-countries" value={text} onChange={(e) => type(e.target.value)} onFocus={(e) => e.target.select()} placeholder="Country or prefix, then Enter" aria-label="Country to reach" autoFocus size={30} />
          <datalist id="bt-countries">{list?.map((e) => <option key={e.dxcc} value={label(e)} />)}</datalist>
        </form>
        <select value={area} onChange={(e) => setArea(e.target.value)} aria-label="Area" title="How far around the country to count your QSOs">
          <option value="">Area: automatic</option>
          <option value="0">Country only</option>
          {[1000, 2000, 3000].map((r) => <option key={r} value={r}>Within {r.toLocaleString()} {units}</option>)}
        </select>
        <select value={month} onChange={(e) => setMonth(e.target.value)} aria-label="Time of year" title="Count only QSOs made around one time of year">
          <option value="">All year</option>
          {MONTHS.map((m, i) => <option key={m} value={i + 1}>Around {m}</option>)}
        </select>
        <select value={mode} onChange={(e) => setMode(e.target.value)} aria-label="Mode">
          <option value="mixed">All modes</option>
          <option value="cw">CW</option>
          <option value="phone">Phone</option>
          <option value="digital">Digital</option>
        </select>
      </div>
      {err && <p className="error">{err}</p>}
      {!target && !err && <p className="muted">Pick a country to see when you have reached that part of the world.</p>}
      {target > 0 && !data && !err && <p className="muted">Counting…</p>}
      {data && (
        <>
          <p className="bt-basis">
            <b>{data.name}</b>
            {data.distance !== null && <> · {fmtDistance(data.distance, units)}</>}
            {" · "}
            {data.qsos === 0 ? (
              <>no QSOs {data.radius ? `within ${fmtDistance(data.radius, units)} of it` : "with it"} to go by</>
            ) : data.radius ? (
              <>
                from {data.qsos.toLocaleString()} QSOs within {fmtDistance(data.radius, units)} of it ({data.country_qsos.toLocaleString()} with {data.name})
              </>
            ) : (
              <>from {data.qsos.toLocaleString()} QSOs with it</>
            )}
            {data.radius > 0 && data.qsos > 0 && (
              <span className="muted">: {data.near.slice(0, 4).map((n) => `${n.name} ${n.qsos}`).join(", ")}{data.near.length > 4 ? `, ${data.near.length - 4} more` : ""}</span>
            )}
          </p>
          {data.bets.length > 0 && (
            <p className="bt-bets">
              <b>Try</b>{" "}
              {data.bets.map((b) => (
                <span key={b.band} className="bt-bet" title={`Worked on ${b.days} days in these hours`}>
                  {b.band} <span className="mono">{two(b.from)}-{two(b.to)}Z</span> <span className="muted">({b.days} {b.days === 1 ? "day" : "days"})</span>
                </span>
              ))}
            </p>
          )}
          <table className="bt-grid" aria-label={`Bands and hours for ${data.name}`}>
            <thead>
              <tr>
                <th>UTC</th>
                {HOURS.map((h) => <th key={h} className={h === nowHour ? "now" : ""}>{two(h)}</th>)}
              </tr>
              {home && sunRow("Sun here", home)}
              {there && sunRow("Sun there", there)}
            </thead>
            <tbody>
              {data.bands.map((b) => (
                <tr key={b.band}>
                  <th scope="row">{b.band}</th>
                  {b.hours.map((c, h) => (
                    <td
                      key={h}
                      className={h === nowHour ? "now" : ""}
                      style={heat(c.days, top)}
                      title={c.qsos ? `${b.band} ${two(h)}Z: ${c.days} ${c.days === 1 ? "day" : "days"}, ${c.qsos} ${c.qsos === 1 ? "QSO" : "QSOs"}\n${c.calls.join(", ")}` : `${b.band} ${two(h)}Z: nothing logged`}
                    >
                      {c.days || ""}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr title="Days you made any QSO in that hour: an empty column above may only mean you weren't on the air">
                <th scope="row">On air</th>
                {data.on_air.map((n, h) => <td key={h} style={heat(n, busiest)} title={`${two(h)}Z: on the air ${n} ${n === 1 ? "day" : "days"}`} />)}
              </tr>
            </tfoot>
          </table>
          <p className="muted small">
            {home && <>Here: {times(date, home)}. </>}
            There: {times(date, there!)}
            {month ? ` (mid ${MONTHS[Number(month) - 1]})` : " (today)"}.{" "}
            {overlap.length > 0 && <>Grey line at both ends: {overlap.map((o) => `${fmtUtc(o.from)}-${fmtUtc(o.to)}`).join(", ")}.</>}
          </p>
          <p className="muted small">
            Numbers are days you made a QSO on that band in that hour, from within {fmtDistance(1000, units)} of this location. In the sun rows, light is day, dark is night and amber is the grey line.
          </p>
        </>
      )}
      <div className="stats-bar">
        <button onClick={onClose}>Close</button>
      </div>
    </Modal>
  );
}
