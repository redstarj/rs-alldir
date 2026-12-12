//! CLI 스모크 테스트: PDF 페이지를 PNG로 렌더링한다.
//! 사용법: cargo run --example render_pdf -- <pdf> <페이지(0부터)> <dpi> <출력png> [pdfium 라이브러리 경로]
use pdfium_render::prelude::*;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let pdf = args.get(1).map(|s| s.as_str()).unwrap_or("/tmp/test3.pdf");
    let page_no: u16 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let dpi: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(150.0);
    let out = args.get(4).map(|s| s.as_str()).unwrap_or("/tmp/rendered.png");
    let lib = args
        .get(5)
        .cloned()
        .unwrap_or_else(|| "pdfium/linux-x64/libpdfium.so".to_string());
    let pdfium = Pdfium::new(Pdfium::bind_to_library(Path::new(&lib))?);
    let doc = pdfium.load_pdf_from_file(pdf, None)?;
    println!("pages: {}", doc.pages().len());
    let page = doc.pages().get(page_no)?;
    println!(
        "page size: {} x {} pt",
        page.width().value,
        page.height().value
    );
    let bitmap = page.render_with_config(
        &PdfRenderConfig::new().scale_page_by_factor(dpi / 72.0),
    )?;
    let img = bitmap.as_image();
    println!("rendered: {} x {}", img.width(), img.height());
    img.as_rgba8()
        .ok_or("RGBA 변환 실패")?
        .save(out)?;
    println!("saved: {out}");
    Ok(())
}
