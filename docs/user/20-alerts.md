# Band openings and push alerts

## Band opening alerts

QRZero can tell you when stations near you start hearing a part of the world on a band, such as Asia on 10 m. It is off until you turn it on.

1. Open **Settings…**, **Alerts** and tick **Alert when a band opens**.
2. Under **Watch for**, pick a band and a continent. For one country, choose **Country…** and enter its prefix, such as `JA` or `VK`. Add a line for each band and area you care about.
3. Click **Save**.

It uses PSK Reporter's live feed: reports from receiving stations in your grid square and the squares around it. You don't need a login or a radio connected. The grid square comes from your current location (**Settings…**, **Locations**) unless you enter another.

An alert is raised when at least the number of **stations** you set from the area have been heard by at least that many different **receivers** nearby, within the time you set (3 stations, 2 receivers and 15 minutes to start with). The same band and area won't alert again until it has dropped below that for an hour. Stations within 500 km of you don't count.

**Popup** and **Sound** choose how QRZero tells you. The popup names a few of the stations with their frequencies. With ntfy set up (below), openings are sent to your phone too.

While it is on, the page shows what is heard now for each line, how many reports arrived in the last five minutes, and the latest alerts.

Things to know:

- Most reports are of FT8 and FT4, so a band that is only busy on SSB may not show.
- Receiving programs send their reports in batches, so an alert can be some minutes behind the air.
- If few stations near you report to PSK Reporter, widen **Listen in** to two squares around yours, or lower the numbers.
- Reception reports come from PSK Reporter (Philip Gladstone), through the live feed run by Tom Fanning, M0LTE.

## Push alerts (ntfy)

QRZero can send its alerts to your phone, tablet or another computer through **ntfy**, a free push service. Alerts then reach you when you are away from the radio: a needed station on the cluster, a station on your watch list, or a DXpedition you still need.

### Setting it up

1. Install the ntfy app on your phone (Android or iPhone), or open ntfy.sh in a browser.
2. In QRZero, open **Settings…**, **Alerts** and tick **Send alerts through ntfy**. QRZero makes up a topic name like `qrzero-k3m9xq2tpa7w`.
3. In the ntfy app, subscribe to that topic (on the same server, ntfy.sh unless you changed it).
4. Click **Send test**. A "QRZero test" message should arrive within a few seconds. **Save** keeps the settings.

ntfy.sh needs no account. Anyone who knows a topic there can read it, so keep the made-up name rather than something like your callsign. If you run your own ntfy server, or reserve a topic on ntfy.sh, enter its address under **Server** and an **Access token**; the token is kept in the system's password store, not in a settings file.

**Priority** sets how insistently your phone announces the alerts (ntfy's levels, from Min to Urgent).

### What is sent

- **Needed cluster spots**, chosen the same way as the sound and popup alerts: something new only, also new bands, also new modes, or also unconfirmed slots. What counts as needed follows **Settings…**, **Awards**, **Spot flags** (the awards, bands and modes you chase, and the DX Marathon). The same call, band and mode is sent at most once in the time you pick (30 minutes to start with). Spots the cluster replays when QRZero connects aren't sent.
- **Watch list and DXpedition alerts**: the same ones that show in the Watch list pane.
- **Band openings**, when the band opening alert above is on.

Each alert has the call and what it is needed for as its title (for example "New zone 25: UA9XX"), and the band, frequency, mode, country, spotter and comment below.

QRZero sends only while it is running, and cluster alerts need the cluster connected. The bottom of the page shows when the last alert went and the last error, if any (a wrong server address, say).
