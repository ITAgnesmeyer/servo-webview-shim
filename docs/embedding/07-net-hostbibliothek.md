# 7 · Die .NET-Hostbibliothek

[◀ 6 Featureschalter und Web-Kompatibilität](06-featureschalter-und-web-kompatibilitaet.md) · [Inhaltsverzeichnis](../embedding.md)


## Beispiel-Host: `ServoWebViewControl` (UserControl)


Die ganze Host-Logik (Erzeugung, Pump, Resize/DPI, Eingabe, Scrollbars,
Kontextmenü, Dropdowns, Tooltips, Dialoge, Cursor, Link-Hover,
Seiten-Metadaten, Zoom, DevTools-Tasten) steckt im Beispiel in einem wiederverwendbaren
`UserControl`, das in **sein eigenes** HWND rendert — es lässt sich daher in
beliebige Container setzen (`Form`-Client, `Panel`, `SplitContainer`, `TabPage`,
docking-fähige Fenster); ein `Form` mit `Dock = Fill` ist davon nicht bevorzugt.
Das Beispiel-`MainForm` ist ein dünner Host: Control erzeugen, `Url` setzen,
`LinkHovered`/`PageInfoChanged` auf den Fenstertitel ziehen, bei `PageClosed`
schließen, Fokus geben; nach dem ersten Complete demonstriert es den
Message-Kanal mit einem Echo-Roundtrip (Antwort als `M:...` im Titel) und
verdrahtet `DevToolsRequested` auf `ServoDevTools.Toggle` (F12).

API des Controls: `Url` (vor dem ersten Handle-Aufbau = Start-URL, danach =
Navigation; folgt Seitennavigationen nach), `IsReady`, `PageTitle`, `IsLoading`,
`Favicon` (Bitmap oder null, P34), `CanGoBack`/`CanGoForward` (fragen den Shim
direkt, P30),
Events `LinkHovered`, `PageInfoChanged`, `PageClosed`, `FaviconChanged` (P34),
`InitializationFailed` und `DevToolsRequested` (F12/Strg+Umschalt+I; ohne
Abonnent laufen die Tasten an die Seite) sowie `HistoryChanged`,
`TraversalCompleted` und die abbrechbaren `NavigationStarting` (args mit `Url`)
und `Unload` (P30; Alt+←/→ und F5 sind im Control belegt — die Seite sieht
diese Tasten nicht), Methoden
`ZoomIn`/`ZoomOut`/`ZoomReset` (für
Toolbar-Buttons o. ä.) sowie `GoBack`/`GoForward`/`Reload` (P30),
`EvaluateJavaScriptAsync` (Task-Ergebnis als
`ServoJsResult`), `PostWebMessage`/`PostWebMessageAsJson` + Event
`WebMessageReceived` und `AddUserScript`/`RemoveUserScript` (P11/P12).
Dazu die Bibliotheksklasse `ServoDevTools` (`Open`/`Toggle`/`Close`, P13). Und `ServoWebViewControl.WebGpuEnabled` (statische Property) schaltet WebGPU prozess-weit ein oder aus (P15, siehe ["WebGPU"](06-featureschalter-und-web-kompatibilitaet.md#webgpu)); `IndexedDbEnabled`, `CssHasSelectorEnabled` und `IntersectionObserverEnabled` (ebenfalls statische Properties) die Web-Kompatibilitäts-Schalter (P16, siehe ["Web-Kompatibilität"](06-featureschalter-und-web-kompatibilitaet.md#web-kompatibilität-indexeddb-has-intersectionobserver)). Die Prozess-einmal-Ziele `StorageDirectory` (P18) und `CacheDirectory`/`CertificatePath`/`HostFile` (P36) haben je eine statische Property plus `TrySet…`-Rückkanal (siehe [Persistente Profile](06-featureschalter-und-web-kompatibilitaet.md#persistente-profile-storage_directory)).

Lifecycle-Hinweis: WinForms kann das Handle eines Controls neu erzeugen
(Sichtbarkeitswechsel, Parent-Wechsel, manche Style-Änderungen). Eine WebView
hängt aber an genau einem HWND, deshalb baut das Control sie in
`OnHandleCreated` auf und in `OnHandleDestroyed` ab (die hinterlegte `Url`
überlebt); wer das selbst macht, muss `servo_webview_destroy` **vor** dem
Handle-Untergang aufrufen. Tastatur und Zeiger erreichen das Control direkt
(Fokus via `TabStop`/`Focus()`), `WM_VSCROLL` der Overlay-Scrollbars kommt als
Kindfenster-Nachricht ebenfalls in seinem `WndProc` an.

---

[◀ 6 Featureschalter und Web-Kompatibilität](06-featureschalter-und-web-kompatibilitaet.md) · [Inhaltsverzeichnis](../embedding.md)
