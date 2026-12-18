//! NTFS의 마스터 파일 테이블($MFT)을 직접 읽는다 (Everything 방식).
//!
//! 볼륨을 여는 데 관리자 권한이 필요하므로 `mft` 모듈의 도우미 프로세스가 쓴다.
//! 여기는 바이트를 해석하기만 한다. 볼륨에는 쓰지 않는다.
// Windows에서만 쓰는 모듈이라 그 밖에서는 안 쓰는 항목이 많다.
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Seek, SeekFrom};

/// 볼륨 최상위 폴더의 레코드 번호.
const ROOT: u64 = 5;
/// 이보다 앞 레코드는 NTFS 자체 파일($MFT, $Bitmap …)이다.
const FIRST_USER: u64 = 24;
const RECORD_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;
/// 1970-01-01을 FILETIME(1601년부터 100ns)으로 적은 값.
const UNIX_EPOCH: u64 = 116_444_736_000_000_000;

#[derive(Default)]
pub struct Node {
    /// (부모 레코드, 이름). 하드 링크면 여러 개다.
    names: Vec<(u64, String)>,
    pub is_dir: bool,
    pub size: u64,
    /// 수정 시간: (유닉스 초, 나노초).
    pub mtime: (u64, u32),
    in_use: bool,
}

pub struct Volume {
    nodes: HashMap<u64, Node>,
    children: HashMap<u64, Vec<(u64, u32)>>,
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

fn le(data: &[u8], at: usize, len: usize) -> Option<u64> {
    let bytes = data.get(at..at.checked_add(len)?)?;
    Some(bytes.iter().rev().fold(0, |v, &b| (v << 8) | u64::from(b)))
}

/// (시작 클러스터, 클러스터 수). 시작이 없으면 빈 구간(sparse).
fn runs(data: &[u8]) -> Vec<(Option<u64>, u64)> {
    let mut out = Vec::new();
    let (mut at, mut lcn) = (0usize, 0i64);
    while let Some(&head) = data.get(at) {
        let (len_bytes, off_bytes) = ((head & 0x0F) as usize, (head >> 4) as usize);
        if head == 0 || len_bytes == 0 || len_bytes > 8 || off_bytes > 8 {
            break;
        }
        let Some(len) = le(data, at + 1, len_bytes) else { break };
        let start = if off_bytes == 0 {
            None
        } else {
            let Some(raw) = le(data, at + 1 + len_bytes, off_bytes) else { break };
            let shift = 64 - 8 * off_bytes as u32;
            lcn = lcn.wrapping_add(((raw << shift) as i64) >> shift);
            u64::try_from(lcn).ok()
        };
        out.push((start, len));
        at += 1 + len_bytes + off_bytes;
    }
    out
}

/// 섹터 끝에 덮어쓴 검사 값을 확인하고 원래 바이트를 되돌린다.
fn fixup(record: &mut [u8]) -> bool {
    let (Some(at), Some(count)) = (le(record, 4, 2), le(record, 6, 2)) else { return false };
    let (at, count) = (at as usize, count as usize);
    if count == 0 || at + count * 2 > record.len() || (count - 1) * 512 > record.len() {
        return false;
    }
    for i in 1..count {
        let end = i * 512 - 2;
        if record[end..end + 2] != record[at..at + 2] {
            return false;
        }
        record.copy_within(at + i * 2..at + i * 2 + 2, end);
    }
    true
}

/// 레코드 하나를 `nodes`에 합친다. 확장 레코드의 내용은 원래(base) 레코드에 붙인다.
/// `mft_runs`에는 $MFT 자신의 뒤쪽 조각이 있으면 더한다.
fn parse_record(number: u64, record: &mut [u8], nodes: &mut HashMap<u64, Node>, mft_runs: &mut VecDeque<(Option<u64>, u64)>) {
    if record.get(..4) != Some(b"FILE") || !fixup(record) {
        return;
    }
    let record = &*record;
    let flags = le(record, 0x16, 2).unwrap_or(0);
    if flags & 1 == 0 {
        return; // 지워진 레코드
    }
    let base = le(record, 0x20, 8).unwrap_or(0) & RECORD_MASK;
    let owner = if base == 0 { number } else { base };
    let node = nodes.entry(owner).or_default();
    if base == 0 {
        node.in_use = true;
        node.is_dir = flags & 2 != 0;
    }
    let mut at = le(record, 0x14, 2).unwrap_or(0) as usize;
    while let (Some(kind), Some(len)) = (le(record, at, 4), le(record, at + 4, 4)) {
        let len = len as usize;
        if kind == 0xFFFF_FFFF || len < 24 {
            break;
        }
        let Some(attr) = at.checked_add(len).and_then(|end| record.get(at..end)) else { break };
        at += len;
        let resident = attr[8] == 0;
        let named = attr[9] != 0;
        let value = || {
            let (size, off) = (le(attr, 0x10, 4)? as usize, le(attr, 0x14, 2)? as usize);
            attr.get(off..off.checked_add(size)?)
        };
        match kind {
            // $STANDARD_INFORMATION
            0x10 if resident => {
                if let Some(time) = value().and_then(|v| le(v, 8, 8)).and_then(|t| t.checked_sub(UNIX_EPOCH)) {
                    node.mtime = (time / 10_000_000, (time % 10_000_000) as u32 * 100);
                }
            }
            // $FILE_NAME. 이름 공간 2는 8.3 짧은 이름이라 뺀다.
            0x30 if resident => {
                let Some(v) = value() else { continue };
                let (Some(parent), Some(count), Some(space)) = (le(v, 0, 8), le(v, 0x40, 1), le(v, 0x41, 1)) else { continue };
                if space == 2 {
                    continue;
                }
                let Some(raw) = v.get(0x42..0x42 + count as usize * 2) else { continue };
                let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                node.names.push((parent & RECORD_MASK, String::from_utf16_lossy(&units)));
            }
            // $DATA (이름 없는 것이 파일 내용)
            0x80 if !named => {
                if resident {
                    node.size = le(attr, 0x10, 4).unwrap_or(0);
                    continue;
                }
                // 크기는 첫 조각(VCN 0)에만 적혀 있다.
                if le(attr, 0x10, 8) == Some(0) {
                    node.size = le(attr, 0x30, 8).unwrap_or(0);
                }
                if owner == 0 {
                    let off = le(attr, 0x20, 2).unwrap_or(0) as usize;
                    mft_runs.extend(runs(attr.get(off..).unwrap_or_default()));
                }
            }
            _ => {}
        }
    }
}

/// 볼륨 전체의 파일 목록을 읽는다. NTFS가 아니면 오류.
pub fn read_volume(volume: &mut (impl Read + Seek)) -> io::Result<Volume> {
    // 볼륨 핸들은 섹터 단위로만 읽을 수 있다.
    let mut boot = vec![0u8; 4096];
    volume.seek(SeekFrom::Start(0))?;
    volume.read_exact(&mut boot)?;
    if boot.get(3..11) != Some(b"NTFS    ") {
        return Err(bad("not NTFS"));
    }
    let sector = le(&boot, 0x0B, 2).unwrap_or(0);
    let spc = boot[0x0D];
    let per_cluster = if spc > 0x80 { 1u64 << (256 - u32::from(spc)).min(20) } else { u64::from(spc) };
    let cluster = sector * per_cluster;
    let size = boot[0x40] as i8;
    let record_size = if size < 0 { 1u64 << u32::from(size.unsigned_abs()).min(20) } else { size as u64 * cluster };
    if cluster == 0 || cluster % 512 != 0 || cluster > 2 << 20 || !(512..=65536).contains(&record_size) {
        return Err(bad("unsupported NTFS layout"));
    }
    let record_size = record_size as usize;
    let chunk_clusters = ((1u64 << 20) / cluster).max(1);

    let mft_start = le(&boot, 0x30, 8).unwrap_or(0).checked_mul(cluster).ok_or_else(|| bad("MFT position"))?;
    let mut first = vec![0u8; record_size.next_multiple_of(cluster as usize)];
    volume.seek(SeekFrom::Start(mft_start))?;
    volume.read_exact(&mut first)?;

    let mut nodes = HashMap::new();
    let mut queue = VecDeque::new();
    parse_record(0, &mut first[..record_size], &mut nodes, &mut queue);
    let total = nodes.get(&0).map_or(0, |n: &Node| n.size) / record_size as u64;
    if queue.is_empty() || total == 0 {
        return Err(bad("$MFT has no data"));
    }
    nodes.clear();

    let mut number = 0u64;
    let mut pending: Vec<u8> = Vec::new();
    let mut buffer = Vec::new();
    while let Some((start, mut length)) = queue.pop_front() {
        let Some(mut lcn) = start else { return Err(bad("$MFT has a hole")) };
        while length > 0 && number < total {
            let take = length.min(chunk_clusters);
            buffer.resize((take * cluster) as usize, 0);
            volume.seek(SeekFrom::Start(lcn * cluster))?;
            volume.read_exact(&mut buffer)?;
            pending.extend_from_slice(&buffer);
            let mut used = 0;
            while pending.len() - used >= record_size && number < total {
                let mut extra = VecDeque::new();
                parse_record(number, &mut pending[used..used + record_size], &mut nodes, &mut extra);
                // 0번 레코드의 조각은 처음에 이미 넣었다. 확장 레코드의 것만 잇는다.
                if number != 0 {
                    queue.extend(extra);
                }
                used += record_size;
                number += 1;
            }
            pending.drain(..used);
            lcn += take;
            length -= take;
        }
    }

    let mut children: HashMap<u64, Vec<(u64, u32)>> = HashMap::new();
    for (&record, node) in &nodes {
        if !node.in_use || record < FIRST_USER {
            continue;
        }
        for (i, (parent, _)) in node.names.iter().enumerate() {
            children.entry(*parent).or_default().push((record, i as u32));
        }
    }
    Ok(Volume { nodes, children })
}

impl Volume {
    fn list(&self, dir: u64) -> impl Iterator<Item = (u64, &str, &Node)> {
        self.children.get(&dir).into_iter().flatten().filter_map(|&(record, i)| {
            let node = self.nodes.get(&record)?;
            Some((record, node.names.get(i as usize)?.1.as_str(), node))
        })
    }

