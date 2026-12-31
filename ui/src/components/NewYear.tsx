import { useState } from "react";
import { localGet, localSet } from "../prefs";

const HIDDEN = "qrzero.newYearHidden";

/**
 * A line in the top bar on 31 December and 1 January (the computer's date). It has no timer of
 * its own: the clock beside it passes the time in.
 */
export default function NewYear({ now }: { now: Date }) {
  const [hidden, setHidden] = useState(() => localGet<{ year: number }>(HIDDEN, { year: 0 }).year);
  const eve = now.getMonth() === 11 && now.getDate() === 31;
  const day = now.getMonth() === 0 && now.getDate() === 1;
  if (!eve && !day) return null;
  const year = now.getFullYear() + (eve ? 1 : 0);
  if (hidden === year) return null;
  return (
    <span className="new-year">
      Happy New Year {year}, 73
      <button className="link-x" title="Hide this until next New Year" aria-label="Hide the New Year greeting" onClick={() => { localSet(HIDDEN, { year }); setHidden(year); }}>×</button>
    </span>
  );
}
