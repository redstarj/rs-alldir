# R.S AllDir (rs-alldir)

[한국어](README.md) | **English**

A file explorer for Windows, written in Rust. It combines a split-pane explorer, an image viewer,
a PDF viewer and more in one program.

- 1 to 4 panels, with tabs
- Image and PDF preview
- Instant file name search
- Open and extract zip, cbz, 7z and cb7 archives like folders (read-only, passwords supported)
- Korean / English interface

## Download

Get it from [Releases](https://github.com/redstarj/rs-alldir/releases), unzip it and run `rs-alldir.exe` (Windows 64-bit).
The normal build keeps settings in your user folder. The portable build (`-portable`) keeps them in the `data` folder next to the program.

## Screen

- **1 to 4 panels** (2 by default). Four panels are arranged 2×2. Each panel has its own tabs.
- **Toolbar:** back, forward, up, new folder, list/thumbnail view, refresh.
- **Address bar:** shows the current folder and accepts a typed path. The **▼** button on the right
  opens favorites, This PC, common folders and drives.
  Add with `★ Add this folder to favorites` and remove with `×`.
- **Preview:** right / bottom / off. Drag the border to resize it.
  Compare mode shows two files side by side.
  Pictures fit the window (PDFs fit the width). Change the size with `−` `+` `Fit`.
  Details are folded; click them (or right-click the picture) to open. **Pin** keeps them open.
- **Start location:** This PC. You can turn on "Restore tabs on start" in settings.
- Light, dark or system theme.
- Choose the interface language in **Settings → General**. At first it follows the Windows display language.

## Settings

**Settings → Open settings** (Ctrl+,): pick a page on the left. General (restore tabs, split, preview position),
appearance (theme, list size, details), browsing (hidden files), search (drives, index, excluded folders), shortcuts.

**Right-click:** on files and folders: open, open with, copy and paste, copy path, shortcut, compress to zip, rename, delete, properties.
On empty space: new folder, new text file, sort, open terminal and more.
**More Windows options** opens the Explorer menu as it is.
Files you copy or cut can be pasted into Explorer, and the other way round.

### Adding a language

Korean, English, Japanese and Simplified Chinese are built in. The Japanese and Chinese texts are machine-assisted and may read awkwardly. A `ja.txt` or `zh.txt` in the `lang` folder takes priority over the built-in one.

A translation file is all it takes; no code changes.

1. Press **Settings → General → Create template**. It writes `template.txt` in the `lang` folder next to the program.
2. Copy it to a name like `ja.txt` or `de.txt`, put the language name after `@name=` and each translation after `=` (UTF-8).
3. Press **Reload** and pick the language.

Empty entries, and entries whose `{}` or `{name}` placeholders differ from the English text, appear in English. The Windows progress window follows the Windows language, and the version history and help pictures are not translated. A wrong translation can make buttons such as Delete misleading, so only use files you trust.

**Help** menu: How to use (topics with screenshots), Check for updates, About.
The update window compares the installed version with the latest one on GitHub.
It downloads and installs only when you press **Update now**. Your settings are kept.
The app also asks GitHub at every start whether there is a new version and shows it in the menu bar (turn this off in **Settings → General**).

## File list

- Click a column header (name, size, date) to sort; click again to reverse.
  In This PC, each section sorts by name, type, total size or free space.
  The **View** menu also has sorting by type. Sorting is saved per panel.
- **Ctrl+wheel** or the View menu changes the list size.
- **Thumbnail view** turns on by itself in folders that are mostly pictures. If you switch it yourself, the folder remembers it.
- Hidden and system files are not shown by default. You can show them from the View menu.
- Double-click (or Enter) opens a file with its default Windows program.

## Search

All three use the same query rules.

- **Quick search** (search box or **Ctrl+F**): results appear over the screen (up to 200).
  Move with ↑↓ and the preview follows. Enter takes the active panel to that folder. Esc closes.
- **Search window** (**Ctrl+Shift+F** or the File menu): a separate window with a table of name, folder, size and date,
  plus a preview (up to 2000, sort by header). Double-click or Enter takes the explorer to that folder.
- **Scope:** your user folder (depth 8) is always included, plus the drives you pick in **Settings (Ctrl+,) → Search**
  (depth 12, the top-level Windows folder excluded). Choose a limit of 600,000 (default), 1.5 million or 3 million files.
  Changes on added fixed disks show up right away. For USB and network drives they show up at the next start or after "Reindex now".
- **Fast NTFS index** (Settings → Search, off by default): reads the file table (MFT) of the disk directly. Windows asks
  for administrator approval when it is turned on, at startup and on reindex. The program itself stays unprivileged; drives
  that are not NTFS, or a declined approval, use the ordinary method.
- If you do not need search, turn the index off in Settings → Search (saves about 50 MB for 600,000 files). The saved index file stays.
  Add folder names or full paths to **Folders excluded from search** on the same page to leave them out.

| Input | Meaning |
|---|---|
| `invoice` | Names containing "invoice" (not case-sensitive) |
| `*.pdf` | `*` is any text, `?` is one character. Matches the whole name |
| `ext:jpg;png` | Extension is jpg or png |
| `*.pdf invoice` | Words separated by spaces must all match |

## Tray

Turn it on in **Settings → General → Background**. It is off at first.

- **Keep in the tray:** closing the window hides it in the tray. Click the icon to reopen; the right-click menu has search, open and quit.
- **Start with Windows:** starts in the tray without a window. It is added to the current user's startup items and needs no administrator rights. If you move the program, turn it on again.
- **Global search hotkey:** when the program is hidden, only the search screen appears. Esc hides it again.

The screen is drawn with Vulkan by default, which uses much less memory than DirectX 12 (about 340 MB down to 80 MB on a PC with AMD graphics).
If a start fails, the next run goes back to DirectX 12, and Remote Desktop sessions use DirectX 12. Vulkan does not work with some remote control programs.
If the window stays black, write `dx12` into `graphics-v1.txt` in the settings folder, or turn off "Save memory (Vulkan)" under **Settings → General → Memory**.

When it hides, the program returns memory to Windows. It may be slow for a moment right after you reopen it.

Files changed while it is hidden are added to the index the next time the window appears (this can take a few seconds).

## File operations

- Right-click menu or **Edit** menu: copy, cut, paste, rename, delete, select all.
- Delete goes to the Recycle Bin by default; the confirmation window also offers permanent delete.
- Copying into the same folder makes `name (1)`. When the name exists in another folder, Windows asks first.
- Drag and drop between panels, and both ways with Windows Explorer.
- Copy, move and delete run in the Windows progress window (time remaining, pause, cancel). When a name already exists, Windows asks whether to replace, skip or keep both.
- **Ctrl+Z** undoes copy, move, delete to the Recycle Bin and rename, newest first. Permanent deletes and replaced files cannot be undone.
- Select several files and press **F2** to rename them together with numbers, dates or find and replace.
- **Archives** (zip, cbz, 7z, cb7): open them like folders (read-only inside). Right-click **Extract** to unpack into the current folder, a folder named after the file or a folder you choose,
  or drag files to another panel. Right-click a zip file to add files to it. Passwords are kept in memory only.

## Shortcuts

| Key | Action |
|---|---|
| ↑ ↓ / Shift+↑↓ | Move / select a range |
| Home End PageUp PageDown | First, last, page |
| Enter / Backspace | Open / parent folder |
| Ctrl+T / Ctrl+W / Ctrl+Tab | New tab / close tab / next tab |
| Ctrl+C / X / V / A | Copy / cut / paste / select all |
| F2 / Delete | Rename / delete |
| Ctrl+Z | Undo |
| Ctrl+wheel | List size |
| Ctrl+, | Settings |
| Ctrl+F / Ctrl+Shift+F | Quick search / search window |
| Ctrl+Alt+F (global) | Search from anywhere while in the tray (changeable in settings) |

## Where settings are stored

`%LOCALAPPDATA%\rs-alldir`: tabs, theme, window position, split, preview position,
view and sort (`views-v1.txt`), favorites (`favorites-v1.txt`), search index.
They are text files; delete them to go back to the initial state.

## Requirements

- `pdfium.dll` in the same folder as `rs-alldir.exe` (PDF page view).
- Fonts: ttf/otf/ttc files in the `fonts\` folder next to the program, otherwise Malgun Gothic.
- The screen is drawn with Vulkan (DirectX 12 if a start fails or memory saving is off).

## Build

```powershell
cargo test
```

```powershell
cargo build --release
```

- The MSVC toolchain needs Visual Studio C++ Build Tools; the GNU toolchain needs MinGW-w64 (WinLibs).
- GNU linking can fail when the user folder path contains non-ASCII characters.
  Put `CARGO_HOME` and `RUSTUP_HOME` in ASCII paths to fix it.

## Not supported yet

- NTFS-based fast full search, file content search.
- Large icon grid view.
- Text search, annotations and table of contents in PDFs.

## Project layout

| File | Contents |
|---|---|
| `src/main.rs` | App state, startup, screen layout |
| `src/winicons.rs` | Windows default icons (toolbar font, folder and file icons) |
| `src/lang.rs` | Interface language (Korean / English) |
| `src/tray.rs`, `src/app/background.rs` | Tray, global hotkey, start with Windows |
| `src/app/` | Features: panels, preview, search window, file operations, settings, menus, shortcuts |
| `src/panel.rs`, `tabs.rs` | Panels (navigation, sorting, selection) and tabs |
| `src/preview.rs`, `thumbs.rs` | Preview (images, PDF), thumbnails |
| `src/graphics.rs` | Graphics backend choice and fallback |
| `src/ntfs.rs`, `mft.rs` | Reading the NTFS file table, and the elevated helper that does it |
| `src/index_store.rs` | Compact in-memory search index |
| `src/indexer.rs`, `index_cache.rs`, `search.rs` | Indexing and watching, index storage, query parsing |
| `src/fileops.rs`, `archive.rs` | File operations, archives |
| `src/clipboard.rs`, `shell.rs` | Windows clipboard and shell (right-click menu, properties, shortcuts) |
| `src/views.rs`, `favorites.rs`, `winstate.rs` | View settings, favorites, window state |
| `src/mypc.rs`, `fonts.rs` | This PC screen, fonts |

## Version history

[CHANGELOG.en.md](CHANGELOG.en.md). In the program: **Help → About → Version history** (Korean only).

## Portable mode

Put an empty `portable.txt` file next to `rs-alldir.exe` to store settings and the index in the `data` folder beside it.

## License

[MIT + Commons Clause](LICENSE).

- Free to use, modify and redistribute, for individuals and companies.
- You may not sell this program, or a product or service whose value comes mostly from it.
- Because of this restriction on selling, it is not an "open source" license by the OSI definition.

For third-party components see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
