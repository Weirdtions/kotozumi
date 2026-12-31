use super::{capture::*, WindowsRuntime};
use image::{DynamicImage, RgbImage};
use std::collections::HashMap;
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, Storage::Xps::PrintWindow, System::Diagnostics::ToolHelp::*,
    UI::WindowsAndMessaging::*,
};

unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
    // EnumWindows invokes this synchronously with our exclusive Vec pointer.
    let windows = &mut *(data as *mut Vec<Window>);
    let mut title = [0u16; 1024];
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    let len = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
    if len > 0 && pid != std::process::id() && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
        windows.push(Window {
            id: format!("{}:{pid}", hwnd as usize),
            title: String::from_utf16_lossy(&title[..len as usize]),
            pid,
            focus_history_id: Some(windows.len() as u32),
            ..Default::default()
        });
    }
    1
}
fn list() -> Vec<Window> {
    let mut wins = Vec::<Window>::new();
    unsafe {
        EnumWindows(Some(visit), &mut wins as *mut _ as isize);
    }
    wins
}
fn resolve(target: &Target) -> Result<Window, String> {
    let mut parents = HashMap::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot != INVALID_HANDLE_VALUE {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of_val(&entry) as u32;
            let mut ok = Process32FirstW(snapshot, &mut entry);
            while ok != 0 {
                parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
                ok = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
        }
    }
    select(&list(), target, |mut child, parent| {
        for _ in 0..64 {
            let Some(&pid) = parents.get(&child) else {
                return false;
            };
            if pid == parent {
                return true;
            }
            child = pid;
        }
        false
    })
}
fn capture(t: &Target) -> Result<DynamicImage, String> {
    let window = resolve(t)?;
    let handle = window
        .id
        .split(':')
        .next()
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or("HWND inválido")? as HWND;
    // The bitmap must be deselected before GetDIBits. Release every GDI
    // object before returning, including when PrintWindow fails.
    unsafe {
        if t.ocr_band.is_some() && GetForegroundWindow() != handle {
            return Err("focus".into());
        }
        let mut r: RECT = std::mem::zeroed();
        if GetClientRect(handle, &mut r) == 0
            || !(1..=16384).contains(&r.right)
            || !(1..=16384).contains(&r.bottom)
        {
            return Err("Área cliente no disponible".into());
        }
        let (w, h) = (r.right, r.bottom);
        let dc = GetDC(handle);
        if dc.is_null() {
            return Err("GetDC falló".into());
        }
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, w, h);
        let mut bytes = vec![0u8; (w * h * 4) as usize];
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut ok = false;
        if !mem.is_null() && !bmp.is_null() {
            let old = SelectObject(mem, bmp);
            let printed = PrintWindow(handle, mem, 3); // CLIENTONLY | RENDERFULLCONTENT
            SelectObject(mem, old);
            ok = printed != 0
                && GetDIBits(
                    mem,
                    bmp,
                    0,
                    h as u32,
                    bytes.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS,
                ) == h;
        }
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(handle, dc);
        if !ok {
            return Err("PrintWindow no pudo capturar la VN".into());
        }
        let rgb = RgbImage::from_fn(w as u32, h as u32, |x, y| {
            let i = ((y * w as u32 + x) * 4) as usize;
            image::Rgb([bytes[i + 2], bytes[i + 1], bytes[i]])
        });
        Ok(DynamicImage::ImageRgb8(rgb))
    }
}
fn stream(pid: Option<u32>, channels: u16, tx: &Feed) -> Result<(), Box<dyn std::error::Error>> {
    use wasapi::*;
    let mut client = if let Some(pid) = pid {
        AudioClient::new_application_loopback_client(pid, true)?
    } else {
        AudioClient::new_default_device_client(Direction::Render)?
    };
    let format = WaveFormat::new(16, 16, SampleType::Int, 48000, channels as usize, None);
    client.initialize_client(
        &format,
        Direction::Capture,
        StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: 0,
        },
        None,
    )?;
    let event = client.set_get_eventhandle()?;
    let input = client.get_audiocaptureclient()?;
    client.start_stream()?;
    while !tx.is_closed() {
        let _ = event.wait_for_event(150);
        while let Some(n) = input.get_next_packet_size()?.filter(|&n| n > 0) {
            let mut bytes = vec![0u8; n as usize * channels as usize * 2];
            let (frames, _) = input.read_from_device(&mut bytes)?;
            let samples = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .take(frames as usize * channels as usize)
                .map(|x| i16::from_le_bytes([x[0], x[1]]))
                .collect();
            if tx
                .blocking_send((
                    samples,
                    if pid.is_some() {
                        "WASAPI · VN"
                    } else {
                        "WASAPI · sistema"
                    },
                ))
                .is_err()
            {
                break;
            }
        }
    }
    client.stop_stream()?;
    Ok(())
}
#[async_trait::async_trait]
impl Capture for WindowsRuntime {
    async fn windows(&self) -> Result<Vec<Window>, String> {
        tokio::task::spawn_blocking(list)
            .await
            .map_err(|e| e.to_string())
    }
    async fn ocr_window(&self, target: &Target) -> Result<String, String> {
        let t = target.clone();
        tokio::task::spawn_blocking(move || resolve(&t).map(|w| w.id))
            .await
            .map_err(|e| e.to_string())?
    }
    async fn screenshot(&self, target: &Target) -> Result<DynamicImage, String> {
        let t = target.clone();
        tokio::task::spawn_blocking(move || {
            let img = capture(&t)?;
            if let Some((top, bottom)) = t.ocr_band {
                let y = img.height() * top / 100;
                Ok(img.crop_imm(0, y, img.width(), img.height() * bottom / 100 - y))
            } else {
                Ok(img)
            }
        })
        .await
        .map_err(|e| e.to_string())?
    }
    async fn record(
        &self,
        target: &Target,
        channels: u16,
        monitor: bool,
        tx: Feed,
    ) -> Result<(), String> {
        let t = target.clone();
        let (done, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let result = (|| {
                wasapi::initialize_mta().ok().map_err(|e| e.to_string())?;
                let pid = if t.pinned.is_some() {
                    resolve(&t).ok().map(|w| w.pid)
                } else {
                    t.pid.or_else(|| resolve(&t).ok().map(|w| w.pid))
                };
                if let Some(id) = pid {
                    let res = stream(Some(id), channels, &tx).map_err(|e| e.to_string());
                    if !monitor || res.is_ok() {
                        return res;
                    }
                }
                if !monitor {
                    return Err("No se identificó el proceso de audio".into());
                }
                stream(None, channels, &tx).map_err(|e| e.to_string())
            })();
            let _ = done.send(result);
        });
        rx.await.map_err(|e| e.to_string())?
    }
}
