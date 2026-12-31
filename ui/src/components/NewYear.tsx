import { useState } from "react";
import { localGet, localSet } from "../prefs";

const HIDDEN = "qrzero.newYearHidden";

/**
 * A line in the top bar from 0000 UTC on 1 January, when the DX Marathon year starts, through
 * 5 January UTC. It has no timer of its own: the clock beside it passes the time in.
 */
export default function NewYear({ now }: { now: Date }) {
  const [hidden, setHidden] = useState(() => localGet<{ year: number }>(HIDDEN, { year: 0 }).year);
  const year = now.getUTCFullYear();
  if (now.getUTCMonth() !== 0 || now.getUTCDate() > 5 || hidden === year) return null;
  return (
    <span className="new-year">
      Happy New Year {year}, 73
      <button className="link-x" title="Hide this until next New Year" aria-label="Hide the New Year greeting" onClick={() => { localSet(HIDDEN, { year }); setHidden(year); }}>×</button>
    </span>
  );
}
