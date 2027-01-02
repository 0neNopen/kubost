//! Isolated verification. No tray, startup key, SMTC sessions, profile store,
//! foreground observation, desktop capture, or interaction with other apps.
#[path = "../tools/qr_check.rs"]
mod qr_check;
use kubost::{
    config::{Config, LocationMode, NotchShape, SurfaceMaterial},
    core::lyrics::Lyrics,
    core::{
        agents::Message,
        events::{AppEvent, MediaCommand},
        live::{Battery, Drive, Hardware, Volume},
        state::{MediaState, Mode, State, Tab, NEVER},
        timer::Control,
    },
    core::{
        state::Share,
        weather::{City, Weather, WeatherMood},
    },
    platform::{
        drag_drop::register_drop_target,
        icons::IconWorker,
        media,
        system::{PrimaryWindowState, Status},
        window::{self, Ole, Window},
    },
    shelf_store::Shelf,
    ui::{
        layout::{Hit, WIDTH},
        notch::{self, Scene},
        renderer::{live_targets, Renderer},
        ribbon::Ribbon,
        settings_window as prefs,
    },
};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{FILETIME, HWND},
    System::{
        Threading::{GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetThreadTimes},
        WindowsProgramming::{QueryProcessCycleTime, QueryThreadCycleTime},
    },
    UI::WindowsAndMessaging::*,
};
type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn status() -> Status {
    Status {
        clock: "09:41".into(),
        battery: Some(76),
        charging: false,
    }
}

