import { useState } from "react";
import { clockDetail, clockDt } from "../clockWarning";
import { useInstances } from "../live";

/**
 * A short warning in the top bar while a WSJT-X's decodes show its computer's clock (or audio)
 * far enough out to hurt. The FTx monitor shows it on that program's own line too.
 */
export default function ClockNotice() {
  const out = useInstances().flatMap((i) => (i.clock_off === null ? [] : [{ id: i.id, name: i.source || i.id, off: i.clock_off }]));
  const [hidden, setHidden] = useState<string[]>([]);
  // A hidden warning comes back if it clears and then returns.
  const stale = hidden.filter((id) => !out.some((o) => o.id === id));
  if (stale.length) setHidden(hidden.filter((id) => !stale.includes(id)));
  const shown = out.filter((o) => !hidden.includes(o.id));
  if (!shown.length) return null;
  const worst = shown.reduce((a, b) => (Math.abs(b.off) > Math.abs(a.off) ? b : a));
  return (
    <span className="clock-notice" role="status">
      <span title={shown.map((o) => clockDetail(o.name, o.off)).join("\n\n")}>Check clock: {clockDt(worst.off)}</span>
      <button className="link-x" title="Hide this warning" aria-label="Hide the clock warning" onClick={() => setHidden(out.map((o) => o.id))}>×</button>
    </span>
  );
}