    /// 드라이브 아래 `path` 폴더의 레코드 번호. 대소문자는 구분하지 않는다.
    pub fn find(&self, path: &[String]) -> Option<u64> {
        path.iter().try_fold(ROOT, |dir, want| {
            let want = want.to_lowercase();
            self.list(dir).find(|(_, name, node)| node.is_dir && name.to_lowercase() == want).map(|(r, ..)| r)
        })
    }

    /// `dir` 아래를 깊이 우선으로 돈다. `visit`(경로 조각, 항목)이 true인 폴더만 들어간다.
    /// `visit`이 `None`을 주면 모두 멈춘다.
    pub fn walk(&self, dir: u64, visit: &mut impl FnMut(&[&str], &Node) -> Option<bool>) {
        let mut names: Vec<&str> = Vec::new();
        let mut stack = vec![self.list(dir).collect::<Vec<_>>().into_iter()];
        while let Some(level) = stack.last_mut() {
            let Some((record, name, node)) = level.next() else {
                stack.pop();
                names.pop();
                continue;
            };
            names.push(name);
            let Some(enter) = visit(&names, node) else { return };
            // 깊이를 막아 두면 망가진 볼륨의 고리에도 끝난다.
            if enter && node.is_dir && stack.len() < 64 {
                stack.push(self.list(record).collect::<Vec<_>>().into_iter());
            } else {
                names.pop();
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Cursor;

    const CLUSTER: usize = 4096;
    const RECORD: usize = 1024;
    /// $MFT를 두 조각으로 나눠 둔다: 클러스터 4..10, 12..18.
    const PIECES: [usize; 2] = [4, 12];
    const PIECE_CLUSTERS: usize = 6;
    pub const RECORDS: u64 = (2 * PIECE_CLUSTERS * CLUSTER / RECORD) as u64;

    fn put(out: &mut [u8], at: usize, value: u64, len: usize) {
        out[at..at + len].copy_from_slice(&value.to_le_bytes()[..len]);
    }

    fn resident(kind: u32, value: &[u8]) -> Vec<u8> {
        let len = (24 + value.len()).next_multiple_of(8);
        let mut a = vec![0u8; len];
        put(&mut a, 0, kind.into(), 4);
        put(&mut a, 4, len as u64, 4);
        put(&mut a, 0x10, value.len() as u64, 4);
        put(&mut a, 0x14, 24, 2);
        a[24..24 + value.len()].copy_from_slice(value);
        a
    }

    fn non_resident(size: u64, list: &[u8]) -> Vec<u8> {
        let len = (0x40 + list.len() + 1).next_multiple_of(8);
        let mut a = vec![0u8; len];
        put(&mut a, 0, 0x80, 4);
        put(&mut a, 4, len as u64, 4);
        a[8] = 1;
        put(&mut a, 0x20, 0x40, 2);
        put(&mut a, 0x30, size, 8);
        a[0x40..0x40 + list.len()].copy_from_slice(list);
        a
    }

    fn file_name(parent: u64, name: &str, space: u8) -> Vec<u8> {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut v = vec![0u8; 0x42 + units.len() * 2];
        put(&mut v, 0, parent | (1 << 48), 8);
        v[0x40] = units.len() as u8;
        v[0x41] = space;
        for (i, u) in units.iter().enumerate() {
            put(&mut v, 0x42 + i * 2, (*u).into(), 2);
        }
        resident(0x30, &v)
    }

    fn modified(secs: u64) -> Vec<u8> {
        let mut v = vec![0u8; 48];
        put(&mut v, 8, UNIX_EPOCH + secs * 10_000_000, 8);
        resident(0x10, &v)
    }

    fn record(flags: u64, base: u64, attrs: &[Vec<u8>]) -> Vec<u8> {
        let mut r = vec![0u8; RECORD];
        r[..4].copy_from_slice(b"FILE");
        put(&mut r, 4, 0x30, 2);
        put(&mut r, 6, 3, 2);
        put(&mut r, 0x14, 0x38, 2);
        put(&mut r, 0x16, flags, 2);
        put(&mut r, 0x20, base, 8);
        let mut at = 0x38;
        for a in attrs {
            r[at..at + a.len()].copy_from_slice(a);
            at += a.len();
        }
        put(&mut r, at, 0xFFFF_FFFF, 4);
        // 검사 값을 섹터 끝에 덮어쓰고 원래 값은 표에 둔다.
        put(&mut r, 0x30, 0xBEEF, 2);
        for i in 1..3 {
            let end = i * 512 - 2;
            r.copy_within(end..end + 2, 0x30 + i * 2);
            put(&mut r, end, 0xBEEF, 2);
        }
        r
    }

    /// 시험에 쓸 파일 하나: (레코드 번호, 부모, 이름, 폴더인지, 크기).
    pub type Spec = (u64, u64, &'static str, bool, u64);

    /// 주어진 파일들이 든 NTFS 볼륨 이미지. `extra`는 레코드를 직접 넣는다.
    pub fn image(files: &[Spec], extra: Vec<(u64, Vec<u8>)>) -> Cursor<Vec<u8>> {
        let mut disk = vec![0u8; 20 * CLUSTER];
        disk[3..11].copy_from_slice(b"NTFS    ");
        put(&mut disk, 0x0B, 512, 2);
        disk[0x0D] = 8;
        put(&mut disk, 0x30, PIECES[0] as u64, 8);
        disk[0x40] = (-10i8) as u8;
        // 6클러스터씩: (길이 1바이트, 위치 1바이트), 두 번째 위치는 앞에서의 차이.
        let list = [0x11, 6, PIECES[0] as u8, 0x11, 6, (PIECES[1] - PIECES[0]) as u8];
        let mft = record(1, 0, &[non_resident(RECORDS * RECORD as u64, &list)]);
        let mut records = vec![(0u64, mft), (ROOT, record(3, 0, &[file_name(ROOT, ".", 3)]))];
        for &(number, parent, name, is_dir, size) in files {
            let mut attrs = vec![modified(1_700_000_000), file_name(parent, name, 1)];
            if !is_dir {
                attrs.push(non_resident(size, &[]));
            }
            records.push((number, record(if is_dir { 3 } else { 1 }, 0, &attrs)));
        }
        records.extend(extra);
        let per_piece = (PIECE_CLUSTERS * CLUSTER / RECORD) as u64;
        for (number, bytes) in records {
            let start = PIECES[(number / per_piece) as usize] * CLUSTER;
            let at = start + (number % per_piece) as usize * RECORD;
            disk[at..at + RECORD].copy_from_slice(&bytes);
        }
        Cursor::new(disk)
    }

    fn everything(v: &Volume) -> Vec<(String, u64)> {
        let mut out = Vec::new();
        v.walk(ROOT, &mut |path, node| {
            out.push((path.join("\\"), node.size));
            Some(true)
        });
        out.sort();
        out
    }

    #[test]
    fn files_come_back_with_paths_sizes_and_times_across_mft_pieces() {
        // 30번은 첫 조각, 40번은 둘째 조각에 있다.
        let mut disk = image(&[(30, ROOT, "Users", true, 0), (40, 30, "사진.jpg", false, 1234)], vec![]);
        let v = read_volume(&mut disk).unwrap();
        assert_eq!(everything(&v), vec![("Users".into(), 0), ("Users\\사진.jpg".into(), 1234)]);
        let dir = v.find(&["users".into()]).unwrap();
        v.walk(dir, &mut |_, node| {
            assert_eq!(node.mtime, (1_700_000_000, 0));
            Some(true)
        });
        assert_eq!(v.find(&["없음".into()]), None);
    }

    #[test]
    fn deleted_system_and_short_names_are_left_out_and_links_show_twice() {
        let extra = vec![
            // 지워진 파일
            (26, record(0, 0, &[file_name(ROOT, "gone", 1)])),
            // 긴 이름과 8.3 이름, 그리고 다른 폴더의 하드 링크
            (27, record(1, 0, &[file_name(ROOT, "long name.txt", 1), file_name(ROOT, "LONGNA~1.TXT", 2), file_name(25, "link.txt", 1), resident(0x80, b"abc")])),
        ];
        let v = read_volume(&mut image(&[(25, ROOT, "d", true, 0), (11, ROOT, "$Extend", true, 0)], extra)).unwrap();
        assert_eq!(everything(&v), vec![("d".into(), 0), ("d\\link.txt".into(), 3), ("long name.txt".into(), 3)]);
    }

    #[test]
    fn a_name_or_size_kept_in_an_extension_record_is_joined() {
        let extra = vec![(28, record(1, 0, &[modified(1)])), (45, record(1, 28, &[file_name(ROOT, "big.bin", 1), non_resident(5_000_000_000, &[])]))];
        let v = read_volume(&mut image(&[], extra)).unwrap();
        assert_eq!(everything(&v), vec![("big.bin".into(), 5_000_000_000)]);
    }

    #[test]
    fn a_torn_record_or_another_filesystem_is_not_believed() {
        let mut torn = record(1, 0, &[file_name(ROOT, "torn", 1)]);
        torn[510] = 0;
        let v = read_volume(&mut image(&[], vec![(29, torn)])).unwrap();
        assert!(everything(&v).is_empty());
        assert!(read_volume(&mut Cursor::new(vec![0u8; 8192])).is_err());
    }

    #[test]
    fn run_lists_go_backwards_and_skip_holes() {
        assert_eq!(runs(&[0x11, 2, 100, 0x11, 3, 0xF0, 0x01, 4, 0x00]), vec![(Some(100), 2), (Some(84), 3), (None, 4)]);
    }
}
