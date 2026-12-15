// R.S AllDir에서 추가한 파일: 윈도우 터치 입력.
//! 손가락(`PT_TOUCH`)의 `WM_POINTER*`를 GPUI 터치 이벤트로 넘긴다. 두드리기·밀어서 스크롤·관성은
//! GPUI 본체가 알아서 한다. 처리했다고 답하므로 Windows가 흉내 마우스 메시지를 만들지 않는다.
//! 그래서 길게 눌러 오른쪽 클릭하는 것은 여기서 대신 만든다. 마우스·펜·터치패드는 건드리지 않는다.
use std::{collections::HashMap, time::Duration, time::Instant};

use gpui::*;
use gpui_util::ResultExt;
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{Input::Pointer::GetPointerType, WindowsAndMessaging::*},
};

use crate::*;

const POINTER_MESSAGE_FLAG_INCONTACT: u32 = 0x0004;
const POINTER_MESSAGE_FLAG_CANCELED: u32 = 0x8000;
/// GPUI의 길게 누르기 시간·흔들림 허용 폭과 같은 값.
const HOLD: Duration = Duration::from_millis(500);
const SLOP: f32 = 8.0;

pub(crate) fn touch_phase(msg: u32, flags: u32) -> Option<TouchPhase> {
    let canceled = flags & POINTER_MESSAGE_FLAG_CANCELED != 0;
    match msg {
        WM_POINTERCAPTURECHANGED => Some(TouchPhase::Cancelled),
        _ if canceled => Some(TouchPhase::Cancelled),
        WM_POINTERDOWN => Some(TouchPhase::Started),
        WM_POINTERUPDATE if flags & POINTER_MESSAGE_FLAG_INCONTACT != 0 => Some(TouchPhase::Moved),
        WM_POINTERUP => Some(TouchPhase::Ended),
        _ => None,
    }
}

pub(crate) fn is_press_and_hold(held: Duration, moved: f32, several_fingers: bool) -> bool {
    held >= HOLD && moved <= SLOP && !several_fingers
}

struct Contact {
    /// Windows는 포인터 번호를 다시 쓰므로 GPUI에는 따로 매긴 번호를 준다.
    id: TouchId,
    start: Point<Pixels>,
    last: Point<Pixels>,
    since: Instant,
    moved: f32,
    several_fingers: bool,
}

#[derive(Default)]
pub(crate) struct TouchContacts {
    down: HashMap<u16, Contact>,
    next: u64,
}

impl TouchContacts {
    /// 메시지 하나를 GPUI에 보낼 입력들로 바꾼다.
    fn translate(&mut self, pointer: u16, phase: TouchPhase, position: Option<Point<Pixels>>) -> Vec<PlatformInput> {
        if phase == TouchPhase::Started {
            let several_fingers = !self.down.is_empty();
            for other in self.down.values_mut() {
                other.several_fingers = true;
            }
            let Some(start) = position else { return Vec::new() };
            self.next += 1;
            let contact = Contact { id: TouchId(self.next), start, last: start, since: Instant::now(), moved: 0., several_fingers };
            self.down.insert(pointer, contact);
        }
        let Some(contact) = self.down.get_mut(&pointer) else { return Vec::new() };
        if let Some(position) = position {
            contact.last = position;
            contact.moved = contact.moved.max((position - contact.start).magnitude() as f32);
        }
        let touch = |phase, contact: &Contact| {
            PlatformInput::Touch(TouchEvent { id: contact.id, phase, position: contact.last, ..Default::default() })
        };
        match phase {
            TouchPhase::Started | TouchPhase::Moved => vec![touch(phase, contact)],
            TouchPhase::Ended if is_press_and_hold(contact.since.elapsed(), contact.moved, contact.several_fingers) => {
                // 두드리기가 되지 않게 취소하고, 누른 자리에 오른쪽 클릭을 만든다.
                let position = contact.start;
                let mut inputs = vec![touch(TouchPhase::Cancelled, contact)];
                inputs.push(PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Right,
                    position,
                    click_count: 1,
                    ..Default::default()
                }));
                inputs.push(PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Right,
                    position,
                    click_count: 1,
                    ..Default::default()
                }));
                self.down.remove(&pointer);
                inputs
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let input = touch(phase, contact);
                self.down.remove(&pointer);
                vec![input]
            }
        }
    }
}

