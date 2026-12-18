//! NTFS 변경 기록(USN 저널)으로, 꺼져 있던 동안 바뀐 폴더만 다시 읽는다.
//!
//! 관리자 권한 없이 읽는 방식(`FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`)은 파일 이름을 주지
//! 않는다. 대신 바뀐 항목의 "부모 폴더 번호"를 주므로, 그 폴더를 열어 지금 목록을 읽고
//! 색인과 맞춰 본다. 순서를 되짚을 필요가 없고 여러 번 맞춰 봐도 결과가 같다.
// Windows에서만 쓰는 모듈이라 그 밖에서는 안 쓰는 항목이 많다.
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::HashSet;
use std::path::PathBuf;

const CREATE: u32 = 0x100;
const DELETE: u32 = 0x200;
const RENAME_OLD: u32 = 0x1000;
const RENAME_NEW: u32 = 0x2000;
const HARD_LINK: u32 = 0x1_0000;
/// 목록이 달라지는 변화만 본다. 내용만 바뀐 것은 색인에 상관없다.
pub const NAME_CHANGES: u32 = CREATE | DELETE | RENAME_OLD | RENAME_NEW | HARD_LINK;
const FOLDER: u32 = 0x10;

/// 이보다 많은 폴더가 바뀌었으면 처음부터 읽는 편이 낫다.
const MAX_FOLDERS: usize = 30_000;

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Record {
    pub file: u64,
    pub parent: u64,
    pub reason: u32,
    pub attributes: u32,
}

fn number(data: &[u8], at: usize, len: usize) -> u64 {
    data[at..at + len].iter().rev().fold(0, |v, &b| (v << 8) | u64::from(b))
}

/// 읽기 결과(앞 8바이트는 다음 위치, 뒤는 USN_RECORD_V2 목록)를 푼다. 깨졌으면 None.
pub fn parse(data: &[u8]) -> Option<(i64, Vec<Record>)> {
    if data.len() < 8 {
        return None;
    }
    let next = number(data, 0, 8) as i64;
    let (mut at, mut records) = (8, Vec::new());
    while at < data.len() {
        if at + 60 > data.len() {
            return None;
        }
        let length = number(data, at, 4) as usize;
        if length < 60 || at + length > data.len() || number(data, at + 4, 2) != 2 {
            return None;
        }
        records.push(Record {
            file: number(data, at + 8, 8),
            parent: number(data, at + 16, 8),
            reason: number(data, at + 40, 4) as u32,
            attributes: number(data, at + 52, 4) as u32,
        });
        at += length;
    }
    Some((next, records))
}

/// 다시 봐야 하는 것: (목록이 달라진 폴더, 새 이름·새 자리를 얻은 폴더).
#[derive(Debug, Default, PartialEq)]
pub struct Touched {
    pub listings: HashSet<u64>,
    /// 새로 만들거나 옮겨 온 폴더. 같은 이름으로 다시 만들었을 수도 있고, 옮겨 온 것은
    /// 안의 기록이 없으므로 통째로 다시 읽는다.
    pub moved: HashSet<u64>,
}

pub fn touched(records: &[Record]) -> Touched {
    let mut out = Touched::default();
    for r in records.iter().filter(|r| r.reason & NAME_CHANGES != 0) {
        out.listings.insert(r.parent);
        if r.attributes & FOLDER != 0 && r.reason & (CREATE | RENAME_NEW) != 0 {
            out.moved.insert(r.file);
        }
    }
    out
}

/// 드라이브 하나를 어디까지 반영했는지.
#[derive(Clone, Debug, PartialEq)]
pub struct Cursor {
    /// `C:\` 꼴.
    pub drive: String,
    pub journal: u64,
    pub next: i64,
}

