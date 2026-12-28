//! 병렬처리 옵션: 압축 풀기·문서 내용 검색처럼 항목이 여럿인 일을
//! 여러 코어에 나눠 돌린다. 기본은 꺼짐이고, 설정에서 켰을 때만 쓴다.
//!
//! 새 라이브러리 없이 표준 스레드만 쓴다. 일꾼 수는 코어 수까지,
//! 최대 8개로 묶는다. 그보다 많으면 디스크를 두고 다투거나 메모리를
//! 더 먹어 오히려 느려지기 쉽다. 결과 순서는 입력 순서 그대로다.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// 쓸 일꾼 수. 옵션이 꺼졌거나 코어가 하나면 1(지금까지와 같은 순차 처리).
pub fn workers() -> usize {
    if !enabled() {
        return 1;
    }
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 8)
}

/// 항목마다 `work`를 돌리고 결과를 입력 순서대로 돌려준다.
/// 일꾼이 하나거나 항목이 적으면 스레드를 만들지 않고 차례로 돌린다.
pub fn map_ordered<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    map_ordered_limit(items, workers(), work)
}

/// 설정 병렬 옵션과 무관하게, 호출한 쪽이 정한 상한 안에서만 나눠 돌린다.
/// 중복·그림 검사처럼 기다림이 긴 일에 쓴다.
pub fn map_ordered_limit<T: Sync, R: Send>(
    items: &[T],
    max_workers: usize,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let workers = max_workers.clamp(1, 8).min(items.len());
    if workers <= 1 || items.len() < 4 {
        return items.iter().map(&work).collect();
    }
    let next = AtomicUsize::new(0);
    let slots: Mutex<Vec<Option<R>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(at) else { break };
                let done = work(item);
                slots.lock().unwrap()[at] = Some(done);
            });
        }
    });
    slots.into_inner().unwrap().into_iter().map(|slot| slot.expect("모든 항목이 처리됐다")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_is_kept_and_off_means_one_worker() {
        set_enabled(false);
        assert_eq!(workers(), 1);
        let items: Vec<u32> = (0..50).collect();
        assert_eq!(map_ordered(&items, |n| n * 2), items.iter().map(|n| n * 2).collect::<Vec<_>>());
        set_enabled(true);
        // 코어가 여럿인 기계에서만 2개 이상이다. 순서 보장은 어느 쪽이든 같다.
        let out = map_ordered(&items, |n| {
            std::thread::sleep(std::time::Duration::from_micros(u64::from(50 - n) * 20));
            n * 3
        });
        assert_eq!(out, items.iter().map(|n| n * 3).collect::<Vec<_>>());
        set_enabled(false);
    }

    /// 병렬처리 체감 측정 (수동 실행): `cargo +nightly test --release bench_parallel -- --ignored --nocapture`
    /// 압축 풀기(zip 24개 항목)·문서 내용 검색(txt 300개)·썸네일(사진 24장)을
    /// 순차와 병렬로 각각 두 번 돌려 빠른 쪽을 적는다. 썸네일은 앱에서 이미
    /// 항목마다 백그라운드 풀에 맡기므로, 병렬 쪽이 지금 앱 동작에 가깝다.
    #[test]
    #[ignore]
    fn bench_parallel() {
        use std::io::Write;
        use std::time::Instant;
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("rsalldir-bench-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 반쯤 압축되는 자료: 무늬 + 의사난수.
        let mut seed = 0x1234_5678u64;
        let mut rnd = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let zip_path = dir.join("bench.zip");
        {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for i in 0..24 {
                zip.start_file(format!("f{i:02}.bin"), opts).unwrap();
                let mut data = vec![0u8; 4 * 1024 * 1024];
                for (at, b) in data.iter_mut().enumerate() {
                    *b = if at % 3 == 0 { (rnd() >> 32) as u8 } else { (at / 1024) as u8 };
                }
                zip.write_all(&data).unwrap();
            }
            zip.finish().unwrap();
        }
        let mut docs = Vec::new();
        for i in 0..300 {
            let path = dir.join(format!("doc{i:03}.txt"));
            let mut text = "회의 자료 예산안 검토 ".repeat(12_000);
            if i % 10 == 0 { text.push_str("찾는낱말"); }
            std::fs::write(&path, text).unwrap();
            docs.push(path);
        }
        let mut photos = Vec::new();
        for i in 0..24 {
            let path = dir.join(format!("photo{i:02}.jpg"));
            let img = image::RgbImage::from_fn(2400, 1800, |x, y| {
                let n = ((x * 31 + y * 17 + i * 101) % 251) as u8;
                image::Rgb([n, (x % 256) as u8, (y % 256) as u8])
            });
            img.save(&path).unwrap();
            photos.push(path);
        }
        let time = |label: &str, run: &mut dyn FnMut() -> usize| {
            let mut best = std::time::Duration::MAX;
            let mut count = 0;
            for _ in 0..2 {
                let at = Instant::now();
                count = run();
                best = best.min(at.elapsed());
            }
            println!("{label}: {:?} (결과 {count})", best);
            best
        };
        for (label, on) in [("순차", false), ("병렬", true)] {
            set_enabled(on);
            println!("== {label} (일꾼 {}개) ==", workers());
            let mut n = 0;
            time("압축 풀기", &mut || {
                n += 1;
                let dest = dir.join(format!("out-{label}-{n}"));
                std::fs::create_dir_all(&dest).unwrap();
                let made = crate::archive::extract_to_pw(&zip_path, "", &dest, None).unwrap();
                std::fs::read_dir(made).unwrap().count()
            });
            let docs2 = docs.clone();
            time("문서 내용 검색", &mut move || crate::search::search_contents_in(docs2.clone(), "찾는낱말", 300).len());
            let mut px = if on { 97 } else { 96 };
            let photos2 = photos.clone();
            time("썸네일 24장", &mut move || {
                px += 2;
                let keys: Vec<_> = photos2.iter().map(|p| crate::thumbs::ThumbKey::new(p, 1, 1, px)).collect();
                map_ordered(&keys, |k| crate::thumbs::decode_thumb(k)).len()
            });
        }
        set_enabled(false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
