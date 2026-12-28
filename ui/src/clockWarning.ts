// Wording for an FtxInstance's clock_off, shared by the top bar and the FTx monitor.

/** The short figure, e.g. "DT +1.3 s". */
export const clockDt = (off: number) => `DT ${off > 0 ? "+" : ""}${off.toFixed(1)} s`;

export function clockDetail(name: string, off: number): string {
  const s = Math.abs(off).toFixed(1);
  return off > 0
    ? `Stations heard by ${name} typically arrive ${s} s late by its computer's clock. That clock may be fast, or the audio from the radio is delayed (over a network, for example). Sync the computer's time; if it is already right, the delay is in the audio.`
    : `Stations heard by ${name} typically arrive ${s} s early by its computer's clock, so that clock is probably slow. Sync the computer's time.`;
}
