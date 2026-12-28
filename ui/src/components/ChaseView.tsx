import { Fragment, useEffect, useState } from "react";
import { api } from "../api";
import { localGet, localSet } from "../prefs";
import { OQRS_ACTIONS, PAPER_ACTIONS } from "../paper";
import { qrzPageUrl } from "./QrzPageLink";
import type { ChaseCandidate, ChaseEntity, ChaseList, Fields, QsoFilter } from "../types";

type Show = "all" | "entity" | "mode" | "band";

const MODE_NAMES: Record<string, string> = { mixed: "Mixed", cw: "CW", phone: "Phone", digital: "Digital" };
const colName = (c: string) => MODE_NAMES[c] ?? c.replace(/(\d)m$/, "$1 m");

/** What confirming everything listed for this entity would add. */
const adds = (e: ChaseEntity) => [...(e.new_entity ? ["New entity"] : []), ...e.modes.map(colName), ...e.bands.map(colName)].join(", ");

/** Cards and OQRS requests already out for any of the entity's QSOs. */
const askedText = (e: ChaseEntity) =>
  e.candidates
    .filter((c) => c.card_sent || c.oqrs)
    .map((c) => `${c.call}: ${c.sent.filter((s) => !s.startsWith("LoTW")).join(", ")}`)
    .join("; ");

