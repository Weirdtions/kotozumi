use super::{Card, Key, Pointer};
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub async fn pointer(key: Key) -> Option<Pointer> {
    let vk = match key {
        Key::Shift => VK_SHIFT,
        Key::Control => VK_CONTROL,
        Key::Alt => VK_MENU,
        Key::Off => 0,
    };
    unsafe {
        let lookup = vk != 0 && GetAsyncKeyState(vk as i32) < 0;
        let hwnd = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut r: RECT = std::mem::zeroed();
        let mut p: POINT = std::mem::zeroed();
        if GetClientRect(hwnd, &mut r) == 0 || GetCursorPos(&mut p) == 0 {
            return None;
        }
        let desktop = [p.x, p.y];
        if ScreenToClient(hwnd, &mut p) == 0 {
            return None;
        }
        Some(Pointer {
            window: format!("{}:{pid}", hwnd as usize),
            lookup,
            desktop,
            bounds: [desktop[0] - p.x, desktop[1] - p.y, r.right, r.bottom],
            actions: [
                lookup && GetAsyncKeyState(0x4b) < 0,
                lookup && GetAsyncKeyState(0x42) < 0,
            ],
            relative: [p.x as f64 / r.right as f64, p.y as f64 / r.bottom as f64],
        })
    }
}
struct Popup {
    marks: Vec<HWND>,
    hwnd: HWND,
    fonts: [HFONT; 3],
}
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            for mark in &self.marks {
                DestroyWindow(*mark);
            }
            for font in self.fonts {
                if !font.is_null() {
                    DeleteObject(font);
                }
            }
        }
    }
}
thread_local! { static POPUP:Cell<Option<Popup>>=const{Cell::new(None)}; }

pub fn display(card: Option<Card>) {
    POPUP.with(|slot| {
        drop(slot.take());
        if let Some(c) = card {
            slot.set(render(c));
        }
    });
}

fn render(c: Card) -> Option<Popup> {
    let [x, y] = c.at;
    // All HWNDs are owned by the UI thread. Child labels share the parent's lifetime.
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(
            MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
            &mut info,
        ) == 0
        {
            return None;
        }
        let area = info.rcWork;
        let width = (area.right - area.left - 16).min(620);
        let height = 300;
        let null = std::ptr::null_mut();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
            windows_sys::w!("STATIC"),
            std::ptr::null(),
            WS_POPUP | WS_BORDER | WS_CLIPCHILDREN,
            (x + 16).min(area.right - width).max(area.left),
            (if y + height + 50 > area.bottom {
                y - height - 16
            } else {
                y + 50
            })
            .max(area.top),
            width,
            height,
            null,
            null,
            null,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return None;
        }
        let fonts = [14, 31, 17].map(|size| {
            CreateFontW(
                -size,
                0,
                0,
                0,
                if size == 31 { 700 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                5,
                0,
                windows_sys::w!("Yu Gothic UI"),
            )
        });
        let label = |text: &str, x, y, w, h, font: HFONT, center: bool| {
            let text: Vec<_> = text.encode_utf16().chain([0]).collect();
            let child = CreateWindowExW(
                0,
                windows_sys::w!("STATIC"),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE | 0x80 | u32::from(center),
                x,
                y,
                w,
                h,
                hwnd,
                null,
                null,
                std::ptr::null(),
            );
            SendMessageW(child, WM_SETFONT, font as usize, 1);
        };
        let mut left = 16;
        for (base, kana) in c.heading {
            let w = (base.chars().count() * 32).max(kana.chars().count() * 15) as i32;
            label(&kana, left, 8, w, 21, fonts[0], true);
            label(&base, left, 29, w, 45, fonts[1], true);
            left += w;
        }
        label(&c.detail, 16, 78, width - 32, 26, fonts[2], false);
        label(&c.body, 16, 110, width - 32, height - 120, fonts[2], false);
        let marks = render_marks(c.marks);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Some(Popup { hwnd, fonts, marks })
    }
}

thread_local! {static UNDERLINES:Cell<Vec<HWND>>=const{Cell::new(Vec::new())};}

pub fn underlines(items: Vec<super::Mark>) {
    UNDERLINES.with(|slot| {
        for hwnd in slot.replace(render_marks(items)) {
            unsafe {
                DestroyWindow(hwnd);
            }
        }
    });
}

fn render_marks(items: Vec<super::Mark>) -> Vec<HWND> {
    unsafe {
        let null = std::ptr::null_mut();
        let mut marks = vec![];
        for mark in items {
            let [mx, my, w, h] = mark.rect;
            let layer = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TRANSPARENT,
                windows_sys::w!("STATIC"),
                std::ptr::null(),
                WS_POPUP | 6,
                mx,
                my,
                w,
                h,
                null,
                null,
                null,
                std::ptr::null(),
            );
            if !layer.is_null() {
                SetLayeredWindowAttributes(
                    layer,
                    0,
                    if mark.selected { 51 } else { 230 },
                    LWA_ALPHA,
                );
                ShowWindow(layer, SW_SHOWNOACTIVATE);
                marks.push(layer);
            }
        }

        marks
    }
}