/// 색인 캐시와 함께 저장하는 표시(`index-usn-v1.txt`).
#[derive(Debug, PartialEq)]
pub struct Checkpoint {
    /// 무엇을 색인했는지(홈, 드라이브, 제외 목록, 한도). 달라지면 처음부터 읽는다.
    pub scope: String,
    /// 이 표시를 쓸 때의 캐시 파일 (크기, 수정 시각). 다른 판이 캐시를 다시 썼으면 어긋난다.
    pub cache: (u64, u128),
    /// 색인이 권한과 상관없이 모든 폴더를 본 방식으로 만들어졌는지. 지금 설정이 아니라 만든 때의 값이다.
    pub all_readable: bool,
    pub cursors: Vec<Cursor>,
}

const VERSION: &str = "USN_V2";

impl Checkpoint {
    pub fn to_text(&self) -> String {
        let mut text = format!("{VERSION}\n{}\n{}\t{}\t{}\n", self.scope, self.cache.0, self.cache.1, u8::from(self.all_readable));
        for c in &self.cursors {
            text += &format!("{}\t{}\t{}\n", c.drive, c.journal, c.next);
        }
        text
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != VERSION {
            return None;
        }
        let scope = lines.next()?.to_string();
        let mut built = lines.next()?.split('\t');
        let cache = (built.next()?.parse().ok()?, built.next()?.parse().ok()?);
        let all_readable = built.next()? == "1";
        let cursors = lines
            .map(|line| {
                let mut f = line.split('\t');
                Some(Cursor { drive: f.next()?.to_string(), journal: f.next()?.parse().ok()?, next: f.next()?.parse().ok()? })
            })
            .collect::<Option<Vec<_>>>()?;
        (!cursors.is_empty()).then_some(Self { scope, cache, all_readable, cursors })
    }
}

/// 저널이 그 사이를 아직 갖고 있는지. 저널을 새로 만들었거나 옛 기록이 밀려났으면 false.
pub fn covers(cursor: &Cursor, journal: u64, first: i64, next: i64) -> bool {
    cursor.journal == journal && cursor.next >= first && cursor.next <= next
}

/// 바뀐 폴더들의 지금 경로와 새 위치.
pub struct Changes {
    pub listings: HashSet<PathBuf>,
    pub moved: HashSet<PathBuf>,
    pub cursors: Vec<Cursor>,
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{GetFinalPathNameByHandleW, OpenFileById, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_DESCRIPTOR, FILE_ID_TYPE, FILE_NAME_NORMALIZED, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE};
    use windows::Win32::System::IO::DeviceIoControl;

    const QUERY_JOURNAL: u32 = 0x0009_00f4;
    const READ_UNPRIVILEGED: u32 = 0x0009_03ab;
    const READ_ATTRIBUTES: u32 = 0x80;

    /// 드라이브의 최상위 폴더. 일반 권한으로 열 수 있고 저널을 물어볼 수 있다.
    pub fn open(drive: &str) -> Option<std::fs::File> {
        std::fs::OpenOptions::new()
            .access_mode(READ_ATTRIBUTES)
            .share_mode(7)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(drive)
            .ok()
    }

    fn control(volume: &std::fs::File, code: u32, input: &[u8], output: &mut [u8]) -> Option<usize> {
        let mut read = 0u32;
        // SAFETY: 두 버퍼는 호출 동안 살아 있고 길이를 그대로 넘긴다.
        unsafe {
            DeviceIoControl(
                HANDLE(volume.as_raw_handle()),
                code,
                (!input.is_empty()).then(|| input.as_ptr().cast()),
                input.len() as u32,
                Some(output.as_mut_ptr().cast()),
                output.len() as u32,
                Some(&mut read),
                None,
            )
            .ok()?;
        }
        Some(read as usize)
    }

    /// (저널 번호, 남아 있는 첫 위치, 다음 위치).
    pub fn journal(volume: &std::fs::File) -> Option<(u64, i64, i64)> {
        let mut out = [0u8; 80];
        (control(volume, QUERY_JOURNAL, &[], &mut out)? >= 24).then(|| (number(&out, 0, 8), number(&out, 8, 8) as i64, number(&out, 16, 8) as i64))
    }

