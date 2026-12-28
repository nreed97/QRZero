import type { Fields } from "./types";

/** A note that is only a manager's call: "K1ABC", "via K1ABC", "QSL via K1ABC". */
function manager(note: string, call: string): string | null {
  const m = /^(?:(?:qsl\s+)?via\s+)?([a-z0-9/]{3,10})$/i.exec(note);
  const c = m?.[1].toUpperCase() ?? "";
  return c !== call.toUpperCase() && /\d/.test(c) && /[A-Z][^A-Z]*[A-Z]/.test(c) && /[A-Z]$/.test(c) ? c : null;
}

/**
 * How a station QSLs, as short parts for one line: its QSL note or manager, then what
 * the lookup service says it takes. Empty when nothing is known.
 */
export function qslRoute(call: string, note: string, station: Fields): string[] {
  const text = note.trim().replace(/\s+/g, " ");
  const via = manager(text, call);
  const parts = text ? [via ? `via ${via}` : text] : [];
  // A route the note itself talks about is left to the note ("no bureau").
  const add = (word: string, label = word) => {
    if (!text.toLowerCase().includes(word.toLowerCase())) parts.push(label);
  };
  // HamQTH tells bureau from direct; QRZ only says whether paper cards are returned.
  const { QRZ_BUREAU: bureau, QRZ_DIRECT: direct, QRZ_MQSL: paper } = station;
  if (bureau === "1") add("bureau");
  if (direct === "1") add("direct");
  if (bureau !== "1" && direct !== "1") {
    if (paper === "1") add("card", "cards");
    else if (paper === "0" || (bureau === "0" && direct === "0")) parts.push("no cards");
  }
  if (station.QRZ_LOTW === "1") add("LoTW");
  if (station.QRZ_EQSL === "1") add("eQSL");
  return parts;
}