// A miniature printed landscape, generated from scratch for the artwork fixture.
fn landscape(n: usize, cool: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let u = x as f32 / n as f32;
            let v = y as f32 / n as f32;
            let mut c = [239., 86. + v * 139., 61. + v * 68.];
            if (u - 0.66).hypot(v - 0.35) < 0.174 {
                c = [255., 227., 165.]
            }
            for (i, (h, a)) in [(0.52, 0.1), (0.65, 0.08), (0.8, 0.06)]
                .into_iter()
                .enumerate()
            {
                let t = u * 7.5 + i as f32 * 2.2;
                if v > h + a * (t.sin() + 0.41 * (t * 2.4).sin() + 0.08 * (t * 13.).cos()) {
                    c = [[168., 61., 53.], [91., 39., 50.], [31., 26., 40.]][i];
                }
            }
            if cool {
                c.swap(0, 2)
            }
            let grain = ((x * 131 + y * 197 + x * y * 17) % 9) as f32 - 4.;
            out.extend([c[2], c[1], c[0]].map(|x| (x + grain) as u8));
            out.push(255);
        }
    }
    out
}
// Write just our premultiplied swap-chain pixels over an opaque, neutral matte.
fn bitmap(path: &Path, bytes: &[u8], width: usize, w: usize, h: usize) -> io::Result<()> {
    let mut f = fs::File::create(path)?;
    f.write_all(b"BM")?;
    for d in [
        (54 + w * h * 4) as u32,
        0,
        54,
        40,
        w as u32,
        h as u32,
        0x00200001,
        0,
        (w * h * 4) as u32,
        0,
        0,
        0,
        0,
    ] {
        f.write_all(&d.to_le_bytes())?;
    }
    let mut out = Vec::with_capacity(w * h * 4);
    let name = path.file_stem().unwrap().to_string_lossy();
    let matte = if name.ends_with("-white") {
        [255, 255, 255]
    } else if name.ends_with("-dark") && !name.starts_with("tray") {
        [29, 22, 20]
    } else {
        [218, 207, 196]
    };
    for row in (0..h).rev() {
        let start = (row * width + (width - w) / 2) * 4;
        for px in bytes[start..start + w * 4].as_chunks::<4>().0 {
            for (channel, bg) in matte.iter().enumerate() {
                out.push((px[channel] as u32 + bg * (255 - px[3] as u32) / 255).min(255) as u8)
            }
            out.push(255);
        }
    }
    f.write_all(&out)
}
fn snap(dir: &Path, name: &str, r: &mut Ribbon, ms: u64, idle: u64) -> Outcome {
    let frame = r.state.step(ms, idle);
    let data = r.snapshot(&frame, ms, true)?;
    let (w, h) = if frame.band > 0. && frame.panel > 0. {
        (976, 476)
    } else if frame.strip > 0. || (frame.w > 240. && frame.panel == 0.) {
        (776, 96)
    } else if frame.panel > 0. {
        (976, 436)
    } else {
        (520, 96)
    };
    bitmap(&dir.join(format!("{name}.bmp")), &data, 976, w, h)?;
    // Re-render the identical frame at high DPI, preserving true contour and
    // face coverage. Never scale up raster captures or sample desktop pixels.
    if matches!(name, "live-timer" | "live-agent-done")
        || name.starts_with("kubo-")
        || name.starts_with("sliver-")
        || name.starts_with("phones-")
        || matches!(
            name,
            "05-centered-60"
                | "08-full-rest"
                | "10-low-beat"
                | "12-critical-beat"
                | "07b-shimmer-wrap"
                | "11-low-rest"
                | "13-critical-rest"
        )
    {
        let scene = Scene {
            frame: &frame,
            status: &r.status,
            media: &r.media,
            shelf: &r.shelf,
            tab: r.state.tab,
            hover: None,
            drag: false,
        };
        let mut detail = Renderer::new(Default::default(), WIDTH, 38., 6., true)?;
        if let Some(key) = r.media.thumbnail_key.as_ref() {
            detail.upload(key.into(), 128, 128, &landscape(128, false))?;
        }
        let px = detail.draw(true, |c| notch::draw(c, &scene))?;
        bitmap(
            &dir.join(format!("detail-{name}.bmp")),
            &px,
            detail.width as usize,
            if frame.w > 190. { 1416 } else { 1128 },
            228,
        )?;
    };
    Ok(())
}
fn captures(dir: &Path) -> Outcome {
    let temp = tempfile::tempdir()?;
    let mut r = Ribbon::create(Config::default(), status(), Shelf::default(), 1, 2., true)?;
    snap(dir, "01-boot-line", &mut r, 195, 0)?;
    snap(dir, "02-boot-unfold", &mut r, 383, 0)?;
    snap(dir, "03-boot-blink", &mut r, 548, 0)?;
    snap(dir, "03b-boot-hop", &mut r, 603, 0)?;
    snap(dir, "03c-boot-glance", &mut r, 849, 0)?;
    r.state.step(1130, 0);
    snap(dir, "04-active", &mut r, 1700, 0)?;

    r.set_status(
        1800,
        Status {
            battery: Some(60),
            ..status()
        },
    );
    snap(dir, "05-centered-60", &mut r, 1800, 0)?;
    for (ms, name, level, charging, offset) in [
        (2000, "06-charging-surge", 85, true, 445),
        (3000, "07-full-shimmer", 100, true, 590),
        (3900, "07b-shimmer-wrap", 100, true, 0),
        (4200, "08-full-rest", 100, true, 0),
        (4500, "09-boundary-20", 20, false, 0),
        (5000, "10-low-beat", 18, false, 120),
        (5700, "11-low-rest", 18, false, 0),
        (6000, "12-critical-beat", 8, false, 435),
        (6700, "13-critical-rest", 8, false, 0),
    ] {
        r.set_status(
            ms,
            Status {
                battery: Some(level),
                charging,
                ..status()
            },
        );
        snap(dir, name, &mut r, ms + offset, 0)?;
    }
    r.set_status(7000, status());

    r.state.window_state = PrimaryWindowState::Maximized;
    r.state.step(7100, 0);
    for (t, level, charging, name) in [
        (7600, 100, true, "sliver-full"),
        (9100, 60, false, "sliver-60"),
        (9900, 8, false, "sliver-critical"),
    ] {
        r.set_status(
            t,
            Status {
                battery: Some(level),
                charging,
                ..status()
            },
        );
        snap(dir, name, &mut r, t + 1150, 0)?;
    }
    r.state.window_state = PrimaryWindowState::Normal;
    r.set_status(12000, status());
    r.state.step(12000, 12000);
    snap(dir, "14-kubo", &mut r, 12500, 12500)?;
    r.set_status(
        13000,
        Status {
            clock: "23:18".into(),
            ..status()
        },
    );
    snap(dir, "kubo-night", &mut r, 13000, 13000)?;
    r.set_status(
        21000,
        Status {
            battery: Some(17),
            ..status()
        },
    );
    snap(dir, "20-kubo-low", &mut r, 21120, 21120)?;
    r.set_status(
        22500,
        Status {
            battery: Some(8),
            ..status()
        },
    );
    snap(dir, "21-kubo-critical", &mut r, 22620, 22620)?;
    r.set_status(23000, status());
    // Deterministic seeds enter each real scheduler gesture on its deadline.
    for (seed, name, offset) in [
        (5, "kubo-look", 175),
        (5, "kubo-blink", 260),
        (1, "kubo-turn", 91),
        (2, "kubo-double", 80),
    ] {
        r.state = State::new(Config::default(), seed);
        r.state.battery(0, r.status.battery, r.status.charging);
        r.state.step(24000, 24000);
        let t = r.state.next;
        r.state.step(t, t);
        snap(dir, name, &mut r, t + offset, t + offset)?;
    }
    r.state = State::new(Config::default(), 1);
    r.state.battery(0, r.status.battery, r.status.charging);
    snap(dir, "kubo-rest", &mut r, 34000, 34000)?;
    for (name, n, charging, t, offset) in [
        ("kubo-charging", 76, true, 35000, 400),
        ("kubo-full", 100, true, 36000, 550),
        ("kubo-low", 18, false, 37500, 120),
        ("kubo-critical", 8, false, 38500, 120),
    ] {
        r.set_status(
            t,
            Status {
                battery: Some(n),
                charging,
                ..status()
            },
        );
        snap(dir, name, &mut r, t + offset, t + offset)?;
    }
    r.set_status(40000, status());
    r.state.step(180000, 180000);
    snap(dir, "kubo-sleep", &mut r, 180600, 180600)?;
    let wake = r.state.next;
    r.state.step(wake, wake);
    snap(dir, "kubo-dream", &mut r, wake + 425, wake + 425)?;
    r.state = State::new(Config::default(), 1);
    r.state.battery(0, r.status.battery, r.status.charging);
    r.state.step(181000, 0);
    let cover = landscape(128, false);
    let key = "media:thumb:probe";
    r.upload(key.into(), 128, 128, cover)?;
    r.track(
        182000,
        MediaState {
            title: media::clean("Tidal Light — Google Chrome"),
            artist: media::clean("Juniper Vale | Brave.UserData.Profile1"),
            thumbnail_key: Some(key.into()),
            has_session: true,
            is_playing: true,
            external: false,
            timeline: Some((86000, 233000)),
        },
    );
    let session = r.media.clone();
    r.state.step(182000, 0);
    snap(dir, "23-media-clock", &mut r, 182635, 0)?;
    r.state.step(182640, 12000);
    snap(dir, "phones-listening", &mut r, 182900, 12260)?;
    let mut next = session.clone();
    next.title = "Harbor Lights".into();
    r.track(183000, next);
    snap(dir, "phones-nod", &mut r, 183110, 12500)?;
    r.state.window_state = PrimaryWindowState::Maximized;
    r.state.step(183200, 0);
    snap(dir, "sliver-playing", &mut r, 183700, 0)?;
    r.state.window_state = PrimaryWindowState::Normal;
    r.state.step(184000, 0);
    r.state.config.show_synced_lyrics = true;
    r.state.lyrics.lines=Lyrics::parse("[01:24.00]The last ferry crosses the bay\n[01:30.00]Paper lanterns mark our way\n[01:41.00]One by one the windows brighten");
    r.state.step(184500, 0);
    snap(dir, "lyrics-compact", &mut r, 185000, 0)?;
    r.state.step(187000, 0);
    snap(dir, "lyrics-transition", &mut r, 187110, 0)?;
    r.state.open(Tab::Music);
    r.state.step(187400, 0);
    snap(dir, "lyrics-expanded", &mut r, 188000, 0)?;
    r.state.config.show_synced_lyrics = false;
    r.state.step(188100, 0);
    snap(dir, "24-music", &mut r, 188600, 0)?;
    r.track(
        194000,
        MediaState {
            title: "Morning Light".into(),
            artist: media::clean("MSEdge"),
            has_session: true,
            ..Default::default()
        },
    );
    snap(dir, "25-no-art", &mut r, 194600, 0)?;
    r.track(195000, MediaState::default());
    snap(dir, "26-no-session", &mut r, 195000, 0)?;
    r.state.open(Tab::Shelf);
    snap(dir, "27-empty-shelf", &mut r, 195010, 0)?;
    let files =
        ["Coast.bmp", "Brief.txt", "Field recordings.zip", "Dusk.bmp"].map(|n| temp.path().join(n));
    for (i, path) in files.iter().enumerate() {
        if i == 0 || i == 3 {
            bitmap(path, &landscape(256, i == 3), 256, 256, 256)?;
        } else {
            fs::File::create(path)?.set_len(if i == 1 { 4382 } else { 1887437 })?;
        }
    }
    r.shelf.add(files.to_vec());
    r.shelf.save(temp.path())?;
    let (tx, rx) = mpsc::channel();
    let icons = IconWorker::spawn(r.window.hwnd, tx);
    icons.request_icons(files.to_vec());
    for expected in &files {
        let AppEvent::IconLoaded {
            path,
            width,
            height,
            bgra,
        } = rx.recv_timeout(Duration::from_secs(8))?
        else {
            return Err("missing Shell icon".into());
        };
        assert_eq!(&path, expected);
        if kubost::platform::icons::raster(&path) {
            assert_eq!((width, height), (96, 96));
            r.upload(path.clone(), width, height, bgra.clone())?;
        }
        assert!(width > 0 && height > 0);
        assert_eq!(bgra.len(), (width * height * 4) as usize);
    }
    // Keep native paper glyphs deterministic for non-image fixtures.
    r.hover = Some(Hit::Remove(1));
    snap(dir, "28-shelf", &mut r, 196000, 0)?;
    r.shelf.toggle_select(0);
    r.shelf.toggle_select(2);
    snap(dir, "29-shelf-multiple", &mut r, 196050, 0)?;
    r.shelf.select_all();
    snap(dir, "30-shelf-all", &mut r, 196100, 0)?;
    assert!(!r.shelf.remove_or_clear(196120));
    snap(dir, "31-shelf-confirm", &mut r, 196150, 0)?;
    r.shelf.deselect_all();
    r.hover = None;
    r.state.drag(true, 196200);
    snap(dir, "32-drop", &mut r, 196500, 0)?;
    r.state.dropped(196600);
    snap(dir, "32b-drop-joy", &mut r, 196875, 0)?;
    r.state.close();
    r.state.open(Tab::Shelf);
    for (i, (name, n, charging)) in [
        ("33-header-charging", 72, true),
        ("34-header-low", 17, false),
        ("35-header-critical", 9, false),
    ]
    .into_iter()
    .enumerate()
    {
        let now = 197000 + i as u64 * 100;
        r.set_status(
            now,
            Status {
                battery: Some(n),
                charging,
                ..status()
            },
        );

        snap(dir, name, &mut r, now, 0)?;
    }
    phase_three(dir, &mut r)?;
    phase_three_b(dir, &mut r)?;
    phase_four(dir, &mut r)?;
    phase_five(dir, &mut r, temp.path())?;
    let win = Window::settings()?;
    let mut renderer = Renderer::new(win.hwnd, prefs::W, prefs::H, 2., false)?;
    let panel_status = Status {
        battery: Some(84),
        ..status()
    };
    let cfg = Config::default();
    for (page, name) in prefs::PAGES.into_iter().zip([
        "36-general",
        "37-appearance",
        "38-music",
        "39-shelf",
        "sky-auto",
        "live-settings",
        "40-about",
    ]) {
        let panel = prefs::Panel::on(page);
        let view = prefs::View {
            city: r.state.sky.city.as_ref(),
            cfg: &cfg,
            status: &panel_status,
            media: &session,
            count: r.shelf.entries.len(),
            startup: false,
        };
        let data = renderer.draw(true, |c| panel.draw(c, &view, 0))?;
        bitmap(&dir.join(format!("{name}.bmp")), &data, 1280, 1280, 920)?;
    }
    let mut panel = prefs::Panel::on(prefs::Page::Appearance);
    for name in [
        "41-preview-wake",
        "42-preview-listening",
        "43-preview-sleep",
    ] {
        panel.replay(0);
        let view = prefs::View {
            city: r.state.sky.city.as_ref(),
            cfg: &cfg,
            status: &panel_status,
            media: &session,
            count: 4,
            startup: false,
        };
        let data = renderer.draw(true, |c| panel.draw(c, &view, 675))?;
        bitmap(&dir.join(format!("{name}.bmp")), &data, 1280, 1280, 920)?;
    }
    for (name, page) in [
        ("sky-manual", prefs::Page::Sky),
        ("city-list", prefs::Page::Sky),
        ("appearance-glass", prefs::Page::Appearance),
    ] {
        let cfg = Config {
            location_mode: LocationMode::Manual,
            material: SurfaceMaterial::LiquidGlass,
            notch_shape: NotchShape::Floating,
            ..Config::default()
        };
        let mut panel = prefs::Panel::on(page);
        panel.picker = name == "city-list";
        let view = prefs::View {
            cfg: &cfg,
            city: r.state.sky.city.as_ref(),
            status: &panel_status,
            media: &session,
            count: 4,
            startup: false,
        };
        let data = renderer.draw(true, |c| panel.draw(c, &view, 0))?;
        bitmap(&dir.join(format!("{name}.bmp")), &data, 1280, 1280, 920)?;
    }
    // Composite the actual bottom-up alpha tray DIBs on synthetic taskbars.
    for (light, name, matte) in [(false, "tray-dark", 24), (true, "tray-light", 244)] {
        for size in [16_usize, 20, 32] {
            let dib = kubost::platform::brand_icon::tray_bitmap_at(light, size);
            let mut pixels = Vec::new();
            for row in dib[40..40 + size * size * 4].chunks_exact(size * 4).rev() {
                for p in row.as_chunks::<4>().0 {
                    let alpha = u32::from(p[3]);
                    let v = (u32::from(p[0]) * alpha + matte * (255 - alpha)) / 255;
                    pixels.extend([v as u8, v as u8, v as u8, 255]);
                }
            }
            let base = if size == 32 {
                name.to_string()
            } else {
                format!("{name}-{size}")
            };
            bitmap(&dir.join(format!("{base}.bmp")), &pixels, size, size, size)?;
        }
    }
    Ok(())
}
fn sample_sky(mood: WeatherMood) -> Weather {
    Weather {
        mood,
        temp: if mood == WeatherMood::ClearDay {
            32
        } else {
            26
        },
        feels: 29,
        high: 33,
        low: 23,
        offset: 420,
        code: if mood == WeatherMood::Rain { 63 } else { 0 },
    }
}
fn phase_three(dir: &Path, r: &mut Ribbon) -> Outcome {
    use WeatherMood::*;
    r.set_status(200000, status());
    for (shape, a) in [
        (NotchShape::Attached, "attached"),
        (NotchShape::Floating, "floating"),
    ] {
        for (material, b) in [
            (SurfaceMaterial::Obsidian, "obsidian"),
            (SurfaceMaterial::LiquidGlass, "glass"),
        ] {
            r.state = State::new(
                Config {
                    notch_shape: shape,
                    material,
                    ..Config::default()
                },
                1,
            );
            r.state.battery(0, Some(76), false);
            r.state.step(2000, 0);
            for matte in ["dark", "white"] {
                snap(dir, &format!("{a}-{b}-{matte}"), r, 2500, 0)?;
            }
        }
    }
    r.state.window_state = PrimaryWindowState::Maximized;
    r.state.step(3000, 0);
    snap(dir, "floating-sliver", r, 3500, 0)?;
    r.state.window_state = PrimaryWindowState::Normal;
    r.state.pointer_x = 42.;
    r.state.step(4100, 0);
    r.state.over(4700);
    snap(dir, "hover-glint", r, 4750, 0)?;
    r.state.open(Tab::Shelf);
    r.state.step(5000, 0);
    r.state.pointer_x = 156.;
    r.state.drag(true, 5600);
    snap(dir, "magnet", r, 5900, 0)?;
    r.state.dropped(6000);
    snap(dir, "ripple", r, 6180, 0)?;
    r.state.open(Tab::Shelf);
    r.state.share = Some(Share::new(
        "http://192.0.2.27:41826/t/0123456789abcdef0123456789abcdef".into(),
    ));
    r.state.share.as_mut().unwrap().files = r.shelf.entries.len();
    snap(dir, "qr-transfer", r, 7000, 0)?;
    r.state.share.as_mut().unwrap().count = 1;
    r.state.share.as_mut().unwrap().seconds = 281;
    r.state.received(7200);
    snap(dir, "qr-received", r, 7400, 0)?;
    r.state.share = None;
    r.state.sky.city = Some(City::curated(0));
    r.state.open(Tab::Weather);
    for (name, mood) in [
        ("day", ClearDay),
        ("clouds", Cloudy),
        ("fog", Fog),
        ("rain", Rain),
        ("storm", Storm),
        ("night", ClearNight),
    ] {
        r.state.sky.weather = Some(sample_sky(mood));
        snap(dir, &format!("weather-{name}"), r, 11200, 0)?;
    }
    r.state.close();
    r.state.step(13000, 15000);
    for (name, mood) in [("sunglasses", ClearDay), ("umbrella", Rain)] {
        r.state.sky.weather = Some(sample_sky(mood));
        snap(dir, &format!("kubo-{name}"), r, 14740, 16740)?;
    }
    r.state.open(Tab::Prayer);
    r.state.sky.weather = None;
    for (i, (name, minute)) in [
        ("dawn", 302),
        ("noon", 711),
        ("dusk", 1065),
        ("night", 1247),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 2 {
            r.state.config.material = SurfaceMaterial::Obsidian;
            r.state.config.notch_shape = NotchShape::Attached;
        }
        let now = 17000 + i as u64 * 1000;
        r.status.clock = kubost::core::prayer::hhmm(minute);
        r.state
            .update_prayer(now, 20000 * 1440 + minute as i64 - 420);
        r.state.step(now, 0);
        snap(dir, &format!("prayer-{name}"), r, now + 750, 0)?;
    }
    r.state.close();
    let t = r.state.sky.prayer.as_ref().unwrap().today[3];
    for (i, (name, minute)) in [("pre-adhan", t - 8), ("prayer-arrival", t)]
        .into_iter()
        .enumerate()
    {
        let now = 22000 + i as u64 * 1000;
        r.status.clock = kubost::core::prayer::hhmm(minute);
        r.state
            .update_prayer(now, 20000 * 1440 + minute as i64 - 420);
        r.state.step(now, 0);
        snap(dir, name, r, now + 600, 0)?;
    }
    Ok(())
}
fn fixture(args: &[&str]) -> Message {
    Message::parse(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>()).unwrap()
}
// The receiver is another copy of this example. It never looks up a product
// window or accepts a target from the command line, even on the error path.
fn receive_fixtures() -> Outcome {
    let window = Window::overlay(1., true)?;
    let inbox = kubost::platform::agents::bind(window.hwnd);
    window::schedule(window.hwnd, 0, 5000);
    println!("{}", window.hwnd.0 as usize);
    io::stdout().flush()?;
    for expected in ipc_fixtures() {
        loop {
            if let Ok(msg) = inbox.try_recv() {
                if msg != expected {
                    return Err("IPC fixture mismatch".into());
                }
                break;
            }
            unsafe {
                let mut m = MSG::default();
                if GetMessageW(&mut m, None, 0, 0).0 <= 0 || m.message == WM_TIMER {
                    return Err("IPC fixture timeout".into());
                }
                DispatchMessageW(&m);
            }
        }
    }
    Ok(())
}
fn verify_ipc() -> Outcome {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
    };
    let mut child = Command::new(env::current_exe()?)
        .arg("--ipc-receiver")
        .stdout(Stdio::piped())
        .spawn()?;
    let sent = (|| -> Outcome {
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line)?;
        let target = HWND(line.trim().parse::<usize>()? as _);
        for message in ipc_fixtures() {
            let mut owner = 0;
            unsafe {
                GetWindowThreadProcessId(target, Some(&mut owner));
            }
            if owner != child.id() || !kubost::platform::agents::send_to(target, &message) {
                return Err("IPC fixture delivery failed".into());
            }
        }
        Ok(())
    })();
    let status = child.wait()?;
    sent?;
    if !status.success() {
        return Err("IPC fixture receiver failed".into());
    }
    println!("WM_COPYDATA notify / agent / clear passed between two isolated probe processes");
    Ok(())
}
fn ipc_fixtures() -> [Message; 3] {
    let agent = fixture(&[
        "--agent",
        "Codex",
        "--state",
        "working",
        "--step",
        "3/5",
        "--summary",
        "Checking tests",
    ]);
    let notice = fixture(&[
        "--notify",
        "Build ready",
        "--tone",
        "success",
        "--detail",
        "All tests passed",
    ]);
    [agent, notice, fixture(&["--clear-agent", "Codex"])]
}
fn phase_five(dir: &Path, r: &mut Ribbon, temp: &Path) -> Outcome {
    use kubost::{core::state::ShareMode, ui::layout::QR_CARD};
    let more = ["Harbor.bmp", "Notebook.md"].map(|n| temp.join(n));
    bitmap(&more[0], &landscape(200, true), 200, 200, 200)?;
    fs::write(&more[1], "Synthetic note")?;
    r.shelf.add(more.to_vec());
    assert_eq!(r.shelf.entries.len(), 6);
    let (tx, rx) = mpsc::channel();
    let icons = IconWorker::spawn(r.window.hwnd, tx);
    icons.request_icons(
        r.shelf
            .entries
            .iter()
            .map(|e| e.path.clone())
            .filter(|p| kubost::platform::icons::raster(p))
            .collect(),
    );
    for _ in 0..3 {
        let AppEvent::IconLoaded {
            path,
            width: 96,
            height: 96,
            bgra,
        } = rx.recv_timeout(Duration::from_secs(5))?
        else {
            return Err("Missing WIC thumbnail".into());
        };
        r.upload(path, 96, 96, bgra)?;
    }
    println!("Shelf: three 96x96 WIC thumbnails decoded from temporary rasters");
    r.shelf.deselect_all();
    r.hover = None;
    r.status = status();
    for (material, name) in [
        (SurfaceMaterial::LiquidGlass, "glass"),
        (SurfaceMaterial::Obsidian, "obsidian"),
    ] {
        r.shelf.scroll(-4);
        r.state = State::new(
            Config {
                material,
                ..Default::default()
            },
            1,
        );
        r.state.open(Tab::Shelf);
        r.state.step(2000, 0);
        snap(dir, &format!("shelf-six-{name}"), r, 3000, 0)?;
        r.shelf.scroll(4);
        assert_eq!(r.shelf.first, 2);
        snap(dir, &format!("shelf-last-{name}"), r, 3100, 0)?;
    }
    for (name, url, mode, n) in [
        ("wifi", qr_check::LAN, ShareMode::Wifi, 33usize),
        ("internet", qr_check::HTTPS, ShareMode::Internet, 45),
    ] {
        let mut view = Share::new(url.into());
        view.mode = mode;
        view.files = if mode == ShareMode::Wifi { 6 } else { 2 };
        view.selected = mode == ShareMode::Internet;
        view.seconds = 288;
        r.state.share = Some(view);
        let frame = r.state.step(4000, 0);
        let pixels = r.snapshot(&frame, 4000, true)?;
        bitmap(
            &dir.join(format!("shelf-qr-{name}.bmp")),
            &pixels,
            976,
            976,
            436,
        )?;
        // Read back physical foreground pixels, never the encoder's bit array.
        let pitch = 270 / (n + 8);
        let (cx, cy) = QR_CARD.center();
        let left = (cx * 2. - (pitch * n) as f32 / 2.).round() as usize;
        let top = (cy * 2. - (pitch * n) as f32 / 2.).round() as usize;
        let decoded = qr_check::decode(n, |x, y| {
            let i = ((top + y * pitch + pitch / 2) * 976 + left + x * pitch + pitch / 2) * 4;
            assert_eq!(pixels[i + 3], 255);
            pixels[i + 1] < 128
        });
        assert_eq!(decoded, url.as_bytes());
        println!(
            "Independent QR decode {name} v{}-M · {} bytes · all RS syndromes zero · {}",
            (n - 17) / 4,
            decoded.len(),
            String::from_utf8(decoded)?
        );
    }
    r.state.share = Some(Share::pending(ShareMode::Internet, 2, true));
    snap(dir, "shelf-connecting", r, 4100, 0)?;
    r.state.share.as_mut().unwrap().error = Some("cloudflared not found");
    snap(dir, "shelf-missing", r, 4200, 0)?;
    r.state = State::new(Config::default(), 1);
    r.state.step(2000, 0);
    for (name, text) in [
        ("link", "https://fixture.invalid/"),
        ("note", "Sample note"),
    ] {
        r.state.live.beam(5000, text, true);
        r.state.step(5000, 0);
        snap(dir, &format!("shelf-beam-{name}"), r, 5700, 0)?;
    }
    Ok(())
}

