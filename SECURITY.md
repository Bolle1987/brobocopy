# Security

[Deutsche Version ↓](#sicherheit)

To report a security issue privately, open the **Security** tab of this repository and choose **Report a vulnerability**. Do not use public issues for security problems.

Only the latest release receives fixes.

## Verifying releases

bRoboCopy verifies the OpenPGP signature of `VERSION` against its built-in release key before it offers an update. This check covers the version file only. Verify the installer or ZIP separately after downloading it.

If the signature identifies a key other than the built-in key, bRoboCopy fetches the public key `signing-key.asc` from `raw.githubusercontent.com`. If that key verifies the signature, bRoboCopy shows a warning with the fingerprint found on GitHub and offers no update. If automatic checks are on, a different key triggers a notification only for a newer version and at most once every 24 hours. Clicking it opens the warning instead of the download page. Use "Check fingerprint manually" to compare it with the one on boll.digital.

The installer, portable ZIP and checksum file each have an OpenPGP signature (`.sig`). You need GnuPG to verify the signature.

On the [signing key page](signing-key.asc), choose "Download raw file". Save `signing-key.asc`, the file you want to check and its matching `.sig` file in the same folder. Open PowerShell in that folder and display the key's fingerprint.

```
gpg --show-keys --fingerprint signing-key.asc
```

Compare the full fingerprint with the one on the [signature page](https://boll.digital/signatures/) and the one below.

`32FF C32C 8C06 FD08 4DF2  79EE 5298 917E FAF8 3A05`

Import the key only if all three match. Replace `<version>` with the version number in the file name and run the verification command for the file you downloaded.

```
gpg --import signing-key.asc
gpg --verify brobocopy-<version>-setup.exe.sig brobocopy-<version>-setup.exe
gpg --verify brobocopy-<version>-portable.zip.sig brobocopy-<version>-portable.zip
gpg --verify brobocopy-<version>.sha256.sig brobocopy-<version>.sha256
```

Use the file only if `gpg` confirms a valid signature from the key with this fingerprint. GnuPG may still warn that the key owner's identity is unverified. If you use the checksum file, verify its signature before comparing the hashes.

The signed file `brobocopy-<version>.sha256` lists the SHA-256 checksums for both packages.

<table><tr></tr><tr><td width="10000"></td></tr></table>

# Sicherheit

Melden Sie Sicherheitslücken vertraulich über **Security** → **Report a vulnerability** in diesem Repository. Verwenden Sie dafür keine öffentlichen Issues. Nur die aktuelle Version erhält Korrekturen.

## Downloads prüfen

Für die Prüfung der OpenPGP-Signatur benötigen Sie GnuPG. Laden Sie den [Signierschlüssel](signing-key.asc) über "Download raw file" herunter. Speichern Sie `signing-key.asc`, die zu prüfende Datei und die passende `.sig`-Datei im selben Ordner. Öffnen Sie dort PowerShell. Die Befehle und den erwarteten Fingerabdruck finden Sie oben unter [Verifying releases](#verifying-releases).

Zeigen Sie mit dem ersten Befehl den vollständigen Fingerabdruck an. Vergleichen Sie ihn mit der Angabe oben und der [Signaturseite](https://boll.digital/signatures/). Importieren Sie den Schlüssel nur, wenn alle drei Werte übereinstimmen.

Ersetzen Sie `<version>` durch die Versionsnummer aus dem Dateinamen und führen Sie den passenden Prüfbefehl für Ihre Datei aus. Verwenden Sie die Datei nur, wenn `gpg` eine gültige Signatur dieses Schlüssels bestätigt. Auch bei gültiger Signatur kann GnuPG melden, dass die Identität des Schlüsselinhabers unbestätigt ist. Wenn Sie die Prüfsummendatei verwenden, prüfen Sie zuerst deren Signatur.

Die signierte Datei `brobocopy-<version>.sha256` enthält die SHA-256-Prüfsummen beider Pakete.

## Automatische und manuelle Update-Suche

Bevor bRoboCopy ein Update anbietet, prüft es die OpenPGP-Signatur der Versionsdatei `VERSION` mit dem eingebauten Schlüssel. Den Download müssen Sie anschließend selbst prüfen.

Verweist die Signatur auf einen anderen Schlüssel, lädt bRoboCopy den öffentlichen Schlüssel `signing-key.asc` von `raw.githubusercontent.com`. Ist die Signatur mit diesem Schlüssel gültig, zeigt bRoboCopy eine Warnung mit dem Fingerabdruck des Schlüssels von GitHub an und bietet kein Update an. Bei der automatischen Suche erhalten Sie die Benachrichtigung nur bei einer neueren Version und höchstens einmal in 24 Stunden. Ein Klick öffnet die Warnung. Über "Fingerabdruck manuell prüfen" können Sie den angezeigten Wert mit der Angabe auf boll.digital vergleichen.
