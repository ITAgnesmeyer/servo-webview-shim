# P25 - Videos auf zdf.de laufen gar nicht (Nutzerbericht Dez 2026) ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Symptom (Nutzerbericht):** Auf zdf.de startet kein Video — anders als auf
  tagesschau.de, wo progressive `<video>`-Quellen mit P20 schon liefen.
- **Untersuchung (Dez 2026, Mini-Harness off-screen, Consent-Klick vorher):**
  - Grundprinzip funktioniert: lokale, mit ffmpeg erzeugte `t.mp4`
    (h264+aac) in `<video autoplay muted>` spielt in der Shim-DLL —
    `readyState:4`, `currentTime` läuft, `canPlayType` sagt „probably“ für
    MP4 und WebM. Feature `media-gstreamer` ist Default in `rust/Cargo.toml`;
    das GStreamer-SDK bringt isomp4/matroska/hls/dash/adaptivedemux2/vpx/
    openh264 mit.
  - Die API fehlt: `window.MediaSource` und `window.ManagedMediaSource` sind
    in Servo `undefined`; der Checkout kennt keinerlei
    `MediaSource`/`SourceBuffer`-WebIDL/-Rust (in
    `components/script/dom/media/` liegen nur MediaStream/MediaSession & co).
    MSE-Player (dash.js/Shaka/HLS.js-Bauart) können damit prinzipbedingt nicht
    füttern.
  - ZDF-Mediathek-Artikel (video/dokus/wiso…): nach Navigation 22 s lang **kein
    `<video>`, kein IFrame, kein Player-Knoten** (`playerN:0`), alle
    Player-Bibliotheken (`jwplayer`,`Hls`,`dashjs`,`videojs`,`shaka`)
    `undefined`; Klick auf den Play-Knopf (`clicked:#playLarge`) plus weitere
    15 s ändert nichts — keine Konsole-Ausgaben (UserScript-Hook), keine
    `.mpd`/`.m3u8`/Media-API-Requests (nur `api.zdf.de/graphql` fürs EPG).
    Die Seite initialisiert ihren Player also gar nicht erst — plausibel eine
    capability-Gating (`MediaSource` vorhanden?) beim Modul-Import, aber
    Interpretation, nicht Beweis.
- **Einordnung (AGENTS-Reihenfolge):** Kein Shim-Schalter möglich (Servo-Pref
  existiert nicht, API fehlt komplett); Host-Polyfill verworfen — es hieße,
  DASH/HLS-Demuxing und MSE komplett neu zu bauen. Also Option 3: Grenze.
- **Grenze (in README dokumentiert):** Adaptive Ströme (DASH/HLS über MSE)
  spielen auf keiner Seite, deren Player MSE braucht — dazu zählt die
  ZDF-Mediathek; progressive `<video src>` (mp4/webm) funktionieren.
  Referenz: Firefox/Chrome implementieren MSE vollständig; im Servo-Kern
  fehlt es (bewusst nicht angefasst). Für die ZDF-Mediathek mildert P26.
- **Aufarbeitung (P25-Nachlese, 16.12.2026):**
  - Upstream-Lage: MSE ist in servo/servo als Issue
    [#22416](https://github.com/servo/servo/issues/22416) offen und seit
    30.11.2026 wieder aktiv (Label `B-roadmap`, `C-assigned`); zwei PRs
    (#47269, #40423 — letzterer gated hinter Pref
    `dom_media_source_extensions_enabled`, „Fixes #22416“) wurden ohne Merge
    geschlossen, servo/media#458 (MSE in libmedia) offen. An der Grenze
    ändert sich also nichts — aber sie hat einen Hebel.
  - **HLS-Befund (neu):** Servos *nativer* HLS-Pfad (`<video src=…m3u8>` →
    `playbin`/`hlsdemux`, ohne MSE!) funktioniert — **wenn die Playlist
    absolute Segment-URLs enthält**. Mit relativen URIs (Normalfall, auch bei
    ffmpeg-`-hls_playlist_type vod`-Ausgabe) stirbt er mit
    `Could not parse playlist … Invalid playlist`
    (`GstHLSDemux:hlsdemux0`). Root-Cause im unveränderten Kern: die
    `servosrc://`-Bridge (`components/media/backends/gstreamer/player.rs`,
    `source.rs`) gibt die Medien-URL als URI ohne Basis-URI weiter, `hlsdemux`
    kann relative Angaben daher nicht auflösen.
  - UserScript-Welttest: `servo_webview_add_user_script`-Skripte laufen in
    der **Hauptwelt** und **vor** den Page-Skripten (Sonde: alle Page-Marks
    sahen `typeof window.__us === "string"` bei 76 ms; Bestätigung im Kern:
    `components/script/dom/userscripts.rs` → `evaluate_js_on_global`).
    Host-seitige Workarounds im P13-/P23-Muster sind damit machbar.
  - **Umsetzung (AGENTS-Stufe 2 — Host-Seite, dokumentiert + abschaltbar):**
    `servo_webview_set_hls_fix(1|0)` /
    `ServoWebViewControl.HlsPlaylistFixEnabled` (prozessweit, Standard
    **aus**, UserScript `HLS_FIX_SCRIPT` am UserContentManager, Muster P23):
    fängt `HTMLMediaElement.src` auf `.m3u8` (http/https), holt die Playlist
    per `fetch`, ersetzt URI-Zeilen und `URI=`-Attribute
    (`EXT-X-STREAM-INF`/`MEDIA`/`MAP`/`I-FRAME-STREAM-INF`) gegen absolute
    URLs und setzt das Ergebnis als Blob unters Element (einmalig pro
    Element, `WeakSet`; danach natives `hlsdemux`-Demuxing). Ein `play()`
    direkt nach dem Blob-`src`-Wechsel verpufft in Servo manchmal
    (Element bleibt `paused` bei `readyState:2` — Load-Start-Race, im Test
    wiederholt beobachtet); das Script spielt deshalb eine Task-Runde
    spaeter erneut, falls das Element dann noch pausiert. Beispiel:
    `SERVO_HLS_FIX=1` schaltet es an.
  - **A/B-Beleg (Mini-Harness, ffmpeg-Fixture mit relativen URIs):** ohne
    Schalter `err:4` + `Invalid playlist`; mit Schalter (zuerst über das
    baugleiche UserScript extern, dann mit dem eingebauten Schalter):
    `src` = Blob-URL, `readyState:4`, `currentTime` bis 5,8 s bei
    `duration:5`, `timeupdate`×13, sauberes Ende. Grenzen:
    Live-Playlists ohne `EXT-X-ENDLIST` laden nicht nach; MSE-Player
    (hls.js/Shaka-Bauart) bleiben unberührt; ZDF-Mediathek bleibt wegen
    MSE-Gating eine Grenze.
