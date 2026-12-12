#!/bin/sh
# PDFium 네이티브 라이브러리를 bblanchon/pdfium-binaries 최신 릴리스에서 받는다.
# Linux용 libpdfium.so -> pdfium/linux-x64/, Windows용 pdfium.dll -> pdfium/win-x64/
# (BSD-style 라이선스, Chromium 프로젝트의 PDFium. Google/Foxit과 무관한 비공식 빌드.)
set -e
cd "$(dirname "$0")/.."
mkdir -p pdfium/linux-x64 pdfium/win-x64 /tmp/pdfium-dl
cd /tmp/pdfium-dl
curl -sL -o pdfium-linux-x64.tgz https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-linux-x64.tgz
curl -sL -o pdfium-win-x64.tgz https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-win-x64.tgz
mkdir -p lx wx
tar xzf pdfium-linux-x64.tgz -C lx
tar xzf pdfium-win-x64.tgz -C wx
cp lx/lib/libpdfium.so ../pdfium/linux-x64/libpdfium.so
cp wx/bin/pdfium.dll ../pdfium/win-x64/pdfium.dll
echo "완료:"
ls -lh ../pdfium/linux-x64/libpdfium.so ../pdfium/win-x64/pdfium.dll
