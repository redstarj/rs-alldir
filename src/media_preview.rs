//! 영상·음성 미리보기. 전문 플레이어가 아니라 파일 탐색 중 대상을 찾는 용도다.
//!
//! Windows 내장 Media Foundation의 frame-server 모드만 쓴다. 엔진이 음성과
//! 동기화를 맡고, 이 모듈은 최대 640x360 프레임 하나만 UI에 넘긴다.
//! 별도 재생 창, 코덱 팩, FFmpeg/libVLC는 쓰지 않는다.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub const VIDEO_EXTS: &[&str] = &["mp4", "m4v", "mov", "wmv", "avi", "mkv", "webm"];
pub const AUDIO_EXTS: &[&str] = &["mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "wma"];
const MAX_FRAME_W: u32 = 640;
const MAX_FRAME_H: u32 = 360;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
}

pub fn kind_of(path: &Path) -> Option<MediaKind> {
    let ext = crate::preview::ext_of(path);
    if VIDEO_EXTS.contains(&ext.as_str()) {
        Some(MediaKind::Video)
    } else if AUDIO_EXTS.contains(&ext.as_str()) {
        Some(MediaKind::Audio)
    } else {
        None
    }
}

#[derive(Clone, Debug, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Snapshot {
    pub position: f64,
    pub duration: f64,
    pub playing: bool,
    pub ended: bool,
    pub has_video: bool,
    pub video_width: u32,
    pub video_height: u32,
    pub error: Option<MediaError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum MediaError {
    Unsupported,
    Failed(String),
}

pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// GPUI RenderImage가 기대하는 BGRA 바이트.
    pub bgra: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug)]
enum Command {
    Toggle,
    Pause,
    Seek(f64),
    SeekBy(f64),
    Volume(f32),
    Muted(bool),
    Stop,
}

#[derive(Default)]
struct Shared {
    snapshot: Mutex<Snapshot>,
    // 최신 프레임 하나만 둔다. UI가 늦으면 옛 프레임은 버려져 메모리가 쌓이지 않는다.
    frame: Mutex<Option<Frame>>,
}

/// 재생 중인 세션은 앱 전체에서 하나만 둔다. 메인·검색 오버레이·검색 창이
/// 각자 세션을 가져도, 한쪽이 재생을 시작하면 다른 쪽은 일시정지한다.
#[derive(Default)]
struct PlaybackArbiter {
    active: Option<(u64, Sender<Command>)>,
}

impl PlaybackArbiter {
    /// `id`가 재생을 맡는다. 멈춰야 할 이전 세션의 명령 통로를 돌려준다.
    fn claim(&mut self, id: u64, tx: Sender<Command>) -> Option<Sender<Command>> {
        match self.active.replace((id, tx)) {
            Some((old_id, old_tx)) if old_id != id => Some(old_tx),
            _ => None,
        }
    }

    fn release(&mut self, id: u64) {
        if self.active.as_ref().is_some_and(|(active, _)| *active == id) {
            self.active = None;
        }
    }
}

fn arbiter() -> &'static Mutex<PlaybackArbiter> {
    static ARBITER: OnceLock<Mutex<PlaybackArbiter>> = OnceLock::new();
    ARBITER.get_or_init(|| Mutex::new(PlaybackArbiter::default()))
}

fn claim_playback(id: u64, tx: &Sender<Command>) {
    let previous = arbiter().lock().ok().and_then(|mut a| a.claim(id, tx.clone()));
    if let Some(previous) = previous {
        let _ = previous.send(Command::Pause);
    }
}

pub struct MediaSession {
    id: u64,
    pub kind: MediaKind,
    subtitles: Arc<Mutex<Vec<Cue>>>,
    pub frame: Option<Arc<gpui::RenderImage>>,
    pub frame_width: u32,
    pub frame_height: u32,
    tx: Sender<Command>,
    shared: Arc<Shared>,
}

