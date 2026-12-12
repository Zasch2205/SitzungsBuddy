# Sitzungsbuddy

Desktop-App zur Live-Begleitung komplexer, mehrtägiger Sitzungen auf macOS und Windows.

## Funktionen

- Excel-Agenda mit TOPs, Pausen (`P`) und Überschriften (`U`) importieren
- Sitzung live steuern: OnAir mit Beenden-Dialog, Pause, Vorwärts- und Rückwärts-Triggern
- Plan-/Ist-Zeiten und voraussichtliches Sitzungsende anzeigen
- Zukünftige Zeilen verschieben, als Block auswählen, auf Halt setzen oder bearbeiten
- Zukünftige TOPs per Rechtsklick parken, zusätzliche Excel-Listen in den TOP-Parkplatz laden und Positionen ans Agenda-Ende zurückholen
- Reduzierte Beameransicht auf einem externen Monitor anzeigen
- Schreibgeschützte Browseransicht über einen temporären Cloudflare Quick Tunnel bereitstellen
- Sitzungsstand lokal sichern und ein AsRun-Log als PDF exportieren
- Vollständigen Projektstand inklusive TOP-Parkplatz als `.sitzungsbuddy`-Datei speichern und laden

## Tech-Stack

- `Tauri v2`
- `React` + `TypeScript`
- `Vite`

## Voraussetzungen

- Node.js 22+
- Rust Toolchain (für Tauri Desktop-Builds)
- Plattformabhängige Tauri-Prerequisites

## Lokale Entwicklung

```bash
npm install
npm run dev
```

Für Desktop-Entwicklung mit Tauri (nach Rust-Installation):

```bash
npm run tauri dev
```

Hinweis: `tauri dev` räumt Port `1420` automatisch frei.

## Projektdateien

Über die Diskette im Kopfbereich wird der vollständige Sitzungsstand als `.sitzungsbuddy`-Datei gespeichert; der Ordner-Knopf lädt ihn wieder. Dazu gehören Agenda, TOP-Parkplatz, Plan- und Ist-Zeiten, getriggerte Positionen sowie Sitzungstitel und -daten. Eine beim Speichern laufende Sitzung wird nach dem Laden zunächst pausiert, damit die Zeit zwischen Speichern und Fortsetzen nicht mitgezählt wird. Projektdateien sind lesbares JSON und nicht verschlüsselt.

## Streaming-Browseransicht

**Voraussetzung:** `cloudflared` muss als eigenständiges Programm auf dem Sitzungsrechner installiert sein; es ist nicht Teil der App. Auf macOS etwa mit `brew install cloudflared`, auf Windows mit `winget install Cloudflare.cloudflared`. Ein Docker-Container wird nicht benötigt.

**Streaming starten** öffnet zunächst den lokalen, schreibgeschützten Dienst auf einer privaten IPv4-Adresse und einem freien Port. Sitzungsbuddy startet danach `cloudflared` direkt auf dem Rechner und wartet auf einen erreichbaren Quick Tunnel. **Link kopieren** legt die generierte `https://…trycloudflare.com/<geheimer-pfad>/`-Adresse in die Zwischenablage. Die Ansicht enthält keine Operator-Bedienelemente. **Streaming beenden** stoppt den Tunnel und den lokalen Dienst; bei einem unerwarteten Prozessende wird der Link als ungültig angezeigt. OnAir und lokale Beameransicht funktionieren auch bei einem Tunnel-Fehler weiter.

Der Link ist ein Zugangsschlüssel, keine Anmeldung. Die Adresse ist grundsätzlich öffentlich erreichbar; Cloudflare verarbeitet den Datenverkehr. Zwischen `cloudflared` und dem lokalen Dienst läuft HTTP. Das Firmennetz muss ausgehende Cloudflare-Verbindungen zulassen und die Browser der Teilnehmenden müssen `trycloudflare.com` erreichen können. Für vertrauliche Sitzungsdaten ist vor der Nutzung die Freigabe der IT erforderlich.

## Aufbau

- `src/App.tsx`: Oberfläche und Sitzungssteuerung
- `src/lib/agenda.ts`: Agenda-Datenmodell und Planungshelfer
- `src/lib/excelImport.ts`: Excel-Import und Validierung
- `src-tauri/src/lib.rs`: native Tauri-Funktionen

Die Zustandsregeln und weitere Refactoring-Schritte stehen in `docs/ARCHITECTURE_DECISIONS.md`.

## Projekt-Dokumentation

- `docs/AGENT_PLAYBOOK.md`
- `docs/PRODUCT_MVP.md`
- `docs/ARCHITECTURE_DECISIONS.md`
- `docs/SECURITY_BASELINE.md`
- `docs/UX_SPEC.md`
- `docs/GITHUB_SETUP.md`
- `docs/BRANCH_PROTECTION.md`
