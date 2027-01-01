<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Bolle1987/brobocopy" alt="License" /></a>
  <a href="https://github.com/Bolle1987/brobocopy/releases/latest"><img src="https://img.shields.io/github/v/release/Bolle1987/brobocopy" alt="Latest release" /></a>
  <a href="https://github.com/Bolle1987/brobocopy/releases"><img src="https://img.shields.io/github/downloads/Bolle1987/brobocopy/total" alt="Downloads" /></a>
</p>

<p align="center"><img src="docs/images/banner.svg" alt="bRoboCopy" /></p>

[Deutsche Version ↓](#deutsch)

bRoboCopy saves jobs for copying, mirroring, and moving folders on Windows and runs them with Robocopy.

<p align="center"><img src="docs/images/screenshot-en.png" alt="bRoboCopy with a list of copy jobs" /></p>

<p align="center"><img src="docs/images/screenshot-edit-en.png" width="640" alt="Job editor with folders, mode, and filters" /></p>

## Download

Get the latest version from [Releases](https://github.com/Bolle1987/brobocopy/releases/latest). bRoboCopy runs on Windows 11 or Windows 10 version 22H2 (build 19045), both x64. The available switches depend on the Robocopy version that comes with Windows.

| Package | Use |
| --- | --- |
| `brobocopy-<version>-setup.exe` | Installs for the current user to `%LOCALAPPDATA%\Programs\brobocopy`, no administrator rights needed. |
| `brobocopy-<version>-portable.zip` | Unpack and run. Jobs, history, and settings stay next to `brobocopy.exe`. If the destination folder already contains `portable.dat`, skip that file when extracting the ZIP to keep your storage locations. |

## Features

- Keeps jobs in named lists and runs the checked ones from top to bottom.
- Previews which files and folders a job would copy, replace, or delete.
- Shows the Robocopy command for every job and updates it as you edit.
- Offers filters, comparison, transfer, and logging options, with a search for fields and switches.
- Records the result, duration, source, and destination of every completed run in the history.
- Monitors a source folder and copies again after a set time and number of changes.
- Imports jobs from CMD, BAT, and RCJ files and exports them as CMD or RCJ.
- Runs the checked jobs from scripts with `brobocopy.exe /run` and returns an exit code.
- Checks for updates manually or automatically, verifies the signature of the version file and opens the download page on request.
- Runs installed or portable, in light or dark mode.

> [!WARNING]
> "Mirror" permanently deletes extra files at the destination, and "Move" removes the copied files from the source. "Run" does both without asking. Check such jobs with "Preview" first.

## Quick start

1. Create a job with Ctrl+N, then choose a source folder, a destination folder, and a mode.
2. Check the jobs you want to run.
3. Press F5 to preview the changes.
4. Press Ctrl+F5 to run the checked jobs.

The [manual](https://boll.digital/brobocopy/manual/) covers all settings. F1 opens it at the section for the current window.

## Languages

English and German. By default bRoboCopy follows the Windows display language; you can change it under "Options".

## Build

Requires Rust (stable, MSVC toolchain) and the Visual C++ Build Tools with a Windows SDK.

```
cargo build --release
```

The result is `target\release\brobocopy.exe`.

## Security

GitHub receives your IP address and installed version with each update check. If the signature identifies a key other than the built-in key, bRoboCopy fetches the public key `signing-key.asc` from `raw.githubusercontent.com`. If that key verifies the signature, bRoboCopy shows a warning with the fingerprint found on GitHub and offers no update. If automatic checks are on, a different key triggers a notification only for a newer version and at most once every 24 hours. Clicking it opens the warning instead of the download page.

Please report security issues privately as described in [SECURITY.md](SECURITY.md).

## License

GPL-3.0-only, see [LICENSE](LICENSE). The delete icon in `res/fluent` is MIT-licensed, see [its license](res/fluent/LICENSE).

## Support

If bRoboCopy is useful to you, you can [say thanks](https://chris-boll.de/donate).

<table><tr></tr><tr><td width="10000"></td></tr></table>

<a name="deutsch"></a>

<p align="center"><img src="docs/images/banner.svg" alt="bRoboCopy" /></p>

bRoboCopy speichert Aufträge zum Kopieren, Spiegeln und Verschieben von Ordnern unter Windows und führt sie mit Robocopy aus.

<p align="center"><img src="docs/images/screenshot-de.png" alt="bRoboCopy mit einer Liste von Kopieraufträgen" /></p>

<p align="center"><img src="docs/images/screenshot-edit-de.png" width="640" alt="Auftragseditor mit Ordnern, Modus und Filtern" /></p>

## Download

Die neueste Version gibt es unter [Releases](https://github.com/Bolle1987/brobocopy/releases/latest). bRoboCopy läuft unter Windows 11 oder Windows 10 Version 22H2 (Build 19045), jeweils mit 64 Bit (x64). Welche Schalter zur Verfügung stehen, hängt vom Robocopy der Windows-Version ab.

| Paket | Verwendung |
| --- | --- |
| `brobocopy-<version>-setup.exe` | Installiert für den aktuellen Benutzer nach `%LOCALAPPDATA%\Programs\brobocopy`, ohne Administratorrechte. |
| `brobocopy-<version>-portable.zip` | Entpacken und starten. Aufträge, Verlauf und Einstellungen bleiben neben `brobocopy.exe`. Beim Entpacken eine vorhandene `portable.dat` überspringen, damit die gewählten Speicherorte erhalten bleiben. |

## Funktionen

- Verwaltet Aufträge in benannten Listen und führt die angehakten von oben nach unten aus.
- Zeigt in der Vorschau, welche Dateien und Ordner ein Auftrag kopieren, ersetzen oder löschen würde.
- Zeigt zu jedem Auftrag den Robocopy-Befehl und passt ihn beim Bearbeiten laufend an.
- Bietet Optionen für Filter, Vergleich, Übertragung und Protokoll, mit einer Suche nach Feldern und Schaltern.
- Hält Ergebnis, Dauer, Quelle und Ziel jedes abgeschlossenen Laufs im Verlauf fest.
- Überwacht einen Quellordner und kopiert nach einer eingestellten Zeit und Zahl von Änderungen erneut.
- Importiert Aufträge aus CMD-, BAT- und RCJ-Dateien und exportiert sie als CMD oder RCJ.
- Führt die angehakten Aufträge mit `brobocopy.exe /run` aus Skripten aus und liefert einen Rückgabewert.
- Sucht manuell oder automatisch nach Updates, prüft die Signatur der Versionsdatei und öffnet auf Wunsch die Download-Seite.
- Läuft installiert oder portabel, hell oder dunkel.

> [!WARNING]
> "Spiegeln" löscht zusätzliche Dateien im Ziel endgültig, "Verschieben" entfernt die kopierten Dateien aus der Quelle. "Ausführen" tut beides ohne Rückfrage. Prüfen Sie solche Aufträge vorher mit "Vorschau".

## Schnellstart

1. Mit Strg+N einen Auftrag anlegen und Quellordner, Zielordner und Modus wählen.
2. Die gewünschten Aufträge anhaken.
3. Mit F5 die Änderungen in der Vorschau prüfen.
4. Mit Strg+F5 die angehakten Aufträge ausführen.

Das [Handbuch](https://boll.digital/brobocopy/manual/) beschreibt alle Einstellungen. F1 öffnet es beim Abschnitt zum gezeigten Fenster.

## Sprachen

Deutsch und Englisch. Standardmäßig folgt bRoboCopy der Anzeigesprache von Windows; umstellen lässt sich die Sprache unter "Optionen".

## Bauen

Voraussetzung: Rust (stable, MSVC-Toolchain) und die Visual C++ Build Tools mit einem Windows SDK.

```
cargo build --release
```

Das Ergebnis ist `target\release\brobocopy.exe`.

## Sicherheit

Bei jeder Update-Suche sieht GitHub die IP-Adresse und die installierte Version. Nennt die Signatur einen anderen Schlüssel als den im Programm hinterlegten, ruft bRoboCopy zusätzlich den öffentlichen Schlüssel `signing-key.asc` von `raw.githubusercontent.com` ab. Ist die Signatur mit diesem Schlüssel gültig, zeigt bRoboCopy eine Warnung mit dem gefundenen Fingerabdruck und bietet kein Update an. Ist die automatische Suche eingeschaltet, meldet sie bei einem anderen Schlüssel nur eine neuere Version und höchstens einmal in 24 Stunden. Ein Klick öffnet die Warnung statt der Download-Seite.

Sicherheitslücken bitte vertraulich melden, wie in [SECURITY.md](SECURITY.md#sicherheit) beschrieben.

## Lizenz

GPL-3.0-only, siehe [LICENSE](LICENSE). Das Löschen-Symbol in `res/fluent` steht unter der MIT-Lizenz, siehe [Lizenztext](res/fluent/LICENSE).

## Danke sagen

Wenn Ihnen bRoboCopy hilft, können Sie [Danke sagen](https://chris-boll.de/danke).
