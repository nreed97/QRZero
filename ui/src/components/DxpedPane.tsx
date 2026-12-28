import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import "../watch.css";
import "../dxped.css";
import { api } from "../api";
import { useColumnDrag } from "../columnDrag";
import { onLive } from "../live";
import { BANDS } from "../modes";
import { localGet, localSet } from "../prefs";
import type { DxpedItem, DxpedList, DxpedPlanned, DxpedSpot } from "../types";
import type { PaneActions } from "./SharedPanes";

const MODE_NAME: Record<string, string> = { CW: "CW", PHONE: "Phone", DIGITAL: "Digital" };
const COLS: [string, string, string?][] = [["call", "Call"], ["when", "When"], ["need", "New for you"], ["op", "This operation"], ["spot", "Last spot"], ["entity", "Entity", "wide"], ["note", "Note", "wide"]];
const blank = (): DxpedPlanned => ({ id: 0, call: "", start: "", end: "", note: "" });
const utc = (t: number) => new Date(t * 1000).toISOString().slice(11, 16);
// One formatter for every row: toLocaleDateString builds a new one on each call, which is slow.
const dayFormat = new Intl.DateTimeFormat("en-GB", { day: "2-digit", month: "short", timeZone: "UTC" });
const short = (d: string) => (d ? dayFormat.format(new Date(`${d}T00:00:00Z`)) : "");
const dates = (i: DxpedItem) => (i.start || i.end ? `${short(i.start)} - ${short(i.end)}` : "no dates");

function needText(i: DxpedItem): string {
  const n = i.need;
  if (n.unknown) return "?";
  if (n.new_dxcc) return "New DXCC";
  const parts = [];
  if (n.bands.length) parts.push(`Bands: ${n.bands.join(" ")}`);
  if (n.modes.length) parts.push(`Modes: ${n.modes.map((m) => MODE_NAME[m] ?? m).join(", ")}`);
  return parts.join("; ") || "Worked";
}

const GROUPS = ["CW", "PHONE", "DIGITAL"] as const;
const CARD_BANDS = ["160m", "80m", "60m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m"];
const BAND_ORDER = BANDS.map(([b]) => b);
const rowKey = (i: DxpedItem) => `${i.manual ? "m" : "f"}${i.id}-${i.call}-${i.start}`;

/** "3 slots · 2 new on now": what this operation is in the log for, and what is on now that isn't. */
function opText(i: DxpedItem): { worked: string; open: number } {
  const n = i.slots.filter((s) => s.worked).length;
  return { worked: n ? `${n} slot${n === 1 ? "" : "s"}` : "not worked", open: i.slots.filter((s) => s.spot && !s.worked).length };
}

