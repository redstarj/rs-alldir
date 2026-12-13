//! 미리보기 패널용 로더 (HoneyView식 이미지 + PDF 렌더링).
//!
//! - 이미지: `image` 크레이트로 열어 긴 변 기준 최대 1600px로 축소한 뒤
//!   egui 텍스처로 쓸 RGBA 데이터를 만든다.
//! - PDF: 메타데이터/텍스트는 `lopdf`로 읽고, 페이지 이미지는
//!   `pdfium-render`(Chromium PDFium 바인딩)로 렌더링한다.
//!   PDFium 네이티브 라이브러리(`libpdfium.so` / `pdfium.dll`)가 없으면
//!   렌더링만 실패하고 메타데이터/텍스트는 그대로 보인다.

use std::path::{Path, PathBuf};

use pdfium_render::prelude::*;

/// PDF 렌더링 DPI 선택지. 기본값은 150.
pub const PDF_DPI_OPTIONS: [u16; 5] = [72, 100, 150, 200, 300];
pub const DEFAULT_PDF_DPI: u16 = 150;
/// 렌더링 결과 한 변의 최대 픽셀 수. DPI가 높아도 이 값을 넘지 않게
/// 실효 DPI를 낮춘다 (메모리/텍스처 폭주 방지).
pub const MAX_RENDER_DIMENSION: u32 = 2500;

#[derive(Debug, Clone, Default)]
pub struct PdfInfo {
    pub pages: usize,
    pub title: Option<String>,
    pub author: Option<String>,
    pub first_page_text: String,
}

/// PDF 한 페이지를 렌더링한 결과 (흰 배경 위에 합성된 RGBA).
#[derive(Debug, Clone)]
pub struct PdfRender {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    /// 요청 DPI에서 긴 변 제한으로 낮춰진 경우의 실제 DPI.
    pub effective_dpi: u16,
}

#[derive(Debug, Clone, Default)]
pub struct PreviewData {
    pub path: Option<PathBuf>,
    /// 백그라운드에서 아직 불러오는 중.
    pub loading: bool,
    pub is_image: bool,
    pub is_pdf: bool,
    pub text: Option<String>,
    pub text_encoding: Option<String>,
    /// egui에 올릴 RGBA 이미지 (w, h, 픽셀).
    pub rgba: Option<(usize, usize, Vec<u8>)>,
    pub pdf: Option<PdfInfo>,
    /// PDF 렌더링 실패 시 메시지 (없으면 메타데이터/텍스트는 그대로 표시).
    pub pdf_render_error: Option<String>,
    pub error: Option<String>,
}

pub fn is_image_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .as_deref(),
        Some("png") | Some("jpg") | Some("jpeg") | Some("gif") | Some("bmp") | Some("webp")
    )
}

pub fn is_text_path(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref(),
        Some("txt") | Some("md") | Some("log") | Some("ini") | Some("json") | Some("xml")
            | Some("csv") | Some("toml") | Some("yaml") | Some("yml") | Some("rs") | Some("py")
            | Some("js") | Some("ts") | Some("html") | Some("css") | Some("sh") | Some("bat")
    )
}

/// 텍스트 파일을 읽는다. UTF-8이 아니면 CP949(EUC-KR)로 읽는다. 최대 2MB, 2,000줄.
pub fn load_text(path: &Path) -> Option<(String, String)> {
    use std::io::Read;
    let mut buf = Vec::new();
    std::fs::File::open(path).ok()?.take(2 * 1024 * 1024).read_to_end(&mut buf).ok()?;
    if buf.contains(&0) {
        return None;
    }
    let (text, enc) = match std::str::from_utf8(&buf) {
        Ok(t) => (t.to_string(), "UTF-8".to_string()),
        Err(_) => {
            let (cow, _, _) = encoding_rs::EUC_KR.decode(&buf);
            (cow.into_owned(), "CP949".to_string())
        }
    };
    let limited: String = text.lines().take(2000).collect::<Vec<_>>().join("\n");
    Some((limited, enc))
}

