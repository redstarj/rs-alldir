//! 문서 열람: 워드(docx)·엑셀(xlsx)·파워포인트(pptx)·한글(hwpx)·오픈도큐먼트(odt·ods·odp)에서 글을 뽑아 미리보기로 보여 준다.
//! 모두 zip 안의 XML이라 외부 프로그램 없이 읽는다. 글자 서식은 버리되
//! 제목·문단·목록·표·시트 같은 구조는 [`Block`]으로 남겨 화면이 구조 있게 그린다.
//! 옛 형식(doc·xls·ppt·hwp)은 legacy.rs가 CFB에서 글을 뽑는다.

use std::io::Read;
use std::path::Path;

use roxmltree::{Document, Node};

use crate::lang::tx;

/// 이보다 큰 문서는 읽지 않는다 (미리보기가 오래 걸리지 않게).
const MAX_FILE: u64 = 64 * 1024 * 1024;
/// XML 한 부분에서 읽는 가장 큰 크기.
const MAX_ENTRY: u64 = 24 * 1024 * 1024;
/// 미리보기에 담는 글자 수.
const MAX_CHARS: usize = 200_000;
/// 한 문서에서 읽는 부분(슬라이드·섹션·시트)의 가장 많은 수. 미리보기라 앞부분만으로 충분하다.
const MAX_PARTS: usize = 200;
/// 엑셀 한 시트에서 보여 주는 줄·칸 수.
const MAX_ROWS: usize = 500;
const MAX_COLS: usize = 40;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Word,
    Sheet,
    Slides,
    Hwpx,
    Odf,
    Legacy,
}

fn kind_of(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "docx" | "docm" | "dotx" => Kind::Word,
        "xlsx" | "xlsm" => Kind::Sheet,
        "pptx" | "pptm" | "ppsx" => Kind::Slides,
        "hwpx" => Kind::Hwpx,
        "odt" | "ods" | "odp" => Kind::Odf,
        "doc" | "xls" | "ppt" | "hwp" => Kind::Legacy,
        _ => return None,
    })
}

/// 미리보기에 구조 있게 그릴 문서 조각.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// 제목 (단계 1부터, 작을수록 큼)
    Heading(u8, String),
    Para(String),
    /// 목록 항목 (들여쓰기 단계 0부터)
    Item(u8, String),
    /// 표: 줄마다 칸들
    Table(Vec<Vec<String>>),
    /// 엑셀 시트: 이름과 줄들
    Sheet(String, Vec<Vec<String>>),
}

impl Block {
    /// 검색·글 미리보기용 평문.
    fn text(&self) -> String {
        match self {
            Block::Heading(_, t) | Block::Para(t) | Block::Item(_, t) => t.clone(),
            Block::Table(rows) => rows.iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n"),
            Block::Sheet(name, rows) => {
                let body = rows.iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n");
                format!("── {name} ──\n{body}")
            }
        }
    }
}

/// 문서 형식이면 구조 조각들을 뽑아 돌려준다. 문서 형식이 아니면 None.
pub fn extract_blocks(path: &Path) -> Option<Result<Vec<Block>, String>> {
    let kind = kind_of(path)?;
    if std::fs::metadata(path).map(|m| m.len() > MAX_FILE).unwrap_or(false) {
        return Some(Err(tx("문서가 커서 미리볼 수 없습니다").into()));
    }
    if kind == Kind::Legacy {
        // 확장자는 옛것인데 속은 zip(새 형식)인 파일이 흔하다. 속을 보고 읽는다.
        if let Some(kind) = sniff_zip(path) {
            return Some(read(path, kind).map_err(|e| tf!("문서를 읽지 못했습니다: {e}"; e)));
        }
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        return Some(crate::legacy::read(path, &ext).map(|lines| {
            lines.into_iter().filter(|l| !l.trim().is_empty()).map(Block::Para).collect()
        }));
    }
    Some(read(path, kind).map_err(|e| tf!("문서를 읽지 못했습니다: {e}"; e)))
}

/// 문서 형식이면 평문을 뽑아 돌려준다 (문서 내부 검색용). 문서 형식이 아니면 None.
pub fn extract(path: &Path) -> Option<Result<String, String>> {
    extract_blocks(path).map(|result| {
        result.map(|blocks| finish(blocks.iter().map(|b| b.text()).collect()))
    })
}