fn phase_four(dir: &Path, r: &mut Ribbon) -> Outcome {
    for (material, surface) in [
        (SurfaceMaterial::Obsidian, "obsidian"),
        (SurfaceMaterial::LiquidGlass, "glass"),
    ] {
        for (name, minute, next, tomorrow) in [
            ("before-subuh", 194, 0, false),
            ("before-ashar", 806, 2, false),
            ("after-isya", 1314, 0, true),
        ] {
            r.state = State::new(
                Config {
                    material,
                    ..Default::default()
                },
                1,
            );
            r.state.sky.city = Some(City::curated(0));
            r.status.clock = kubost::core::prayer::hhmm(minute);
            r.state
                .update_prayer(2000, 20005 * 1440 + i64::from(minute) - 420);
            let p = r.state.sky.prayer.as_ref().unwrap();
            assert_eq!((p.next, p.tomorrow), (next, tomorrow));
            if tomorrow {
                assert_eq!((p.time, p.remaining), (241, 367));
            }
            r.state.open(Tab::Prayer);
            r.state.step(2000, 0);
            snap(dir, &format!("astrolabe-{surface}-{name}"), r, 2800, 0)?;
        }
    }
    r.status = status();
    let (title, artist) =
        media::parse_external_media_title("player.exe", "Harbor, Fixture").unwrap();
    assert_eq!((&*title, &*artist), ("Harbor", "Fixture"));
    assert!(media::parse_external_media_title("chrome.exe", "Harbor, Fixture").is_none());
    r.state = State::new(
        Config {
            show_synced_lyrics: true,
            ..Default::default()
        },
        1,
    );
    let cover = "media:thumb:synthetic";
    r.upload(cover.into(), 128, 128, landscape(128, false))?;
    r.track(
        2000,
        MediaState {
            title,
            artist,
            has_session: true,
            is_playing: true,
            external: true,
            thumbnail_key: Some(cover.into()),
            ..Default::default()
        },
    );
    r.state.lyrics.lines =
        Lyrics::parse("[00:00.00]Synthetic first line\n[00:05.00]Synthetic next line");
    r.state.open(Tab::Music);
    r.state.step(2000, 0);
    snap(dir, "external-player", r, 2800, 0)?;
    let mut fixture = r.media.clone();
    assert!(fixture.timeline.is_none());
    fixture.is_playing = false;
    r.track(2900, fixture.clone());
    assert_eq!(r.state.lyrics.position(6000, false).unwrap().0, 900);
    fixture.is_playing = true;
    r.track(6000, fixture);
    assert_eq!(r.state.lyrics.position(6200, true).unwrap().0, 1100);
    r.track(6300, Default::default());
    for (name, w, h, floating, top, lean, slide) in [
        ("attached", 156., 32., 0., 0., 0., 0.),
        ("island", 156., 32., 1., 7., 0., 0.),
        ("sliver", 104., 11., 0., 0., 0., 0.),
        ("floating-sliver", 118., 10., 1., 4., 0., 0.),
        ("lean", 460., 206., 0., 0., 4., 0.),
        ("slide", 460., 224., 1., 7., -4., 0.35),
    ] {
        r.state = State::new(Config::default(), 1);
        let mut frame = r.state.step(2000, 0);
        frame.glass = true;
        frame.w = w;
        frame.h = h;
        frame.floating = floating;
        frame.top = top;
        frame.slide = slide;
        frame.lean = lean;
        frame.slim = if h <= 11. { 1. } else { 0. };
        frame.panel = if h > 100. { 1. } else { 0. };
        let pixels = r.snapshot(&frame, 2000, true)?;
        let gpu = r.gpu.as_mut().unwrap();
        let outside = gpu.check_glass_mask(&frame, &pixels)?;
        println!("Composition clip {name} outside={outside}");
        assert_eq!(outside, 0);
        bitmap(
            &dir.join(format!("clip-{name}-white.bmp")),
            &pixels,
            gpu.width as usize,
            gpu.width as usize,
            ((h + top + 6.) * 2.) as usize,
        )?;
    }
    Ok(())
}

