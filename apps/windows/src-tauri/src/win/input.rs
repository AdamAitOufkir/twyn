//! Remote touchpad/keyboard: turn InputEvents into SendInput calls.

use std::sync::Mutex;

use tandem_core::protocol::{InputEvent, MouseButton, SpecialKey, modifiers};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Sub-pixel remainders so slow finger movement still moves the pointer.
static CARRY: Mutex<(f32, f32, f32, f32)> = Mutex::new((0.0, 0.0, 0.0, 0.0));

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
}

fn send(inputs: &[INPUT]) {
    if !inputs.is_empty() {
        unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    }
}

fn button_flags(b: MouseButton) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) {
    match b {
        MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
    }
}

fn vk_for(k: SpecialKey) -> (VIRTUAL_KEY, bool) {
    // (key, is_extended)
    match k {
        SpecialKey::Enter => (VK_RETURN, false),
        SpecialKey::Backspace => (VK_BACK, false),
        SpecialKey::Delete => (VK_DELETE, true),
        SpecialKey::Tab => (VK_TAB, false),
        SpecialKey::Escape => (VK_ESCAPE, false),
        SpecialKey::Left => (VK_LEFT, true),
        SpecialKey::Right => (VK_RIGHT, true),
        SpecialKey::Up => (VK_UP, true),
        SpecialKey::Down => (VK_DOWN, true),
        SpecialKey::Home => (VK_HOME, true),
        SpecialKey::End => (VK_END, true),
        SpecialKey::PageUp => (VK_PRIOR, true),
        SpecialKey::PageDown => (VK_NEXT, true),
        SpecialKey::Space => (VK_SPACE, false),
        SpecialKey::F(n) => (VIRTUAL_KEY(VK_F1.0 + (n.clamp(1, 24) as u16 - 1)), false),
        SpecialKey::VolumeUp => (VK_VOLUME_UP, true),
        SpecialKey::VolumeDown => (VK_VOLUME_DOWN, true),
        SpecialKey::Mute => (VK_VOLUME_MUTE, true),
        SpecialKey::PlayPause => (VK_MEDIA_PLAY_PAUSE, true),
        SpecialKey::NextTrack => (VK_MEDIA_NEXT_TRACK, true),
        SpecialKey::PrevTrack => (VK_MEDIA_PREV_TRACK, true),
    }
}

pub fn inject(ev: &InputEvent) {
    match *ev {
        InputEvent::Move { dx, dy } => {
            let mut c = CARRY.lock().unwrap();
            c.0 += dx;
            c.1 += dy;
            let (ix, iy) = (c.0.trunc(), c.1.trunc());
            c.0 -= ix;
            c.1 -= iy;
            if ix != 0.0 || iy != 0.0 {
                send(&[mouse(MOUSEEVENTF_MOVE, ix as i32, iy as i32, 0)]);
            }
        }
        InputEvent::Scroll { dx, dy } => {
            // dx/dy are in "notches"; WHEEL_DELTA (120) per notch, fractional allowed.
            let mut c = CARRY.lock().unwrap();
            c.2 += dx * 120.0;
            c.3 += dy * 120.0;
            let (ix, iy) = (c.2.trunc(), c.3.trunc());
            c.2 -= ix;
            c.3 -= iy;
            let mut v = vec![];
            if iy != 0.0 {
                v.push(mouse(MOUSEEVENTF_WHEEL, 0, 0, -(iy as i32)));
            }
            if ix != 0.0 {
                v.push(mouse(MOUSEEVENTF_HWHEEL, 0, 0, ix as i32));
            }
            send(&v);
        }
        InputEvent::Button { button, pressed } => {
            let (down, up) = button_flags(button);
            send(&[mouse(if pressed { down } else { up }, 0, 0, 0)]);
        }
        InputEvent::Click { button, count } => {
            let (down, up) = button_flags(button);
            let v: Vec<INPUT> =
                (0..count.clamp(1, 3)).flat_map(|_| [mouse(down, 0, 0, 0), mouse(up, 0, 0, 0)]).collect();
            send(&v);
        }
        InputEvent::Key { key: k, modifiers: m } => {
            let mods: Vec<VIRTUAL_KEY> = [
                (modifiers::CTRL, VK_CONTROL),
                (modifiers::ALT, VK_MENU),
                (modifiers::SHIFT, VK_SHIFT),
                (modifiers::META, VK_LWIN),
            ]
            .into_iter()
            .filter(|(bit, _)| m & bit != 0)
            .map(|(_, vk)| vk)
            .collect();
            let (vk, ext) = vk_for(k);
            let ext = if ext { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
            let mut v: Vec<INPUT> = mods.iter().map(|&vk| key(vk, 0, KEYBD_EVENT_FLAGS(0))).collect();
            v.push(key(vk, 0, ext));
            v.push(key(vk, 0, ext | KEYEVENTF_KEYUP));
            v.extend(mods.iter().rev().map(|&vk| key(vk, 0, KEYEVENTF_KEYUP)));
            send(&v);
        }
        InputEvent::Text(ref s) => {
            // KEYEVENTF_UNICODE types any character regardless of keyboard layout.
            let mut v = Vec::with_capacity(s.len() * 2);
            for u in s.encode_utf16() {
                if u == '\n' as u16 {
                    v.push(key(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)));
                    v.push(key(VK_RETURN, 0, KEYEVENTF_KEYUP));
                    continue;
                }
                v.push(key(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE));
                v.push(key(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
            send(&v);
        }
    }
}