/// 문서 내부 검색 대상 확장자인지.
pub fn is_document(path: &Path) -> bool {
    kind_of(path).is_some()
}

/// 파일이 zip이면 안에 든 부분으로 문서 종류를 알아낸다.
fn sniff_zip(path: &Path) -> Option<Kind> {
    let mut head = [0u8; 2];
    std::fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    if &head != b"PK" {
        return None;
    }
    let zip = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let has = |name: &str| zip.file_names().any(|n| n == name);
    if has("word/document.xml") {
        Some(Kind::Word)
    } else if has("xl/workbook.xml") {
        Some(Kind::Sheet)
    } else if zip.file_names().any(|n| n.starts_with("ppt/slides/")) {
        Some(Kind::Slides)
    } else if zip.file_names().any(|n| n.starts_with("Contents/section")) {
        Some(Kind::Hwpx)
    } else if has("content.xml") {
        Some(Kind::Odf)
    } else {
        None
    }
}

fn read(path: &Path, kind: Kind) -> Result<Vec<Block>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let blocks = match kind {
        Kind::Word => paragraphs(&entry(&mut zip, "word/document.xml")?, Flavor::Ooxml)?,
        Kind::Hwpx => {
            let mut names: Vec<String> = zip.file_names().filter(|n| n.starts_with("Contents/section") && n.ends_with(".xml")).map(String::from).collect();
            names.sort_by_key(|n| number_in(n));
            names.truncate(MAX_PARTS);
            let mut all = Vec::new();
            for name in names {
                all.extend(paragraphs(&entry(&mut zip, &name)?, Flavor::Ooxml)?);
            }
            all
        }
        Kind::Odf => paragraphs(&entry(&mut zip, "content.xml")?, Flavor::Odf)?,
        Kind::Slides => slides(&mut zip)?,
        Kind::Sheet => sheets(&mut zip)?,
        Kind::Legacy => unreachable!(),
    };
    Ok(blocks)
}