fn phase_three_b(dir: &Path, r: &mut Ribbon) -> Outcome {
    let [agent, notice, _] = ipc_fixtures();
    assert!(Message::parse(&["--notify".into(), "x".repeat(4097)]).is_none());
    assert!(
        Message::drop_file("../Codex.json", br#"{"name":"Codex","state":"done"}"#, 0, 0).is_none()
    );
    assert_eq!(kubost::core::live::letters(16).collect::<String>(), "E");
    assert_eq!(kubost::core::live::battery_percent(&[101]), None);
    verify_ipc()?;
    r.status = status();
    r.state = State::new(Default::default(), 1);
    r.state.battery(0, Some(76), false);
    r.media = MediaState::default();
    r.state.step(1800, 0);
    let id = Volume {
        letter: 'E',
        serial: 123,
    };
    let drive = Hardware::Drives {
        mask: 16,
        attached: true,
        items: vec![Drive {
            id,
            label: "Studio".into(),
        }],
    };
    let battery = Hardware::Batteries(vec![Battery {
        id: "fixture".into(),
        name: "Studio Headset".into(),
        level: 85,
    }]);
    r.state.live.hardware(2300, drive.clone());
    snap(dir, "live-usb", r, 2500, 0)?;
    r.state.live.hardware(
        2550,
        Hardware::Drives {
            mask: 16,
            attached: true,
            items: vec![Drive {
                id,
                label: "Field recordings 2026".into(),
            }],
        },
    );
    snap(dir, "live-long-usb", r, 2550, 0)?;
    r.state.live.hardware(2600, Hardware::Ejected(id, false));
    snap(dir, "live-busy", r, 2700, 0)?;
    r.state.live.hardware(2800, Hardware::Ejected(id, true));
    snap(dir, "live-ejected", r, 2900, 0)?;
    r.state.live.caps(3000, true);
    snap(dir, "live-caps-on", r, 3150, 0)?;
    r.state.live.caps(3300, false);
    snap(dir, "live-caps-off", r, 3400, 0)?;
    r.state.live.hardware(3500, battery.clone());
    snap(dir, "live-bluetooth", r, 3700, 0)?;
    r.state.live.hardware(
        3750,
        Hardware::Batteries(vec![Battery {
            id: "long".into(),
            name: "Wireless Studio Headset Pro".into(),
            level: 12,
        }]),
    );
    snap(dir, "live-long-bluetooth", r, 3750, 0)?;
    r.state.live.message(3800, 0, agent.clone());
    snap(dir, "live-agent-working", r, 4000, 0)?;
    for (i, state) in ["waiting", "error", "done"].into_iter().enumerate() {
        let now = 5000 + i as u64 * 1000;
        r.state
            .live
            .message(now, 0, fixture(&["--agent", "Codex", "--state", state]));
        snap(dir, &format!("live-agent-{state}"), r, now + 360, 0)?;
    }
    r.state.live.message(8400, 0, notice);
    snap(dir, "live-notify", r, 8500, 0)?;
    r.state.live.timer.apply(Control::Sleep, 10000);
    r.state.live.timer.apply(Control::Toggle, 10000);
    snap(dir, "live-timer", r, 388000, 0)?;
    r.track(
        388010,
        MediaState {
            has_session: true,
            is_playing: true,
            title: "Fixture".into(),
            ..Default::default()
        },
    );
    r.state.step(388010, 0);
    snap(dir, "live-timer-music", r, 388600, 0)?;
    assert_eq!(r.state.next, 389000);
    r.track(388650, MediaState::default());
    r.state.step(400000, 0);
    r.state.step(401000, 0);
    assert_eq!(
        r.state.live.finish(1510000, true),
        Some(MediaCommand::TogglePlayPause)
    );
    assert_eq!(r.state.live.finish(1510001, true), None);
    snap(dir, "live-sleep-done", r, 1510550, 0)?;
    r.state.live.timer.apply(Control::Toggle, 1520000);
    assert_eq!(r.state.live.finish(3020000, false), None);
    snap(dir, "live-timer-done", r, 3020550, 0)?;
    for (material, name) in [
        (SurfaceMaterial::Obsidian, "obsidian"),
        (SurfaceMaterial::LiquidGlass, "glass"),
    ] {
        r.state = State::new(
            Config {
                material,
                ..Default::default()
            },
            1,
        );
        r.state.open(Tab::Live);
        r.state.step(2000, 0);
        snap(dir, &format!("live-idle-{name}"), r, 2600, 0)?;
        r.state.live.timer.apply(Control::Toggle, 3000);
        r.state.live.timer.apply(Control::Sleep, 3000);
        r.state.live.hardware(3500, drive.clone());
        r.state.live.hardware(3600, battery.clone());
        r.state.live.message(3700, 0, agent.clone());
        snap(dir, &format!("live-active-{name}"), r, 381000, 0)?;
    }
    Ok(())
}
// Report UI costs separately to diagnose process-time quanta without
// subtracting worker or driver activity from the strict process gate.
fn counters(ui: bool) -> Outcome<(u64, u64)> {
    let mut cycles = 0;
    let mut birth = FILETIME::default();
    let mut exit = birth;
    let mut kernel = birth;
    let mut user = birth;
    unsafe {
        if ui {
            GetThreadTimes(
                GetCurrentThread(),
                &mut birth,
                &mut exit,
                &mut kernel,
                &mut user,
            )?;
            QueryThreadCycleTime(GetCurrentThread(), &mut cycles)?;
        } else {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut birth,
                &mut exit,
                &mut kernel,
                &mut user,
            )?;
            QueryProcessCycleTime(GetCurrentProcess(), &mut cycles)?;
        }
    }
    let ticks = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) | v.dwLowDateTime as u64;
    Ok((ticks(kernel) + ticks(user), cycles))
}
fn pump(r: &mut Ribbon, base: u64, idle: u64, duration: u64) -> Outcome<u64> {
    let mut wakes = 0;
    let clock = Instant::now();
    loop {
        let elapsed = clock.elapsed().as_millis() as u64;
        if elapsed >= duration {
            break;
        }
        let now = base + elapsed;
        // Exercise the production idle API while keeping expression timing synthetic.
        if !r.state.hidden() {
            let _ = std::hint::black_box(kubost::platform::system::idle_ms());
        }
        let deadline = r.advance(now, idle + elapsed)?;
        window::schedule(r.window.hwnd, now, deadline.min(base + duration));
        unsafe {
            let mut m = MSG::default();
            if GetMessageW(&mut m, None, 0, 0).0 <= 0 {
                return Err("unexpected quit".into());
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
            wakes += 1;
        }
    }
    window::schedule(r.window.hwnd, base + duration, NEVER);
    // A delayed WM_TIMER can skip the end of a surge or spring. Always
    // evaluate the exact boundary, including the end of measured intervals
    // where the zero-redraw assertion must still hold.
    r.advance(base + duration, idle + duration)?;
    Ok(wakes)
}
fn measure(r: &mut Ribbon, base: u64, idle: u64, label: &str) -> Outcome {
    println!("sample {label}");
    io::stdout().flush()?;
    let count = r.frames;
    let start = Instant::now();
    let (before, cycles) = counters(false)?;
    let (ui, ui_cycles) = counters(true)?;
    let wakes = pump(r, base, idle, if label == "Critical" { 3000 } else { 5000 })?;
    let (ui_after, ui_end) = counters(true)?;
    let (after, end) = counters(false)?;
    println!(
        "{label} elapsed={} ms cpu={:.4} ms draws={} messages={wakes} ui_ms={:.4} process_cycles={} ui_cycles={}",
        start.elapsed().as_millis(),
        (after - before) as f64 / 10000.,
        r.frames - count,
        (ui_after - ui) as f64 / 10000.,
        end - cycles,
        ui_end - ui_cycles
    );
    assert_eq!(count, r.frames);
    Ok(())
}
fn verify_panel(r: &mut Ribbon, now: u64) -> Outcome {
    let base = live_targets();
    let before = r.gpu.as_ref().unwrap().memory()?;
    let mut draws = 0;
    for _ in 0..5 {
        let mut p = prefs::ControlPanel::new()?;
        let hwnd = p.window.hwnd;
        for page in prefs::PAGES {
            p.panel = prefs::Panel::on(page);
            let view = prefs::View::new(r, false);
            assert_eq!(p.update(&view, 0)?, NEVER);
            assert_eq!(live_targets(), base + 1);
            let frames = p.frames;
            assert_eq!(p.update(&view, 5000)?, NEVER);
            assert_eq!(frames, p.frames);
        }
        draws += p.frames;
        drop(p);
        r.request_trim(now);
        assert_eq!(live_targets(), base);
        assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
    }
    let after = r.gpu.as_ref().unwrap().memory()?;
    println!("Control Panel: 5 open/close cycles, {draws} page draws, 0 extra resting draws, 0 retained panel HWNDs, targets before={base} during={} after={}",base+1,live_targets());
    println!("Process DXGI before panel={before:?} after close={after:?} bytes (local, non-local)");
    Ok(())
}
fn live(stress: bool) -> Outcome {
    let mut r = Ribbon::create(
        Config::default(),
        status(),
        Shelf::default(),
        1,
        window::dpi(),
        true,
    )?;
    println!("DXGI adapter {}", r.gpu.as_ref().unwrap().adapter_name()?);
    let (tx, _rx) = mpsc::channel();
    let _drop = register_drop_target(r.window.hwnd, tx.clone())?;
    let drops = tempfile::tempdir()?;
    let _watch = kubost::platform::agents::Watcher::start(
        drops.path().to_owned(),
        tx.clone(),
        r.window.hwnd,
    )
    .ok_or("watch creation failed")?;
    // The worker is idle. Never submit real hardware work or register raw input.
    let _devices = kubost::platform::hardware::Worker::new(r.window.hwnd, tx.clone());
    let _icons = IconWorker::spawn(r.window.hwnd, tx);
    if stress {
        r.state.config.material = SurfaceMaterial::LiquidGlass;
        r.state.config.notch_shape = NotchShape::Floating;
    }
    if !stress {
        pump(&mut r, 0, 0, 2650)?;
        assert_eq!(r.state.mode, Mode::Active);
        measure(&mut r, 2650, 2650, "Active")?;
        for (start, name, level, charging, settle) in [
            (8000, "Charging", 72, true, 1200),
            (15000, "Full", 100, true, 1400),
            (22000, "Low", 19, false, 850),
            (29000, "Critical", 9, false, 850),
        ] {
            r.set_status(
                start,
                Status {
                    battery: Some(level),
                    charging,
                    ..status()
                },
            );
            pump(&mut r, start, 0, settle)?;
            measure(&mut r, start + settle, settle, name)?;
        }
        r.set_status(34000, status());
        for (i, name) in ["Idle", "DeepSleep"].into_iter().enumerate() {
            let base = 35000 + i as u64 * 7000;
            let idle = if i == 1 { 180000 } else { 10000 };
            r.state = State::new(Config::default(), 1);
            r.state.battery(0, r.status.battery, r.status.charging);
            r.dirty = true;
            pump(&mut r, base, idle, 800)?;
            assert!(matches!(r.state.mode, Mode::Idle | Mode::DeepIdle));
            measure(&mut r, base + 800, idle + 800, name)?;
        }
        r.state.window_state = PrimaryWindowState::Maximized;
        pump(&mut r, 49000, 0, 800)?;
        assert_eq!(r.state.mode, Mode::Sliver);
        measure(&mut r, 49800, 800, "Sliver")?;
        r.state.config.notch_shape = NotchShape::Floating;
        r.state.config.material = SurfaceMaterial::LiquidGlass;
        pump(&mut r, 55000, 0, 1500)?;
        measure(&mut r, 56500, 1500, "FloatingSliver")?;
        r.state.window_state = PrimaryWindowState::Normal;
        let cover = "media:thumb:fixture";
        r.upload(cover.into(), 128, 128, landscape(128, false))?;
        r.track(
            62000,
            MediaState {
                thumbnail_key: Some(cover.into()),
                has_session: true,
                is_playing: true,
                title: "Harbor".into(),
                artist: "Fixture".into(),
                external: false,
                timeline: Some((0, 120000)),
            },
        );
        r.state.config.show_synced_lyrics = true;
        r.state.lyrics.lines =
            Lyrics::parse("[00:00.00]Still water\n[00:01.26]Harbor lights\n[00:20.00]Blue hour");
        // Exercise another line after the session settles. Include refaulted
        // rendering pages in the quiet measurement.
        pump(&mut r, 62000, 0, 1850)?;
        assert_eq!(r.state.next, 82000);
        measure(&mut r, 63850, 1850, "StaticLyrics")?;
        r.state.open(Tab::Music);
        pump(&mut r, 69000, 0, 750)?;
        assert_eq!(r.state.mode, Mode::Expanded(Tab::Music));
        measure(&mut r, 69750, 750, "ExpandedLyrics")?;
        r.state.window_state = PrimaryWindowState::Fullscreen;
        pump(&mut r, 75000, 75000, 750)?;
        assert_eq!(r.state.mode, Mode::Hidden);
        assert_eq!(r.state.next, NEVER);
        assert!(!unsafe { IsWindowVisible(r.window.hwnd) }.as_bool());
        measure(&mut r, 75750, 75750, "Hidden")?;
        r.state.window_state = PrimaryWindowState::Normal;
        r.state.config.show_synced_lyrics = false;
        r.track(81000, Default::default());
        r.state = State::new(Default::default(), 1);
        r.state.live.timer.apply(Control::Toggle, 81000);
        r.state.live.timer.apply(Control::Toggle, 82000);
        r.state.live.message(
            82000,
            0,
            fixture(&["--agent", "Codex", "--state", "working", "--step", "3/5"]),
        );
        r.state.open(Tab::Live);
        pump(&mut r, 86000, 0, 800)?;
        assert_eq!(r.state.mode, Mode::Expanded(Tab::Live));
        assert_eq!(r.state.next, 1882000);
        measure(&mut r, 86800, 800, "LivePaused")?;
        r.state.close();
        pump(&mut r, 92000, 0, 800)?;
        assert_eq!(r.state.mode, Mode::Active);
        // At +800 the production close trim has just evicted cold pages.
        // Record the next 800 ms separately, as for Control Panel re-entry,
        // then measure a full five seconds with the same message pump.
        let frames = r.frames;
        let (before, cycles) = counters(false)?;
        let wakes = pump(&mut r, 92800, 800, 800)?;
        let (after, end) = counters(false)?;
        println!(
            "Live post-trim 800 ms process_ms={:.4} draws={} messages={wakes} process_cycles={}",
            (after - before) as f64 / 10000.,
            r.frames - frames,
            end - cycles
        );
        assert_eq!(r.frames, frames);
        measure(&mut r, 93600, 1600, "AgentRest")?;
    }
    // Stress actual card and album rendering after the quiet samples.
    let temp = tempfile::tempdir()?;
    for i in 0..4 {
        let path = temp.path().join(format!("Landscape {i}.bmp"));
        let pixels = landscape(48, i % 2 == 0);
        bitmap(&path, &pixels, 48, 48, 48)?;
        r.shelf.add(vec![path.clone()]);
        r.upload(path, 48, 48, pixels)?;
    }
    r.shelf.select_all();
    let cycles = if stress { 120 } else { 50 };
    for i in 0..cycles {
        let key = format!("media:thumb:{i}");
        r.upload(PathBuf::from(&key), 128, 128, landscape(128, i % 2 == 1))?;
        r.track(
            99000 + i * 1000,
            MediaState {
                title: format!("Tidal Light {i}"),
                artist: "Juniper Vale".into(),
                thumbnail_key: Some(key),
                has_session: true,
                is_playing: true,
                external: false,
                timeline: Some((86000, 233000)),
            },
        );
        let start = 99000 + i * 1000;
        r.state.open(if stress {
            [Tab::Shelf, Tab::Music, Tab::Weather, Tab::Prayer, Tab::Live][(i % 5) as usize]
        } else if i % 2 == 0 {
            Tab::Shelf
        } else {
            Tab::Music
        });
        if stress {
            r.state.sky.city = Some(City::curated(0));
            r.state.sky.weather = Some(sample_sky(
                [
                    WeatherMood::ClearDay,
                    WeatherMood::Rain,
                    WeatherMood::ClearNight,
                ][(i % 3) as usize],
            ));
            r.state.update_prayer(start, 20000 * 1440 + 240 + i as i64);
            if r.state.tab == Tab::Live {
                r.state
                    .live
                    .message(start, 0, fixture(&["--agent", "Codex", "--state", "done"]));
                r.state.live.timer.apply(Control::Reset, start);
                r.state.live.timer.apply(Control::Toggle, start);
            } else {
                r.state.live.timer.apply(Control::Reset, start);
            }
            if i % 10 == 0 {
                r.state.share = Some(Share::new(
                    "http://192.0.2.1:41001/t/0123456789abcdef0123456789abcdef".into(),
                ));
            }
        }
        for dt in (0..=450).step_by(50) {
            r.advance(start + dt, 0)?;
        }
        r.state.share = None;
        r.state.close();
        for dt in (500..=950).step_by(50) {
            r.advance(start + dt, 0)?;
        }
        assert_eq!(r.gpu.as_ref().unwrap().image_count(), 5);
        if [0, 4, 12, 24, 37, 49].contains(&i) || (i + 1) % 10 == 0 {
            let usage = r.gpu.as_ref().unwrap().memory()?;
            println!(
                "cycle {} DXGI local={} non-local={} bytes",
                i + 1,
                usage[0],
                usage[1]
            );
        }
    }
    let end = 99000 + cycles * 1000;
    r.state.live = Default::default();
    r.track(end, MediaState::default());
    r.shelf = Shelf::default();
    r.evict();
    assert_eq!(r.gpu.as_ref().unwrap().image_count(), 0);
    println!("cache held four shelf entries and one cover per cycle, then released all images");
    if stress {
        pump(&mut r, end, 0, 6000)?;
        let usage = r.gpu.as_ref().unwrap().memory()?;
        println!(
            "after 6 s at rest on same device DXGI local={} non-local={} bytes",
            usage[0], usage[1]
        );
    }
    let scale = r.scale;
    for factor in [0.9, 1.15, 1.30, 1.0] {
        r.rebuild(scale * factor)?;
        r.advance(end + 6500, 0)?;
    }
    if !stress {
        let t = end + 7000;
        verify_panel(&mut r, t)?;
        r.state = State::new(Config::default(), 1);
        r.state.battery(0, r.status.battery, r.status.charging);
        r.dirty = true;
        pump(&mut r, t, 0, 1600)?;
        measure(&mut r, t + 1600, 1600, "PanelClosed")?;
        // Let the same 30-second working-set cooldown used after closing the
        // real window elapse on the message pump, including normal idle bursts.
        pump(&mut r, t + 6600, 6600, 24900)?;
        pump(&mut r, t + 31500, 0, 600)?;
        measure(&mut r, t + 32100, 600, "SettledAfterClose")?;
        println!(
            "DXGI after panel cooldown={:?} bytes (local, non-local)",
            r.gpu.as_ref().unwrap().memory()?
        );
    }
    println!("completed {} frames and 4 DPI/scale rebuilds", r.frames);
    Ok(())
}
fn main() -> Outcome {
    let _ole = Ole::init()?;
    if env::args_os().nth(1).is_some_and(|s| s == "--ipc-receiver") {
        return receive_fixtures();
    }
    println!(
        "probe scale={} (offscreen D3D11 with WARP fallback)",
        window::dpi()
    );
    if let Some(dir) = env::args_os().nth(1) {
        if dir == "--gpu" {
            live(true)
        } else {
            captures(&PathBuf::from(dir))
        }
    } else {
        live(false)
    }
}
