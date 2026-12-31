use super::{Card, Key, Pointer};
use gtk::{
    glib::{self, translate::ToGlibPtr},
    prelude::*,
};
use std::{cell::RefCell, path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

pub async fn pointer(key: Key) -> Option<Pointer> {
    let name = match key {
        Key::Shift => "Shift",
        Key::Alt => "Alt",
        Key::Control => "Control",
        Key::Off => "",
    };
    let socket = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?)
        .join("hypr")
        .join(std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?)
        .join(".socket.sock");
    let lookup = if name.is_empty() {
        "false".into()
    } else {
        format!(r#"(hl.is_key_down("{name}_L") or hl.is_key_down("{name}_R"))"#)
    };
    let request = format!(
        r#"/repl local w=hl.get_active_window();if not w then return "-" end local active={lookup};local p=hl.get_cursor_pos();return table.concat({{w.address,w.at.x,w.at.y,w.size.x,w.size.y,p.x,p.y,active and 1 or 0,active and hl.is_key_down("k") and 1 or 0,active and hl.is_key_down("b") and 1 or 0}},",")"#
    );
    let response = tokio::time::timeout(Duration::from_millis(150), async {
        let mut stream = UnixStream::connect(socket).await.ok()?;
        stream.write_all(request.as_bytes()).await.ok()?;
        let mut data = String::new();
        stream.take(512).read_to_string(&mut data).await.ok()?;
        Some(data)
    })
    .await
    .ok()??;
    let mut parts = response.trim().split(',');
    let window = parts.next()?.to_string();
    let mut num = || parts.next()?.parse::<f64>().ok();
    let (x, y, w, h, px, py) = (num()?, num()?, num()?, num()?, num()?, num()?);
    Some(Pointer {
        lookup: num()? != 0.,
        window,
        bounds: [x as i32, y as i32, w as i32, h as i32],
        actions: [num()? != 0., num()? != 0.],
        relative: [(px - x) / w, (py - y) / h],
        desktop: [px as i32, py as i32],
    })
}

#[link(name = "gtk-layer-shell")]
extern "C" {
    fn gtk_layer_is_supported() -> i32;
    fn gtk_layer_init_for_window(win: *mut gtk::ffi::GtkWindow);
    fn gtk_layer_set_namespace(win: *mut gtk::ffi::GtkWindow, name: *const std::ffi::c_char);
    fn gtk_layer_set_monitor(
        win: *mut gtk::ffi::GtkWindow,
        monitor: *mut gtk::gdk::ffi::GdkMonitor,
    );
    fn gtk_layer_set_layer(win: *mut gtk::ffi::GtkWindow, layer: i32);
    fn gtk_layer_set_anchor(win: *mut gtk::ffi::GtkWindow, edge: i32, on: i32);
    fn gtk_layer_set_margin(win: *mut gtk::ffi::GtkWindow, edge: i32, margin: i32);
    fn gtk_layer_set_exclusive_zone(win: *mut gtk::ffi::GtkWindow, zone: i32);
}
thread_local! {static MARKS:RefCell<Vec<gtk::Window>>=const{RefCell::new(Vec::new())};static POPUP:RefCell<Option<gtk::Window>>=const {RefCell::new(None)};}

// Runs on GTK's main thread. The layer never takes keyboard or pointer focus.
pub fn display(card: Option<Card>) {
    POPUP.with(|cell| render(cell, card))
}

fn render(cell: &RefCell<Option<gtk::Window>>, card: Option<Card>) {
    MARKS.with(|slot| {
        for w in slot.take() {
            w.close()
        }
    });
    if let Some(old) = cell.take() {
        old.close()
    }
    let Some(Card {
        marks,
        at: [x, y],
        heading,
        detail,
        body,
    }) = card
    else {
        return;
    };
    let Some(monitor) = gtk::gdk::Display::default().and_then(|d| d.monitor_at_point(x, y)) else {
        return;
    };
    let rect = monitor.geometry();
    let win = gtk::Window::new(gtk::WindowType::Toplevel);
    win.set_decorated(false);
    win.set_accept_focus(false);
    let width = (rect.width() - 24).clamp(220, 620);
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 10);
    panel.set_border_width(18);
    let css = gtk::CssProvider::new();
    let _ = css.load_from_data(b"window { background-color:#14151c; border:1px solid #795735; }");
    win.style_context().add_provider(&css, 800);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    for (base, kana) in heading {
        let run = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let rt = gtk::Label::new(None);
        rt.set_markup(&format!(
            "<span foreground='#ffc575' size='11000'>{}</span>",
            glib::markup_escape_text(if kana.is_empty() { " " } else { &kana })
        ));
        let glyph = gtk::Label::new(None);
        glyph.set_markup(&format!(
            "<span foreground='#faf5e9' weight='bold' size='24000'>{}</span>",
            glib::markup_escape_text(&base)
        ));
        run.add(&rt);
        run.add(&glyph);
        row.add(&run);
    }
    panel.add(&row);
    for (value, color, size) in [(detail, "#7fe4c1", 10500), (body, "#faf5e9", 12500)] {
        let label = gtk::Label::new(None);
        label.set_line_wrap(true);
        label.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
        label.set_max_width_chars(1);
        label.set_size_request(width - 38, -1);
        label.set_lines(9);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_xalign(0.);
        label.set_markup(&format!(
            "<span foreground='{color}' size='{size}'>{}</span>",
            glib::markup_escape_text(&value)
        ));
        panel.add(&label);
    }
    win.add(&panel);
    let left = (x - rect.x() + 16).clamp(0, (rect.width() - width - 8).max(0));
    let top = if y - rect.y() > rect.height() - 390 {
        (y - rect.y() - 375).max(0)
    } else {
        y - rect.y() + 50
    };
    MARKS.with(|slot| {
        for mark in marks {
            let [mx, my, w, h] = mark.rect;
            let layer = transparent_layer(w, h);
            layer.connect_draw(move |_, cr| {
                // Use per-pixel alpha. Wayland compositors can ignore window opacity.
                cr.set_operator(gtk::cairo::Operator::Source);
                cr.set_source_rgba(1., 187. / 255., 68. / 255., 0.20);
                let _ = cr.paint();
                glib::Propagation::Stop
            });
            show(&monitor, &layer, mx - rect.x(), my - rect.y());
            slot.borrow_mut().push(layer);
        }
    });
    show(&monitor, &win, left, top);
    cell.replace(Some(win));
}

