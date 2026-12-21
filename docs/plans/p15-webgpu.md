# P15 - WebGPU optional aktivieren ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Machbarkeit geklaert (Dez 2026, Quellen- und Build-Check):** Servo bringt
  WebGPU mit (`components/webgpu` auf wgpu-Basis), aber zweifach abgestellt:
  (1) Cargo-Feature `webgpu` am `servo`-Crate — nicht in dessen `default`
  (checked per `cargo tree`: kein wgpu im Abhaengigkeitsbaum); (2) die
  prozess-weite Pref `dom_webgpu_enabled` (Standard `false`; kanonischer
  Key ist der Feldname, die servoshell-CLI zeigt ihn als
  `--pref dom.webgpu.enabled`). Die `navigator.gpu`-Bindings werden bei
  Dokumentanlage anhand der Pref exponiert. Build mit aktiviertem Feature
   gegen das geteilte target/-Verzeichnis getestet (wgpu-Stapel bereits im
  cacheffizient; DLL linkt, Export vorhanden).
- **Design:**
  - Shim: eigenes Cargo-Feature `webgpu` (in `default`, mappt auf
    `servo/webgpu`); Prozess-Static fuer den Schalter; Export
    `servo_webview_set_webgpu(int) -> int`. Wirkung in zwei Pfaden: vor dem
    ersten Start uebergibt `shared_servo()` Builder-Preferences mit der
    gesetzten Pref (`build()` setzt die globalen Preferences sonst auf
    Standard zurueck — Vorab-`set_preference` verpufft); im Betrieb sofort
    ueber `Servo::set_preference("dom_webgpu_enabled", Bool)` (neue
    Dokumente; geladene Seiten muessen neu laden).
  - .NET: statische Property `ServoWebViewControl.WebGpuEnabled` (die Pref
    ist prozess-global, daher keine Instanz-Property); Beispiel schaltet sie
    ueber die Umgebungsvariable `SERVO_WEBGPU=1`.
- **Schritte:**
  1. Shim: Feature + Static + Export + Builder-Prefs; `rust/build.ps1`;
     Code-Commit.
  2. .NET: Bindung, statische Property, Beispiel-Umgebungsschalter;
     Code-Commit.
  3. Test + Doku: Rauchtest (Probe `navigator.gpu` erst aus, Runtime-Toggle
     + Start-Pfad je `GPU-ON`; Canvas-Clear-Render -> `RENDER-OK-<format>`);
     README (Features/Grenzen), `docs/embedding.md` (ABI-Tabelle +
     Abschnitt), hier ✅. Doku-Commit.
- **Grenzen (mit der Umsetzung zu dokumentieren):**
  - Schalter wirkt prozess-weit fuer alle Views (Servo-Pref ist global);
    dokument-wechselnder Effekt erst nach Reload der Seite.
  - Backend-Wahl laeuft automatisch ueber wgpu; die Pref
    `dom_webgpu_wgpu_backend` ist nicht durchgereicht.
  - Kein Feature im Sinne einer ABI-Versionierung: ohne Cargo-Feature
    kompiliert der Shim ohne wgpu-Stapel (kleinere DLL), der Export bleibt
    dann folgenlos (Pref ohne Implementierung).
