# HaiRohr

Schlanker, ruhiger Videoplayer für Windows und Linux. Ohne Konto, ohne Werbung, ohne Shorts.

Stand: Etappe 1, der Player-Test. Man fügt einen Videolink ein, das Video läuft in einem eigenen Fenster.

## Voraussetzungen

HaiRohr nutzt drei Programme, die installiert sein müssen: `mpv`, `yt-dlp` und eine JavaScript-Laufzeit (`deno`, `quickjs` oder `node`). Fehlt etwas, zeigt die App den passenden Installationsbefehl.

| System | Befehl |
| --- | --- |
| Arch | `sudo pacman -S mpv yt-dlp yt-dlp-ejs deno` |
| Windows | `winget install yt-dlp.yt-dlp DenoLand.Deno shinchiro.mpv` |

## Aus dem Quellcode starten

Zusätzlich nötig: Rust, Node.js ab Version 22.12 und die [Tauri-Voraussetzungen](https://v2.tauri.app/start/prerequisites/). Unter Arch:

```sh
sudo pacman -S --needed base-devel webkit2gtk-4.1 librsvg rust nodejs npm
```

Dann:

```sh
npm install
npm run tauri dev
```

Tests: `cargo test` im Ordner `src-tauri`.

## Aufbau

| Datei | Aufgabe |
| --- | --- |
| `src/App.tsx` | Oberfläche |
| `src/Legal.tsx` | Seite «Rechtliches» |
| `src-tauri/src/link.rs` | prüft Links und liest die Video-ID |
| `src-tauri/src/tools.rs` | findet mpv, yt-dlp und die JavaScript-Laufzeit |
| `src-tauri/src/player.rs` | startet mpv und meldet den Zustand |

Die fertigen Pakete baut GitHub Actions bei jedem Push auf `main`. Sie liegen beim jeweiligen Lauf unter «Artifacts».

## Rechtliches

HaiRohr ist ein unabhängiges, inoffizielles Projekt. Es ist nicht mit Google LLC oder YouTube verbunden und wird von ihnen weder unterstützt noch geprüft. YouTube ist eine Marke von Google LLC. Die App speichert und verbreitet selbst keine Videos. Alle Inhalte gehören ihren jeweiligen Rechteinhabern. Nutzer sind selbst dafür verantwortlich, geltendes Recht und die Bedingungen der Dienste einzuhalten. Die Software wird ohne Gewähr bereitgestellt.