fn transparent_layer(width: i32, height: i32) -> gtk::Window {
    let win = gtk::Window::new(gtk::WindowType::Toplevel);
    win.set_decorated(false);
    win.set_accept_focus(false);
    win.set_app_paintable(true);
    if let Some(screen) = GtkWindowExt::screen(&win) {
        win.set_visual(screen.rgba_visual().as_ref());
    }
    win.set_size_request(width, height);
    win
}

fn show(monitor: &gtk::gdk::Monitor, win: &gtk::Window, left: i32, top: i32) {
    // SAFETY: both objects are live GTK instances. Layer setup precedes realization.
    unsafe {
        if gtk_layer_is_supported() == 0 {
            return;
        }
        let ptr = win.to_glib_none().0;
        gtk_layer_init_for_window(ptr);
        // Avoid blur and xray rules targeting generic gtk-layer-shell panels.
        gtk_layer_set_namespace(ptr, c"kotozumi-ocr".as_ptr());
        gtk_layer_set_monitor(ptr, monitor.to_glib_none().0);
        gtk_layer_set_layer(ptr, 3);
        gtk_layer_set_exclusive_zone(ptr, -1);
        for (edge, margin) in [(0, left), (2, top)] {
            gtk_layer_set_anchor(ptr, edge, 1);
            gtk_layer_set_margin(ptr, edge, margin);
        }
    }
    win.input_shape_combine_region(Some(&gtk::cairo::Region::create()));
    win.show_all();
}

thread_local! {static UNDERLINES:RefCell<Option<gtk::Window>>=const{RefCell::new(None)};}
static PAINTED: std::sync::Mutex<Vec<super::Mark>> = std::sync::Mutex::new(Vec::new());

// Draw every underline in one transparent, input-transparent surface.
pub fn underlines(marks: Vec<super::Mark>) {
    UNDERLINES.with(|slot| {
        if let Some(old) = slot.take() {
            old.close();
        }
        let mut painted = PAINTED.lock().unwrap_or_else(|e| e.into_inner());
        painted.clear();
        let Some(first) = marks.first() else { return };
        let Some(monitor) = gtk::gdk::Display::default()
            .and_then(|d| d.monitor_at_point(first.rect[0], first.rect[1]))
        else {
            return;
        };
        let rect = monitor.geometry();
        let win = transparent_layer(rect.width(), rect.height());
        painted.clone_from(&marks);
        win.connect_draw(move |_, cr| {
            cr.set_operator(gtk::cairo::Operator::Source);
            cr.set_source_rgba(0., 0., 0., 0.);
            let _ = cr.paint();
            cr.set_source_rgb(1., 187. / 255., 68. / 255.);
            for m in &marks {
                let [x, y, w, h] = m.rect;
                cr.rectangle(
                    (x - rect.x()) as f64,
                    (y - rect.y()) as f64,
                    w as f64,
                    h as f64,
                );
            }
            let _ = cr.fill();
            glib::Propagation::Stop
        });
        show(&monitor, &win, 0, 0);
        slot.replace(Some(win));
    });
}