impl WindowsWindowInner {
    /// 손가락 터치가 아니면 `None`을 돌려 Windows 기본 처리에 맡긴다.
    pub(crate) fn handle_touch_msg(&self, handle: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<isize> {
        let pointer = wparam.loword();
        let tracked = self.state.touch.borrow().down.contains_key(&pointer);
        if msg != WM_POINTERCAPTURECHANGED {
            let mut kind = POINTER_INPUT_TYPE::default();
            unsafe { GetPointerType(pointer as u32, &mut kind) }.ok()?;
            if kind != PT_TOUCH {
                return None;
            }
        } else if !tracked {
            return None;
        }
        let Some(phase) = touch_phase(msg, wparam.hiword() as u32) else { return Some(0) };
        // WM_POINTERCAPTURECHANGED의 lParam은 좌표가 아니라 창 핸들이다.
        let position = (msg != WM_POINTERCAPTURECHANGED).then(|| {
            let mut point = POINT { x: lparam.signed_loword().into(), y: lparam.signed_hiword().into() };
            unsafe { ScreenToClient(handle, &mut point).ok().log_err() };
            logical_point(point.x as f32, point.y as f32, self.state.scale_factor.get())
        });
        let inputs = self.state.touch.borrow_mut().translate(pointer, phase, position);
        if let Some(mut func) = self.state.callbacks.input.take() {
            for input in inputs {
                func(input);
            }
            self.state.callbacks.input.set(Some(func));
        }
        Some(0)
    }
}

#[cfg(test)]
mod tests {
    // `use super::*`는 gpui의 `test` 매크로까지 들여온다.
    use super::{is_press_and_hold, touch_phase, Duration, POINTER_MESSAGE_FLAG_CANCELED, POINTER_MESSAGE_FLAG_INCONTACT};
    use gpui::TouchPhase;
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[test]
    fn pointer_messages_map_to_touch_phases() {
        let contact = POINTER_MESSAGE_FLAG_INCONTACT;
        let canceled = POINTER_MESSAGE_FLAG_CANCELED;
        assert_eq!(touch_phase(WM_POINTERDOWN, contact), Some(TouchPhase::Started));
        assert_eq!(touch_phase(WM_POINTERUPDATE, contact), Some(TouchPhase::Moved));
        // 떠 있기만 한 손가락의 움직임은 버린다.
        assert_eq!(touch_phase(WM_POINTERUPDATE, 0), None);
        assert_eq!(touch_phase(WM_POINTERUP, 0), Some(TouchPhase::Ended));
        assert_eq!(touch_phase(WM_POINTERUP, canceled), Some(TouchPhase::Cancelled));
        assert_eq!(touch_phase(WM_POINTERUPDATE, contact | canceled), Some(TouchPhase::Cancelled));
        assert_eq!(touch_phase(WM_POINTERCAPTURECHANGED, 0), Some(TouchPhase::Cancelled));
    }

    #[test]
    fn a_still_long_press_is_a_right_click() {
        let long = Duration::from_millis(700);
        assert!(is_press_and_hold(long, 2.0, false));
        assert!(!is_press_and_hold(Duration::from_millis(200), 2.0, false));
        // 움직였으면 스크롤이고, 손가락이 둘이면 두 손가락 스크롤이다.
        assert!(!is_press_and_hold(long, 30.0, false));
        assert!(!is_press_and_hold(long, 2.0, true));
    }
}