    /// `from`부터 끝까지 읽는다. (기록, 다음에 읽을 위치)
    pub fn read(volume: &std::fs::File, journal: u64, from: i64) -> Option<(Vec<Record>, i64)> {
        let mut records = Vec::new();
        let mut at = from;
        let mut out = vec![0u8; 64 * 1024];
        loop {
            // READ_USN_JOURNAL_DATA_V0: 시작, 이유, 닫힐 때만, 제한 시간, 기다릴 바이트, 저널 번호.
            let mut input = Vec::with_capacity(40);
            input.extend_from_slice(&at.to_le_bytes());
            input.extend_from_slice(&NAME_CHANGES.to_le_bytes());
            input.extend_from_slice(&0u32.to_le_bytes());
            input.extend_from_slice(&0u64.to_le_bytes());
            input.extend_from_slice(&0u64.to_le_bytes());
            input.extend_from_slice(&journal.to_le_bytes());
            let length = control(volume, READ_UNPRIVILEGED, &input, &mut out)?;
            let (next, mut more) = parse(&out[..length])?;
            records.append(&mut more);
            if records.len() > 2_000_000 {
                return None;
            }
            if next <= at {
                return Some((records, at));
            }
            at = next;
        }
    }

    /// 파일 번호가 가리키는 지금 경로. 지워졌거나 열 권한이 없으면 None.
    pub fn path_of(volume: &std::fs::File, file: u64) -> Option<PathBuf> {
        let mut id = FILE_ID_DESCRIPTOR { dwSize: std::mem::size_of::<FILE_ID_DESCRIPTOR>() as u32, Type: FILE_ID_TYPE(0), ..Default::default() };
        id.Anonymous.FileId = file as i64;
        // SAFETY: 받은 핸들은 바로 OwnedHandle이 닫는다. 버퍼 길이는 슬라이스가 알려 준다.
        unsafe {
            let raw = OpenFileById(HANDLE(volume.as_raw_handle()), &id, READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, FILE_FLAG_BACKUP_SEMANTICS).ok()?;
            let handle = OwnedHandle::from_raw_handle(raw.0);
            let mut text = vec![0u16; 32 * 1024];
            let length = GetFinalPathNameByHandleW(HANDLE(handle.as_raw_handle()), &mut text, FILE_NAME_NORMALIZED) as usize;
            if length == 0 || length >= text.len() {
                return None;
            }
            let full = String::from_utf16(&text[..length]).ok()?;
            Some(PathBuf::from(full.strip_prefix(r"\\?\").unwrap_or(&full)))
        }
    }
}

/// 지금 위치들. 전체를 읽기 **전에** 잡아 두어야 읽는 동안의 변화가 빠지지 않는다.
/// 저널이 없는 드라이브가 하나라도 있으면 None.
#[cfg(windows)]
pub fn cursors(drives: &[String]) -> Option<Vec<Cursor>> {
    drives
        .iter()
        .map(|drive| {
            let (journal, _, next) = win::journal(&win::open(drive)?)?;
            Some(Cursor { drive: drive.clone(), journal, next })
        })
        .collect()
}

/// `from` 뒤로 바뀐 폴더. 이어 읽을 수 없으면 None (처음부터 읽어야 한다).
#[cfg(windows)]
pub fn changes(from: &[Cursor]) -> Option<Changes> {
    let mut out = Changes { listings: HashSet::new(), moved: HashSet::new(), cursors: Vec::new() };
    for cursor in from {
        let volume = win::open(&cursor.drive)?;
        let (journal, first, next) = win::journal(&volume)?;
        if !covers(cursor, journal, first, next) {
            return None;
        }
        let (records, next) = win::read(&volume, journal, cursor.next)?;
        let touched = touched(&records);
        if touched.listings.len() > MAX_FOLDERS {
            return None;
        }
        out.listings.extend(touched.listings.iter().filter_map(|&f| win::path_of(&volume, f)));
        out.moved.extend(touched.moved.iter().filter_map(|&f| win::path_of(&volume, f)));
        out.cursors.push(Cursor { drive: cursor.drive.clone(), journal, next });
    }
    Some(out)
}

#[cfg(not(windows))]
pub fn cursors(_: &[String]) -> Option<Vec<Cursor>> {
    None
}

#[cfg(not(windows))]
pub fn changes(_: &[Cursor]) -> Option<Changes> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(file: u64, parent: u64, reason: u32, attributes: u32) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[0..4].copy_from_slice(&64u32.to_le_bytes());
        r[4..6].copy_from_slice(&2u16.to_le_bytes());
        r[8..16].copy_from_slice(&file.to_le_bytes());
        r[16..24].copy_from_slice(&parent.to_le_bytes());
        r[40..44].copy_from_slice(&reason.to_le_bytes());
        r[52..56].copy_from_slice(&attributes.to_le_bytes());
        r
    }

    #[test]
    fn records_are_read_and_damage_is_refused() {
        let mut data = 77i64.to_le_bytes().to_vec();
        data.extend(record(10, 5, CREATE, 0x20));
        data.extend(record(11, 6, DELETE, 0x10));
        let (next, records) = parse(&data).unwrap();
        assert_eq!(next, 77);
        assert_eq!(records, [Record { file: 10, parent: 5, reason: CREATE, attributes: 0x20 }, Record { file: 11, parent: 6, reason: DELETE, attributes: 0x10 }]);
        assert!(parse(&data[..data.len() - 1]).is_none(), "잘린 기록");
        data[12] = 3;
        assert!(parse(&data).is_none(), "모르는 판(V3)");
    }

    #[test]
    fn only_name_changes_count_and_moved_folders_are_marked() {
        let r = |file, parent, reason, attributes| Record { file, parent, reason, attributes };
        let got = touched(&[r(1, 100, CREATE, 0x20), r(2, 101, 0x4, 0x20), r(3, 102, RENAME_OLD, 0x10), r(3, 103, RENAME_NEW, 0x10), r(4, 104, RENAME_NEW, 0x20), r(5, 105, CREATE, 0x10)]);
        assert_eq!(got.listings, [100, 102, 103, 104, 105].into_iter().collect());
        assert_eq!(got.moved, [3, 5].into_iter().collect());
    }

    #[test]
    fn a_checkpoint_round_trips_and_nonsense_is_ignored() {
        let c = Checkpoint { scope: "home|C:\\".into(), cache: (12, 34), all_readable: true, cursors: vec![Cursor { drive: "C:\\".into(), journal: 9, next: 100 }] };
        assert_eq!(Checkpoint::parse(&c.to_text()), Some(c));
        assert_eq!(Checkpoint::parse("USN_V2\nx\n1\t2\t0\n"), None, "드라이브가 없다");
        assert_eq!(Checkpoint::parse("other\n"), None);
    }

    #[test]
    fn a_wrapped_or_recreated_journal_is_not_trusted() {
        let c = Cursor { drive: "C:\\".into(), journal: 9, next: 100 };
        assert!(covers(&c, 9, 50, 200));
        assert!(!covers(&c, 8, 50, 200), "새로 만든 저널");
        assert!(!covers(&c, 9, 150, 200), "밀려난 기록");
        assert!(!covers(&c, 9, 0, 90), "뒤로 간 위치");
    }

    #[test]
    #[ignore = "이 PC의 실제 드라이브를 읽는다: 직접 실행"]
    #[cfg(windows)]
    fn a_real_volume_reports_the_folder_of_a_new_and_a_removed_file() {
        let dir = std::env::temp_dir().join(format!("rs_alldir_usn_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let drive = format!("{}\\", dir.components().next().unwrap().as_os_str().to_string_lossy());
        let start = cursors(&[drive]).expect("저널");
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        std::fs::create_dir(dir.join("old")).unwrap();
        std::fs::rename(dir.join("old"), dir.join("new")).unwrap();
        let got = changes(&start).expect("이어 읽기");
        let real = std::fs::canonicalize(&dir).unwrap();
        let real = PathBuf::from(real.to_string_lossy().trim_start_matches(r"\\?\"));
        assert!(got.listings.contains(&real), "{real:?} {:?}", got.listings.len());
        assert!(got.moved.contains(&real.join("new")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
