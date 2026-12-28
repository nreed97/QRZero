import { ANTENNA_BANDS } from "../antennas";
import type { OpeningRule, OpeningsConfig, OpeningsView } from "../types";

const AREAS = [["AF", "Africa"], ["AS", "Asia"], ["EU", "Europe"], ["NA", "North America"], ["OC", "Oceania"], ["SA", "South America"]];
const utc = (t: number) => new Date(t * 1000).toISOString().slice(11, 16);

/** The band opening alert's part of the Alerts settings; saved with the rest of that page. */
export default function BandOpenings({ view, cfg, onChange }: { view: OpeningsView; cfg: OpeningsConfig; onChange: (c: OpeningsConfig) => void }) {
  const set = (patch: Partial<OpeningsConfig>) => onChange({ ...cfg, ...patch });
  const setRule = (i: number, patch: Partial<OpeningRule>) => set({ rules: cfg.rules.map((r, j) => (j === i ? { ...r, ...patch } : r)) });
  const newRule: OpeningRule = { band: "10m", continent: "AS", prefix: "" };
  const off = !cfg.enabled;
  const number = (label: string, key: "stations" | "receivers" | "minutes", min: number, max: number) => (
    <input type="number" className="opening-num" aria-label={label} min={min} max={max} value={cfg[key]} disabled={off} onChange={(e) => set({ [key]: Number(e.target.value) })} />
  );
  return (
    <fieldset>
      <legend>Band openings</legend>
      <label className="check">
        <input type="checkbox" checked={cfg.enabled} onChange={(e) => set({ enabled: e.target.checked, rules: e.target.checked && !cfg.rules.length ? [newRule] : cfg.rules })} /> Alert when a band opens
      </label>
      <p className="small muted">Tells you when stations near you start hearing a part of the world, from PSK Reporter's live feed. That is mostly FT8 and FT4, a few minutes behind the air.</p>
      <div>Watch for:</div>
      {cfg.rules.map((r, i) => {
        const country = !r.continent;
        return (
          <div className="opening-row" key={i}>
            <select aria-label="Band" value={r.band} disabled={off} onChange={(e) => setRule(i, { band: e.target.value })}>
              {ANTENNA_BANDS.map((b) => <option key={b}>{b}</option>)}
            </select>
            <span>to</span>
            <select aria-label="Area" value={r.continent} disabled={off} onChange={(e) => setRule(i, { continent: e.target.value, prefix: "" })}>
              {AREAS.map(([code, name]) => <option key={code} value={code}>{name}</option>)}
              <option value="">Country…</option>
            </select>
            {country && <input className="mono prefix" aria-label="Country prefix" placeholder="JA" value={r.prefix} disabled={off} onChange={(e) => setRule(i, { prefix: e.target.value })} />}
            <button disabled={off} onClick={() => set({ rules: cfg.rules.filter((_, j) => j !== i) })}>Remove</button>
          </div>
        );
      })}
      <div className="opening-row">
        <button disabled={off} onClick={() => set({ rules: [...cfg.rules, newRule] })}>Add</button>
      </div>
      <div className="opening-row">
        <span>Alert at</span>
        {number("Stations", "stations", 1, 50)}
        <span>stations heard by</span>
        {number("Receivers", "receivers", 1, 20)}
        <span>receivers within</span>
        {number("Minutes", "minutes", 5, 60)}
        <span>minutes</span>
      </div>
      <div className="opening-row">
        <label>
          Listen in{" "}
          <select value={cfg.reach} disabled={off} onChange={(e) => set({ reach: Number(e.target.value) })}>
            <option value={0}>my grid square only</option>
            <option value={1}>my square and those around it</option>
            <option value={2}>two squares around mine</option>
          </select>
        </label>
        <label>
          Grid{" "}
          <input className="mono prefix" value={cfg.grid} disabled={off} placeholder="location's" title="Leave empty to use the current location's grid square" onChange={(e) => set({ grid: e.target.value })} />
        </label>
        <label className="check"><input type="checkbox" checked={cfg.popup} disabled={off} onChange={(e) => set({ popup: e.target.checked })} /> Popup</label>
        <label className="check"><input type="checkbox" checked={cfg.sound} disabled={off} onChange={(e) => set({ sound: e.target.checked })} /> Sound</label>
      </div>
      {view.config.enabled && (
        <div className="small muted" aria-label="Band openings now">
          <div>
            {view.state}
            {view.grid ? `, around ${view.grid}` : ""}. {view.reports_5min} report{view.reports_5min === 1 ? "" : "s"} in the last 5 minutes.
          </div>
          {view.rules.map((r) => (
            <div key={`${r.band} ${r.area}`}>
              {r.band} to {r.area}: {r.stations} station{r.stations === 1 ? "" : "s"}, {r.receivers} receiver{r.receivers === 1 ? "" : "s"}
              {r.open ? <b> (open)</b> : null}
            </div>
          ))}
          {view.recent.slice(0, 5).map((o) => (
            <div key={`${o.at} ${o.band} ${o.area}`}>Alert {utc(o.at)}z: {o.band} open to {o.area}</div>
          ))}
        </div>
      )}
    </fieldset>
  );
}
