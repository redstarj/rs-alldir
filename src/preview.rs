//! 미리보기: 이미지(gpui img) + 텍스트 + PDF.
//! PDF는 Windows 내장 Windows.Data.Pdf로 렌더링해 임시 PNG로 저장하고
//! gpui img로 보여준다. 별도 DLL은 필요 없다.
use std::path::{Path, PathBuf};

pub enum Preview {
    /// 보여 줄 그림 파일. 원본이 아니라 표시 크기에 맞춘 축소본 임시 파일이다
    /// (원본을 `img()`에 넣으면 gpui 자산 캐시에 원본이 그대로 쌓인다).
    /// 축소할 수 없으면 원본 경로가 들어간다.
    Image(PathBuf),
    /// 렌더링된 임시 PNG 경로, 현재 페이지(0부터), 전체 페이지 수
    Pdf(PathBuf, usize, usize),
    /// 문서 구조 조각들 (제목·문단·목록·표·시트).
    Doc(std::sync::Arc<Vec<crate::docview::Block>>),
    /// 영상·음성은 설명만 담는다. 재생 객체는 메인 미리보기 패널만 만든다.
    #[allow(dead_code)]
    Media(PathBuf, crate::media_preview::MediaKind),
    Text(String),
    None(String),
}

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp", "ico"];
const TEXT_EXTS: &[&str] = &[
    "txt", "md", "log", "ini", "json", "xml", "csv", "toml", "yaml", "yml", "rs", "py", "js",
    "ts", "html", "css", "sh", "bat", "ps1", "c", "cpp", "h", "java", "go", "srt",
];

pub fn ext_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// `rotate`는 시계 방향 90도 단위(0~3), `flip`은 좌우 반전(이미지만 쓴다).
pub fn load_page(path: &Path, page: usize, rotate: u8, flip: bool) -> Preview {
    let ext = ext_of(path);
    if let Some(kind) = crate::media_preview::kind_of(path) {
        return Preview::Media(path.to_path_buf(), kind);
    }
    if IMAGE_EXTS.contains(&ext.as_str()) {
        return Preview::Image(transformed_image(path, rotate, flip, false));
    }
    if ext == "pdf" {
        return match render_pdf(path, page) {
            Ok((png, total)) => Preview::Pdf(
                transformed_image(&png, rotate, false, true),
                page.min(total.saturating_sub(1)),
                total,
            ),
            Err(e) => Preview::None(e),
        };
    }
    if let Some(document) = crate::docview::extract_blocks(path) {
        return match document {
            Ok(blocks) if !blocks.is_empty() => Preview::Doc(blocks.into()),
            Ok(_) => Preview::None(crate::lang::tx("(글이 없는 문서)").into()),
            Err(why) => Preview::None(why),
        };
    }
    if TEXT_EXTS.contains(&ext.as_str()) {
        // decode_text는 앞 512KiB만 쓰므로 그만큼만 읽는다 (큰 로그 파일도 미리보기가 멈추지 않게).
        use std::io::Read;
        let read_head = std::fs::File::open(path).and_then(|file| {
            let mut bytes = Vec::new();
            file.take(512 * 1024).read_to_end(&mut bytes).map(|_| bytes)
        });
        return match read_head {
            Ok(bytes) => Preview::Text(decode_text(&bytes)),
            Err(e) => Preview::None(tf!("읽기 실패: {e}"; e)),
        };
    }
    // 모르는 확장자는 크기를 먼저 보고, 작을 때만 읽는다.
    if std::fs::metadata(path).map(|m| m.len() <= 512 * 1024).unwrap_or(false) {
        if let Ok(bytes) = std::fs::read(path) {
            if !bytes.contains(&0) {
                return Preview::Text(decode_text(&bytes));
            }
        }
    }
    Preview::None(crate::lang::tx("미리보기 없음").into())
}

/// 압축 안 파일 등 바이트로 받은 내용 미리보기.
pub fn from_bytes(name: &str, bytes: &[u8], rotate: u8, flip: bool) -> Preview {
    let ext = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if IMAGE_EXTS.contains(&ext.as_str()) {
        // 원본 바이트를 그대로 쓰지 않고 축소본으로 만든다 (자산 누적 방지).
        if let Ok(img) = image::load_from_memory(bytes) {
            let tmp = temp_path(&format!("img-{:x}-r{}f{}.png", bytes_hash(bytes), rotate % 4, flip as u8));
            if transform(img.thumbnail(PREVIEW_PX, PREVIEW_PX), rotate, flip).save(&tmp).is_ok() {
                return Preview::Image(tmp);
            }
        }
        let tmp = temp_path(&format!("img.{ext}"));
        if std::fs::write(&tmp, bytes).is_ok() {
            return Preview::Image(tmp);
        }
    }
    if TEXT_EXTS.contains(&ext.as_str()) || !bytes.contains(&0) {
        return Preview::Text(decode_text(bytes));
    }
    Preview::None(crate::lang::tx("미리보기 없음").into())
}

