# P32 — Skripte abschaltbar machen (Schalter `javascript_enabled` und `scripts_blocked`) ⬜

> Übersicht und Legende: [plans.md](../plans.md)

- **Ausgangslage:** Bei der Durchsicht fiel auf, dass der Shim angeforderte
  JS-Ausführungen ausnahmslos an libservo weitergibt. **Korrektur gegenüber
  der ersten Audit-Notiz:** die vermutete `UserContentManager`-Prüfung
  `allow_js` **existiert nicht** (in keiner Servo-Revision; Beobachtung
  stammte aus einem anderen Browser-Toolkit). Auch eine
  `dom_javascript_enabled`-Pref fehlt; das in älteren Revisionen existierende
  `SchemeList`-Feld mit `javascript`-Eintrag ist im aktuellen Baum nicht mehr
  vorhanden. **Servo bietet kernseitig keinen JS-Aus-Schalter** — alles ist
  host-seitig zu lösen. Was es gibt: den Delegate-Hook
  `load_web_resource` (P21-Pfad) mit `WebResourceLoad::cancel()`
  (`external/servo/components/servo/webview_delegate.rs:316`) für Subresource-
  Lasten, und (nach P30) das `request_navigation`-Veto für `javascript:`-URLs.
- **Umsetzung:**
  1. Export `servo_webview_set_javascript_enabled(handle, 0|1)` + property
     `ServoWebViewControl.IsJavaScriptEnabled` (Default **an**). Aus:
     `servo_webview_evaluate_js` liefert keine ID (Callback unterbleibt);
     betroffen sind nur **vom Host angeforderte** Auswertungen (P11/P12/
     P13-Brückenlaufen weiter, siehe P33 für deren Abschaltung).
  2. Export `servo_webview_set_scripts_blocked(handle, 0|1)` (Default 0):
     aus = `load_web_resource` beantwortet Lasten mit Destination
     *script* mit `cancel()` statt sie zu laden; `javascript:`-URLs werden
     über das P30-Navigations-Veto abgewiesen. dokumentierte Grenze:
     Inline-`<script>`-Blöcke und On-Attribute laufen ohne Netzlast und
     sind nicht erfasst (kein Kern-Hebel).
- **Betroffene Dateien:** `rust/src/lib.rs`, `dotnet/ServoWebView/ServoWebViewControl.cs`,
  README-Schalterliste, `docs/embedding/05-javascript-und-inspektion.md`,
  „Bekannte Grenzen“ (Inline-Skripte).
- **Test:** UI-Test (Hinweis): Seite mit `<script src=extern>` ändert
  `document.title` — mit Block bleibt der Titel; `evaluate_js` mit
  `javascript_enabled=0` liefert keinen Callback.
- **Stand:** ⬜ geplant.