/// zip 안의 XML 한 부분을 글로 읽는다.
fn entry(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Result<String, String> {
    let file = zip.by_name(name).map_err(|_| tf!("{name}이 없습니다"; name))?;
    let mut text = String::new();
    // 상한을 넘으면 잘린 XML을 파싱해 엉뚱한 오류를 내지 말고, 넘었다고 알린다.
    file.take(MAX_ENTRY + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
    if text.len() as u64 > MAX_ENTRY {
        return Err(tx("문서가 커서 미리볼 수 없습니다").into());
    }
    Ok(text)
}

/// 파일 이름 속 숫자 (slide12.xml → 12). 숫자 순서로 늘어놓으려고 쓴다.
fn number_in(name: &str) -> u32 {
    let digits: String = name.chars().filter(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq)]
enum Flavor {
    /// 워드·파워포인트·한글: 글은 `t` 요소 안에 있다.
    Ooxml,
    /// 오픈도큐먼트: 글이 문단 요소 안에 바로 있다.
    Odf,
}

fn parse(xml: &str) -> Result<Document<'_>, String> {
    Document::parse(xml).map_err(|e| e.to_string())
}

/// 본문의 문단·제목·목록·표를 구조 조각으로 늘어놓는다.
fn paragraphs(xml: &str, flavor: Flavor) -> Result<Vec<Block>, String> {
    let doc = parse(xml)?;
    let mut blocks = Vec::new();
    walk(doc.root_element(), flavor, &mut blocks);
    Ok(blocks)
}

fn walk(node: Node, flavor: Flavor, blocks: &mut Vec<Block>) {
    if !node.is_element() {
        return;
    }
    match node.tag_name().name() {
        // 표는 통째로 한 조각이다. 안의 문단은 칸 글로 합친다.
        "tbl" | "table" => {
            let mut rows = Vec::new();
            collect_rows(node, flavor, &mut rows);
            if rows.iter().any(|r| r.iter().any(|c| !c.trim().is_empty())) {
                // ODS 표는 이름이 시트 이름이다.
                match node.attributes().find(|a| a.name() == "name").map(|a| a.value()) {
                    Some(name) if !name.is_empty() => blocks.push(Block::Sheet(name.to_string(), rows)),
                    _ => blocks.push(Block::Table(rows)),
                }
            }
        }
        "p" | "h" => {
            let mut line = String::new();
            inline(node, flavor, &mut line);
            let line = line.trim().to_string();
            if line.is_empty() {
                return;
            }
            if let Some(level) = heading_level(node) {
                blocks.push(Block::Heading(level, line));
            } else if let Some(level) = list_level(node) {
                blocks.push(Block::Item(level, line));
            } else {
                blocks.push(Block::Para(line));
            }
        }
        _ => {
            for child in node.children() {
                walk(child, flavor, blocks);
            }
        }
    }
}

fn collect_rows(node: Node, flavor: Flavor, rows: &mut Vec<Vec<String>>) {
    for child in node.children().filter(|c| c.is_element()) {
        match child.tag_name().name() {
            "tr" | "table-row" => {
                let mut cells = Vec::new();
                for cell in child.children().filter(|c| matches!(c.tag_name().name(), "tc" | "table-cell")) {
                    let mut inner = Vec::new();
                    walk(cell, flavor, &mut inner);
                    cells.push(
                        inner
                            .iter()
                            .map(|b| b.text())
                            .map(|t| t.trim().to_string())
                            .filter(|t| !t.is_empty())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                }
                if cells.iter().any(|c| !c.trim().is_empty()) {
                    rows.push(cells);
                }
            }
            // 표 머리말(thead 등) 안의 줄도 줍는다. 중첩 표는 칸 글로 이미 들어갔다.
            "tbl" | "table" => {}
            _ => collect_rows(child, flavor, rows),
        }
    }
}

/// 문단이 제목이면 단계. 워드 pStyle(Heading1·제목 1), ODF h의 outline-level.
fn heading_level(node: Node) -> Option<u8> {
    if node.tag_name().name() == "h" {
        let level = node
            .attributes()
            .find(|a| a.name() == "outline-level")
            .and_then(|a| a.value().parse::<u8>().ok())
            .unwrap_or(1);
        return Some(level.clamp(1, 6));
    }
    let style = node
        .descendants()
        .find(|n| n.tag_name().name() == "pStyle")
        .and_then(|n| n.attributes().find(|a| a.name() == "val").map(|a| a.value().to_string()))?;
    // w:val처럼 네임스페이스가 붙어도 위에서 지역 이름으로 찾는다.
    let lower = style.to_lowercase();
    for prefix in ["heading", "제목", "title"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let level = rest.trim().parse::<u8>().unwrap_or(1);
            return Some(level.clamp(1, 6));
        }
    }
    None
}

/// 문단이 목록 항목이면 들여쓰기 단계 (워드 numPr/ilvl).
fn list_level(node: Node) -> Option<u8> {
    let num_pr = node.descendants().find(|n| n.tag_name().name() == "numPr")?;
    let level = num_pr
        .descendants()
        .find(|n| n.tag_name().name() == "ilvl")
        .and_then(|n| n.attributes().find(|a| a.name() == "val").and_then(|a| a.value().parse::<u8>().ok()))
        .unwrap_or(0);
    Some(level.min(8))
}

/// 한 문단 안의 글: 글 조각, 탭, 줄바꿈.
fn inline(node: Node, flavor: Flavor, out: &mut String) {
    for child in node.descendants().skip(1) {
        if child.is_text() {
            let in_text = child.parent().is_some_and(|p| p.tag_name().name() == "t");
            if flavor == Flavor::Odf || in_text {
                out.push_str(child.text().unwrap_or(""));
            }
        } else if child.is_element() {
            match child.tag_name().name() {
                "tab" => out.push('\t'),
                "br" | "cr" | "lineBreak" | "line-break" => out.push('\n'),
                "s" if flavor == Flavor::Odf => {
                    let count = child.attributes().find(|a| a.name() == "c").and_then(|a| a.value().parse::<usize>().ok()).unwrap_or(1);
                    out.extend(std::iter::repeat_n(' ', count.min(100)));
                }
                _ => {}
            }
        }
    }
}

fn slides(zip: &mut zip::ZipArchive<std::fs::File>) -> Result<Vec<Block>, String> {
    let mut names: Vec<String> = zip.file_names().filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml")).map(String::from).collect();
    names.sort_by_key(|n| number_in(n));
    names.truncate(MAX_PARTS);
    let mut blocks = Vec::new();
    for (i, name) in names.iter().enumerate() {
        blocks.push(Block::Heading(2, tf!("슬라이드 {}", i + 1)));
        blocks.extend(paragraphs(&entry(zip, name)?, Flavor::Ooxml)?);
    }
    Ok(blocks)
}

/// 엑셀: 시트마다 이름과 칸 줄들을 구조 조각으로.
fn sheets(zip: &mut zip::ZipArchive<std::fs::File>) -> Result<Vec<Block>, String> {
    let shared = match entry(zip, "xl/sharedStrings.xml") {
        Ok(xml) => {
            let doc = parse(&xml)?;
            doc.root_element().children().filter(|n| n.tag_name().name() == "si").map(|si| shared_text(si)).collect::<Vec<_>>()
        }
        Err(_) => Vec::new(),
    };
    let names: Vec<String> = match entry(zip, "xl/workbook.xml") {
        Ok(xml) => parse(&xml)?.descendants().filter(|n| n.tag_name().name() == "sheet").filter_map(|n| n.attribute("name").map(String::from)).collect(),
        Err(_) => Vec::new(),
    };
    let mut files: Vec<String> = zip.file_names().filter(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml")).map(String::from).collect();
    files.sort_by_key(|n| number_in(n));
    files.truncate(MAX_PARTS);
    let mut blocks = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let sheet_name = names.get(i).cloned().unwrap_or_else(|| format!("{} {}", tx("시트"), i + 1));
        let mut lines: Vec<Vec<String>> = Vec::new();
        let xml = entry(zip, file)?;
        let doc = parse(&xml)?;
        let mut shown = 0;
        for row in doc.descendants().filter(|n| n.tag_name().name() == "row") {
            if shown >= MAX_ROWS {
                lines.push(vec![format!("… {}", tx("(이하 생략)"))]);
                break;
            }
            let mut cells: Vec<String> = Vec::new();
            for cell in row.children().filter(|n| n.tag_name().name() == "c") {
                let col = cell.attribute("r").map(column_of).unwrap_or(cells.len());
                if col >= MAX_COLS {
                    continue;
                }
                if cells.len() <= col {
                    cells.resize(col + 1, String::new());
                }
                cells[col] = cell_value(cell, &shared);
            }
            if cells.iter().any(|c| !c.is_empty()) {
                lines.push(cells);
                shown += 1;
            }
        }
        blocks.push(Block::Sheet(sheet_name, lines));
    }
    Ok(blocks)
}

/// 공유 문자열 하나: 서식 조각들을 이어 붙이되 발음 표기(rPh)는 뺀다.
fn shared_text(si: Node) -> String {
    let mut out = String::new();
    for t in si.descendants().filter(|n| n.tag_name().name() == "t") {
        let in_phonetic = t.ancestors().any(|a| a.tag_name().name() == "rPh");
        if !in_phonetic {
            out.push_str(&t.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect::<String>());
        }
    }
    out
}

fn cell_value(cell: Node, shared: &[String]) -> String {
    let value = cell.children().find(|n| n.tag_name().name() == "v").and_then(|v| v.text()).unwrap_or("");
    match cell.attribute("t") {
        Some("s") => value.parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(),
        Some("inlineStr") => cell.descendants().filter(|n| n.tag_name().name() == "t").filter_map(|n| n.text()).collect(),
        Some("b") => (if value == "1" { "TRUE" } else { "FALSE" }).into(),
        _ => value.replace(['\t', '\n'], " "),
    }
}

/// "BC12" → 칸 번호 (A=0).
fn column_of(reference: &str) -> usize {
    let mut n = 0usize;
    for c in reference.chars().take_while(char::is_ascii_alphabetic) {
        n = n * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1);
    }
    n.saturating_sub(1)
}