fn decode_text(bytes: &[u8]) -> String {
    let slice = &bytes[..bytes.len().min(512 * 1024)];
    if slice.contains(&0) {
        return crate::lang::tx("바이너리 파일").into();
    }
    let text = match std::str::from_utf8(slice) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(slice).0.into_owned(),
    };
    text.lines().take(500).collect::<Vec<_>>().join("\n")
}

#[cfg(windows)]
fn path_hash(path: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("rs-alldir-gpui-{}-{name}", std::process::id()))
}

fn render_pdf(path: &Path, page_index: usize) -> Result<(PathBuf, usize), String> {
    #[cfg(windows)]
    {
        // 암호 PDF처럼 내장 렌더러가 거절하면 까닭을 그대로 보여 준다.
        render_pdf_winrt(path, page_index)
            .map_err(|e| tf!("PDF 열기 실패: {e:?}"; e))
    }
    #[cfg(not(windows))]
    {
        let _ = (path, page_index);
        Err(crate::lang::tx("PDF 미리보기는 Windows에서만 됩니다").into())
    }
}

/// Windows.Data.Pdf로 한 페이지를 임시 PNG로 렌더링한다.
///
/// 호출 스레드의 COM 아파트먼트가 STA면 비동기 완료 통지가 그 스레드의
/// 메시지 펌프를 기다려 블로킹 대기와 교착할 수 있어, 전용 스레드를 띄워
/// MTA로 초기화한 뒤 그 안에서만 WinRT를 쓴다.
#[cfg(windows)]
fn render_pdf_winrt(path: &Path, page_index: usize) -> Result<(PathBuf, usize), String> {
    let owned = path.to_path_buf();
    std::thread::spawn(move || render_pdf_winrt_here(&owned, page_index))
        .join()
        .map_err(|_| "Windows.Data.Pdf thread panicked".to_string())?
}

#[cfg(windows)]
fn render_pdf_winrt_here(path: &Path, page_index: usize) -> Result<(PathBuf, usize), String> {
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

    // 이 오류 문자열은 위에서 번역된 머리말 뒤에 붙어 사용자에게 보인다.
    fn fail(e: windows::core::Error) -> String {
        format!("Windows.Data.Pdf failed: {e}")
    }

    // 이미 초기화된 경우(S_FALSE)도 성공으로 돌아오며, 실패는 무시하고 진행한다
    // (실패하면 아래 첫 WinRT 호출에서 오류가 난다).
    let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let result = (|| -> Result<(PathBuf, usize), String> {
        // StorageFile은 절대 경로만 받는다. canonicalize는 `\\?\` 접두사를
        // 붙여 오히려 거절당할 수 있어 쓰지 않고, 붙어 온 접두사만 벗긴다.
        let absolute = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map_err(|e| format!("current_dir failed: {e}"))?
                .join(path)
        };
        let absolute = match absolute.to_str() {
            Some(s) if s.starts_with(r"\\?\UNC\") => PathBuf::from(format!(r"\\{}", &s[8..])),
            Some(s) if s.starts_with(r"\\?\") => PathBuf::from(&s[4..]),
            _ => absolute,
        };

        // 비동기 API는 windows-future의 get()으로 블로킹 대기한다
        // (완료 이벤트를 기다리므로 상태 폴링보다 헛돎이 없다).
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(absolute.as_os_str()))
            .and_then(|op| op.get())
            .map_err(fail)?;
        // 암호가 걸린 PDF는 여기서 실패한다.
        let doc = PdfDocument::LoadFromFileAsync(&file)
            .and_then(|op| op.get())
            .map_err(fail)?;
        let total = doc.PageCount().map_err(fail)? as usize;
        if total == 0 {
            return Err(crate::lang::tx("PDF에 페이지가 없습니다").into());
        }
        let idx = page_index.min(total - 1);
        let page = doc.GetPage(idx as u32).map_err(fail)?;

        // Size는 DIP(96dpi) 단위다. 150dpi 상당으로 키우되
        // 최대 변은 1600px로 맞춘다.
        let size = page.Size().map_err(fail)?;
        let longest = size.Width.max(size.Height);
        if !longest.is_finite() || longest <= 0.0 {
            return Err("unknown PDF page size".into());
        }
        let scale = (150.0f32 / 96.0).min(1600.0 / longest);
        let dest = |v: f32| ((v * scale).round() as u32).clamp(1, 1600);
        let options = PdfPageRenderOptions::new().map_err(fail)?;
        options.SetDestinationWidth(dest(size.Width)).map_err(fail)?;
        options.SetDestinationHeight(dest(size.Height)).map_err(fail)?;
        // 고대비 모드에서도 문서 원래 색으로 그린다.
        options.SetIsIgnoringHighContrast(true).map_err(fail)?;

        // 기본 인코더는 PNG다. 아래에서 PNG 서명을 확인한다.
        let stream = InMemoryRandomAccessStream::new().map_err(fail)?;
        page.RenderWithOptionsToStreamAsync(&stream, &options)
            .and_then(|op| op.get())
            .map_err(fail)?;
        let _ = page.Close();

        let len = stream.Size().map_err(fail)?;
        if len == 0 || len > 64 * 1024 * 1024 {
            return Err(format!("unexpected Windows.Data.Pdf render size: {len}"));
        }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).map_err(fail)?)
            .map_err(fail)?;
        let mut bytes = Vec::with_capacity(len as usize);
        while (bytes.len() as u64) < len {
            let want = (len - bytes.len() as u64) as u32;
            let got = reader.LoadAsync(want).and_then(|op| op.get()).map_err(fail)?;
            if got == 0 {
                return Err("short read from Windows.Data.Pdf render stream".into());
            }
            let start = bytes.len();
            bytes.resize(start + got as usize, 0);
            reader.ReadBytes(&mut bytes[start..]).map_err(fail)?;
        }
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Windows.Data.Pdf render result is not PNG".into());
        }

        // 창끼리 나눠 쓰는 임시 파일 이름 규칙을 유지한다.
        let out = temp_path(&format!("pdf-{:x}-{idx}.png", path_hash(path)));
        std::fs::write(&out, &bytes).map_err(|e| tf!("임시 이미지 저장 실패: {e}"; e))?;
        Ok((out, total))
    })();
    // WinRT 객체는 위 클로저 안에서 모두 떨어진 뒤에 초기화 해제를 맞춘다.
    if initialized {
        unsafe { RoUninitialize() };
    }
    result
}

