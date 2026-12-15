# R.S AllDir (rs-alldir)

[한국어](README.md) | **English**

A file explorer for Windows, written in Rust: split panes, image and PDF preview, file name search
and a small text editor in one program. From 0.19.0 the interface is drawn with [GPUI](https://www.gpui.rs/).

## Download

Get it from [Releases](https://github.com/redstarj/rs-alldir/releases/latest), unzip it and run `rs-alldir.exe` in the `rs-alldir` folder (Windows 64-bit).

| File | Where settings are saved |
|---|---|
| `rs-alldir-<version>-win-x64.zip` (normal) | `%LOCALAPPDATA%\rs-alldir` |
| `rs-alldir-<version>-win-x64-portable.zip` (portable) | the `data` folder next to the program |

Keep `pdfium.dll` in the same folder as the program. The program is not code-signed, so Windows may warn about an unknown publisher.

**Old PCs:** this version draws with DirectX 11 only. If you need the OpenGL mode, use [0.17.1](https://github.com/redstarj/rs-alldir/releases/tag/v0.17.1).

## Features

- **1 to 4 panels** with tabs, address bar and favorites
- **File list:** name, date modified, type and size columns, sort by header, list or grid view (the grid shows picture thumbnails)
- **Preview:** pictures, text and PDF; right, bottom or off; compare two files
- **Touch:** swipe to scroll, long press for the right-click menu
- **Editing:** **F4** or "Edit" in the right-click menu opens the built-in editor. Python, Rust and Markdown are highlighted.
  UTF-8, UTF-16 LE and CP949 files keep their encoding and line endings, and unsaved text is asked about before closing.
  Settings → File operations can switch to Notepad or another program.
- **Opening:** a double-clicked file (or Enter) opens with its Windows program.
- **Archives** (zip, cbz, 7z, cb7): open and extract like folders (passwords supported), create zips and add files to them
- **File operations:** copy, move and delete in the Windows progress window, undo, batch rename, drag and drop.
  Settings choose what happens when a name exists (keep both, replace, replace if newer, keep).
- **Right-click menu:** hide or reorder items; the Windows menu is available too.
- **Languages:** 한국어, English, 日本語, 简体中文. Dark or light theme.
- **Tray:** turn it on or off in Settings → General. Global search hotkey (Ctrl+Alt+Space by default), start with Windows.
- **Updates:** checks for a new version and tells you.

## Search

Press **Ctrl+F** and type a name. Your user folder is always indexed; Settings → Search adds drives and excluded folders.
The index limit is set there too (1.5 million by default).

**Ctrl+Shift+F** (or "Search window" on the search row) opens a separate search window. Combine kinds such as images, documents and archives with drives, sort by name, path, size or date, and preview pictures, PDFs, text and Word, Excel, PowerPoint and Hangul documents (old formats too) on the right.

| Input | Meaning |
|---|---|
| `invoice` | Names containing "invoice" (not case-sensitive) |
| `*.pdf` | `*` is any text, `?` is one character |
| `ext:jpg;png` | Extension is jpg or png |
| `*.pdf invoice` | Words separated by spaces must all match |

- Everything is read once. Later starts use the NTFS change journal and read only the folders that changed (no administrator prompt).
- **Fast NTFS index** (Settings → Search, off by default) reads the file table of the disk directly. Windows asks for administrator approval.
- Items deleted inside a folder whose listing is denied can stay in the index until the next full read.

## Shortcuts

| Key | Action |
|---|---|
| ↑ ↓ Home End PageUp PageDown | Move |
| Enter / Backspace | Open / parent folder |
| Tab | Switch panel |
| Ctrl+T / Ctrl+W / Ctrl+Tab | New tab / close tab / next tab |
| Ctrl+C / X / V / A | Copy / cut / paste / select all |
| F2 / Ctrl+F2 | Rename / batch rename |
| F4 | Edit |
| F5 / F6 | Copy / move to the other panel |
| Delete / Shift+Delete | Delete / delete permanently |
| Ctrl+Z | Undo |
| Ctrl+Shift+N | New folder |
| Ctrl+L / Ctrl+F | Type a path / search |
| Ctrl+, | Settings |

Shortcuts can be changed in Settings.

## Coming from 0.17.1

The normal build uses the same settings folder and takes over your settings on the first run.
Not there yet: graphics mode choice (OpenGL, Vulkan), dragging files out to Explorer, adding translation files, a program icon.
The earlier source is on the [`dev-0.17` branch](https://github.com/redstarj/rs-alldir/tree/dev-0.17).

## Build

```powershell
cargo +nightly test
```

```powershell
cargo +nightly build --release
```

Built with Rust nightly and the Visual Studio C++ Build Tools. Put `pdfium.dll` from [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) next to the program.

## Version history

[CHANGELOG.en.md](CHANGELOG.en.md)

## License

[MIT + Commons Clause](LICENSE). Free to use, modify and redistribute for individuals and companies; you may not sell it.
Because of that restriction it is not an "open source" license by the OSI definition. For third-party components see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