pub fn is_pdf_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false)
}

/// 확장자가 아니라 파일 내용으로 형식을 알아낸다 (이름만 `.bmp`인 PNG 등).
fn decode_file(path: &Path) -> image::ImageResult<image::DynamicImage> {
    image::ImageReader::open(path)?.with_guessed_format()?.decode()
}

/// 긴 변이 `max`를 넘지 않게 읽는다. 작은 그림은 그대로 둔다.
///
/// 일반 파일은 Windows 이미지 기능(WIC)으로 읽으면서 줄여, 원본 전체를 메모리에 펼치지 않는다.
/// 압축 파일 안의 그림이나 WIC가 못 읽는 형식은 다 읽은 뒤 줄인다.
pub fn open_scaled(path: &Path, max: u32) -> Result<image::DynamicImage, String> {
    let shrink = |img: image::DynamicImage| {
        // (`thumbnail`은 작은 그림도 지정 크기까지 키우므로 큰 것만 줄인다.)
        if img.width() > max || img.height() > max {
            img.thumbnail(max, max)
        } else {
            img
        }
    };
    if let Some((zip, inner)) = crate::archive::split(path) {
        let bytes = crate::archive::read(&zip, &inner, ARCHIVE_IMAGE_LIMIT)?;
        return image::load_from_memory(&bytes).map(shrink).map_err(|e| e.to_string());
    }
    #[cfg(windows)]
    if let Some(img) = wic::open(path, max) {
        return Ok(img);
    }
    decode_file(path).map(shrink).map_err(|e| e.to_string())
}

#[cfg(windows)]
mod wic {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

    pub fn open(path: &Path, max: u32) -> Option<image::DynamicImage> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: 살아 있는 버퍼만 넘기고, COM 객체는 이 함수 안에서 놓는다.
        unsafe {
            // 이미 준비된 스레드면 그대로 쓴다. 스레드마다 한 번이라 풀지 않는다.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let decoder = factory.CreateDecoderFromFilename(PCWSTR(wide.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h).ok()?;
            if w == 0 || h == 0 {
                return None;
            }
            let scale = f64::min(1.0, f64::from(max) / f64::from(w.max(h)));
            let (nw, nh) = (((f64::from(w) * scale).round() as u32).max(1), ((f64::from(h) * scale).round() as u32).max(1));
            let source: IWICBitmapSource = if (nw, nh) == (w, h) {
                frame.into()
            } else {
                let scaler = factory.CreateBitmapScaler().ok()?;
                scaler.Initialize(&frame, nw, nh, WICBitmapInterpolationModeFant).ok()?;
                scaler.into()
            };
            let rgba = factory.CreateFormatConverter().ok()?;
            rgba.Initialize(&source, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
            let stride = nw.checked_mul(4)?;
            let len = usize::try_from(stride.checked_mul(nh)?).ok()?;
            let mut pixels = Vec::new();
            pixels.try_reserve_exact(len).ok()?;
            pixels.resize(len, 0);
            rgba.CopyPixels(std::ptr::null(), stride, &mut pixels).ok()?;
            image::RgbaImage::from_raw(nw, nh, pixels).map(image::DynamicImage::ImageRgba8)
        }
    }
}

/// 압축 파일 안에서 한 번에 읽을 이미지의 최대 크기.
const ARCHIVE_IMAGE_LIMIT: u64 = 80 * 1_000_000;

