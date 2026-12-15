# Third-party notices

## PDFium

The distributed package includes `pdfium.dll` (version 161.0.8206.0), built by
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) from
the Chromium PDFium project. PDFium and its bundled components keep their own
licenses. Their texts are in the `pdfium-licenses` folder next to the DLL. Keep
that folder when you redistribute `pdfium.dll`.

## Rust crates

Rust dependencies are listed in `Cargo.lock`. Each crate keeps its own license.

`vendor/gpui_platform_windows` is a modified copy of `gpui_platform_windows` 0.3.0
(Apache License 2.0, text in that folder). The change adds Windows touch input; see
`vendor/gpui_platform_windows/MODIFIED.md`.