/// 미리보기 그림의 한 변 최대 크기. 표시 칸보다 크게 둬서 Ctrl+ 확대 때도 덜 뭉갠다.
const PREVIEW_PX: u32 = 1024;

/// 미리보기 확대 배율 한 단계. 0.25~4배 사이에서 1.25배씩 오간다.
pub fn zoom_step(current: f32, step: i32) -> f32 {
    if step == 0 {
        return 1.0;
    }
    (current * 1.25f32.powi(step)).clamp(0.25, 4.0)
}

fn bytes_hash(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.len().hash(&mut hasher);
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// 좌우 반전 뒤 시계 방향으로 돌린다.
fn transform(img: image::DynamicImage, rotate: u8, flip: bool) -> image::DynamicImage {
    let img = if flip { img.fliph() } else { img };
    match rotate % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img,
    }
}

/// 회전·반전이 없으면 축소본 그대로, 있으면 돌린 임시 파일을 만든다.
/// PDF 렌더링 PNG도 이 길을 탄다.
fn transformed_image(path: &Path, rotate: u8, flip: bool, already_scaled: bool) -> PathBuf {
    if rotate % 4 == 0 && !flip {
        return if already_scaled { path.to_path_buf() } else { scaled_image(path) };
    }
    let base = if already_scaled { path.to_path_buf() } else { scaled_image(path) };
    let out = std::env::temp_dir()
        .join("rs-alldir-gpui-preview")
        .join(format!(
            "t{:x}-r{}f{}.png",
            bytes_hash(base.to_string_lossy().as_bytes()),
            rotate % 4,
            flip as u8
        ));
    if out.exists() {
        return out;
    }
    let Ok(img) = image::open(&base) else {
        return base;
    };
    if std::fs::create_dir_all(out.parent().unwrap()).is_err() {
        return base;
    }
    match transform(img, rotate, flip).save(&out) {
        Ok(()) => out,
        Err(_) => base,
    }
}

/// 그림 크기를 읽어 둔 것. 그릴 때마다 파일 머리를 다시 읽지 않게 한다.
fn image_dims(path: &Path) -> Option<(u32, u32)> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (u32, u32)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(dims) = cache.lock().ok().and_then(|c| c.get(path).copied()) {
        return Some(dims);
    }
    let dims = image::image_dimensions(path).ok()?;
    if let Ok(mut c) = cache.lock() {
        if c.len() > 128 {
            c.clear();
            c.shrink_to_fit();
        }
        c.insert(path.to_path_buf(), dims);
    }
    Some(dims)
}

