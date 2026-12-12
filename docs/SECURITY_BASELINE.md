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
   - Signierte Builds für macOS und Windows
   - Reproduzierbarer Build-Prozess über CI

## Optionale Streaming-Browseransicht

- Der lokale HTTP-Dienst und `cloudflared` starten nur nach Bestätigung im Hauptfenster. Beide enden beim Abschalten oder Schließen der App.
- Ein zufälliger Pfad schützt ausschließlich lesende Endpunkte; jede neue Freigabe erhält einen neuen Schlüssel. Die öffentliche Quick-Tunnel-Domain allein zeigt keine Sitzungsdaten.
- Es werden nur angezeigte Beamer-Daten übertragen, keine gespeicherten Sitzungsstände oder Operator-Aktionen.
- Die Cloudflare-URL ist öffentlich erreichbar für alle mit vollständigem Link. Es gibt keine zusätzliche Anmeldung. Der Datenverkehr ist bis Cloudflare per HTTPS geschützt, wird dort verarbeitet und zwischen lokalem Dienst und `cloudflared` unverschlüsselt übertragen.
- Firmen-IT und Datenschutz müssen die Nutzung externer Tunnel sowie die übertragenen Inhalte vorab freigeben. Link-Vorschauen in Messengern können den geheimen Pfad abrufen.
- Eine nicht erreichbare Streaming-Ansicht darf OnAir, Zeitmessung und lokale Beameransicht nicht beeinträchtigen.

