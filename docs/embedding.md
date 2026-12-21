# Einbetten des Shims (C-ABI)

`servo_webview_shim.dll` ist ein `cdylib` mit C-Funktionen (`cdecl`, `utf-8`-Strings).
`rust/build.ps1` legt es nach dem Build zentral in `lib\release\` bzw.
`lib\debug\` ab (je Profil); die DotNet-Projekte dieses Repos kopieren die per
`ShimProfile` gewählte Variante (Default release) per `Directory.Build.props`
in ihre Bin-Ordner.
Alle Aufrufe müssen **vom UI-Thread des Host-Fensters** kommen: Servos Zustand ist
`Rc`-basiert und nicht `Send`. Koordinaten und Größen sind **physische Pixel**
(Gerätekoordinaten), der HiDPI-Faktor wird separat über `scale` mitgeteilt.

Die Referenz ist nach Aufgaben in Kapitel-Dateien unter [docs/embedding/](embedding/) aufgeteilt — je Kapitel ein Dokument mit Verweis auf das vorherige und das nächste Kapitel. Vollständiges Inhaltsverzeichnis:

## 1 · [Grundlagen und Lebenszyklus](embedding/01-grundlagen-und-lebenszyklus.md)
- [Funktionen](embedding/01-grundlagen-und-lebenszyklus.md#funktionen)
- [Aufrufreihenfolge](embedding/01-grundlagen-und-lebenszyklus.md#aufrufreihenfolge)
- [Warum die Start-URL über `create` läuft](embedding/01-grundlagen-und-lebenszyklus.md#warum-die-start-url-über-create-läuft)
- [Mehrere WebViews pro Prozess](embedding/01-grundlagen-und-lebenszyklus.md#mehrere-webviews-pro-prozess)

## 2 · [Umgebung und Fehlerbilder](embedding/02-umgebung-und-fehlerbilder.md)
- [TLS](embedding/02-umgebung-und-fehlerbilder.md#tls)
- [Bekannte Begleitumstände (nicht-fatal)](embedding/02-umgebung-und-fehlerbilder.md#bekannte-begleitumstände-nicht-fatal)

## 3 · [Darstellung, Eingabe und Host-Controls](embedding/03-darstellung-eingabe-und-host-controls.md)
- [Pump-Takt (adaptiv)](embedding/03-darstellung-eingabe-und-host-controls.md#pump-takt-adaptiv)
- [Scrollbars](embedding/03-darstellung-eingabe-und-host-controls.md#scrollbars)
- [Mauszeiger (Hover-Cursor)](embedding/03-darstellung-eingabe-und-host-controls.md#mauszeiger-hover-cursor)
- [Zoom (Seitenzoom)](embedding/03-darstellung-eingabe-und-host-controls.md#zoom-seitenzoom)
- [Tastatur: Wiederholung und IME](embedding/03-darstellung-eingabe-und-host-controls.md#tastatur-wiederholung-und-ime)
- [Kontextmenü (Rechtsklick)](embedding/03-darstellung-eingabe-und-host-controls.md#kontextmenü-rechtsklick)
- [Embedder-Controls: Dropdown, Tooltip, Dialog](embedding/03-darstellung-eingabe-und-host-controls.md#embedder-controls-dropdown-tooltip-dialog)

## 4 · [Seitenereignisse und Fenster](embedding/04-seitenereignisse-und-fenster.md)
- [Link-Hover (Status-Text)](embedding/04-seitenereignisse-und-fenster.md#link-hover-status-text)
- [Seiten-Metadaten (URL/Titel/Ladestatus) + close/crash](embedding/04-seitenereignisse-und-fenster.md#seiten-metadaten-urltitelladestatus--closecrash)
- [Vollbild](embedding/04-seitenereignisse-und-fenster.md#vollbild)
- [Neues Fenster (`window.open`, `target=_blank`)](embedding/04-seitenereignisse-und-fenster.md#neues-fenster-windowopen-target_blank)

## 5 · [JavaScript und Inspektion](embedding/05-javascript-und-inspektion.md)
- [JS-Auswertung und Message-Kanal](embedding/05-javascript-und-inspektion.md#js-auswertung-und-message-kanal)
- [Mini-DevTools (P13)](embedding/05-javascript-und-inspektion.md#mini-devtools-p13)

## 6 · [Featureschalter und Web-Kompatibilität](embedding/06-featureschalter-und-web-kompatibilitaet.md)
- [WebGPU](embedding/06-featureschalter-und-web-kompatibilitaet.md#webgpu)
- [Web-Kompatibilität (IndexedDB, `:has()`, IntersectionObserver)](embedding/06-featureschalter-und-web-kompatibilitaet.md#web-kompatibilität-indexeddb-has-intersectionobserver)
- [MIME-Typ-Eingriff (Rohtext statt „Unknown content type")](embedding/06-featureschalter-und-web-kompatibilitaet.md#mime-typ-eingriff-rohtext-statt-unknown-content-type)
- [Persistente Profile (`storage_directory`)](embedding/06-featureschalter-und-web-kompatibilitaet.md#persistente-profile-storage_directory)

## 7 · [Die .NET-Hostbibliothek](embedding/07-net-hostbibliothek.md)
- [Beispiel-Host: `ServoWebViewControl` (UserControl)](embedding/07-net-hostbibliothek.md#beispiel-host-servowebviewcontrol-usercontrol)
