# P8 — Multi-WebView pro Prozess (getestet statt „ungetestet") ✅

> Übersicht und Legende: [plans.md](../plans.md)

- **Befund**: Ein zweites `ServoBuilder::build()` panics in Servos globalem
  `Opts`-OnceLock (`Already initialized`); `setup_logging`/TLS-Provider waren
  schon `Once`-geschützt. Lösung im Shim: **eine geteilte Servo-Instanz**
  (thread-lokales `OnceCell<Servo>`, Rc-Klon pro Handle); jedes WebView bringt
  seinen eigenen `WindowRenderingContext` + Delegate mit. Drop-Reihenfolge der
  Felder gedreht (WebView vor Servo), damit der gemeinsame Kern erst beim
  letzten Handle herunterfährt (`ServoInner::Drop` spinnt den Eventloop).
- **Beispiel**: Schalter `--two` baut `SplitContainer` mit zwei Controls;
  `window.close()` schließt dort nur die eine View.
- Verifikation: Rauchtest `p8_smoke.ps1` — beide Views tippen unabhängig
  (Werte akkumulieren getrennt), `window.close()` rechts lässt den Prozess
  leben und links weiter tippen; P3–P7-Rauchtests gegengeprüft (grün).
- Umsetzung: Commit `8e531d7`.
