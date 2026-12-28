# FTx monitor and other programs

QRZero listens to WSJT-X, JTDX and N1MM Logger+ over UDP. Set them up in **Settings → Radios and programs**.

## WSJT-X and JTDX

In WSJT-X open **File → Settings → Reporting** and set:

- **UDP Server**: 127.0.0.1, port **2237** (or the address shown in QRZero's settings).

If you run several copies of WSJT-X or JTDX and each sends to its own port, list them all in Settings, **Radios and programs**, **Listen on**, separated by commas: for example `127.0.0.1:2237, 127.0.0.1:2238`. QRZero listens on every one. (Copies that share one port with a multicast group work too: fill in **Multicast group** instead.)
- Tick **Accept UDP requests**, so QRZero can ask WSJT-X to call a station and use the controls in the FTx monitor. Without it WSJT-X ignores every request.

QSOs you log in WSJT-X are added to the open log at the selected location, unless the same QSO is already there. If WSJT-X didn't fill in `MY_ANTENNA`, QRZero adds the antenna whose bands include the QSO's band (see **Equipment**). Turn this off with **Log QSOs that WSJT-X / JTDX log** if another logger already does it.

Each QSO logged this way (and from N1MM) is also looked up, and whatever WSJT-X left out, such as name, QTH, state, county and grid, is filled in. What WSJT-X sent is never overwritten. This needs a QRZ or HamQTH login; turn it off under Settings, **Radios and programs**, **QSOs logged by other programs**.

Only one program can listen on a UDP port. If you also use GridTracker or JTAlert, either add their address under **Pass on to** (or as a relay under **Settings → UDP connections**), or set a **multicast group** (for example 224.0.0.1) in WSJT-X and in every program that listens.

## The FTx monitor

Click the **FTx monitor** tab (next to the Log tab to start with). Drag the tab beside the log to see both, or pop it out to its own window. It collects the decodes from every running WSJT-X and JTDX, so several radios and bands appear in one list, newest at the top.

| Flag | Meaning |
| --- | --- |
| **New DXCC** | You have never worked this entity |
| **Marathon country** / **Marathon zone** | A country (DXCC or WAE) or CQ zone you haven't worked this calendar year, for the CQ DX Marathon. Shown only while **DX Marathon** is ticked under **Settings…**, **Awards**, **Spot flags**, and only on the bands and modes chosen there |
| **New band** / **New mode** | You've worked the entity, but not on this band or mode |
| **New grid** | A four-character grid square you haven't worked on this band. Only on 6 m and up (VHF, UHF, microwave), where grids are chased; on HF it isn't flagged. Spots in the DX cluster don't carry a grid, so this flag is FTx only. Switch it off under **Alerts and filters…** |
| **New call** | A station you've never worked |
| **New on band** | You've worked the station, but not on this band |
| **Worked** | Already worked on this band |

Decodes addressed to your callsign (any of your configured calls) from the latest decode period are collected in a **Calling you** group pinned at the top of the list, newest first, and are not repeated further down. When the next period starts they move on down the list in their normal place, still shaded, and only the new period's callers are pinned. Untick **Pin calling you** in **Options** to turn the group off, and they stay in the list in their normal place, still shaded; the choice is remembered. The rest of the list works as before. The group applies to the line view; in **Call boxes** your callers already come first in each period.

Rows calling you are highlighted, and needed stations are shaded. Stations on your watch list (see **Watch list**) are marked **Watched**, with their call in colour in the message.

- **Click** a decode to put the call, grid, band and mode into the QSO panel and look it up. Clicking never retunes a radio: the QSO panel switches to the radio (slice) that program is tied to, or to one already on that band, and just fills in the form.
- **Double-click** to have that WSJT-X call the station, as if you'd double-clicked it in WSJT-X.
- **From the keyboard** (list view), click the table or <kbd>Tab</kbd> to it, then <kbd>Up</kbd> and <kbd>Down</kbd> select a decode, <kbd>Enter</kbd> fills it in like a click and <kbd>Ctrl</kbd>+<kbd>Enter</kbd> calls the station like a double-click.
- **CQ only** and **Needed only** narrow the list; the source box (**All sources**) shows one WSJT-X or JTDX at a time.
- The **period timer** is a short readout on each WSJT-X or JTDX control line, such as `E 9 TX`: **E** or **O** says whether the current transmit/receive period is an even or an odd one, and the number is the seconds left in it (15 s periods for FT8, 7.5 s for FT4, 60 s for JT modes, otherwise the period the program reports). WSJT-X doesn't report which slot it transmits in, so once a program has transmitted, QRZero remembers that slot and adds **TX** or **RX** (red in the transmit slot). Until then only the letter and seconds show. It follows this computer's clock, which must be set accurately, as for WSJT-X itself. Switch it off with **Period timer** in **Options**.
- **Options** (in the toolbar) holds the settings you change less often: **View**, **Within each period, sort by**, **Period breaks**, **Pin calling you**, **Period timer** and **Alerts and filters…**. Choices stay in the menu until you click elsewhere, and are remembered.
- **Within each period, sort by** orders the decodes inside each decode period. Time always comes first: the newest period is at the top, whatever you choose. **Decode order** (the default) leaves them as they arrived; **DXCC** sorts by entity name, A to Z, with stations whose entity isn't known last; **Flags** puts the most important alert first, in the order of the alert list, then worked stations; **Offset** goes by audio frequency, lowest first. Your own transmissions come first in their period. While **Pin calling you** is on, stations that called you in the latest period stay in the **Calling you** group on top. Call boxes are not affected.
- **Period breaks** (in Options) draws a line between decode periods (every 15 seconds for FT8), with the period's time and how many decodes and calls it had.

### Running WSJT-X from the monitor

Above the decodes there is one short line for each WSJT-X or JTDX, in its colour:

- Its source tag and name.
- **TX** in red while it is on the air (the whole line turns red too), **Tx on** when Enable Tx is ticked and it is waiting for its period, **Tx off** otherwise.
- **Tx:** the message it is sending, or will send next.
- Where the QSO has got to (see below), while it is in a QSO or calling CQ.
- **Tx watchdog** in red when WSJT-X's watchdog has stopped transmitting. Tick Enable Tx in WSJT-X, or answer a station, to carry on.
- The buttons described under *Controls*.

**More controls** also shows the rest: band, mode and dial frequency, **Decoding** while it decodes, **DX** call and grid, **Rpt** the report it will send, **Rx** and **Tx** audio offsets in Hz, and the T/R period.

With the source box set to one program, only its line shows.

#### Colouring stations in WSJT-X

In **Settings → Radios and programs**, tick **Colour needed and watched stations in WSJT-X's Band Activity window** and QRZero asks WSJT-X to colour each new decode's sender there: **orange** for a new DXCC, **yellow** for a new band for that DXCC, **blue** for a station on your watch list. It is off by default, needs **Accept UDP requests** like the controls, and WSJT-X keeps a colour for the rest of its session, even after you have worked the station.

#### Where the QSO is

QRZero works this out from the message being sent, compared with your call:

| Shown | Message being sent |
| --- | --- |
| **Calling CQ** | CQ N0CALL EN34 |
| **Calling K1ABC** | K1ABC N0CALL EN34 |
| **Sending report** | K1ABC N0CALL -12 |
| **Sending R+report** | K1ABC N0CALL R-08 (**Sending R+grid** for the contest R EN34) |
| **Sending RRR** / **Sending RR73** | K1ABC N0CALL RR73 |
| **Sending 73** | K1ABC N0CALL 73 |
| **Sending free text** | anything else |

Nothing is shown when Enable Tx is off and nothing is being sent. WSJT-X doesn't report its QSO state, only the message, so a free-text QSO or a message from someone else's call shows as free text.

#### Controls

- **Halt TX** stops transmitting at once, as WSJT-X's Halt Tx button does.
- **Stop after this** unticks Enable Tx, so the current transmission finishes and no more follow.
- **Call CQ** puts "CQ *your call* *grid*" (from WSJT-X's own settings) in Tx5 and sends it next.
- **More controls** opens a second line:
  - **Message**, **Send**: puts any text in Tx5 and sends it next; **Set Tx5** only puts it there. Free text is up to 13 characters.
  - **DX call**, **Grid**, **Set DX**: fills in WSJT-X's DX call and grid and generates the standard messages, ready to call that station.
  - **Rx offset**, **Set Rx**: moves WSJT-X's Rx frequency.
  - **Mode**: switches between FT8 and FT4.
  - **Configuration**, **Switch**: switches WSJT-X to another of its configurations, by its exact name.
  - **Replay**: WSJT-X sends everything in its Band Activity window again, for example after QRZero was restarted. Decodes already listed aren't repeated.
  - **Clear windows**: clears WSJT-X's Band Activity and Rx Frequency windows, and that program's decodes here.
- **Double-click** a decode to answer it, as before.

Send and Call CQ only go out while Enable Tx is on in WSJT-X, and QRZero can't tick it for you (see below). If it is off, Call CQ still puts the CQ in Tx5 and clicks Now, then tells you to tick Enable Tx in WSJT-X; the message is sent at the next period once you do. Both also need **Accept UDP requests** ticked in WSJT-X. Answering a decode by double-clicking it ticks Enable Tx too, if WSJT-X's **Double-click on call sets Tx enable** setting is on.

#### What can't be done from here

WSJT-X's UDP interface only accepts a short list of requests, so some things still need WSJT-X itself:

- **Ticking Enable Tx.** There is no request for it. Answering a decode (double-click) can tick it, as above; Halt TX and Stop after this can untick it. This is why **Call CQ** and **Send** do nothing on the air while Enable Tx is off: they only fill in and select Tx5, and QRZero tells you when Enable Tx is off. Tick Enable Tx in WSJT-X (the checkbox, or Alt+N) and the message goes out at the next period. QRZero doesn't press that key for you.
- **Choosing Tx1 to Tx6.** WSJT-X moves through them by itself; QRZero can only set and send Tx5 (free text).
- **The Tx offset.** Only the Rx offset can be set. Set the Tx offset in WSJT-X (Shift+click the waterfall, or the Rx to Tx button).
- **Clearing the DX call.** An empty DX call means "leave it as it is", so it can be changed but not emptied.
- **The dial frequency, band and power**, Hold Tx Freq, auto sequencing and the other settings.
- **JTDX** accepts fewer requests than WSJT-X: it ignores switching configuration, and may ignore other requests depending on its version.

To make a column wider or narrower, drag the right edge of its heading; double-click that edge to give the column its normal width back. Widths are remembered on this computer. (In the list view; the grouped view has fixed columns.)

### Your transmissions in the list

Each time a program transmits, the message is added to the list once for that period, marked **TX** in red with the Tx offset in the Freq column and **Sent** in the Flags column. In **Call boxes** it is a red **TX:** line at the top of that period. These lines always show, whatever the filters; click and double-click do nothing on them. They need WSJT-X 2.1 or later, which sends the Tx message.

### Call boxes

Set **View** to **Call boxes** (in **Options**) to see the stations heard rather than every line, much like JTAlert's callsign list. Each period gets its own row of boxes, one per station, with its signal report. The newest period is at the top.

- A box is coloured by its most important alert, with a short tag beside the call: **ME** calling you, **WL** on your watch list, **DXCC** new country, **MAR** Marathon country or zone this year, **BAND** country new on this band, **MODE** country new in this mode, **NEW** new call, **NB** call new on this band. The colours and which alerts are on are yours to choose (see below).
- A line under the box means the station is calling CQ. A grey call is already worked on this band.
- The boxes in a row are in order of importance, following the alert list, with CQs ahead of the rest and worked stations last.
- Hover over a box to see the full message, country and alerts. Click and double-click work as in the line view, and **CQ only**, **Needed only** and the source box apply here too.

Both choices are remembered.

### Alerts and filters

**Alerts and filters…** in the **Options** menu chooses which stations stand out and which are hidden. Changes apply straight away, in the main window and any popped-out monitor.

- **Alerts**: tick the ones you want and pick a colour for each. A station gets the colour of the first ticked alert that fits it, from the top of the list down. The same colours shade the rows in the line view and name the alerts in its Flags column. **Needed only** shows just the stations with a ticked alert. New call and New call on band are off to start with. New grid applies on 6 m and up only.
- **Hide stations already worked on this band.** A station that is still needed for this year's Marathon stays in the list.
- **Weakest signal to show**: hides decodes below that many dB. Leave it empty to show all.
- **Continents to show**: tick the ones you want; with none ticked, all are shown.
- **Calls to ignore**: a list such as `K1ABC, W1AW, VE*`, where a `*` at the end matches every call starting with what comes before it.

Stations calling you always show, whatever the filters. **Reset** puts everything back as it started.

### Where each decode came from

Every decode has a short tag in the **Src** column and a coloured left edge; each WSJT-X or JTDX gets its own colour, the same one as its line in the control strip above the list. Hover over the tag for the full story: the program, its instance name, its configuration, the radio it's on and the dial frequency.

QRZero works the source out from what the program sends, in this order:

1. **A slice or receiver in the instance name or configuration name.** "Slice A", "slice-b", "VFO B" or "RX2" anywhere in either gives the tag **A**, **B**, ... and a label such as *Slice A · WSJT-X*.
2. **A radio QRZero follows on the same frequency.** If one of your rigs (Hamlib, TCI or a serial rig, not WSJT-X or N1MM) is within 3 kHz of the instance's dial frequency, the decode is labelled with that radio, for example *FT-991A · JTDX*. With TCI each Flex slice is its own radio (*FLEX-6600 A*, *FLEX-6600 B*), so the slice letter comes from there. If two radios sit on the same frequency and nothing in the names says which, QRZero doesn't guess.
3. **The configuration name** (other than "Default"), then **the instance name**.

To make this reliable with several copies, name them after the slice:

- **WSJT-X**: start each copy with `--rig-name`, for example a shortcut to `wsjtx.exe --rig-name="Slice A"`. Its instance name becomes *WSJT-X - Slice A*. Without a slice in the name, the tag is the first few characters of the rig name (`--rig-name=IC7300` shows **IC7**).
- **WSJT-X configurations** (**File → Settings**, **Configurations** menu): a configuration called "Flex Slice B" labels that copy *Slice B* too. Recent WSJT-X versions send the configuration name; JTDX doesn't.
- **JTDX**: its instance name starts with JTDX. Most versions accept the same `--rig-name` option; otherwise QRZero relies on the radio's frequency (step 2).

The DXCC flags need the country file (see below) and compare with QSOs in the open log.

## Clock warning

FT8 and FT4 need the clock of the computer running WSJT-X to be right. QRZero watches the time offset (**DT**) of the decodes, and when the stations heard typically differ from that clock by 1 second or more (FT8), or 0.5 seconds (FT4), it shows **Check clock** with the figure in the top bar and on that program's line in the FTx monitor. Hover over it for which program and which way.

- **DT +** means signals arrive late: the clock may be fast, or the audio from the radio is delayed, as it can be from a networked radio such as a Flex. **DT −** means they arrive early: the clock is probably slow.
- Each WSJT-X or JTDX is judged on its own, so it is that program's computer to check, which need not be the one QRZero runs on. Set its time from the internet (on Windows, **Settings → Time & language → Date & time → Sync now**; on a Mac, turn on automatic date and time).
- It takes at least six different stations over two periods, taking the middle value, so a few stations with bad clocks don't set it off. It goes away by itself once the offsets come back.
- With the clock several seconds out WSJT-X decodes little or nothing, so there is nothing to judge from. If decodes stop on a busy band, check the clock.

## N1MM Logger+

In N1MM open **Config → Configure Ports, Mode Control, Winkey, etc → Broadcast Data**, tick **Contacts** and **Radio**, and set the address to `127.0.0.1:12060`. QSOs logged in N1MM are copied into the open log; when you edit or delete one in N1MM, QRZero follows.  N1MM's own radio info is ignored; QRZero follows the radio connection itself.

## Country file

DXCC entities for decodes, spots and the map come from AD1C's country files (country-files.com). QRZero downloads `cty.csv` when it first starts and every two weeks after. If your PC can't reach the site, download the file elsewhere and use **Load cty.csv or cty.dat…**. Both buttons are in **Settings → Callsign lookup**, under **Country file**, and act at once.

When a QSO is logged without a DXCC entity (for example with QRZ lookups off), QRZero fills in `DXCC`, `COUNTRY`, `CONT`, `CQZ` and `ITUZ` from the country file.