// grim includes layer-shell surfaces. Restore only our amber pixels inside
// the last painted strokes, using the adjacent row (column for vertical text).
pub(crate) fn clean_capture(img: &mut image::RgbImage, at: [i32; 2], size: [i32; 2]) {
    let painted = PAINTED.lock().unwrap_or_else(|e| e.into_inner());
    for m in painted.iter() {
        clean_mark(img, at, size, m.rect);
    }
}

fn clean_mark(img: &mut image::RgbImage, at: [i32; 2], size: [i32; 2], rect: [i32; 4]) {
    let pos = |i: usize, d: u32, n: i32| {
        ((n - at[i]) as f64 * d as f64 / size[i] as f64)
            .round()
            .clamp(0., d as f64) as u32
    };
    let x0 = pos(0, img.width(), rect[0]).saturating_sub(1);
    let y0 = pos(1, img.height(), rect[1]).saturating_sub(1);
    let x1 = (pos(0, img.width(), rect[0] + rect[2]) + 1).min(img.width());
    let y1 = (pos(1, img.height(), rect[1] + rect[3]) + 1).min(img.height());
    for y in y0..y1 {
        for x in x0..x1 {
            let [r, g, b] = img.get_pixel(x, y).0;
            if r > 246 && g.abs_diff(187) < 9 && b.abs_diff(68) < 9 {
                let source = if rect[2] >= rect[3] {
                    img.get_pixel(x, y0)
                } else {
                    img.get_pixel(x0, y)
                };
                img.put_pixel(x, y, *source);
            }
        }
    }
}

#[test]
fn live_layer_smoke_test() {
    if std::env::var_os("KOTO_LAYER_TEST").is_none() {
        return;
    }
    gtk::init().unwrap();
    let monitor = gtk::gdk::Display::default()
        .unwrap()
        .monitor_at_point(120, 150)
        .unwrap();
    let backdrop = transparent_layer(76, 36);
    backdrop.connect_draw(|_, cr| {
        cr.set_source_rgb(0., 0., 0.);
        let _ = cr.paint();
        cr.set_source_rgb(1., 1., 1.);
        cr.rectangle(38., 0., 38., 36.);
        let _ = cr.fill();
        glib::Propagation::Stop
    });
    show(&monitor, &backdrop, 114, 136);
    underlines(vec![super::Mark {
        rect: [120, 164, 62, 2],
        selected: false,
    }]);
    display(Some(Card {
        marks: vec![super::Mark {
            rect: [118, 140, 60, 20],
            selected: true,
        }],
        at: [120, 150],
        heading: crate::dictionary::ruby::split("忘れる", "わすれる"),
        detail: "Kotozumi · JMdict".into(),
        body: "to forget".into(),
    }));
    for _ in 0..12 {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    POPUP.with(|cell| assert!(cell.borrow().as_ref().unwrap().is_mapped()));
    if std::env::var_os("KOTO_TEST_PIXELS").is_some() {
        let out = std::process::Command::new("grim")
            .args(["-g", "124,148 48x20", "-"])
            .output()
            .unwrap();
        let img = image::load_from_memory(&out.stdout).unwrap().to_rgb8();
        // Verify actual composited contrast, allowing fractional scaling and
        // compositor color transforms. An opaque highlight would flatten it.
        let dark = img.get_pixel(1, 1).0;
        let light = img.get_pixel(img.width() - 2, 1).0;
        assert!(
            light[2].saturating_sub(dark[2]) > 100,
            "contrast: {dark:?} {light:?}"
        );
        assert!(dark[0] > dark[2]);
        assert!(img.pixels().any(|p| p[0] > 210 && p[1] > 120 && p[2] < 115));
    }
    backdrop.close();
    display(None);
    POPUP.with(|cell| assert!(cell.borrow().is_none()));
    UNDERLINES.with(|slot| assert!(slot.borrow().as_ref().unwrap().is_mapped()));
    underlines(vec![]);
}

#[test]
fn removes_only_painted_strokes_from_scaled_capture() {
    let amber = image::Rgb([255, 187, 68]);
    let mut img = image::RgbImage::new(100, 100);
    img.put_pixel(10, 10, amber);
    img.put_pixel(30, 41, amber);
    img.put_pixel(32, 41, image::Rgb([255; 3]));
    clean_mark(&mut img, [-50, 0], [50, 50], [-40, 20, 20, 2]);
    assert_eq!(img.get_pixel(10, 10), &amber);
    assert_eq!(img.get_pixel(30, 41).0, [0; 3]);
    assert_eq!(img.get_pixel(32, 41).0, [255; 3]);
}