/// 미리보기 칸(max_w×max_h)에 맞춘 표시 크기. 배율을 곱하되
/// 원래 그림보다 크게는 배율만큼만 키운다(작은 그림이 칸을 꽉 채우지 않게).
/// 크기를 모르면 칸 크기를 그대로 돌려준다.
pub fn display_size(path: &Path, max_w: f32, max_h: f32, zoom: f32) -> (f32, f32) {
    let Some((w, h)) = image_dims(path) else {
        return (max_w * zoom, max_h * zoom);
    };
    let (w, h) = (w as f32, h as f32);
    let scale = (max_w / w).min(max_h / h).min(1.0) * zoom;
    ((w * scale).max(1.0), (h * scale).max(1.0))
}

/// 끌어서 옮긴 스크롤 위치를 허용 범위(0 ~ 최대)로 가둔다.
/// 스크롤 오프셋은 아래·오른쪽으로 갈수록 음수다.
pub fn clamp_pan(offset: f32, max_offset: f32) -> f32 {
    offset.clamp(max_offset.min(0.0), 0.0)
}

/// 원본 그림을 축소본 임시 파일로 만든다. 이미 만든 것이 있으면 디코딩 없이 쓴다.
/// 축소할 수 없으면 원본 경로를 돌려준다. 백그라운드에서 부른다.
fn scaled_image(path: &Path) -> PathBuf {
    let meta = std::fs::metadata(path).ok();
    let modified = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let len = meta.map(|m| m.len()).unwrap_or(0);
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    modified.hash(&mut hasher);
    len.hash(&mut hasher);
    let out = std::env::temp_dir()
        .join("rs-alldir-gpui-preview")
        .join(format!("{:x}-{PREVIEW_PX}.png", hasher.finish()));
    if out.exists() {
        return out;
    }
    let Ok(img) = image::open(path) else {
        return path.to_path_buf();
    };
    if std::fs::create_dir_all(out.parent().unwrap()).is_err() {
        return path.to_path_buf();
    }
    match img.thumbnail(PREVIEW_PX, PREVIEW_PX).save(&out) {
        Ok(()) => out,
        Err(_) => path.to_path_buf(),
    }
}

impl Preview {
    /// `img()`에 넣은 파일 경로. 교체·닫을 때 자산 캐시에서 빼는 데 쓴다.
    pub fn image_path(&self) -> Option<&Path> {
        match self {
            Preview::Image(path) | Preview::Pdf(path, _, _) => Some(path),
            _ => None,
        }
    }

    /// 우리가 만든 임시 파일이면 지운다 (원본 파일은 건드리지 않는다).
    pub fn remove_temp(&self) {
        if let Some(path) = self.image_path() {
            let temp = std::env::temp_dir();
            let ours = path.starts_with(temp.join("rs-alldir-gpui-preview"))
                || path.file_name().is_some_and(|n| {
                    let n = n.to_string_lossy();
                    // PDF 임시 파일은 창끼리 나눠 쓰므로 지우지 않는다.
                    n.starts_with(&format!("rs-alldir-gpui-{}-img", std::process::id()))
                });
            if ours {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{clamp_pan, transform, zoom_step};

    #[test]
    fn zoom_steps_clamp_and_reset() {
        assert_eq!(zoom_step(1.0, 0), 1.0);
        assert!((zoom_step(1.0, 1) - 1.25).abs() < 0.001);
        assert!((zoom_step(1.25, -1) - 1.0).abs() < 0.001);
        assert_eq!(zoom_step(4.0, 1), 4.0);
        assert_eq!(zoom_step(0.25, -1), 0.25);
    }

    #[test]
    fn pan_clamps_to_scroll_range() {
        assert_eq!(clamp_pan(10.0, -500.0), 0.0);
        assert_eq!(clamp_pan(-600.0, -500.0), -500.0);
        assert_eq!(clamp_pan(-200.0, -500.0), -200.0);
        assert_eq!(clamp_pan(-10.0, 0.0), 0.0);
    }

    #[test]
    fn rotate_swaps_dimensions_flip_keeps() {
        let img = image::DynamicImage::new_rgb8(4, 2);
        assert_eq!((transform(img.clone(), 1, false).width(), transform(img.clone(), 1, false).height()), (2, 4));
        assert_eq!((transform(img.clone(), 2, false).width(), transform(img.clone(), 2, false).height()), (4, 2));
        assert_eq!((transform(img, 0, true).width(), transform(image::DynamicImage::new_rgb8(4, 2), 0, true).height()), (4, 2));
    }
}
