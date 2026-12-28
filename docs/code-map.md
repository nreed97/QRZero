# Where things live

A module-level map for finding the right code fast. It lists folders and modules, not functions or files within them, so it stays true as code moves inside a module. If a PR adds, renames, moves or removes a module (a Rust file under `crates/`, a UI area, a workflow), update this map in the same PR.

Search tip: each Rust module starts with a `//!` doc comment saying what it is, so `rg '^//!' crates` gives a one-line summary of every module.

## Layout

| Path | What it is |
| --- | --- |
| `crates/core` | Log and pure logic: no network servers, no UI. |
| `crates/radio` | Protocol clients for radios, UDP programs and the cluster. |
| `crates/server` | Local HTTP API (`/api`), the live station state, and the embedded UI. |
| `src-tauri` | Thin desktop shell (window, installer) around the server. |
| `ui` | React + Vite front end. The same UI runs in the app and in a browser. |
| `docs/user` | In-app Help, bundled by `ui/src/components/HelpView.tsx`. |
| `scripts` | Developer scripts that are not part of the app (`site-clips.mjs` records the website's demo clips; `readme-screenshots.mjs` retakes `docs/screenshots` in dark mode from a made-up log). |
| `.github/workflows` | `ci.yml` (tests and builds), `release.yml` (installers on tag) and `pages.yml` (publishes `site/`). |
| `site` | The public website (plain HTML/CSS, no build step), deployed to GitHub Pages. Screenshots in `site/img` are copies of `docs/screenshots`; the demo clips in `site/clips` are recorded by `scripts/site-clips.mjs`. |

## Core (`crates/core/src`)

- Log database, schema and migrations: `store.rs`. ADIF import/export: `adif.rs`. Backups and restore: `backup.rs`. Passwords: `secrets.rs`.
- QSO fields, bands and modes: `model.rs`, `band.rs`.
- DXCC resolution from the country file: `cty.rs`. "Have I worked it?" sets: `worked.rs`.
- Awards (DXCC, WAS, WAZ, WPX and the rest): `awards.rs`. CW club awards (SKCC, CWops, NAQCC, FISTS): `cwclubs.rs`.
- Log statistics (the Statistics window's filtered text summary, map points and year-picture facts): `stats.rs`. CQ DX Marathon (countries and zones per year): `marathon.rs`. DXCC confirmation chase list and how to ask for each: `chase.rs`. Best time to try a country (bands by UTC hour from the log): `besttime.rs`.
- QSL services: uploads in `qsl.rs`; confirmation downloads, eQSL and matching in `confirm.rs`.
- Callsign lookup: `qrz.rs`, `hamqth.rs`.
- Tests: `crates/core/tests` (`perf.rs` is the ignored large-log speed test).

## Radio and UDP integrations (`crates/radio/src`)

- Rig control backends (Hamlib, TCI, Icom, Kenwood, Yaesu, serial): `rig/` (start at `rig/mod.rs`).
- WSJT-X / JTDX: `wsjtx.rs`. N1MM Logger+: `n1mm.rs`. PstRotatorAz: `pst.rs`. Direct rotator control: `rotor.rs`.
- DX cluster client: `cluster.rs`. PSK Reporter live feed (a small MQTT client): `pskreporter.rs`.

## Server (`crates/server/src`)

- API routes, app state and settings: `lib.rs`. Binary entry point: `main.rs`.
- The live station (rig connections, WSJT-X/N1MM/Pst over UDP, event stream): `station.rs`.
- Judging from decode time offsets that a WSJT-X computer's clock is out: `clock.rs`.
- Cluster connection and spot flagging (and the Spotted me list of the user's own calls): `cluster.rs`. Watch list: `watch.rs`.
- Online uploads and QSL queues: `qsl.rs`. Confirmation chase list and the LoTW user list download (only on request): `chase.rs`. Label printing: `label.rs`.
- Push alerts through ntfy (needed spots, watch list, DXpeditions, band openings): `notify.rs`.
- Custom UDP connections and relay: `udp_out.rs`. Programs started with QRZero: `startup.rs`.
- Backups API: `backups.rs`. Update check: `updates.rs`.
- POTA activator spots (read when a pane asks, no background polling): `pota.rs`.
- PSK Reporter feed of chosen calls (off by default, connected only while on): `psk.rs`.
- Band opening alerts from the same feed, heard around the station's grid (off by default): `openings.rs`.
- Feeds: `propagation.rs`, `contests.rs`, `dxped.rs`, `mostwanted.rs` (Club Log Most Wanted ranks).
- Tests: `crates/server/tests` (each file is named for its area; `api.rs` is the general one).

## UI (`ui/src`)

- App shell, docked and pop-out layout: `App.tsx`, `components/Workspace.tsx`, `components/Popout.tsx`, `workspace.ts`.
- Frameless windows (QRZero's own title bar, and the title commands it sends the desktop shell): `frame.ts`, `components/WindowControls.tsx`.
- Panes and dialogs: `components/*.tsx`, named for what they show (for example `LogGrid`, `ClusterPane`, `SpottedMePane`, `PskPane`, `BestTimeDialog`, `BandMapPane`, `AwardsPane`, `QslDialog`, `StatsDialog`, `SettingsDialog`; `FolderBrowser` is the folder chooser of the export dialog and the Backups settings; `BandOpeningSettings` is the band opening part of the Alerts settings; `ScopePicker` is the shared "which QSOs" chooser of the export and bulk edit dialogs). Header and radio readout: `MainMenu.tsx`, `VfoBar.tsx`.
- The Statistics window's year-in-review picture, drawn on a canvas: `yearPicture.ts`.
- Server calls: `api.ts` (everything goes over `/api`). Live events: `live.ts`. Shared types: `types.ts`. The user's mode list (`modes.ts`, ADIF mode table in `adifModes.ts`, edited in `components/ModesSettings.tsx`; its CW/Phone/Digital choices reach the server's `awards::mode_group` through the `modes` preference).
- Per-feature helpers and saved preferences sit beside the components as `*.ts` and `*.css`. Settings search index: `settingsIndex.ts`. Keyboard shortcuts: `shortcuts.ts`, `shortcutKeys.ts`.
- End-to-end tests: `ui/e2e/*.spec.ts` (Playwright; `smoke.spec.ts` is the broad one, config in `ui/playwright.config.ts`).

## Desktop shell and release

- `src-tauri`: windows (frameless by default, driven by `qrzero:` page-title commands), remembered window size/place/maximized state (`window_state.rs`), the message box shown when the log can't be opened at start (`startup_error.rs`), icons, installer config (`tauri.conf.json`).
- CI jobs (Linux tests plus e2e, Windows installer, macOS build) are in `.github/workflows/ci.yml`; tag-triggered release builds are in `.github/workflows/release.yml`; the website deploy is `.github/workflows/pages.yml`.
