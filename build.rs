//! 빌드 스크립트: PDFium 네이티브 라이브러리를 실행 파일 옆에 복사한다.
//!
//! `pdfium-render`는 PDFium을 런타임에 동적 로딩하므로, exe 옆에
//! 플랫폼에 맞는 라이브러리가 있어야 한다.
//! - Linux: `pdfium/linux-x64/libpdfium.so`
//! - Windows: `pdfium/win-x64/pdfium.dll`
//!
//! 이 스크립트는 빌드 대상(`TARGET`)에 맞는 파일을 찾아
//! 출력 디렉터리(`target/<profile>/` 또는
//! `target/<triple>/<profile>/`)에 복사한다.
//! 크로스 빌드(`--target x86_64-pc-windows-gnu`) 때도 똑같이 동작한다.
//! 라이브러리 파일이 없어도 빌드는 계속되지만, 실행 시 PDF 렌더링이
//! 안 되고 lopdf 메타데이터/텍스트만 보인다.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    // exe 아이콘 (Windows 대상일 때만).
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let _ = embed_resource::compile("assets/app.rc", embed_resource::NONE);
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let target = env::var("TARGET").unwrap_or_default();

    let (subdir, file) = if target.contains("windows") {
        ("win-x64", "pdfium.dll")
    } else if target.contains("apple") {
        ("mac-x64", "libpdfium.dylib")
    } else {
        ("linux-x64", "libpdfium.so")
    };

    let src = manifest_dir.join("pdfium").join(subdir).join(file);
    println!("cargo:rerun-if-changed=pdfium/{subdir}/{file}");

    // OUT_DIR = <target>/<profile>/build/<패키지>-<해시>/out
    // (또는 <target>/<profile>/build/<패키지>/<해시>/out)
    // 조상 중 이름이 <profile>(debug/release)인 디렉터리가
    // 실행 파일이 생기는 곳이다.
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let profile_dir = out_dir.ancestors().find(|p| {
        matches!(
            p.file_name().and_then(|n| n.to_str()),
            Some("debug") | Some("release")
        )
    });
    let Some(profile_dir) = profile_dir else {
        println!("cargo:warning=PDFium 라이브러리 복사 대상 디렉터리를 찾지 못했습니다.");
        return;
    };

    if !src.exists() {
        println!(
            "cargo:warning=PDFium 라이브러리가 없습니다: {} (PDF 렌더링이 안 됩니다. scripts/fetch-pdfium.sh 참고)",
            src.display()
        );
        return;
    }
    let dest = profile_dir.join(file);
    if let Err(e) = fs::copy(&src, &dest) {
        println!(
            "cargo:warning=PDFium 라이브러리 복사 실패: {} -> {}: {e}",
            src.display(),
            dest.display()
        );
    }
}