/** Worked but never confirmed for DXCC, most helpful first, and how to ask for each. */
export default function ChaseView({ logId, call, stamp, onShowQsos }: { logId: number; call: string; stamp: number; onShowQsos: (f: QsoFilter) => void }) {
  const [data, setData] = useState<ChaseList | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [reload, setReload] = useState(0);
  const [open, setOpen] = useState<number | null>(null);
  const [opts, setOpts] = useState<{ show: Show; hideAsked: boolean }>(() => localGet("qrzero.chase", { show: "all", hideAsked: false }));
  const set = (patch: Partial<typeof opts>) => {
    const next = { ...opts, ...patch };
    setOpts(next);
    localSet("qrzero.chase", next);
  };

  useEffect(() => {
    let live = true;
    setErr("");
    api
      .chase(logId, call ? [call] : [])
      .then((d) => live && setData(d))
      .catch((e) => live && setErr(e.message));
    return () => {
      live = false;
    };
  }, [logId, call, stamp, reload]);

  const fetchUsers = async () => {
    setBusy(true);
    setErr("");
    try {
      await api.chaseLotwUsers();
      setReload((n) => n + 1);
    } catch (e) {
      setErr((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const mark = async (id: number, fields: Fields) => {
    setErr("");
    try {
      await api.markQsos([id], fields);
      setReload((n) => n + 1);
    } catch (e) {
      setErr((e as Error).message);
    }
  };

  if (!data) return err ? <div className="ftx-msg small err">{err}</div> : null;
  const rows = data.entities.filter(
    (e) =>
      (opts.show === "all" || (opts.show === "entity" ? e.new_entity : opts.show === "mode" ? e.modes.length > 0 : e.bands.length > 0)) &&
      // The best QSO is "already asked" only when nothing else is left to ask for.
      !(opts.hideAsked && e.candidates[0].ask.route === "asked")
  );
  const short = Object.entries(data.five_short);

  return (
    <div className="award-scroll">
      <div className="chase-head small">
        <label>Show{" "}
          <select value={opts.show} onChange={(e) => set({ show: e.target.value as Show })}>
            <option value="all">Everything</option>
            <option value="entity">New entities</option>
            <option value="mode">Modes</option>
            <option value="band">Bands</option>
          </select>
        </label>
        <label className="check"><input type="checkbox" checked={opts.hideAsked} onChange={(e) => set({ hideAsked: e.target.checked })} /> Hide already asked</label>
        <span title="Confirming all of these with LoTW or cards would add this much">
          <b>{data.new_entities}</b> entities, <b>{data.mode_slots}</b> mode and <b>{data.band_slots}</b> band slots to confirm
          {short.length > 0 && <span className="muted"> · 5BDXCC: {short.map(([b, n]) => `${colName(b)} at ${n}`).join(", ")}</span>}
        </span>
        <span className="spacer" />
        <span className="muted">{data.lotw_users_date ? `LoTW user list from ${data.lotw_users_date}` : "Who uses LoTW isn't known yet"}</span>
        <button className="small" disabled={busy} onClick={() => void fetchUsers()} title="Download ARRL's list of LoTW users and their last upload dates (a few MB). Only done when you click.">
          {busy ? "Downloading…" : data.lotw_users_date ? "Update list" : "Get LoTW user list"}
        </button>
      </div>
      {err && <div className="ftx-msg small err">{err}</div>}
      <table className="award-table chase-table">
        <thead>
          <tr>
            <th className="name">Entity</th>
            <th className="name">Would add</th>
            <th className="name">Ask</th>
            <th className="name">How to ask</th>
            <th className="name">Already asked</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((e) => {
            const best = e.candidates[0];
            const isOpen = open === e.dxcc;
            return (
              <Fragment key={e.dxcc}>
                <tr onClick={() => setOpen(isOpen ? null : e.dxcc)} aria-expanded={isOpen} title={isOpen ? "Hide the QSOs" : "Show the QSOs to ask about"}>
                  <td className="name">{isOpen ? "▾" : "▸"} {e.name}{e.deleted && <span className="muted"> (deleted)</span>}</td>
                  <td className={`name${e.new_entity ? " chase-new" : ""}`}>{adds(e)}</td>
                  <td className="name mono">{best.call} <span className="muted">{best.date.slice(0, 4)} {best.band} {best.mode}</span></td>
                  <td className="name" title={best.ask.why}>{best.ask.how}</td>
                  <td className="name muted">{askedText(e)}</td>
                </tr>
                {isOpen && (
                  <tr className="chase-detail">
                    <td colSpan={5}>
                      <table>
                        <tbody>
                          {e.candidates.map((c) => <Candidate key={c.id} c={c} mark={mark} onShowQsos={onShowQsos} />)}
                        </tbody>
                      </table>
                    </td>
                  </tr>
                )}
              </Fragment>
            );
          })}
          {rows.length === 0 && (
            <tr><td className="muted" colSpan={5}>{data.entities.length === 0 ? "Everything worked is confirmed." : "Nothing matches."}</td></tr>
          )}
        </tbody>
      </table>
      <div className="ftx-msg small muted">
        Counts what DXCC accepts: LoTW, paper cards and credit already granted. eQSL, QRZ and Club Log matches don't count. Shows the newest few QSOs for each missing slot.
      </div>
    </div>
  );
}

function Candidate({ c, mark, onShowQsos }: { c: ChaseCandidate; mark: (id: number, fields: Fields) => Promise<void>; onShowQsos: (f: QsoFilter) => void }) {
  return (
    <tr>
      <td className="mono"><b>{c.call}</b></td>
      <td>{c.date}</td>
      <td>{c.band} {c.mode}</td>
      <td>for {c.fills.map(colName).join(", ")}</td>
      <td className="chase-why">
        <b>{c.ask.how}.</b> {c.ask.why}
        {c.qsl_via && <div className="muted">QSL note: {c.qsl_via}</div>}
        {c.matched.length > 0 && <div className="muted">Matched on {c.matched.join(", ")}, so their log has it.</div>}
      </td>
      <td className="muted">{c.sent.map((s) => <div key={s}>{s}</div>)}</td>
      <td className="chase-actions">
        <button className="small" disabled={c.card_sent} onClick={() => void mark(c.id, PAPER_ACTIONS[0].fields())} title="Add this QSO to the paper card queue">Queue card</button>
        <button className="small" disabled={c.oqrs} onClick={() => void mark(c.id, OQRS_ACTIONS[0].fields())} title="Record that you asked through Club Log OQRS">Mark OQRS</button>
        <a className="button-link small" href={qrzPageUrl(c.call)} target="_blank" rel="noopener noreferrer">QRZ.com</a>
        <a className="button-link small" href={`https://clublog.org/logsearch/${encodeURI(c.call)}`} target="_blank" rel="noopener noreferrer" title="Search their Club Log log, where OQRS requests are made">Club Log</a>
        <button className="small" onClick={() => onShowQsos({ call: c.call })} title="Show QSOs with this call in the log">In log</button>
      </td>
    </tr>
  );
}