impl MediaSession {
    pub fn start(path: PathBuf, kind: MediaKind, autoplay: bool, volume: f32, muted: bool) -> Self {
        let subtitles = Arc::new(Mutex::new(Vec::new()));
        let subtitle_slot = subtitles.clone();
        let subtitle_path = path.clone();
        std::thread::spawn(move || {
            let cues = load_sidecar_subtitles(&subtitle_path);
            if let Ok(mut slot) = subtitle_slot.lock() {
                *slot = cues;
            }
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let shared = Arc::new(Shared::default());
        let worker_shared = shared.clone();
        let worker_path = path.clone();
        std::thread::spawn(move || run_worker(worker_path, autoplay, volume, muted, rx, worker_shared));
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        if autoplay {
            claim_playback(id, &tx);
        }
        Self {
            id,
            kind,
            subtitles,
            frame: None,
            frame_width: 0,
            frame_height: 0,
            tx,
            shared,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.shared.snapshot.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// 새 프레임이 있으면 RenderImage로 바꾸고 이전 이미지를 돌려준다.
    /// 호출자는 이전 이미지를 `cx.drop_image`으로 명시적으로 버려야 한다.
    pub fn take_frame(&mut self) -> Option<Arc<gpui::RenderImage>> {
        let frame = self.shared.frame.lock().ok()?.take()?;
        let buffer = image::RgbaImage::from_raw(frame.width, frame.height, frame.bgra)?;
        let image = Arc::new(gpui::RenderImage::new(vec![image::Frame::new(buffer)]));
        self.frame_width = frame.width;
        self.frame_height = frame.height;
        self.frame.replace(image)
    }

    pub fn toggle(&self) {
        if !self.snapshot().playing {
            claim_playback(self.id, &self.tx);
        }
        let _ = self.tx.send(Command::Toggle);
    }


    pub fn seek(&self, seconds: f64) {
        let _ = self.tx.send(Command::Seek(seconds));
    }

    pub fn seek_by(&self, seconds: f64) {
        let _ = self.tx.send(Command::SeekBy(seconds));
    }

    pub fn set_volume(&self, volume: f32) {
        let _ = self.tx.send(Command::Volume(volume.clamp(0.0, 1.0)));
    }

    pub fn set_muted(&self, muted: bool) {
        let _ = self.tx.send(Command::Muted(muted));
    }

    pub fn subtitle_at(&self, seconds: f64) -> Option<String> {
        let cues = self.subtitles.lock().ok()?;
        cue_at(&cues, seconds).map(str::to_string)
    }

    pub fn has_subtitles(&self) -> bool {
        self.subtitles.lock().map(|cues| !cues.is_empty()).unwrap_or(false)
    }
}

impl Drop for MediaSession {
    fn drop(&mut self) {
        if let Ok(mut a) = arbiter().lock() {
            a.release(self.id);
        }
        let _ = self.tx.send(Command::Stop);
    }
}

/// 영상 섬네일 한 장과 재생시간. 재생 세션을 맡지 않고 음소거로 한 장만
/// 가져오므로 메인 미리보기 소리를 멈추지 않는다. 실패하면 None.
pub fn capture_thumbnail(path: &Path, out: &Path, max_px: u32) -> Option<f64> {
    #[cfg(windows)]
    {
        win::capture(path.to_path_buf(), out.to_path_buf(), max_px).ok()
    }
    #[cfg(not(windows))]
    {
        let _ = (path, out, max_px);
        None
    }
}

pub fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "--:--".into();
    }
    let total = seconds.round() as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

pub fn frame_size(native_w: u32, native_h: u32) -> (u32, u32) {
    if native_w == 0 || native_h == 0 {
        return (MAX_FRAME_W, MAX_FRAME_H);
    }
    let scale = (MAX_FRAME_W as f64 / native_w as f64)
        .min(MAX_FRAME_H as f64 / native_h as f64)
        .min(1.0);
    let even = |v: f64| ((v.round() as u32).max(2) / 2) * 2;
    (
        even(native_w as f64 * scale).min(MAX_FRAME_W),
        even(native_h as f64 * scale).min(MAX_FRAME_H),
    )
}

fn cue_at(cues: &[Cue], seconds: f64) -> Option<&str> {
    let at = cues.partition_point(|cue| cue.start <= seconds);
    let cue = cues.get(at.checked_sub(1)?)?;
    (seconds <= cue.end).then_some(cue.text.as_str())
}

fn load_sidecar_subtitles(media_path: &Path) -> Vec<Cue> {
    let Some(path) = sidecar_subtitle_path(media_path) else {
        return Vec::new();
    };
    // 자막은 미리보기 보조용이라 큰 파일은 읽지 않는다.
    let Ok(bytes) = std::fs::read(&path) else {
        return Vec::new();
    };
    if bytes.len() > 4 * 1024 * 1024 {
        return Vec::new();
    }
    parse_subtitles(&decode_subtitle_bytes(&bytes))
}

fn sidecar_subtitle_path(media_path: &Path) -> Option<PathBuf> {
    let stem = media_path.file_stem()?.to_string_lossy().into_owned();
    let dir = media_path.parent()?;
    let mut candidates = Vec::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let ext = crate::preview::ext_of(&path);
        if !matches!(ext.as_str(), "srt" | "vtt") {
            continue;
        }
        let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
            continue;
        };
        let rank = if name.eq_ignore_ascii_case(&stem) {
            0
        } else if name
            .strip_prefix(&stem)
            .is_some_and(|rest| rest.eq_ignore_ascii_case(".ko") || rest.eq_ignore_ascii_case(".kor"))
        {
            1
        } else if name
            .strip_prefix(&stem)
            .is_some_and(|rest| rest.eq_ignore_ascii_case(".en") || rest.eq_ignore_ascii_case(".eng"))
        {
            2
        } else {
            continue;
        };
        candidates.push((rank, path));
    }
    candidates.sort_by_key(|(rank, _)| *rank);
    candidates.into_iter().next().map(|(_, path)| path)
}

fn decode_subtitle_bytes(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(bytes).0.into_owned(),
    }
}

