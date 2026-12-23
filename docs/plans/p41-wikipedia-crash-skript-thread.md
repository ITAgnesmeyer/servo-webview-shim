# P41 — Wikipedia-Crash im Script-Thread (Upstream-Beobachtung)

Status: ⬜ (beobachtet seit 23.12.2026; keine Shim-Änderung geplant,
Isolierung läuft)

## Beobachtung

Der Beispiel-Host mit aktuellem Checkout (`D:\servo\servo` @ `91b6a64324c`)
crasht beim Laden von **wikipedia.org** hart:

- Exit-Code `0xc0000409` (FAST_FAIL_FATAL_APP_EXIT-artig), Subcode 0x39 =
  **Shadow-Stack-Korruption**, gemeldet in `ntdll!RtlFreeHeap`.
- Thread: *Script*; indikativer Frame (Symbole offset-verschmiert, daher
  Vorbehalt): `script::dom::node::Node::insert`.
- Reprodukte absturzfreie Seiten (servo.org, Datei-Seiten, Delay-Server) im
  selben Binary laufen normal — es hängt an Wikipedia-artigem Inhalt.
- `SERVO_JS=0` (Skripte aus) **verhindert** den Crash nicht — der Pfad trotz
  Schalter aktiv bleibt, ist selbst ein Befund (P32/P33-Gegend).
- Crash-Dumps: `%LOCALAPPDATA%\CrashDumps\ServoWebViewExample.exe.*.dmp`;
  Lesart: `cdb -z <dmp> -y D:\servo\servo\target\release -c ".ecxr; k 30; q"`
  (`C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe`).

## Heißer Verdacht

Der Checkout-Zweig um `91b6a64324c` enthält #51025-Umarbeitungen an genau
der Frame-Stelle:

- `2780941c4bc` — „use rooted_vec in Node::adopt, Node::insert“
- `3ed1c03e9fe` — (Nachbar desselben Themenfelds)

Shadow-Stack-Fehler bei `RtlFreeHeap` passen zu einem Root-/GC-Lifetime-
Fehler (Free einer Rooted-Vec-Box am falschen Punkt) — Hypothese, nicht
bewiesen.

## Plan (alles ohne Servo-Änderung)

1. **Bisect durch Revisions-Wechsel des Checkouts** (Arbeitsbaum umschalten,
   nie patchen): Probiere eine Rev **vor** `2780941c4bc` gegen identische
   Shim-Konfiguration; **jede Rev in ihr eigenes `CARGO_TARGET_DIR`** —
   das Contamination-Debakel um P40-Schritt 4 (Bisect-Worktree schrieb ins
   gemeinsame `target`) verbietet geteilte Zielverzeichnisse.
2. Minimal-Repro suchen: Wikipedia-Artikel → ggf. nur ein DOM-Insert-Muster
   (z. B. `document.write`-Kaskade/`appendChild`-Schleife) als lokale Seite;
   das trennt „Wikipedia-Inhalt“ von „Node::insert an sich“.
3. Bei Bestätigung: **Upstream ist bewusst nicht in diesem Repo** (keine
   Issues/PRs, AGENTS-Regel) — Befund bleibt als externe Grenze dokumentiert
   (README „Bekannte Grenzen“), Shim-Seite kann den Crash nicht umgehen
   (er entsteht tief im Script-Thread).

## Randnotiz

Während der Isolierung entstand die Mess-Infrastruktur für P40-Schritt 4
(Delay-Server, Tasten-Harness); deren Gruben (VK-Nummern, Shift-Scan-Code,
TopMost vor Screen-Capture) stehen in `p40-stop-und-pinch.md` unter
„Befunde aus Schritt 4“.
