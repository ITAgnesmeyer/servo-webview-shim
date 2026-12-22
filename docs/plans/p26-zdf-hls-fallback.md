# P26 - ZDF-Mediathek: natives HLS aus dem ld+json der Seite (Dez 2026) ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Auslöser (Nutzerbericht):** „`SERVO_HLS_FIX` bringt nichts bei ZDF.“ —
  Richtig, denn der Fix (P25-Nachlese) fängt native `.m3u8`-`src`-Angaben;
  der NGPlayer der Mediathek spielt aber über MSE und bleibt damit in der
  P25-Grenze. Die Suche nach dem nächsten Hebel förderte jedoch zutage, dass
  die Grenze für Mediathek-VOD doch eine Host-Brücke hat.
- **Befund (neu):** Die Videoseite liefert dasselbe Programm nativ mit: Die
  serverseitig gerenderten `ld+json`-Blöcke enthalten unter `contentUrl` ein
  öffentliches, DRM-freies `master.m3u8` (`zdfvod.akamaized.net`, MPEG-TS,
  `avc1.4d401f,mp4a.40.2`; alle Variant- und Segment-URIs absolut).
  Direkttest in einem lokalen `<video src=…m3u8>`: `readyState:4`,
  `currentTime` läuft (duration 1943 s). Zugleich bestätigte die Sonde den
  P25-Befund von der anderen Seite: das initiale HTML enthält **kein
  `<video>`** (`videoTagCount:0`, keine Player-Ids/-Klassen/-Custom-Elements),
  und auch der Chromium-Vergleich zeigt das Video nicht im Light-DOM — ein
  nur übernehmendes Script griffe also nie, nötig war ein Injektions-Zweig.
- **Einordnung (AGENTS-Reihenfolge):** Kein Kernhebel (MSE-Grenze bleibt);
  aber die Seite selbst stellt die abspielbare Quelle bereit → Stufe 2:
  Host-Seite. Polyfillartig und seitenbezogen, deshalb dokumentiert und
  per Default **abgeschaltet**.
- **Umsetzung:** Export `servo_webview_set_zdf_hls(1|0)` (prozessweit, zählt
  pro View-Erzeugung), Control-Schalter
  `ServoWebViewControl.ZdfHlsFallbackEnabled`, Beispiel-Env
  `SERVO_ZDF_HLS=1`. Das UserScript `ZDF_HLS_SCRIPT` (Hauptwelt, vor den
  Page-Scripts, Muster P23/P25) nimmt pro Dokument höchstens ein Video ins
  Spiel: taucht ein sichtbares, leeres `<video>` (kein `src`/`srcObject`,
  ≥200×80 px) auf, erhält es die Playlist; sonst zeigt es nach ~4 s
  Hydration-Frist ein eigenes `<video controls playsinline>` als festes
  Overlay oben am Fensterrand (zentriert, 90 % der Viewportbreite, max.
  920 px, 16:9; ein x-Knopf blendet es für dieses Dokument aus — zur
  Vorgeschichte der Kasten-Heuristik siehe „Nachsteuerung“). Anlauf zuerst
  ohne Ton, eine Runde später gemuteter
  Zweitanlauf, falls noch `paused` (Autoplay-Block, P25-Befund).
  SPA-Navigationen (`history.pushState`) entfernen das eigene Video und
  starten je Dokument neu. Der HLS-Fix (P25) ist nicht nötig — die
  VOD-Manifests sind durchgehend absolut; mit dem Fix wandert die URL
  trotzdem korrekt durch den Blob-Rewrite (zur Live-Absolutierung siehe
  „Nachtrag“).
- **Nachsteuerung (Nutzerbericht „funktioniert das nicht“, Dez 2026):** Die
  DOM-Sonde war grün — das Fenster selbst zeigte aber nichts. Der
  Selbst-Screenshot eines sichtbaren Harness-Fensters brachte den Befund:
  die Kasten-Heuristik (größter „player“-Treffer, sonst größtes 16:9-artiges
  Feld, top < 2000) landete auf einem Inhalts-`SECTION` (1084×1291 px, oben
  bei y≈590) — im 1100×760-Fenster lag die Video-Mitte bereits unter dem
  Viewport (`elementFromPoint` dort: nichts), im Beispiel-Fenster (Client
  1000×640) erst recht; clipping war es nicht (alle Vorfahren
  `overflow:visible`). Der echte Player-Kasten der Mediathek ist vor der
  Hydration zu flach für das 16:9-Raster (Höhe/Breite ≈ 0.24) und wurde
  darum nie gefunden. Seither ist das eigene Video ein festes Overlay oben
  am Rand — deterministisch sichtbar, mit x-Knopf statt Heuristik.
- **Nebenbefund (TLS für GStreamer-Unteranfragen):** https-HLS-Playlists
  scheiterten zunächst komplett — `hlsdemux` holt Unter-Playlists über
  GLib-Netzwerk statt Servos rustls-Stapel, und ohne auffindbares TLS-Modul
  heißt es „TLS/SSL support not available; install glib-networking“. Im
  GStreamer-SDK liegt das OpenSSL-Modul unter `lib\gio\modules`; die
  Beispiel-App setzt nun `GIO_MODULE_DIR` darauf (wie zuvor schon `PATH`,
  `GST_PLUGIN_PATH`, `GST_REGISTRY`). Ohne diese Variable findet ein Host
  kein https-HLS — in `docs/embedding.md` (Abschnitt „TLS“) dokumentiert.
