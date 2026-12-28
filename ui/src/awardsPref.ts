import { useSyncExternalStore } from "react";
import { localGet, localSet, onLocalPrefsLoaded } from "./prefs";

/** Every award QRZero tracks, in the order the Awards pane lists them. */
export const AWARD_LIST: { key: string; name: string; what: string; group: "main" | "cw" }[] = [
  { key: "dxcc", name: "DXCC", what: "Entities, plus the Challenge, 5BDXCC and Honor Roll", group: "main" },
  { key: "was", name: "WAS", what: "The 50 US states, plus 5BWAS and Triple Play", group: "main" },
  { key: "waz", name: "WAZ", what: "The 40 CQ zones, plus 5BWAZ", group: "main" },
  { key: "wpx", name: "WPX", what: "Callsign prefixes", group: "main" },
  { key: "wac", name: "WAC", what: "The six continents", group: "main" },
  { key: "itu", name: "ITU", what: "The 90 ITU zones", group: "main" },
  { key: "vucc", name: "VUCC", what: "Grid squares on 6 m and up", group: "main" },
  { key: "iota", name: "IOTA", what: "Island groups", group: "main" },
  { key: "counties", name: "Counties", what: "US counties (USA-CA)", group: "main" },
  { key: "marathon", name: "Marathon", what: "CQ DX Marathon: countries and zones each year", group: "main" },
  { key: "chase", name: "To confirm", what: "DXCC entities, modes and bands worked but not confirmed, and how to ask", group: "main" },
  { key: "skcc", name: "SKCC", what: "Straight Key Century Club levels (CW)", group: "cw" },
  { key: "cwops", name: "CWops", what: "ACA, CMA, ACMA and CWT medals (CW)", group: "cw" },
  { key: "naqcc", name: "NAQCC", what: "Friendship Club, 200 members (CW)", group: "cw" },
  { key: "fists", name: "FISTS", what: "Century, Silver, Gold and Diamond, and WAS (CW)", group: "cw" },
];

const KEY = "qrzero.awards_off";
const listeners = new Set<() => void>();
const read = () => localGet<{ off: string[] }>(KEY, { off: [] }).off ?? [];
let off: string[] = read();
// The saved copy from the database arrives after this module loads.
onLocalPrefsLoaded(() => {
  off = read();
  listeners.forEach((l) => l());
});

/** Awards the operator has hidden. Everything is on until switched off, so awards added later show up too. */
export function awardsOff(): readonly string[] {
  return off;
}

export function setAwardEnabled(key: string, on: boolean) {
  const next = on ? off.filter((k) => k !== key) : off.includes(key) ? off : [...off, key];
  off = next;
  localSet(KEY, { off });
  listeners.forEach((l) => l());
}

export function setAwardsOff(keys: string[]) {
  off = keys;
  localSet(KEY, { off });
  listeners.forEach((l) => l());
}

export function useAwardsOff(): readonly string[] {
  return useSyncExternalStore(
    (cb) => (listeners.add(cb), () => void listeners.delete(cb)),
    awardsOff,
  );
}

const VERIFIED_KEY = "qrzero.awards_verified";
const readVerified = () => !!localGet<{ on: boolean }>(VERIFIED_KEY, { on: false }).on;
let verified = readVerified();
onLocalPrefsLoaded(() => {
  verified = readVerified();
  listeners.forEach((l) => l());
});

/** Whether the Awards pane shows QSOs LoTW granted credit for as verified (V). Off until switched on. */
export function useTrackVerified(): boolean {
  return useSyncExternalStore(
    (cb) => (listeners.add(cb), () => void listeners.delete(cb)),
    () => verified,
  );
}

export function setTrackVerified(on: boolean) {
  verified = on;
  localSet(VERIFIED_KEY, { on });
  listeners.forEach((l) => l());
}
