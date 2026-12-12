# Sitzungsbuddy

Desktop-App zur Live-Begleitung komplexer, mehrtägiger Sitzungen auf macOS und Windows.

## Funktionen

- Excel-Agenda mit TOPs, Pausen (`P`) und Überschriften (`U`) importieren
- Sitzung live steuern: OnAir mit Beenden-Dialog, Pause, Vorwärts- und Rückwärts-Triggern
- Plan-/Ist-Zeiten und voraussichtliches Sitzungsende anzeigen
- Zukünftige Zeilen verschieben, als Block auswählen, auf Halt setzen oder bearbeiten
- Zukünftige TOPs per Rechtsklick parken, zusätzliche Excel-Listen in den TOP-Parkplatz laden und Positionen ans Agenda-Ende zurückholen
- Reduzierte Beameransicht auf einem externen Monitor anzeigen
- Schreibgeschützte LAN-Browseransicht mit kopierbarem Zugangslink bereitstellen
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

## LAN-Ansicht

In der Desktop-App startet **LAN starten** einen lokalen, schreibgeschützten Webdienst. **Link kopieren** legt den für diese Freigabe erzeugten Zugangslink in die Zwischenablage. Teilnehmende können ihn im Browser öffnen, sofern ihre Geräte die private IPv4-Adresse des Sitzungsrechners erreichen. Die App wählt einen freien Port; eine Firewall-Freigabe oder IT-Genehmigung kann erforderlich sein. WLAN-Client-Isolierung oder getrennte Netzwerkbereiche verhindern den Zugriff, ohne die lokale Sitzung zu beeinträchtigen.

Der Link enthält einen zufälligen Zugangsschlüssel und wird beim Beenden der Freigabe ungültig. Die Verbindung nutzt lokales **HTTP ohne Verschlüsselung**; Link und Sitzungsdaten daher nur in dafür freigegebenen Netzen teilen. Die LAN-Ansicht überträgt keine Operator-Bedienelemente und bietet keine Schreibfunktion.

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