- **Test (Dez 2026, Mini-Harness mit echtem Fenster + Selbst-Screenshot,
  echte ZDF-Seite, ~18 s):** mit `SERVO_ZDF_HLS=1` — mit *und* ohne
  `SERVO_HLS_FIX=1` — `videos:1`, eigenes Element (`ours:true`), Overlay bei
  y=8, 920×518, `readyState:4`, `currentTime` 10–16 s bei `duration`
  1943.3 s, `paused:false`, `error:0`; im Screenshot Bild der Sendung und
  Regiebalken („00:08 / 32:23“) klar sichtbar, x-Knopf oben rechts. Ohne
  Schalter weiterhin `videos:0` (reine P25-Grenze).
- **Grenzen (bewusst):** nur `*.zdf.de`/`*.zdfmedia.de`; höchstens ein Video
  pro Dokument; auth-pflichtige Beitrags-JSONs (FSK-/Geo-Sperren) werden
  nicht nachgebaut — eine gesperrte Sendung scheitert wie auf der Seite am
  CDN; keine EME-verschlüsselten Filme (Live kam erst im Nachtrag dazu);
  Injektionsort: festes
  Overlay oben am Rand (x-Knopf blendet es aus). Die MSE-Grenze selbst besteht weiter (upstream
  servo/servo#22416) und gilt für jede Seite, deren Player kein natives
  HLS-Angebot macht.

## Nachtrag (22.12.2026) — Live- und /play/-Routen

- **Auslöser (Nutzerbericht):** „`https://www.zdf.de/play/live-tv/…` bewegt
  sich nicht“ — schwarz, `readyState 0`. Die neue ZDF-App (Next.js/RSC) führt
  im eigenen DOM keinen VideoObject; ihr Wiedergabe-JSON holt sie zur Laufzeit
  per graphql von `api.zdf.de` und läuft dann wie die Mediathek in die
  MSE-Grenze (P25).
- **Fundquellen (neu im Script):** (1) `canonicalProbe`: der canonical-Link der
  App-Seite zeigt auf die alte serverseitig gerenderte Artikelseite, deren
  `ld+json` das öffentliche Live-`master.m3u8` führt — höchstens ein
  same-origin-`fetch` pro Dokument; (2) ein passiver **Netz-Mitleser**
  (fetch-/XHR-Wraper, nur JSON-/m3u8-artige Antworten): was die Seite selbst
  erfolgreich von `api.zdf.de` bekommt, wird notiert (`snipped`/`variantHint`/
  `masterTxt`). Mitleser-Funde überleben SPA-Navigationen; ein früher Abbruch
  (45-s-Frist) re-armiert, wenn später doch noch ein Fund eintrifft.
- **Befunde an der Live-Kette (Logs tit18–tit23, jeweils ohne Servo-Änderung):**
  1. Der Live-Master darf **nie direkt** aufs Element: `hlsdemux` scheitert an
     zwei `#EXT-X-STREAM-INF` mit gleichem BANDWIDTH („Invalid playlist“), und
     nach dem Fehler baut Servos Media-Element die Pipeline nicht mehr um
     (`load()` wirkungslos, `networkState 3` persistent).
  2. Die Variante steckt bei ZDF in einer **nackten URI-Zeile** unter dem
     STREAM-INF, nicht im `URI=`-Attribut — die alte Auslösung fand sie nie.
  3. Servos Media-Stack füttert `hlsdemux` über **appsrc ohne Basis-URI**
     („uri_join: Can’t build a valid uri_copy“, GStreamer 1.26): relative
     Segment-Zeilen (bei ZDF-Live üblich) laufen so nie an. Der allgemeine
     Hebel wäre der HLS-Fix (P25) — der ZDF-Fallback macht es seit diesem
     Nachtrag selbst: Playlist holen, alle URIs absolut schreiben, als `blob:`
     mounten (abhängigkeitsfrei; doppelte Rewrites mit P25 gibt es nicht, der
     Hook erkennt Blob-URLs nicht als `.m3u8` und reicht sie durch).
  4. Eine Blob-Playlist kann `hlsdemux` **nicht nachladen** (ihre URI ist der
     Blob) — mit laufendem Update-Loop bringt sie „Internal data stream
     error“, das Bild gefriert am Fensterende. Abhilfe `liveForecast`: die
     ZDF-Segmente sind strikt fortlaufend nummeriert, also wird ein
     Prognose-Fenster (folgende Segmentnummern + `#EXT-X-ENDLIST`) angehängt —
     ein Pseudo-VOD, das 1:1 mit der echten Zeit läuft; `seekLive` setzt an
     das reale Fensterende, die tick-Wache steckt vor dem Prognoseende und
     nach Segment-Aussetzern (`error` + `readyState < 2`) neu nach.
- **Test (22.12., `SERVO_ZDF_HLS=1` ohne `SERVO_HLS_FIX`):** zdfinfo-Live:
  `readyState 4`, 0 Player-Fehler über 6 min; Screenshots in 15-/20-s-
  Abständen zeigen unterschiedliche Fernsehbilder, die Player-Anzeige läuft
  sekundengenau mit der echten Zeit (03:02:21 → 03:02:41 nach 20 s). VOD
  (`heute journal`) unverändert: `readyState 4`, Bild bewegt, 0 Fehler.
  Tagesschau (fremder Host): keine Script-Spur, Seitentitel unberührt (die
  Leuchtturm-Diagnose dieses Nachtrags ist wieder ausgebaut).

Grenzen (ergänzt): Live läuft als Prognose-Fenster — die Zeitanzeige zeigt
Fensterzeit statt Sendezeit, ohne tick-Wache gefriert das Bild am Fensterende,
und ein Programm-/Segmentnummern-Wechsel (Mitternacht, Reset der Nummerierung)
heilt erst beim nächsten Wache-Durchlauf. Die übrigen Grenzen des Plans
gelten unverändert; „kein Live“ aus dem Grenzen-Punkt ist überholt.
