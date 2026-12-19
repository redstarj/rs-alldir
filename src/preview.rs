//! 미리보기: 이미지(gpui img) + 텍스트 + PDF(pdfium.dll 동적 로드).
//! PDF는 pdfium-render로 페이지를 렌더링해 임시 PNG로 저장하고 gpui img로 보여준다.
//! pdfium.dll이 없으면 안내 문구를 표시한다.
use std::path::{Path, PathBuf};

pub enum Preview {
    /// 보여 줄 그림 파일. 원본이 아니라 표시 크기에 맞춘 축소본 임시 파일이다
    /// (원본을 `img()`에 넣으면 gpui 자산 캐시에 원본이 그대로 쌓인다).
    /// 축소할 수 없으면 원본 경로가 들어간다.
    Image(PathBuf),
    /// 렌더링된 임시 PNG 경로, 현재 페이지(0부터), 전체 페이지 수
    Pdf(PathBuf, usize, usize),
    /// 문서 구조 조각들 (제목·문단·목록·표·시트).
    Doc(Vec<crate::docview::Block>),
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

pub fn load_page(path: &Path, page: usize) -> Preview {
    let ext = ext_of(path);
    if IMAGE_EXTS.contains(&ext.as_str()) {
        return Preview::Image(scaled_image(path));
    }
    if ext == "pdf" {
        return match render_pdf(path, page) {
            Ok((png, total)) => Preview::Pdf(png, page.min(total.saturating_sub(1)), total),
            Err(e) => Preview::None(e),
        };
    }
    if let Some(document) = crate::docview::extract_blocks(path) {
        return match document {
            Ok(blocks) if !blocks.is_empty() => Preview::Doc(blocks),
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
pub fn from_bytes(name: &str, bytes: &[u8]) -> Preview {
    let ext = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if IMAGE_EXTS.contains(&ext.as_str()) {
        // 원본 바이트를 그대로 쓰지 않고 축소본으로 만든다 (자산 누적 방지).
        if let Ok(img) = image::load_from_memory(bytes) {
            let tmp = temp_path(&format!("img-{:x}.png", bytes_hash(bytes)));
            if img.thumbnail(PREVIEW_PX, PREVIEW_PX).save(&tmp).is_ok() {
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
    use pdfium_render::prelude::*;
    let lib_name = Pdfium::pdfium_platform_library_name();
    let lib_display = lib_name.to_string_lossy().into_owned();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let candidates = [
        exe_dir.join(&lib_name),
        exe_dir.join("pdfium").join(&lib_name),
        PathBuf::from(&lib_name),
    ];
    let mut pdfium = None;
    for cand in &candidates {
        if cand.exists() {
            if let Ok(bindings) = Pdfium::bind_to_library(cand) {
                pdfium = Some(Pdfium::new(bindings));
                break;
            }
        }
    }
    let pdfium = match pdfium {
        Some(p) => p,
        None => match Pdfium::bind_to_system_library() {
            Ok(bindings) => Pdfium::new(bindings),
            Err(_) => {
                return Err(tf!(
                    "PDF 미리보기: {lib_display}이 없습니다.\n실행 파일 옆에 {lib_display}을 두세요. (0.17 zip에 포함)"; lib_display))
            }
        },
    };
    let doc = pdfium
        .load_pdf_from_file(path, None)
        .map_err(|e| tf!("PDF 열기 실패: {e:?}"; e = format!("{e:?}")))?;
    let total = doc.pages().len() as usize;
    if total == 0 {
        return Err(crate::lang::tx("PDF에 페이지가 없습니다").into());
    }
    let idx = page_index.min(total - 1);
    let page = doc
        .pages()
        .get(idx as u16)
        .map_err(|e| tf!("페이지 가져오기 실패: {e:?}"; e = format!("{e:?}")))?;
    let scale = 150.0f32 / 72.0;
    let longest = (page.width().value * scale).max(page.height().value * scale);
    let scale = if longest > 1600.0 { scale * 1600.0 / longest } else { scale };
    let bitmap = page
        .render_with_config(&PdfRenderConfig::new().scale_page_by_factor(scale))
        .map_err(|e| tf!("페이지 렌더링 실패: {e:?}"; e = format!("{e:?}")))?;
    let img = bitmap.as_image().to_rgba8();
    // 창이 여럿(메인·검색)이어도, 파일이 달라도 서로의 그림을 덮어쓰지 않게 경로로 이름을 가른다.
    let out = temp_path(&format!("pdf-{:x}-{idx}.png", path_hash(path)));
    img.save(&out).map_err(|e| tf!("임시 이미지 저장 실패: {e}"; e))?;
    Ok((out, total))
}

/// 미리보기 그림의 한 변 최대 크기. 표시 칸(최대 380×560)보다 조금 크게 둔다.
const PREVIEW_PX: u32 = 640;

fn bytes_hash(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.len().hash(&mut hasher);
    bytes.hash(&mut hasher);
    hasher.finish()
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
        .join(format!("{:x}.png", hasher.finish()));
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
