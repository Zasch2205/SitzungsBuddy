# Security Baseline

## Threat Model (MVP)

- Manipulierte oder fehlerhafte Excel-Dateien
- Abstürze mit Datenverlust während Live-Sitzung
- Unsichere Drittanbieter-Abhängigkeiten
- Unsichere Update-/Release-Artefakte

## Mindestmaßnahmen

1. **Input-Validierung**
   - Nur erlaubte Dateitypen (`.xlsx`, optional `.xls`)
   - Strikte Schema-Prüfung für Importspalten
   - Größen- und Werte-Grenzen (z. B. Dauer > 0)
2. **Sichere Defaults**
   - Keine Ausführung eingebetteter Office-Inhalte
   - Beamer-Ansicht ohne interne Metadaten
3. **Dependency Hygiene**
   - Lockfile verpflichtend
   - Vulnerability-Scan in CI
4. **Release-Sicherheit**
   - Mac App Store/TestFlight: Apple-Distribution-Signatur und Bereitstellungsprofil prüfen
   - Öffentliche DMG: Developer-ID-Signatur und Notarisierung erforderlich
   - Öffentliche Windows-Installer: Authenticode-Signatur erforderlich; ohne Zertifikat als unsigniert kennzeichnen
   - Reproduzierbarer Build-Prozess über CI

## Optionale Streaming-Browseransicht

- Der lokale HTTP-Dienst und `cloudflared` starten nur nach Bestätigung im Hauptfenster. Beide enden beim Abschalten oder Schließen der App.
- Ein zufälliger Pfad schützt die statischen Dateien. Der Datenendpunkt verlangt beim Streaming zusätzlich einen zufälligen Zugangscode, der getrennt vom Link weitergegeben wird. Jede neue Freigabe erhält beides neu.
- Es werden nur angezeigte Beamer-Daten übertragen, keine gespeicherten Sitzungsstände oder Operator-Aktionen.
- Der lokale Streaming-Dienst bindet nur an `127.0.0.1`. Der Datenverkehr ist bis Cloudflare per HTTPS geschützt, wird dort verarbeitet und zwischen lokalem Dienst und `cloudflared` unverschlüsselt über Loopback übertragen.
- Link und Code bilden zusammen den Zugang. Es gibt keine Benutzerkonten und keine individuelle Widerrufsmöglichkeit; zum Widerrufen die Freigabe beenden und neu starten.
- Firmen-IT und Datenschutz müssen die Nutzung externer Tunnel sowie die übertragenen Inhalte vorab freigeben. Link und Code über getrennte Kanäle weitergeben.
- Eine nicht erreichbare Streaming-Ansicht darf OnAir, Zeitmessung und lokale Beameransicht nicht beeinträchtigen.

## Abhängigkeitsprüfung für 1.3.2

- `npm audit --audit-level=high` und `cargo audit --file src-tauri/Cargo.lock` melden am 13. Dezember 2026 keine als Vulnerability eingestuften Treffer. CI und Release prüfen beide Lockfiles erneut.
- RustSec meldet weiterhin drei Hinweise ohne aktuellen Fix im verwendeten Mac-/Windows-Codepfad: `chrono` ist eine nicht aktivierte optionale Abhängigkeit von `serde_with`; `glib` und `proc-macro-error` gehören zum Linux-Zweig von Tauri. Die Hinweise bei künftigen Tauri-Updates erneut prüfen.
- Die GitHub-Downloads bleiben ohne Developer-ID- beziehungsweise Authenticode-Zertifikat unsignierte Testpakete. Die App-Store-Variante nutzt bereits Apple Distribution.

