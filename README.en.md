# R.S AllDir 0.18.0 (GPUI) — pre-release

[한국어](README.md) | **English**

A test build that replaces the egui interface with GPUI. The stable version is [0.17.1](https://github.com/redstarj/rs-alldir/releases/latest).
For the feature list, see the [README on main](https://github.com/redstarj/rs-alldir/blob/main/README.en.md). The layout follows 0.17.

## Download

[v0.18.0 pre-release](https://github.com/redstarj/rs-alldir/releases/tag/v0.18.0)

| File | Where settings are saved |
|---|---|
| `rs-alldir-0.18.0-win-x64.zip` (normal) | your user folder |
| `rs-alldir-0.18.0-win-x64-portable.zip` (portable) | the `data` folder next to the program |

Unzip and run `rs-alldir.exe` in the `rs-alldir` folder. Keep `pdfium.dll` in the same folder.
The normal build shares the settings folder (`%LOCALAPPDATA%\rs-alldir`) with 0.17.1. Try the portable build first.

## Differences from 0.17.1

- The search index uses less memory. With about 950,000 entries on one PC, 0.17.1 used 127MB and this build about 60MB (fast NTFS index off).
- Everything is read only once. Later starts use the NTFS change journal and read just the folders that changed, without an administrator prompt.
- A full read happens again when you change index settings, when the journal no longer covers the gap, when a non-NTFS drive is indexed, or when 0.17.1 rewrote the index file.

## Missing

- Graphics mode choice. On Windows it draws with DirectX 11 only.
- The "This PC" view, "follow system" theme, and the list to choose from when names clash.
- An icon on the program file.

## Not verified yet

- Korean IME composition
- Opening a terminal
- Updating by actually downloading from GitHub
- Taking over the run-at-startup setting

## Known limits

- Reading changes can exceed the maximum index size.
- Items deleted inside a folder whose listing is denied can stay in the index until the next full read.

## Build

```
cargo +nightly build --release
```

Built with Rust nightly. Put `pdfium.dll` from [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) next to the program.

## License

MIT + Commons Clause (free for personal and company use, no selling). [LICENSE](LICENSE), [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)
