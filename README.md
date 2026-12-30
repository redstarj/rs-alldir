# R.S AllDir

**English** | [한국어](README.ko.md) | [日本語](README.ja.md) | [中文](README.zh.md)

A fast file explorer for Windows, written in Rust with [GPUI](https://www.gpui.rs/).
File explorer, image viewer, instant search and PDF viewer in one program —
instead of opening four separate tools.

> ⭐ If R.S AllDir is useful to you, please [star this repository](https://github.com/redstarj/rs-alldir). It helps other people find it.

📱 **Also on Android:** [download the Android version](https://github.com/redstarj/rs-alldir-android-releases/releases/latest).

![R.S AllDir demo](docs/demo.gif)

![R.S AllDir screenshot](docs/screenshot.png)

## Features

- **1–4 panels** with tabs (reopen closed tabs), address bar (subfolder completion), favorites and recent folders
- **File list:** name / date / type / size columns plus optional date created, link target, attributes and tags columns,
  sorting, list filter and pattern select, list and grid (thumbnail) views, extension colors,
  optional folder-size column, and a flat subfolder list grouped by date, type, or size
- **Preview:** images, text, PDF (built-in Windows.Data.Pdf, no extra DLL), video/audio (built-in Media Foundation, panel only),
  Word / Excel / PowerPoint / Hangul (hwp, hwpx) documents with tables and headings,
  two-file compare preview
- **Instant search:** indexed file names across drives (NTFS change journal keeps it fresh;
  optional fast NTFS index reads the file table directly).
  Syntax: `a | b` (or), `!word` (exclude), `(a|b) c` (groups), `ext:jpg;png`,
  `size:>10mb`, `date:today`, `date:last7d`, `tag:work`, `label:red`, wildcards `*` and `?`.
  Frequent searches can be named and saved. Color labels and text tags are saved by path
  in this PC's app settings: renaming or moving inside R.S AllDir carries them, but copies,
  outside moves/renames, and other PCs do not
- **Document content search** (opt-in): search inside documents and text files,
  with the matching passage shown. Off by default so everyday search stays fast
- **Archives** (zip, cbz, 7z, cb7): browse and extract like folders, passwords supported;
  edit inside zip/cbz (add, delete, rename, new folder)
- **File operations:** copy / move / delete with the Windows progress window,
  Recycle Bin delete (Shift+Delete for permanent), undo, batch rename, drag and drop,
  duplicate finder (SHA-256), two-folder compare
- **Network (UNC):** open `\\server\share` from the address bar, list shares with `\\server`,
  map network drives
- **Workspaces:** save and restore panel/tab layouts; synchronized navigation across panels
- **Built-in text editor** (F4) with syntax highlighting for Python, Rust and Markdown;
  keeps UTF-8 / UTF-16 LE / CP949 encoding and line endings
- **Right-click menu:** own commands first, Windows shell menu below; items can be hidden or reordered
- **Tray resident** with a global search hotkey (Ctrl+Alt+Space by default), start with Windows
- **Languages:** English, 한국어, 日本語, 简体中文. Dark and light themes
- **Auto-update:** checks GitHub Releases and installs new versions
- **Built-in user manual:** Help > User manual (or Ctrl+K, search "manual") with table of contents and search;
  the manual source in [`docs/manual/`](docs/manual/README.md) is embedded in the build and updates with the app version

## Download

Get the latest build from [Releases](https://github.com/redstarj/rs-alldir/releases/latest),
unzip it and run `rs-alldir.exe` in the `rs-alldir` folder (Windows 64-bit).

| File | Where settings are saved |
|---|---|
| `rs-alldir-<version>-win-x64.zip` (normal) | `%LOCALAPPDATA%\rs-alldir` |
| `rs-alldir-<version>-win-x64-portable.zip` (portable) | the `data` folder next to the program |

The program is not code-signed, so Windows may warn about an unknown publisher.
This build draws with DirectX 11 only; for very old PCs that need OpenGL,
use [0.17.1](https://github.com/redstarj/rs-alldir/releases/tag/v0.17.1).

### Android version

A separate, smaller app for phones (Android 8.0 or later). Get the APK from the [Android download page](https://github.com/redstarj/rs-alldir-android-releases); its source code is not published.

## Shortcuts (summary)

| Key | Action |
|---|---|
| Enter / Backspace | Open / parent folder |
| Tab | Switch panel |
| Ctrl+T / Ctrl+W / Ctrl+Tab | New tab / close tab / next tab |
| Ctrl+Shift+T / Ctrl+Shift+Tab | Reopen closed tab / previous tab |
| Ctrl+C / X / V / A | Copy / cut / paste / select all |
| Ctrl+E / Ctrl+M / Ctrl+I | Filter list / select by pattern / invert selection |
| F2 / Ctrl+F2 | Rename / batch rename |
| F4 | Edit |
| F5 | Refresh (Ctrl+R also works) |
| Ctrl+F5 / Ctrl+F6 | Copy / move to the other panel |
| Delete / Shift+Delete | Delete (Recycle Bin) / delete permanently |
| Ctrl+Z | Undo |
| Ctrl+Shift+N (Ctrl+N) | New folder |
| Alt+← / Alt+→ / Alt+↑ | Back / forward / up |
| Ctrl+L / Ctrl+F / Ctrl+Shift+F | Type a path / search / search window |
| Ctrl+, | Settings |

Shortcuts can be changed in Settings.

## Build

```powershell
cargo +nightly build --release
```

Rust nightly and the Visual Studio C++ Build Tools are required (GPUI needs nightly).

- **Release files** don't need to be built by hand. Pushing a tag such as `v0.21.35` makes the
  GitHub Actions Windows runner build with nightly and publish the regular and portable zips with
  their SHA-256 values ([`.github/workflows/release.yml`](.github/workflows/release.yml)). A manual run without a tag only keeps the zips as artifacts.
- **To check without Visual Studio**, run the Windows-target checks with the GNU toolchain.
  On Linux or WSL, install MinGW (`gcc-mingw-w64-x86-64`, `binutils-mingw-w64-x86-64`), then:

  ```sh
  rustup +nightly target add x86_64-pc-windows-gnu
  cargo +nightly clippy --target x86_64-pc-windows-gnu --locked
  cargo +nightly test --locked   # tests that use Windows paths or APIs run only on Windows
  ```

  Binaries built this way are not the release build; releases are the MSVC builds made by Actions.

## Version history

[CHANGELOG.en.md](CHANGELOG.en.md)

## License

[MIT + Commons Clause](LICENSE). Free to use, modify and redistribute for individuals
and companies; you may not sell it. Because of that restriction it is not an
"open source" license by the OSI definition.
Third-party components: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