/// 같은 폴더 안에서 이미지 파일만 이름순으로 모은다 (이전/다음 이동용).
pub fn sibling_images(path: &Path) -> Vec<PathBuf> {
    if let Some((zip, inner)) = crate::archive::split(path) {
        let up = inner.rsplit_once('/').map(|(a, _)| a).unwrap_or("");
        let mut out: Vec<PathBuf> = crate::archive::list(&zip, up)
            .unwrap_or_default()
            .into_iter()
            .filter(|i| !i.is_dir)
            .map(|i| crate::archive::join(&zip, &i.inner))
            .filter(|p| is_image_path(p))
            .collect();
        out.sort();
        return out;
    }
    let Some(parent) = path.parent() else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(parent) {
        for item in rd.flatten() {
            let p = item.path();
            if is_image_path(&p) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn extract_text(doc: &lopdf::Document, page_no: u32) -> String {
    doc.extract_text(&[page_no]).unwrap_or_default()
}

/// PDF 문서 정보 글자열을 읽는다. 알아볼 수 없으면 None.
fn decode_pdf_text(bytes: &[u8]) -> Option<String> {
    let utf16 = |b: &[u8]| {
        let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16(&units).ok()
    };
    let text = if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        utf16(rest)
    } else if bytes.len() >= 2 && bytes.len() % 2 == 0 && bytes[0] == 0 {
        utf16(bytes)
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        Some(s.trim_start_matches('\u{feff}').to_string())
    } else {
        let (s, _, bad) = encoding_rs::EUC_KR.decode(bytes);
        (!bad).then(|| s.into_owned())
    }?;
    let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    // 암호화되었거나 모르는 글자표면 깨진 채 보여 주지 않는다.
    let broken = text.chars().any(|c| c.is_control() || c == '\u{fffd}');
    (!text.is_empty() && !broken).then(|| text.to_string())
}

#[cfg(test)]
mod decode_tests {
    use super::decode_pdf_text;

    fn utf16(s: &str, bom: bool) -> Vec<u8> {
        let mut v = if bom { vec![0xFE, 0xFF] } else { Vec::new() };
        v.extend(s.encode_utf16().flat_map(u16::to_be_bytes));
        v
    }

    #[test]
    fn utf16_utf8_and_korean_code_page_titles_are_readable() {
        assert_eq!(decode_pdf_text(&utf16("정부24 증명", true)).as_deref(), Some("정부24 증명"));
        assert_eq!(decode_pdf_text(&utf16("Report", false)).as_deref(), Some("Report"));
        assert_eq!(decode_pdf_text("병적증명서".as_bytes()).as_deref(), Some("병적증명서"));
        let cp949 = encoding_rs::EUC_KR.encode("병적증명서").0.into_owned();
        assert_eq!(decode_pdf_text(&cp949).as_deref(), Some("병적증명서"));
    }

    #[test]
    fn unreadable_bytes_are_hidden_instead_of_shown_as_boxes() {
        assert_eq!(decode_pdf_text(&[0x01, 0x8F, 0x02, 0xFF, 0x00, 0x13]), None);
        assert_eq!(decode_pdf_text(b""), None);
    }
}

fn load_pdf(path: &Path) -> Result<PdfInfo, String> {
    let doc = lopdf::Document::load(path).map_err(|e| format!("PDF 열기 실패: {e}"))?;
    let pages = doc.get_pages();
    let count = pages.len();
    let first_page_no = pages.keys().min().copied().unwrap_or(1);
    let text = extract_text(&doc, first_page_no);
    let text: String = text.chars().take(500).collect();

    let info = doc.trailer.get(b"Info").ok();
    let (mut title, mut author) = (None, None);
    if let Some(info_ref) = info {
        if let Ok(id) = info_ref.as_reference() {
            if let Ok(info_dict) = doc.get_dictionary(id) {
                if let Ok(t) = info_dict.get(b"Title") {
                    title = t.as_str().ok().and_then(decode_pdf_text);
                }
                if let Ok(a) = info_dict.get(b"Author") {
                    author = a.as_str().ok().and_then(decode_pdf_text);
                }
            }
        }
    }
    Ok(PdfInfo {
        pages: count,
        title,
        author,
        first_page_text: text,
    })
}

// ---------------------------------------------------------------------------
// PDFium 렌더링
// ---------------------------------------------------------------------------

/// 현재 플랫폼의 PDFium 라이브러리 하위 폴더명.
fn pdfium_platform_subdir() -> &'static str {
    if cfg!(target_os = "windows") {
        "win-x64"
    } else if cfg!(target_os = "macos") {
        "mac-x64"
    } else {
        "linux-x64"
    }
}

/// PDFium 라이브러리 파일을 찾을 후보 디렉터리들 (우선순위 순).
/// 실행 파일 위치 기준만 본다. 현재 폴더는 남이 DLL을 넣어둘 수 있어 보지 않는다.
fn pdfium_candidate_dirs() -> Vec<PathBuf> {
    #[allow(unused_mut)] // 테스트 빌드에서만 항목을 더한다.
    let mut dirs = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(candidate_dirs_for))
        .unwrap_or_default();
    // cargo test 바이너리는 target 깊숙이 있으므로 테스트에서만 프로젝트 폴더를 본다.
    #[cfg(test)]
    dirs.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("pdfium")
            .join(pdfium_platform_subdir()),
    );
    dirs
}

