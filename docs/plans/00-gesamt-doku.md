# Gesamt-Doku nach Abschluss ✅

> Übersicht und Legende: [plans.md](../plans.md)

- README „Bekannte Grenzen / To-dos" gelichtet: erledigte Punkte sind zu
  Verhaltensbeschreibungen mit Restgrenzen geworden (Tooltips nur via `alt`,
  Dropdown-Zweit-Klick, Fenster-Anfragen URL-los, IME-Pfad statisch geprüft);
  reine To-dos sind keiner mehr, CI ist als Grenze dokumentiert (P9 🟨);
- `docs/embedding.md`: alle neuen Exporte in der ABI-Tabelle mit eigenen
  Abschnitten (Seiten-Metadaten, Embedder-Controls, Pump-Takt, Tastatur/IME,
  Vollbild, Neues Fenster, Mehrere WebViews); dieses plans.md durchgängig ✅
  (P1–P8), P9 🟨 (Repo-Seite vorbereitet; `ci.yml` bewusst noch nicht),
  P10 🟨 (Aufteilung erfolgt, NuGet-Schritte offen), P11/P12 ✅ (JS-Eval
  und Message-Kanal sind fertig; Restgrenzen in `docs/embedding.md`),
  P13 ✅ (Mini-DevTools fertig; Grenzen in `docs/embedding.md`),
  P14 ✅ (echtes Hilfs-Fenster fertig; `servo_webview_accept_new_window`
  und synchrones `NewWindowRequested`; Grenzen in `docs/embedding.md`).
  P15 ✅ (WebGPU einkompiliert; prozessweiter Schalter
  `servo_webview_set_webgpu` / `ServoWebViewControl.WebGpuEnabled`;
  Grenzen in `docs/embedding.md`),
  P16 ✅ (Web-Kompatibilität: IndexedDB-, `:has()`- und
  IntersectionObserver-Schalter (`servo_webview_set_indexeddb` /
  `servo_webview_set_has_selector` /
  `servo_webview_set_intersection_observer` bzw.
  `ServoWebViewControl.IndexedDbEnabled` / `CssHasSelectorEnabled` /
  `IntersectionObserverEnabled`); tagesschau.de und ardsounds.de laufen
  fehlerfrei; Grenzen in `docs/embedding.md`),
  P17 ✅ (generischer Pref-Schalter `servo_webview_set_pref` /
  `servo_webview_get_pref` / `servo_webview_pref_exists` bzw.
  `ServoWebViewControl.SetPreference`/`GetPreference`/`PreferenceExists`;
  Präfs nach Feldname mit exists/type_of-Guards gegen die Panik-Gefahr der
  generierten Zugriffe, Startliste für den Kaltstart;
  `dom_webgpu_wgpu_backend` als String-Pref erreichbar; Grenzen in
  `docs/embedding.md`),
  P18 ✅ (persistentes Profil `servo_webview_set_storage_dir` bzw.
  `ServoWebViewControl.StorageDirectory`/`TrySetStorageDirectory`;
  IndexedDB überlebt Prozessneustarts, Beispiel-Defaultprofil unter
  `%LOCALAPPDATA%`; Grenzen in `docs/embedding.md`),
  P19 ✅ (Prozess-Exit ohne HÄngsleiche: `servo_webview_shutdown` gibt
  den Anker auf die geteilte Instanz frei, `ServoWebViewControl` zühlt
  die Handles und ruft es nach dem letzten `destroy`; Grenzen in
  `docs/embedding.md`).
  P20 ✅ (SVG-Werte von `pointer-events` über
  `servo_webview_set_svg_properties` bzw.
  `ServoWebViewControl.CssSvgPropertiesEnabled` prozessweit an; die
  ARD-/tagesschau-Bedienleiste ist damit trafbar; Grenzen in
  `docs/embedding.md`),
  P21 ✅ (MIME-Typ-Eingriff: Rohtext statt „Unknown content type“ bei
  Dokumenten mit bekannter Endung via `load_web_resource`-Interception;
  Schalter `servo_webview_set_mime_retype`/`..._set_mime_defaults` und
  `ServoWebViewControl.MimeRetypeEnabled`/`MimeDefaultsEnabled`, eigene Regeln
  per `servo_webview_add_mime_rule`; Grenzen in `docs/embedding.md`),
  P22 ✅ (Trefferquellen des MIME-Eingriffs verbreitert: Query-Muster
  (`?displayMode=plain`, `?plain=1`) und 51-Endungen-Registry aus
  `ITAgnesmeyer/MimeTypeExtension` (MIT) statt 9 starrer Defaults, dazu als
  dritte Quelle das Pfad-Muster `/api/article/body` nach Nutzerbericht),
  P23 ✅ (SVG-Sprite-Polyfill: externes `<use href="datei.svg#id">` wird per
  UserScript ins Dokument kopiert und auf den von Servo gerenderten
  Gleichdokument-Pfad `#id` umgeschrieben; Schalter
  `servo_webview_set_svg_sprite`/`ServoWebViewControl.SvgSpriteInliningEnabled`,
  im Beispiel default-an, `SERVO_SVG_SPRITE=0` aus; die zdf.de-Icons sind
  damit sichtbar; Grenzen in `docs/plans/`/`docs/embedding.md`),
  P24 ✅ (aspect-ratio an nicht-ersetzten Boxen prozessweit an über
  `servo_webview_set_aspect_ratio` /
  `ServoWebViewControl.CssAspectRatioEnabled`, im Beispiel default-an,
  `SERVO_ASPECT_RATIO=0` aus; die zdf.de-Teaser-Wand kollabiert nicht mehr
  (docH 4478 → 9551, Inhaltszeilen 29 → 137 von 144); Grenzen in
  `docs/embedding.md`),
  P25 ✅ (Video/MSE: progressive Quellen spielen; der native HLS-Pfad ist
  vorhanden, scheitert aber an relativen Playlist-URIs (Basis-URI-Verlust der
  `servosrc://`-Bridge) — dafür prozessweiter Schalter
  `servo_webview_set_hls_fix` / `ServoWebViewControl.HlsPlaylistFixEnabled`
  (Playlist-Rewrite per UserScript, Blob statt relativer URI; Beispiel
  `SERVO_HLS_FIX=1`, Standard aus). MediaSource bleibt Grenze (upstream
  servo/servo#22416, offen); für die ZDF-Mediathek mildert P26; Grenzen
  in `docs/plans/`/`docs/embedding.md`),
  P26 ✅ (ZDF-HLS-Fallback: Das UserScript
  `servo_webview_set_zdf_hls` / `ServoWebViewControl.ZdfHlsFallbackEnabled`
  (Beispiel `SERVO_ZDF_HLS=1`, Standard aus) legt das öffentliche
  `master.m3u8` aus dem `ld+json`-Block der Mediathekseite in ein
  Seitenvideo oder in ein eigenes `<video controls>` als festes Overlay;
  GStreamer-Unteranfragen
  über https brauchen dabei `GIO_MODULE_DIR` auf das SDK-Modulverzeichnis,
  das Beispiel setzt es; Grenzen in `docs/plans/`/`docs/embedding.md`).