/** The band and mode grid of one operation. */
function Scorecard({ item, onSpot }: { item: DxpedItem; onSpot: (s: DxpedSpot, qsy: boolean) => void }) {
  const extra = item.slots.map((s) => s.band).filter((b) => !CARD_BANDS.includes(b));
  const bands = [...new Set([...CARD_BANDS, ...extra])].sort((a, b) => BAND_ORDER.indexOf(a) - BAND_ORDER.indexOf(b));
  const at = new Map(item.slots.map((s) => [`${s.band} ${s.group}`, s]));
  const counted = item.start || item.end
    ? `QSOs ${item.start ? `from ${short(item.start)}` : "up"} to ${item.end ? short(item.end) : "now"}, with a day to spare`
    : "QSOs from any date";
  return (
    <div className="dxcc-slots" aria-label={`${item.call} scorecard`}>
      <div className="ah-title">{item.call}: W worked, * spotted in the last 30 minutes, shaded is on now. {counted}{item.call.length <= 3 ? `; any ${item.call} call, as the calendar gives only the prefix` : ""}.</div>
      <table>
        <thead>
          <tr>
            <th />
            {bands.map((b) => <th key={b}>{b.replace(/(?<![cm])m$/, "")}</th>)}
          </tr>
        </thead>
        <tbody>
          {GROUPS.map((g) => (
            <tr key={g}>
              <th>{g === "DIGITAL" ? "DIG" : g === "PHONE" ? "PH" : g}</th>
              {bands.map((b) => {
                const s = at.get(`${b} ${g}`);
                const spot = s?.spot;
                const what = `${b} ${MODE_NAME[g]}: ${s?.worked ? "worked" : "not worked"}`;
                return (
                  <td
                    key={b}
                    className={[s?.worked && "worked", spot && "now pick"].filter(Boolean).join(" ")}
                    title={spot ? `${what}. ${spot.call} spotted on ${(spot.freq_hz / 1000).toFixed(1)} at ${utc(spot.time)}z (click to fill in, double-click to tune too)` : what}
                    onClick={spot ? () => onSpot(spot, false) : undefined}
                    onDoubleClick={spot ? () => onSpot(spot, true) : undefined}
                  >{s?.worked ? "W" : spot ? "*" : ""}</td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** DXpeditions on the air or coming up, marked with what each would be new for. */
export default function DxpedPane({ act, refreshKey }: { act: PaneActions; refreshKey?: number }) {
  const [list, setList] = useState<DxpedList | null>(null);
  const [onlyNeeded, setOnlyNeeded] = useState(() => localGet("qrzero.dxped", { only: false }).only);
  const colDrag = useColumnDrag("qrzero.dxpedCols", COLS.map((c) => c[0]), useRef(null));
  const sized = Object.keys(colDrag.widths).length > 0;
  const [draft, setDraft] = useState<DxpedPlanned | null>(null);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState("");
  const [err, setErr] = useState("");

  const load = useCallback(() => api.dxpeditions().then(setList).catch((e) => setErr((e as Error).message)), []);

  useEffect(() => {
    void load();
    const timer = window.setInterval(() => void load(), 60_000);
    const off = onLive((e) => {
      if (e.type === "watch_hit" || e.type === "cty") void load();
    });
    return () => {
      window.clearInterval(timer);
      off();
    };
  }, [load]);

  // The scorecards follow the log.
  useEffect(() => {
    if (refreshKey) void load();
  }, [load, refreshKey]);

  const refresh = async () => {
    setBusy(true);
    setErr("");
    try {
      setList(await api.refreshDxpeditions());
    } catch (e) {
      setErr((e as Error).message);
    }
    setBusy(false);
  };

  const mine = (): DxpedPlanned[] => (list?.items ?? []).filter((i) => i.manual).map(({ id, call, start, end, note }) => ({ id, call, start, end, note }));
  const save = async (next: DxpedPlanned[]) => {
    setErr("");
    try {
      setList(await api.saveDxpeditions(next));
      return true;
    } catch (e) {
      setErr((e as Error).message);
      return false;
    }
  };
  const commit = async () => {
    if (!draft || !draft.call.trim()) return setErr("Type the call.");
    if (draft.start && draft.end && draft.end < draft.start) return setErr("The end date is before the start.");
    if (await save([...mine(), draft])) setDraft(null);
  };

  const pickSpot = (s: DxpedSpot, qsy: boolean) => act.onPick({ call: s.call, grid: s.grid, band: s.band, mode: s.mode, freq_hz: s.freq_hz, qsy });
  const pick = (i: DxpedItem, qsy = false) =>
    i.spot ? pickSpot(i.spot, qsy) : act.onPick({ call: i.call, grid: null, band: null, mode: "", freq_hz: 0 });

  const shown = (list?.items ?? []).filter((i) => !onlyNeeded || i.needed || i.need.unknown);
  // On the air now first, needed ones ahead of the rest.
  shown.sort((a, b) => Number(b.active) - Number(a.active) || Number(b.needed) - Number(a.needed) || a.start.localeCompare(b.start) || a.call.localeCompare(b.call));

  return (
    <div className="watch-pane dxped-pane">
      <div className="panel-title">
        <span>DXpeditions</span>
        <span className="small muted">{list ? `${shown.length} shown` : ""}</span>
        <span className="spacer" />
        <label className="check small" title="Hide ones that would add nothing to your log">
          <input type="checkbox" checked={onlyNeeded} onChange={(e) => { setOnlyNeeded(e.target.checked); localSet("qrzero.dxped", { only: e.target.checked }); }} /> Needed only
        </label>
        <button className="tiny" onClick={() => void refresh()} disabled={busy} title="Read the DXpedition calendar again">{busy ? "Reading…" : "Refresh"}</button>
        <button className="tiny" onClick={() => setDraft(blank())} disabled={draft !== null}>Add call…</button>
      </div>
      {(err || list?.error) && <div className="watch-msg small err">{err || `${list?.error}. Showing the last list that was read.`}</div>}
      {draft && (
        <div className="watch-edit" onKeyDown={(e) => {
          if (e.key === "Enter" && (e.target as HTMLElement).tagName === "INPUT") void commit();
          if (e.key === "Escape") setDraft(null);
        }}>
          <div className="watch-edit-row">
            <input className="watch-value mono" value={draft.call} autoFocus placeholder="Call, e.g. VP8LP" aria-label="Call" onChange={(e) => setDraft({ ...draft, call: e.target.value.toUpperCase().replace(/\s/g, "") })} />
            <label className="small muted">From <input type="date" value={draft.start} onChange={(e) => setDraft({ ...draft, start: e.target.value })} /></label>
            <label className="small muted">To <input type="date" value={draft.end} onChange={(e) => setDraft({ ...draft, end: e.target.value })} /></label>
            <input className="watch-note" value={draft.note} placeholder="Note" aria-label="Note" onChange={(e) => setDraft({ ...draft, note: e.target.value })} />
            <button className="primary" onClick={() => void commit()}>Add</button>
            <button onClick={() => setDraft(null)}>Cancel</button>
          </div>
          <div className="small muted">Dates are UTC. Leave them empty to keep the call listed and alerting until you remove it.</div>
        </div>
      )}
      <div className="watch-list dxped-list">
        {list && shown.length === 0 && (
          <div className="watch-empty muted small">
            {list.items.length === 0
              ? "No DXpeditions listed yet. The calendar is read from NG3K's page when QRZero starts and every few hours after that; press Refresh to read it now, or add a call yourself."
              : "Nothing on the list would be new for you. Untick Needed only to see them all."}
          </div>
        )}
        {shown.length > 0 && (
          <table className={`watch-table hits${sized ? " sized" : ""}`}>
            <thead>
              <tr>
                {COLS.map(([key, label, cls]) => (
                  <th key={key} className={cls} style={colDrag.widths[key] ? { width: colDrag.widths[key] } : undefined}>
                    {label}
                    <span className="col-resize" onPointerDown={(e) => colDrag.resize(e, key)} onDoubleClick={() => colDrag.setWidth(key, 0)} title="Drag to resize, double-click to reset" />
                  </th>
                ))}
                <th />
              </tr>
            </thead>
            <tbody>
              {shown.map((i) => {
                const key = rowKey(i);
                const op = opText(i);
                return (
                <Fragment key={key}>
                <tr className={i.needed ? "need" : "dim"} onClick={() => { setOpen(key); pick(i); }} onDoubleClick={() => pick(i, true)} title={i.spot ? `Click to fill in ${i.spot.call}; double-click to tune too` : `Click to fill in ${i.call}`}>
                  <td className="mono watch-call">
                    <button className="dxped-open" aria-expanded={open === key} aria-label={`${i.call} bands and modes`} title="Show the bands and modes" onClick={(e) => { e.stopPropagation(); setOpen(open === key ? "" : key); }} onDoubleClick={(e) => e.stopPropagation()}>{open === key ? "\u25be" : "\u25b8"}</button>
                    {i.call}
                    {op.open > 0 && <span className="dxped-on" title={`On now on ${op.open} band and mode slot${op.open === 1 ? "" : "s"} you haven't worked`}> *{op.open}</span>}
                  </td>
                  <td>{i.active ? <b>Now</b> : "Soon"} <span className="muted">{dates(i)}</span></td>
                  <td className="dxped-need" title={needText(i)}>{needText(i)}</td>
                  <td>{op.worked}{op.open > 0 && <span className="dxped-on"> · {op.open} new on now</span>}</td>
                  <td className="mono">{i.spot ? <>{(i.spot.freq_hz / 1000).toFixed(1)} {i.spot.mode} <span className="muted">{utc(i.spot.time)}z</span></> : <span className="muted">not spotted</span>}</td>
                  <td className="wide">{i.entity ?? <span className="muted">unknown</span>}</td>
                  <td className="watch-detail wide" title={i.note}>{i.note}</td>
                  <td className="c-act">
                    {i.manual && (
                      <button className="tiny danger" onClick={(e) => {
                        e.stopPropagation();
                        if (window.confirm(`Remove ${i.call} from your DXpeditions?`)) void save(mine().filter((m) => m.id !== i.id));
                      }}>Delete</button>
                    )}
                  </td>
                </tr>
                {open === key && (
                  <tr className="dxped-card">
                    <td colSpan={COLS.length + 1}><Scorecard item={i} onSpot={pickSpot} /></td>
                  </tr>
                )}
                </Fragment>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
      <div className="dxped-foot small muted">
        {list?.fetched_at ? `Calendar read ${new Date(list.fetched_at * 1000).toISOString().slice(0, 16).replace("T", " ")} UTC from NG3K.` : "Calendar not read yet."} Spots come from the DX cluster; a needed one raises a Watch list alert.
      </div>
    </div>
  );
}