/// 줄들을 글 하나로 합친다: 빈 줄은 연달아 하나만, 너무 길면 자른다.
fn finish(lines: Vec<String>) -> String {
    let mut out = String::new();
    let mut chars = 0usize;
    let mut blank = true;
    for line in lines {
        let line = line.trim_end();
        if line.is_empty() {
            if !blank {
                out.push('\n');
                chars += 1;
            }
            blank = true;
            continue;
        }
        blank = false;
        out.push_str(line);
        out.push('\n');
        chars += line.chars().count() + 1;
        if chars > MAX_CHARS {
            let cut: String = out.chars().take(MAX_CHARS).collect();
            return format!("{cut}\n… {}", tx("(이하 생략)"));
        }
    }
    if out.trim().is_empty() {
        return tx("(글이 없는 문서)").to_string();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make(name: &str, parts: &[(&str, &str)]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("rsg-doc-{}-{name}", std::process::id()));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (entry, body) in parts {
            zip.start_file(*entry, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    fn text(path: &std::path::Path) -> String {
        let out = extract(path).expect("문서 형식").expect("읽힘");
        let _ = std::fs::remove_file(path);
        out
    }

    #[test]
    fn word_paragraphs_tabs_and_tables() {
        let xml = r#"<w:document xmlns:w="w"><w:body>
            <w:p><w:r><w:t>안녕</w:t></w:r><w:r><w:tab/><w:t>세상</w:t></w:r></w:p>
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>이름</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>값</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
            </w:body></w:document>"#;
        let out = text(&make("a.docx", &[("word/document.xml", xml)]));
        assert_eq!(out, "안녕\t세상\n이름\t값\n");
    }

    #[test]
    fn word_headings_lists_and_tables_keep_structure() {
        let xml = r#"<w:document xmlns:w="w"><w:body>
            <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>제목</w:t></w:r></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/></w:numPr></w:pPr><w:r><w:t>항목</w:t></w:r></w:p>
            <w:p><w:r><w:t>본문</w:t></w:r></w:p>
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
            </w:body></w:document>"#;
        let path = make("blocks.docx", &[("word/document.xml", xml)]);
        let blocks = extract_blocks(&path).unwrap().unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            blocks,
            vec![
                Block::Heading(1, "제목".into()),
                Block::Item(1, "항목".into()),
                Block::Para("본문".into()),
                Block::Table(vec![vec!["a".into(), "b".into()]]),
            ]
        );
    }

    #[test]
    fn spreadsheet_cells_land_in_their_columns() {
        let shared = r#"<sst><si><t>제품</t></si><si><r><t>수</t></r><r><t>량</t></r><rPh><t>ignored</t></rPh></si></sst>"#;
        let book = r#"<workbook><sheets><sheet name="판매"/></sheets></workbook>"#;
        let sheet = r#"<worksheet><sheetData>
            <row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c></row>
            <row r="2"><c r="A2"><v>12</v></c><c r="B2" t="b"><v>1</v></c></row></sheetData></worksheet>"#;
        let out = text(&make("a.xlsx", &[("xl/sharedStrings.xml", shared), ("xl/workbook.xml", book), ("xl/worksheets/sheet1.xml", sheet)]));
        assert!(out.contains("── 판매 ──"));
        assert!(out.contains("제품\t\t수량\n"));
        assert!(out.contains("12\tTRUE\n"));
        assert!(!out.contains("ignored"));
    }

    #[test]
    fn slides_come_in_numeric_order() {
        let slide = |s: &str| format!(r#"<p:sld xmlns:p="p" xmlns:a="a"><a:p><a:r><a:t>{s}</a:t></a:r></a:p></p:sld>"#);
        let (s2, s10) = (slide("둘"), slide("열"));
        let out = text(&make("a.pptx", &[("ppt/slides/slide10.xml", &s10), ("ppt/slides/slide2.xml", &s2)]));
        let two = out.find('둘').unwrap();
        let ten = out.find('열').unwrap();
        assert!(two < ten);
    }

    #[test]
    fn hwpx_sections_and_open_document_text() {
        let section = r#"<hs:sec xmlns:hs="s" xmlns:hp="p"><hp:p><hp:run><hp:t>한글 문서</hp:t></hp:run></hp:p></hs:sec>"#;
        assert_eq!(text(&make("a.hwpx", &[("Contents/section0.xml", section)])), "한글 문서\n");
        let odf = r#"<office:document-content xmlns:office="o" xmlns:text="t"><office:body><office:text>
            <text:p>첫 줄<text:s text:c="2"/>끝</text:p></office:text></office:body></office:document-content>"#;
        assert_eq!(text(&make("a.odt", &[("content.xml", odf)])), "첫 줄  끝\n");
    }

    #[test]
    fn legacy_and_broken_files_say_so() {
        assert!(extract(Path::new("a.txt")).is_none());
        assert!(extract(Path::new("a.hwp")).unwrap().is_err());
        let path = std::env::temp_dir().join(format!("rsg-doc-{}-broken.docx", std::process::id()));
        std::fs::write(&path, "not a zip").unwrap();
        assert!(extract(&path).unwrap().is_err());
        let _ = std::fs::remove_file(path);
    }
}
