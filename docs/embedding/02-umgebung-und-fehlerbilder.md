# 2 · Umgebung und Fehlerbilder

[◀ 1 Grundlagen und Lebenszyklus](01-grundlagen-und-lebenszyklus.md) · [Inhaltsverzeichnis](../embedding.md) · [3 Darstellung, Eingabe und Host-Controls ▶](03-darstellung-eingabe-und-host-controls.md)


## TLS

Vor der Servo-Initialisierung installiert der Shim den rustls-Crypto-Provider
`aws_lc_rs` (`rustls::crypto::aws_lc_rs::default_provider().install_default()`),
wie in `servo/components/servo/Cargo.toml` für Embedder beschrieben. Ohne Provider
schlagen HTTPS-Requests fehl.

Nicht über diesen Stapel laufen die Unteranfragen von GStreamers HLS-/DASH-
Demuxern (`hlsdemux` holt die Variante-/Media-Playlists selbst): die gehen über
glibs TLS-Module. Im GStreamer-SDK des Servo-Checkouts liegt das OpenSSL-Modul
unter `lib\gio\modules`, wird aber nicht immer automatisch gefunden — ohne es
melden https-Playlists „TLS/SSL support not available; install
glib-networking“. Das Beispiel zeigt deshalb per `GIO_MODULE_DIR` auf dieses
Verzeichnis; ein Host, der natives HLS über https nutzt, sollte das ebenso
tun. Der Hauptmedienstrom ist davon nicht betroffen (er läuft über
Servos Netzstapel via `servosrc://`).

## Bekannte Begleitumstände (nicht-fatal)

- `Missing optimized shader source` (WebRender): Shader laufen unoptimiert →
  Performance, kein Funktionsverlust.
- `couldn't open ...localstorage.json` (beim ersten Start ist der Store noch leer).
- GStreamer meldet `ErrorLoadingPlugins` und fällt auf eine Minimal-Init zurück, wenn
  `GST_PLUGIN_PATH` nicht zeigt. Die Beispiel-App setzt `PATH`, `GST_PLUGIN_PATH`,
  `GST_REGISTRY` und `GIO_MODULE_DIR` selbst; ein Host ohne diese Variablen verliert
  nur Video/Audio.

---

[◀ 1 Grundlagen und Lebenszyklus](01-grundlagen-und-lebenszyklus.md) · [Inhaltsverzeichnis](../embedding.md) · [3 Darstellung, Eingabe und Host-Controls ▶](03-darstellung-eingabe-und-host-controls.md)
