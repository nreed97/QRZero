# Importing and exporting ADIF

QRZero reads and writes ADIF `.adi` files, the format every logger and QSL service understands.

## Importing

Choose **Import ADIF…** from the **☰** menu at the right of the top bar.

| Option | What it does |
| --- | --- |
| **Location for these QSOs** | Links the imported QSOs to one of your locations. Your default location is picked to start with. |
| **Location details** | *Fill in* adds the location's `MY_…` fields only where the file has none. *Replace* overwrites the file's `MY_…` fields. *Don't change* links the QSOs without touching their fields. |
| **Skip duplicates** | Skips a record when the log already has the same call on the same band and mode within one minute. Safe to leave on. |
| **Add new station callsigns** | Adds any `STATION_CALLSIGN` the log doesn't know yet to your callsign list, which is handy if you have held more than one call. |
| **Back up the log first** | Makes a *before import* backup of the whole log before anything is imported, so a wrong file can be undone by restoring it. If the backup fails, nothing is imported. It starts ticked or not according to **Settings → Backups**. |

Every field in the file is kept, including fields other programs add for themselves. Records without a call, date or time can't be imported and are listed in the summary.

Files written by older Windows programs in Windows-1252 rather than UTF-8 are read correctly, so accented names come through intact.

## Exporting

Choose **Export ADIF…** from the **☰** menu, or select rows in the grid and choose **Export selected**.

**What to export**

- **Whole log**: every QSO in the log (the choice when nothing is selected).
- **Selected QSOs**: the rows you selected in the grid.
- **What the log grid shows now**: whatever your current search and band/mode filter shows.
- **Choose filters**: any combination of date range (UTC), bands, modes, station callsigns, locations, and one ADIF field value. For example, field `LOTW_QSL_SENT` with an empty value exports QSOs that have no LoTW sent status.

The dialog shows how many QSOs will be exported before you start. **Save to** shows the folder the file will be written to and its name. The folder starts as your Documents folder and QRZero remembers the one you used last. Type a path, or press **Browse…** to pick a folder: the left side lists your Desktop, Documents, Downloads and home folders and, on Windows, each drive under **This PC**. Click a folder to select it, double-click it (or press Enter) to open it, and use **Up** to go back a level. You can also type or paste a path in the box at the top and press Enter. **Use this folder** takes the selected folder, or the open one if none is selected. Hidden and system folders are left out. The file name is filled in from the log name and date, and you can change it. When the export finishes, the dialog shows the full path of the file. The folder is on the computer running QRZero.

**Fields**

- **Standard** writes the ADIF fields other loggers and QSL services use: call, date and time, band, frequency, mode, reports, station and location details, QSL statuses and so on.
- **Full** writes every field stored with each QSO, including fields from other programs (`APP_…`). Use it for backups or moving to another QRZero install.

The file is saved to your Downloads folder, named after the log and the date.

## Bulk edit

To set the same optional field on many QSOs at once (a contest ID, a comment, a POTA reference), choose **Bulk edit QSOs…** from the **☰** menu, or select rows in the grid and choose **Bulk edit**.

Pick the QSOs the same way as for an export: the selected rows, what the grid shows now, or filters. Then list the changes. Each line is an ADIF field name and either **Set to** a value or **Clear**. Lines left empty are ignored, and only the fields you list are written.

Call, date, time, band, mode, station callsign, DXCC and the QSL and upload status fields can't be changed this way. A QSO already uploaded to QRZ or Club Log is marked for re-upload, as when you edit it by hand.

**Move to another log** sends the chosen QSOs, with their station callsigns, to another log or to a new one. Use it to clean up after an import put a call in the wrong log, or when you logged under the wrong log for a while. To find the QSOs, choose filters: tick the station callsign, or narrow by dates, band, mode or an ADIF field. A move can be combined with field changes (the changes are made first). Awards, Worked before and the log grid are per log, so moved QSOs stop counting in the log they left. It can't be undone, but moving them back with the same filters works.

The dialog shows how many QSOs will be edited and asks you to confirm. The edit is all or nothing, and it can't be undone, so check the count first.
