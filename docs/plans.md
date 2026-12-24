# Arbeitsplan: Abarbeitung der „Bekannten Grenzen / To-dos“ — Übersicht

Die Pläne leben als Einzeldokumente in [`docs/plans/`](plans/) (pro Thema
ein Dokument `pXX-…md`); diese Datei führt nur noch den Status. Stand:
jeweils aktuell gehalten; ✅-Einträge nennen den umsetzenden Commit im
Dokument.

Legende: ⬜ geplant · 🟨 in Arbeit · ✅ fertig · ⛔ nicht umsetzbar (Begründung im Dokument) ·
⏸ zurückgestellt (langfristig; Reaktivierung nur nach manueller Freigabe)

| Plan | Thema | Status | Dokument |
|------|-------|--------|----------|
| P1 | Bridge: Seiten-Metadaten (URL/Titel/Ladestatus, window.close, Crash) | ✅ | [p1-bridge-seiten-metadaten.md](plans/p1-bridge-seiten-metadaten.md) |
| P2 | Zoom per Strg+Wheel | ✅ | [p2-zoom-per-strg-wheel.md](plans/p2-zoom-per-strg-wheel.md) |
| P3 | Bridge: Embedder-Controls (Select-Dropdown, Tooltip, JS-Dialoge) | ✅ | [p3-bridge-embedder-controls.md](plans/p3-bridge-embedder-controls.md) |
| P4 | Pump bedarfsgesteuert statt starr 60 Hz („vsync-artig“) | ✅ | [p4-pump-bedarfsgesteuert.md](plans/p4-pump-bedarfsgesteuert.md) |
| P5 | Tastatur/IME: Wiederholungen + Komposition | ✅ | [p5-tastatur-ime.md](plans/p5-tastatur-ime.md) |
| P6 | Vollbild (`notify_fullscreen_state_changed`) | ✅ | [p6-vollbild.md](plans/p6-vollbild.md) |
| P7 | `window.open` / `request_create_new` | ✅ | [p7-window-open.md](plans/p7-window-open.md) |
| P8 | Multi-WebView pro Prozess (getestet statt „ungetestet“) | ✅ | [p8-multi-webview-prozess.md](plans/p8-multi-webview-prozess.md) |
| P9 | CI | ⏸ zurückgestellt (Repo-Seite vorbereitet; Reaktivierung nur nach manueller Freigabe, wenn die grundlegenden Punkte abgearbeitet sind) | [p9-ci.md](plans/p9-ci.md) |
| P10 | ServoWebViewControl als eigenes Projekt → NuGet-Paket | ⏸ zurückgestellt (Aufteilung erfolgt; Reaktivierung nur nach manueller Freigabe, wenn die grundlegenden Punkte abgearbeitet sind) | [p10-steuerung-nuget.md](plans/p10-steuerung-nuget.md) |
| P11 | JavaScript aus dem Control auswerten | ✅ | [p11-javascript-auswerten.md](plans/p11-javascript-auswerten.md) |
| P12 | Message-Kanal à la WebView2 (`chrome.webview`) | ✅ | [p12-message-kanal.md](plans/p12-message-kanal.md) |
| P13 | Mini-DevTools im Control (eigene Inspect-Seite) | ✅ | [p13-mini-devtools.md](plans/p13-mini-devtools.md) |
| P14 | Neues Fenster als eigenes Fenster (`window.open`, `target=_blank`) | ✅ | [p14-neues-fenster.md](plans/p14-neues-fenster.md) |
| P15 | WebGPU optional aktivieren | ✅ | [p15-webgpu.md](plans/p15-webgpu.md) |
| P16 | Web-Kompatibilität: IndexedDB, `:has()` und IntersectionObserver | ✅ | [p16-web-kompatibilitaet.md](plans/p16-web-kompatibilitaet.md) |
| P17 | Generischer Pref-Schalter | ✅ | [p17-generischer-pref-schalter.md](plans/p17-generischer-pref-schalter.md) |
| P18 | storage_directory: persistente IndexedDB und Profilort | ✅ | [p18-storage-directory.md](plans/p18-storage-directory.md) |
| P19 | Prozess-Exit: keine Hängsleiche im Taskmanager | ✅ | [p19-prozess-exit.md](plans/p19-prozess-exit.md) |
| P20 | `pointer-events` für ARD-/tagesschau-Bedienelemente | ✅ | [p20-pointer-events.md](plans/p20-pointer-events.md) |
| P21 | MIME-Typ-Eingriff: Rohtext statt „Unknown content type“ | ✅ | [p21-mime-typ-eingriff.md](plans/p21-mime-typ-eingriff.md) |
| P22 | Trefferquellen verbreitern: Query-Muster + Endungs-Registry (Nutzerbericht zu P21) | ✅ | [p22-trefferquellen-mime.md](plans/p22-trefferquellen-mime.md) |
| P23 | Externe SVG-Sprites: fehlende Icons/Buttons auf zdf.de (Nutzerbericht Dez 2026) | ✅ | [p23-externe-svg-sprites.md](plans/p23-externe-svg-sprites.md) |
| P24 | `aspect-ratio` an nicht-ersetzten Boxen: ZDF-Rumpf kollabiert (Nutzerbericht Dez 2026) | ✅ | [p24-aspect-ratio.md](plans/p24-aspect-ratio.md) |
| P25 | Videos auf zdf.de laufen gar nicht (Nutzerbericht Dez 2026) | ✅ | [p25-videos-zdf-mse.md](plans/p25-videos-zdf-mse.md) |
| P26 | ZDF-Mediathek: natives HLS aus dem ld+json der Seite (Dez 2026) | ✅ | [p26-zdf-hls-fallback.md](plans/p26-zdf-hls-fallback.md) |
| P27 | Checkout-Update: Servo main 5ea3cfe82a7 → 482d1b148b1 → 1884f3b2cd8 | ✅ (dokumentarisch 21.12., s. P37) | [p27-checkout-update.md](plans/p27-checkout-update.md) |
| P28 | Pref-Aufzählung: alle Schalter der servoshell-Config auslesbar und setzbar | ✅ | [p28-pref-aufzaehlung.md](plans/p28-pref-aufzaehlung.md) |
| P29 | Wake-up-Signal für den Eventloop (EventLoopWaker statt reinem Takt) | ✅ | [p29-wakeup-signal-fuer-den-eventloop.md](plans/p29-wakeup-signal-fuer-den-eventloop.md) |
| P30 | Navigation: Verlaufs-Exporte, Verlaufs-/Navigationsereignisse, Veto | ✅ | [p30-navigation-und-verlauf.md](plans/p30-navigation-und-verlauf.md) |
| P31 | Konsole nativ, Kernel-Fehler, DevTools-Server-Anbindung | ✅ | [p31-konsole-fehler-devtools-server.md](plans/p31-konsole-fehler-devtools-server.md) |
| P32 | Skripte abschaltbar machen (javascript_enabled, scripts_blocked) | ✅ | [p32-skripte-abschalten.md](plans/p32-skripte-abschalten.md) |
| P33 | Brückenskripte folgen dem JavaScript-Schalter | ✅ | [p33-brueckenskripte-folgen-js-schalter.md](plans/p33-brueckenskripte-folgen-js-schalter.md) |
| P34 | Favicon: natives Ereignis und Pixel-Callback | ✅ | [p34-favicon-ereignis-und-export.md](plans/p34-favicon-ereignis-und-export.md) |
| P35 | Async Clipboard: Präferenz-Hebel statt Brücke | ✅ | [p35-async-clipboard-pref.md](plans/p35-async-clipboard-pref.md) |
| P36 | Profil-/TLS-Ergänzungen: cache_directory, certificate_path, host_file | ✅ | [p36-profil-und-tls-ergaenzungen.md](plans/p36-profil-und-tls-ergaenzungen.md) |
| P37 | Grenzen nachziehen: „Bekannte Grenzen“ gegen Kern, rustdoc und Upstream-Issues | ✅ | [p37-grenzen-nachziehen.md](plans/p37-grenzen-nachziehen.md) |
| P38 | Echter DevTools-Inspektor in der App (RDP-Client im Panel) | ✅ | [p38-devtools-inspektor-in-der-app.md](plans/p38-devtools-inspektor-in-der-app.md) |
| P39 | YouTube-Ergebnisliste: Grenze „SPA-Upgrade im Kern“ (Doku) | ✅ | [p39-youtube-suchliste.md](plans/p39-youtube-suchliste.md) |
| P40 | Stop: laufende Fahrt abbrechen + Pinch-Zoom-Brücke (Hebel aus neuem Checkout) | ✅ | [p40-stop-und-pinch.md](plans/p40-stop-und-pinch.md) |
| P41 | Wikipedia-Crash im Script-Thread: hermetischer Repro (centralNotice-Kaskade), Timing-Fenster, Grenze dokumentiert | ✅ | [p41-wikipedia-crash-skript-thread.md](plans/p41-wikipedia-crash-skript-thread.md) |
| P42 | surfman-Startwarnung: GPU-Auswahl-Symbole fehlen in der Host-EXE (Cosmetics, notiert) | ⬜ | [p42-surfman-gpu-symbole.md](plans/p42-surfman-gpu-symbole.md) |
| P43 | Browser-Leiste (Zurück/Vor/Stopp/Neu laden + Adresse) als eigenes Steuerelement, Statusleiste im Beispiel | ✅ | [p43-browser-leiste-statusleiste.md](plans/p43-browser-leiste-statusleiste.md) |
| P44 | tagesschau-Player-Knöpfe unerreichbar: zweiter Stylo-Pin-Drift, Fix + Drift-Wache; Frame-Frage verneint | ✅ | [p44-stylo-pin-drift-abermals.md](plans/p44-stylo-pin-drift-abermals.md) |

Historische Gesamt-Doku aller Abschnitte: [00-gesamt-doku.md](plans/00-gesamt-doku.md)