fn candidate_dirs_for(exe_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![
        exe_dir.to_path_buf(),
        exe_dir.join("pdfium").join(pdfium_platform_subdir()),
    ];
    // `cargo run --example`의 exe는 target/<profile>/examples/에 있다.
    if exe_dir.ends_with("examples") {
        dirs.extend(exe_dir.parent().map(Path::to_path_buf));
    }
    dirs
}

/// PDFium 라이브러리 파일을 찾아 바인딩한 `Pdfium`을 만든다.
/// 없으면 시스템 라이브러리를 시도하고, 그것도 없으면 한글 오류를 반환한다.
pub fn bind_pdfium() -> Result<Pdfium, String> {
    let lib_name = Pdfium::pdfium_platform_library_name();
    let mut tried: Vec<PathBuf> = Vec::new();
    for dir in pdfium_candidate_dirs() {
        let candidate = dir.join(&lib_name);
        tried.push(candidate.clone());
        if candidate.is_file() {
            match Pdfium::bind_to_library(&candidate) {
                Ok(bindings) => return Ok(Pdfium::new(bindings)),
                Err(e) => {
                    return Err(format!(
                        "PDFium 라이브러리 로딩 실패 ({}): {:?}",
                        candidate.display(),
                        e
                    ));
                }
            }
        }
    }
    // 번들된 라이브러리가 없으면 시스템에 설치된 것을 시도한다.
    // Windows는 이름만으로 DLL을 찾으면 현재 폴더까지 뒤지므로 시도하지 않는다.
    let system = if cfg!(windows) {
        None
    } else {
        Pdfium::bind_to_system_library().ok()
    };
    match system {
        Some(bindings) => Ok(Pdfium::new(bindings)),
        None => Err(format!(
            "PDFium 라이브러리({})를 찾을 수 없습니다. 실행 파일 옆에 {}을 두거나 scripts/fetch-pdfium.sh로 받아오세요. (찾아본 위치: {})",
            lib_name.to_string_lossy(),
            lib_name.to_string_lossy(),
            tried
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// PDF의 `page_index`(0부터) 페이지를 `dpi`로 렌더링한다.
/// 투명 픽셀은 흰 배경 위에 합성해서 반환한다.
pub fn render_pdf_page(path: &Path, page_index: usize, dpi: u16) -> Result<PdfRender, String> {
    let pdfium = bind_pdfium()?;
    let doc = pdfium
        .load_pdf_from_file(path, None)
        .map_err(|e| format!("PDF 열기 실패: {e:?}"))?;
    let page_count = doc.pages().len() as usize;
    if page_index >= page_count {
        return Err(format!(
            "페이지 {page_index}가 없습니다 (전체 {page_count}페이지)"
        ));
    }
    let page = doc
        .pages()
        .get(page_index as u16)
        .map_err(|e| format!("페이지 가져오기 실패: {e:?}"))?;

    // 요청 DPI 그대로면 긴 변이 제한을 넘을 수 있어 실효 DPI를 낮춘다.
    let mut scale = dpi as f32 / 72.0;
    let w_pt = page.width().value;
    let h_pt = page.height().value;
    let longest = (w_pt * scale).max(h_pt * scale);
    if longest > MAX_RENDER_DIMENSION as f32 {
        scale *= MAX_RENDER_DIMENSION as f32 / longest;
    }
    let effective_dpi = (scale * 72.0).round() as u16;

    let bitmap = page
        .render_with_config(&PdfRenderConfig::new().scale_page_by_factor(scale))
        .map_err(|e| format!("페이지 렌더링 실패: {e:?}"))?;
    let img = bitmap.as_image();
    let rgba_img = img.to_rgba8();
    let (w, h) = (rgba_img.width() as usize, rgba_img.height() as usize);
    let mut raw = rgba_img.into_raw();

    // 알파가 있는 픽셀은 흰 배경 위에 합성한다 (투명 배경 PDF 대비).
    if raw.chunks_exact(4).any(|p| p[3] < 255) {
        for px in raw.chunks_exact_mut(4) {
            let a = px[3] as u16;
            if a == 255 {
                continue;
            }
            for c in px.iter_mut().take(3) {
                *c = ((*c as u16 * a + 255 * (255 - a)) / 255) as u8;
            }
            px[3] = 255;
        }
    }
    Ok(PdfRender {
        width: w,
        height: h,
        rgba: raw,
        effective_dpi,
    })
}

/// 선택된 파일에 대한 미리보기 데이터를 만든다. 이미지/PDF가 아니면 기본 정보만.
/// PDF는 여기서 렌더링하지 않는다 (무거우므로 UI에서 페이지/DPI가 정해지면
/// `render_pdf_page`로 따로 렌더링한다).
pub fn load_preview(path: &Path) -> PreviewData {
    let mut data = PreviewData {
        path: Some(path.to_path_buf()),
        ..Default::default()
    };
    if is_image_path(path) {
        data.is_image = true;
        // 큰 이미지만 미리보기용으로 줄여 읽는다.
        let opened = open_scaled(path, 1600);
        match opened {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let (w, h) = (rgba.width() as usize, rgba.height() as usize);
                data.rgba = Some((w, h, rgba.into_raw()));
            }
            Err(e) => data.error = Some(format!("이미지 열기 실패: {e}")),
        }
    } else if is_text_path(path) {
        if let Some((text, enc)) = load_text(path) {
            data.text = Some(text);
            data.text_encoding = Some(enc);
        }
    } else if is_pdf_path(path) {
        data.is_pdf = true;
        match load_pdf(path) {
            Ok(info) => data.pdf = Some(info),
            Err(e) => data.error = Some(e),
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 테스트용 최소 PDF(3페이지, Helvetica 텍스트 + 색 사각형)를 바이트로 만든다.
    fn make_test_pdf() -> Vec<u8> {
        fn esc(s: &str) -> String {
            s.replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)")
        }
        let pages = [
            ("Page 1 hello", "First page", (0.9f32, 0.2, 0.2)),
            ("Page 2 hello", "Second page", (0.2, 0.6, 0.2)),
            ("Page 3 hello", "Third page", (0.2, 0.3, 0.9)),
        ];
        let mut objs: Vec<Vec<u8>> = vec![
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [4 0 R 5 0 R 6 0 R] /Count 3 >>".to_vec(),
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        ];
        for i in 0..3 {
            objs.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                    7 + i
                )
                .into_bytes(),
            );
        }
        for (i, (title, body, (r, g, b))) in pages.iter().enumerate() {
            let stream = format!(
                "{r} {g} {b} rg 72 620 200 60 re f\n0 0 0 rg BT /F1 36 Tf 72 720 Td ({}) Tj ET\nBT /F1 18 Tf 72 560 Td ({}) Tj ET\nBT /F1 14 Tf 72 100 Td (Page {} / 3) Tj ET\n",
                esc(title),
                esc(body),
                i + 1
            );
            objs.push(
                format!("<< /Length {} >>\nstream\n{}endstream", stream.len(), stream)
                    .into_bytes(),
            );
        }
        objs.push(b"<< /Title (Test PDF 3 pages) /Author (QH Test) >>".to_vec());

        let mut out: Vec<u8> = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(o);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref_pos = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n", objs.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R /Info 10 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
                objs.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    fn write_test_pdf() -> PathBuf {
        // 테스트가 동시에 돌아도 서로의 파일을 덮어쓰지 않게 호출마다 새 폴더를 쓴다.
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("qh_test_pdf_render_{}_{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample-3page.pdf");
        std::fs::write(&path, make_test_pdf()).unwrap();
        path
    }

    #[test]
    fn image_preview_loads() {
        let dir = std::env::temp_dir().join("qh_test_preview");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("red.png");
        let img = image::RgbImage::new(20, 10);
        img.save(&path).unwrap();

        let data = load_preview(&path);
        assert!(data.is_image);
        assert!(data.error.is_none());
        let (w, h, _) = data.rgba.expect("rgba 데이터");
        assert_eq!((w, h), (20, 10));
        assert!(is_image_path(&path));
        assert!(!is_pdf_path(&path));
        assert_eq!(sibling_images(&path), vec![path]);
    }

    #[test]
    fn dll_is_looked_up_next_to_the_exe_first_and_never_in_the_current_folder() {
        let exe_dir = Path::new("X:/apps/viewer");
        let dirs = candidate_dirs_for(exe_dir);
        assert_eq!(dirs[0], exe_dir);
        assert!(dirs.iter().all(|d| d.starts_with(exe_dir)), "{dirs:?}");
    }

    #[test]
    fn pdf_path_detection() {
        // 플랫폼 중립 경로로 검사한다 (Windows에서는 /tmp가 없다).
        assert!(is_pdf_path(Path::new("a.pdf")));
        assert!(is_pdf_path(Path::new("a.PDF")));
        assert!(!is_pdf_path(Path::new("a.png")));
    }

    #[test]
    fn pdf_render_first_page_at_72dpi() {
        let path = write_test_pdf();
        let info = load_preview(&path);
        assert!(info.is_pdf);
        assert_eq!(info.pdf.as_ref().unwrap().pages, 3);

        let render = render_pdf_page(&path, 0, 72).expect("1페이지 렌더링");
        // A4(595x842pt)를 72 DPI로 렌더링하면 595x842px이다.
        assert_eq!((render.width, render.height), (595, 842));
        assert_eq!(render.effective_dpi, 72);
        assert_eq!(render.rgba.len(), 595 * 842 * 4);
        // 모서리는 흰 배경, 색 사각형 영역(72~272, 162~222 in image coords)은 빨강 계열이다.
        let px = |x: usize, y: usize| -> (u8, u8, u8, u8) {
            let i = (y * render.width + x) * 4;
            (
                render.rgba[i],
                render.rgba[i + 1],
                render.rgba[i + 2],
                render.rgba[i + 3],
            )
        };
        assert_eq!(px(10, 10), (255, 255, 255, 255));
        let (r, g, b, a) = px(150, 190);
        assert!(r > 200 && g < 100 && b < 100 && a == 255, "사각형 픽셀: {r},{g},{b},{a}");
        // 텍스트가 그려졌는지: 흰색이 아닌 픽셀이 있어야 한다.
        assert!(render
            .rgba
            .chunks_exact(4)
            .any(|p| p[0] < 250 || p[1] < 250 || p[2] < 250));
    }

    #[test]
    fn pdf_render_second_page_and_dpi_150() {
        let path = write_test_pdf();
        let render = render_pdf_page(&path, 1, 150).expect("2페이지 150 DPI 렌더링");
        // 595pt * 150/72 = 1240px, 842pt * 150/72 = 1754px
        assert_eq!((render.width, render.height), (1240, 1754));
        assert_eq!(render.effective_dpi, 150);
    }

    #[test]
    fn pdf_render_page_out_of_range_errors() {
        let path = write_test_pdf();
        assert!(render_pdf_page(&path, 3, 72).is_err());
    }

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn zip_with_images(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rsalldir-prevzip-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let z = d.join("book.cbz");
        let (a, b) = (png_bytes(8, 4), png_bytes(3, 3));
        crate::archive::make_test_zip(
            &z,
            &[("p/02.png", &b), ("p/01.png", &a), ("p/notes.txt", b"t"), ("top.png", &b)],
        );
        z
    }

    #[test]
    fn an_image_inside_a_zip_previews_like_a_normal_file() {
        let z = zip_with_images("preview");
        let data = load_preview(&crate::archive::join(&z, "p/01.png"));
        assert!(data.is_image);
        assert!(data.error.is_none(), "{:?}", data.error);
        let (w, h, px) = data.rgba.expect("decoded");
        assert_eq!((w, h, px.len()), (8, 4, 8 * 4 * 4));
    }

    #[test]
    fn a_broken_image_inside_a_zip_reports_an_error() {
        let d = std::env::temp_dir().join(format!("rsalldir-prevzip-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let z = d.join("bad.zip");
        crate::archive::make_test_zip(&z, &[("x.png", b"not an image")]);
        let data = load_preview(&crate::archive::join(&z, "x.png"));
        assert!(data.rgba.is_none());
        assert!(data.error.is_some());
    }

    #[test]
    fn siblings_inside_a_zip_are_the_images_of_the_same_folder_in_name_order() {
        let z = zip_with_images("sib");
        let sib = sibling_images(&crate::archive::join(&z, "p/02.png"));
        assert_eq!(
            sib,
            vec![crate::archive::join(&z, "p/01.png"), crate::archive::join(&z, "p/02.png")]
        );
    }

    #[test]
    fn open_scaled_reads_from_a_zip_too() {
        let z = zip_with_images("open");
        let img = open_scaled(&crate::archive::join(&z, "top.png"), 96).unwrap();
        assert_eq!((img.width(), img.height()), (3, 3));
        assert!(open_scaled(&crate::archive::join(&z, "missing.png"), 96).is_err());
    }

    #[test]
    fn large_pictures_are_shrunk_while_decoding_and_small_ones_are_not() {
        let dir = std::env::temp_dir().join(format!("rsalldir_scaled_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.jpg");
        image::RgbImage::from_pixel(4000, 3000, image::Rgb([200, 30, 30])).save(&big).unwrap();
        let out = open_scaled(&big, 96).unwrap();
        assert_eq!((out.width(), out.height()), (96, 72));
        let px = out.to_rgba8().get_pixel(10, 10).0;
        assert!(px[0] > 180 && px[1] < 60 && px[3] == 255, "{px:?}");
        // 투명도는 그대로, 작은 그림은 키우지 않는다.
        let small = dir.join("small.png");
        image::RgbaImage::from_pixel(5, 2, image::Rgba([0, 255, 0, 128])).save(&small).unwrap();
        let out = open_scaled(&small, 96).unwrap().to_rgba8();
        assert_eq!((out.width(), out.height(), out.get_pixel(0, 0).0), (5, 2, [0, 255, 0, 128]));
        let broken = dir.join("broken.jpg");
        std::fs::write(&broken, b"not a picture").unwrap();
        assert!(open_scaled(&broken, 96).is_err());
        // 읽고 난 파일은 바로 지울 수 있다.
        std::fs::remove_file(&big).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