pub fn parse_subtitles(text: &str) -> Vec<Cue> {
    let mut cues = Vec::new();
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    for block in normalized.split("\n\n") {
        let mut lines = block.lines().map(str::trim).filter(|line| !line.is_empty());
        let Some(first) = lines.next() else { continue };
        let timing = if first.contains("-->") {
            first
        } else {
            match lines.next() {
                Some(line) if line.contains("-->") => line,
                _ => continue,
            }
        };
        let Some((start, end)) = timing.split_once("-->") else {
            continue;
        };
        let Some(start) = parse_timestamp(start) else { continue };
        let Some(end) = parse_timestamp(end.split_whitespace().next().unwrap_or_default()) else {
            continue;
        };
        let text = lines
            .map(strip_subtitle_tags)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if !text.is_empty() && end >= start {
            cues.push(Cue { start, end, text });
        }
    }
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    cues
}

fn parse_timestamp(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    let mut parts = text.rsplit(':');
    let seconds: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next().unwrap_or("0").parse().ok()?;
    let hours: f64 = parts.next().unwrap_or("0").parse().ok()?;
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

fn strip_subtitle_tags(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_tag = false;
    for ch in line.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

fn set_error(shared: &Shared, error: MediaError) {
    if let Ok(mut snapshot) = shared.snapshot.lock() {
        snapshot.playing = false;
        snapshot.error = Some(error);
    }
}

#[cfg(not(windows))]
fn run_worker(
    _path: PathBuf,
    _autoplay: bool,
    _volume: f32,
    _muted: bool,
    rx: Receiver<Command>,
    shared: Arc<Shared>,
) {
    set_error(&shared, MediaError::Unsupported);
    while let Ok(command) = rx.recv() {
        if matches!(command, Command::Stop) {
            break;
        }
    }
}

#[cfg(windows)]
fn run_worker(
    path: PathBuf,
    autoplay: bool,
    volume: f32,
    muted: bool,
    rx: Receiver<Command>,
    shared: Arc<Shared>,
) {
    if let Err(error) = win::run(path, autoplay, volume, muted, rx, &shared) {
        set_error(&shared, error);
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::time::Duration;
    use windows::core::{BSTR, Interface};
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
        D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_MAP_READ,
        D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
        D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Media::MediaFoundation::{
        CLSID_MFMediaEngineClassFactory, IMFMediaEngine, IMFMediaEngineClassFactory,
        IMFMediaEngineNotify, IMFMediaEngineNotify_Impl, MFARGB, MFCreateAttributes,
        MFCreateDXGIDeviceManager, MFStartup, MFVideoNormalizedRect, MF_MEDIA_ENGINE_CALLBACK,
        MF_MEDIA_ENGINE_DXGI_MANAGER, MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED,
        MF_MEDIA_ENGINE_EVENT_ENDED, MF_MEDIA_ENGINE_EVENT_ERROR,
        MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, MF_VERSION,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    };

    #[windows_core::implement(IMFMediaEngineNotify)]
    struct Notify {
        event: Arc<AtomicI32>,
    }

    impl IMFMediaEngineNotify_Impl for Notify_Impl {
        fn EventNotify(&self, event: u32, _param1: usize, _param2: u32) -> windows::core::Result<()> {
            self.event.store(event as i32, Ordering::SeqCst);
            Ok(())
        }
    }

    struct Engine {
        engine: IMFMediaEngine,
        context: ID3D11DeviceContext,
        device: ID3D11Device,
        // 아래 객체들은 엔진보다 오래 살아야 한다.
        _manager: windows::Win32::Media::MediaFoundation::IMFDXGIDeviceManager,
        _notify: IMFMediaEngineNotify,
        event: Arc<AtomicI32>,
        texture: Option<(u32, u32, ID3D11Texture2D, ID3D11Texture2D)>,
    }

    pub fn run(
        path: PathBuf,
        autoplay: bool,
        volume: f32,
        muted: bool,
        rx: Receiver<Command>,
        shared: &Shared,
    ) -> Result<(), MediaError> {
        // SAFETY: 이 전용 스레드에서만 COM/Media Foundation 객체를 만들고 쓴다.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let result = run_here(path, autoplay, volume, muted, rx, shared);
        if com.is_ok() {
            // SAFETY: 위 CoInitializeEx와 짝이다. 객체는 run_here 안에서 모두 떨어졌다.
            unsafe { CoUninitialize() };
        }
        result
    }

    pub fn capture(path: PathBuf, out: PathBuf, max_px: u32) -> Result<f64, MediaError> {
        // SAFETY: 이 전용 스레드에서만 COM/Media Foundation 객체를 만들고 쓴다.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let result = capture_here(path, out, max_px);
        if com.is_ok() {
            // SAFETY: 위 CoInitializeEx와 짝이다.
            unsafe { CoUninitialize() };
        }
        result
    }

    fn capture_here(path: PathBuf, out: PathBuf, max_px: u32) -> Result<f64, MediaError> {
        let shared = Shared::default();
        let mut player = Engine::new(&path, 0.0, true)?;
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        let mut seeked = false;
        let mut duration = 0.0;
        let result = loop {
            if std::time::Instant::now() >= deadline {
                break Err(MediaError::Failed("thumbnail timeout".into()));
            }
            if let Err(error) = player.poll(&shared) {
                break Err(error);
            }
            let snapshot = shared.snapshot.lock().map(|s| s.clone()).unwrap_or_default();
            if snapshot.duration > 0.0 {
                duration = snapshot.duration;
            }
            if !seeked && duration > 0.0 {
                if let Ok(mut slot) = shared.frame.lock() {
                    *slot = None;
                }
                let target = (duration * 0.1).min(1.0);
                // SAFETY: 음소거 캡처 전용 엔진이다. 재생 중재자를 건드리지 않는다.
                unsafe {
                    let _ = player.engine.SetCurrentTime(target);
                    let _ = player.engine.Play();
                }
                seeked = true;
            }
            let frame = shared.frame.lock().ok().and_then(|mut slot| slot.take());
            if seeked {
                if let Some(frame) = frame {
                    break save_frame(frame, &out, max_px).map(|()| duration);
                }
            }
            std::thread::sleep(Duration::from_millis(16));
        };
        // SAFETY: 캡처가 끝나면 엔진을 명시적으로 멈춘다.
        unsafe {
            let _ = player.engine.Pause();
            let _ = player.engine.Shutdown();
        }
        result
    }

    fn save_frame(frame: Frame, out: &Path, max_px: u32) -> Result<(), MediaError> {
        let mut rgba = frame.bgra;
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        let image = image::RgbaImage::from_raw(frame.width, frame.height, rgba)
            .ok_or_else(|| MediaError::Failed("thumbnail frame".into()))?;
        let thumb = image::DynamicImage::ImageRgba8(image).thumbnail(max_px.max(16), max_px.max(16));
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| MediaError::Failed(e.to_string()))?;
        }
        thumb.save(out).map_err(|e| MediaError::Failed(e.to_string()))
    }

    fn run_here(
        path: PathBuf,
        autoplay: bool,
        volume: f32,
        muted: bool,
        rx: Receiver<Command>,
        shared: &Shared,
    ) -> Result<(), MediaError> {
        let mut player = Engine::new(&path, volume, muted)?;
        if autoplay {
            // SAFETY: 엔진은 이 스레드가 소유한다.
            unsafe { player.engine.Play() }.map_err(failed)?;
        }

        loop {
            match rx.recv_timeout(Duration::from_millis(16)) {
                Ok(Command::Stop) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Ok(Command::Toggle) => {
                    // SAFETY: 엔진은 이 스레드가 소유한다.
                    unsafe {
                        if player.engine.IsPaused().as_bool() || player.engine.IsEnded().as_bool() {
                            if player.engine.IsEnded().as_bool() {
                                let _ = player.engine.SetCurrentTime(0.0);
                            }
                            player.engine.Play().map_err(failed)?;
                        } else {
                            player.engine.Pause().map_err(failed)?;
                        }
                    }
                }
                Ok(Command::Pause) => {
                    // SAFETY: 엔진은 이 스레드가 소유한다.
                    unsafe { player.engine.Pause() }.map_err(failed)?;
                }
                Ok(Command::Seek(seconds)) => {
                    // SAFETY: 엔진은 이 스레드가 소유한다.
                    unsafe { player.engine.SetCurrentTime(seconds.max(0.0)) }.map_err(failed)?;
                }
                Ok(Command::SeekBy(delta)) => {
                    // SAFETY: 엔진은 이 스레드가 소유한다.
                    unsafe {
                        let now = player.engine.GetCurrentTime();
                        let duration = player.engine.GetDuration();
                        let target = (now + delta).max(0.0);
                        player
                            .engine
                            .SetCurrentTime(if duration.is_finite() && duration > 0.0 {
                                target.min(duration)
                            } else {
                                target
                            })
                            .map_err(failed)?;
                    }
                }
                Ok(Command::Volume(volume)) => {
                    // SAFETY: 엔진은 이 스레드가 소유한다.
                    unsafe { player.engine.SetVolume(f64::from(volume.clamp(0.0, 1.0))) }
                        .map_err(failed)?;
                }
                Ok(Command::Muted(muted)) => {
                    // SAFETY: 엔진은 이 스레드가 소유한다.
                    unsafe { player.engine.SetMuted(muted) }.map_err(failed)?;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
            player.poll(shared)?;
        }

        // SAFETY: 종료 전에 엔진을 명시적으로 멈춰 소리가 남지 않게 한다.
        unsafe {
            let _ = player.engine.Pause();
            let _ = player.engine.Shutdown();
        }
        Ok(())
    }

    impl Engine {
        fn new(path: &Path, volume: f32, muted: bool) -> Result<Self, MediaError> {
            // SAFETY: 전용 스레드에서 Media Foundation을 시작한다.
            unsafe { MFStartup(MF_VERSION, 0) }.map_err(failed)?;

            let (device, context) = create_device()?;
            // SAFETY: Media Foundation이 다른 스레드에서도 장치를 쓸 수 있게 보호한다.
            if let Ok(multithread) = context.cast::<ID3D11Multithread>() {
                unsafe { let _ = multithread.SetMultithreadProtected(true); };
            }

            let mut token = 0u32;
            let mut manager = None;
            // SAFETY: 출력 자리는 토큰과 인터페이스 포인터 하나씩이다.
            unsafe { MFCreateDXGIDeviceManager(&mut token, &mut manager) }.map_err(failed)?;
            let manager = manager.ok_or_else(|| MediaError::Failed("DXGI device manager".into()))?;
            // SAFETY: 방금 만든 장치와 토큰을 넘긴다.
            unsafe { manager.ResetDevice(&device, token) }.map_err(failed)?;

            let event = Arc::new(AtomicI32::new(0));
            let notify: IMFMediaEngineNotify = Notify { event: event.clone() }.into();
            let mut attrs = None;
            // SAFETY: 출력 자리는 IMFAttributes 포인터 하나다.
            unsafe { MFCreateAttributes(&mut attrs, 3) }.map_err(failed)?;
            let attrs = attrs.ok_or_else(|| MediaError::Failed("Media Foundation attributes".into()))?;
            // SAFETY: 콜백, DXGI 관리자, 출력 형식을 frame-server 모드로 지정한다.
            unsafe {
                attrs
                    .SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)
                    .map_err(failed)?;
                attrs
                    .SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)
                    .map_err(failed)?;
                attrs
                    .SetUINT32(
                        &MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT,
                        DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
                    )
                    .map_err(failed)?;
            }

            // SAFETY: Media Engine 클래스 팩토리를 이 스레드에서 만든다.
            let factory: IMFMediaEngineClassFactory =
                unsafe { CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER) }
                    .map_err(failed)?;
            // SAFETY: 위에서 만든 속성으로 엔진을 만든다.
            let engine = unsafe { factory.CreateInstance(0, &attrs) }.map_err(failed)?;

            let source = source_url(path);
            // SAFETY: BSTR은 호출 동안 살아 있다.
            unsafe {
                engine.SetVolume(f64::from(volume.clamp(0.0, 1.0))).map_err(failed)?;
                engine.SetMuted(muted).map_err(failed)?;
                engine.SetSource(&BSTR::from(source.as_str())).map_err(failed)?;
                engine.Load().map_err(failed)?;
            }

            Ok(Self {
                engine,
                context,
                device,
                _manager: manager,
                _notify: notify,
                event,
                texture: None,
            })
        }

        fn poll(&mut self, shared: &Shared) -> Result<(), MediaError> {
            // SAFETY: 엔진 상태 조회와 프레임 복사는 이 스레드에서만 한다.
            unsafe {
                let event = self.event.swap(0, Ordering::SeqCst);
                if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 {
                    let code = self
                        .engine
                        .GetError()
                        .map(|error| error.GetErrorCode())
                        .unwrap_or(0);
                    return Err(if code == MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED.0 as u16 {
                        MediaError::Unsupported
                    } else {
                        MediaError::Failed(format!("Media Foundation error {code}"))
                    });
                }

                let mut native_w = 0u32;
                let mut native_h = 0u32;
                let _ = self
                    .engine
                    .GetNativeVideoSize(Some(&mut native_w), Some(&mut native_h));
                let has_video = self.engine.HasVideo().as_bool() && native_w > 0 && native_h > 0;

                if has_video && self.engine.OnVideoStreamTick().is_ok() {
                    self.copy_frame(native_w, native_h, shared)?;
                }

                if let Ok(mut snapshot) = shared.snapshot.lock() {
                    snapshot.position = finite_or_zero(self.engine.GetCurrentTime());
                    snapshot.duration = finite_or_zero(self.engine.GetDuration());
                    snapshot.playing = !self.engine.IsPaused().as_bool() && !self.engine.IsEnded().as_bool();
                    snapshot.ended = self.engine.IsEnded().as_bool()
                        || event == MF_MEDIA_ENGINE_EVENT_ENDED.0;
                    snapshot.has_video = has_video;
                    snapshot.video_width = native_w;
                    snapshot.video_height = native_h;
                }
            }
            Ok(())
        }

        fn copy_frame(&mut self, native_w: u32, native_h: u32, shared: &Shared) -> Result<(), MediaError> {
            let (width, height) = frame_size(native_w, native_h);
            if self
                .texture
                .as_ref()
                .is_none_or(|(w, h, _, _)| *w != width || *h != height)
            {
                self.texture = Some((
                    width,
                    height,
                    create_texture(&self.device, width, height, false)?,
                    create_texture(&self.device, width, height, true)?,
                ));
            }
            let (_, _, target, staging) = self.texture.as_ref().unwrap();
            let src = MFVideoNormalizedRect { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
            let dst = RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 };
            let border = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
            // SAFETY: 대상 텍스처와 사각형은 호출 동안 살아 있고 크기가 맞는다.
            unsafe {
                self.engine
                    .TransferVideoFrame(target, Some(&src), &dst, Some(&border))
                    .map_err(failed)?;
                self.context.CopyResource(staging, target);
            }

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: staging 텍스처를 읽기 전용으로 매핑하고 아래에서 반드시 해제한다.
            unsafe {
                self.context
                    .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                    .map_err(failed)?;
            }
            let row_bytes = width as usize * 4;
            let mut bgra = vec![0u8; row_bytes * height as usize];
            // SAFETY: mapped.RowPitch와 높이가 가리키는 범위만 행 단위로 복사한다.
            unsafe {
                for row in 0..height as usize {
                    let from = (mapped.pData as *const u8).add(row * mapped.RowPitch as usize);
                    let to = bgra.as_mut_ptr().add(row * row_bytes);
                    std::ptr::copy_nonoverlapping(from, to, row_bytes);
                }
                self.context.Unmap(staging, 0);
            }

            if let Ok(mut slot) = shared.frame.lock() {
                *slot = Some(Frame { width, height, bgra });
            }
            Ok(())
        }
    }

    fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext), MediaError> {
        for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            let mut device = None;
            let mut context = None;
            // SAFETY: 출력 자리는 장치와 컨텍스트 포인터 하나씩이다.
            let result = unsafe {
                D3D11CreateDevice(
                    None,
                    driver,
                    windows::Win32::Foundation::HMODULE::default(),
                    D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            };
            if result.is_ok() {
                if let (Some(device), Some(context)) = (device, context) {
                    return Ok((device, context));
                }
            }
        }
        Err(MediaError::Failed("Direct3D 11 device".into()))
    }

    fn create_texture(
        device: &ID3D11Device,
        width: u32,
        height: u32,
        staging: bool,
    ) -> Result<ID3D11Texture2D, MediaError> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: if staging { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT },
            BindFlags: if staging {
                0
            } else {
                (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32
            },
            CPUAccessFlags: if staging { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 },
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: 설명 구조체와 출력 자리는 호출 동안 살아 있다.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }.map_err(failed)?;
        texture.ok_or_else(|| MediaError::Failed("Direct3D texture".into()))
    }

    fn source_url(path: &Path) -> String {
        let text = path.to_string_lossy().replace('\\', "/");
        let mut encoded = String::with_capacity(text.len());
        for ch in text.chars() {
            match ch {
                '%' | '#' | '?' | ' ' => encoded.push_str(&format!("%{:02X}", ch as u32)),
                _ => encoded.push(ch),
            }
        }
        if encoded.starts_with("//") {
            format!("file:{encoded}")
        } else {
            format!("file:///{encoded}")
        }
    }

    fn finite_or_zero(value: f64) -> f64 {
        if value.is_finite() && value > 0.0 { value } else { 0.0 }
    }

    fn failed(error: windows::core::Error) -> MediaError {
        MediaError::Failed(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_extensions_are_preview_only_candidates() {
        assert_eq!(kind_of(Path::new("a.MP4")), Some(MediaKind::Video));
        assert_eq!(kind_of(Path::new("a.flac")), Some(MediaKind::Audio));
        assert_eq!(kind_of(Path::new("a.txt")), None);
    }

    #[test]
    fn frame_is_capped_for_preview() {
        assert_eq!(frame_size(3840, 2160), (640, 360));
        assert_eq!(frame_size(320, 240), (320, 240));
        assert_eq!(frame_size(1080, 1920), (202, 360));
    }

    #[test]
    fn subtitles_parse_srt_and_vtt() {
        let cues = parse_subtitles(
            "1\n00:00:01,000 --> 00:00:03,500\n<i>안녕</i> 하세요\n\n00:04.000 --> 00:05.000\n둘째 줄\n",
        );
        assert_eq!(cues.len(), 2);
        assert_eq!(cue_at(&cues, 2.0), Some("안녕 하세요"));
        assert_eq!(cue_at(&cues, 3.6), None);
        assert_eq!(cue_at(&cues, 4.5), Some("둘째 줄"));
    }

    #[test]
    fn subtitle_bytes_fall_back_to_euc_kr() {
        let (bytes, _, _) = encoding_rs::EUC_KR.encode("한글 자막");
        assert_eq!(decode_subtitle_bytes(&bytes), "한글 자막");
    }

    #[test]
    fn playback_arbiter_pauses_only_the_previous_session() {
        let mut arbiter = PlaybackArbiter::default();
        let (tx1, rx1) = std::sync::mpsc::channel();
        let (tx2, _rx2) = std::sync::mpsc::channel();
        assert!(arbiter.claim(1, tx1.clone()).is_none());
        // 같은 세션이 다시 맡으면 자기 자신을 멈추지 않는다.
        assert!(arbiter.claim(1, tx1).is_none());
        let previous = arbiter.claim(2, tx2).expect("previous session");
        previous.send(Command::Pause).unwrap();
        assert!(matches!(rx1.recv().unwrap(), Command::Pause));
        // 이미 밀려난 세션이 끝나도 지금 재생 중인 세션은 풀리지 않는다.
        arbiter.release(1);
        assert_eq!(arbiter.active.as_ref().map(|(id, _)| *id), Some(2));
        arbiter.release(2);
        assert!(arbiter.active.is_none());
    }

    #[test]
    fn time_format_is_stable() {
        assert_eq!(format_time(65.0), "01:05");
        assert_eq!(format_time(3661.0), "1:01:01");
        assert_eq!(format_time(f64::NAN), "--:--");
    }
}
