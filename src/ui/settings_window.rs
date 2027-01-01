//! Shared Control Panel model, hit regions, and native window lifetime.
use super::{kinetic, layout::*, notch, renderer::*, ribbon::Ribbon};
use crate::{
    config::{
        Config, LocationMode, NotchShape, PrayerMethod, SurfaceMaterial, DELAYS, HOVER_DELAYS,
        REMINDERS, SCALES,
    },
    core::weather::{City, CITIES},
    core::{
        motif,
        state::{MediaState, State, Tab, NEVER},
    },
    platform::{system::Status, window::Window},
    shelf_store::Shelf as FileShelf,
};
use windows::core::Result;

pub const W: f32 = 640.;
pub const H: f32 = 460.;
const SIDE: f32 = 174.;
const X: f32 = 198.;
const RIGHT: f32 = 616.;
const PAD: f32 = 216.;
const END: f32 = 598.;
const PREVIEW: Rect = rect(X, 88., 418., 90.);
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    General,
    Appearance,
    Music,
    Shelf,
    Sky,
    Live,
    About,
}
use Page::*;
pub const PAGES: [Page; 7] = [General, Appearance, Music, Shelf, Sky, Live, About];
impl Page {
    fn heading(self) -> (&'static str, &'static str) {
        match self {
            General => (
                "General",
                "Choose how the notch starts, opens and stays in view.",
            ),
            Appearance => (
                "Appearance",
                "Preview the notch and set how it behaves at rest.",
            ),
            Music => ("Music", "Control how the current Windows session looks."),
            Shelf => ("Shelf", "Manage pinned files and local storage."),
            Sky => (
                "Sky & Prayer",
                "Choose a city for local weather and prayer times.",
            ),
            Live => ("Live", "Choose which updates appear on the notch."),
            About => ("About", "Version, technology and local configuration."),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Nav(Page),
    Usb,
    Caps,
    Bluetooth,
    Agents,
    Shape(NotchShape),
    Surface(SurfaceMaterial),
    Location(LocationMode),
    Weather,
    Effects,
    Prayer,
    Method(PrayerMethod),
    Reminder(u32),
    Refresh,
    Pick,
    Search,
    Choose(usize),
    Back,
    Startup,
    Scale(u32),
    Fullscreen,
    Hover(u32),
    Reset,
    Preview,
    Shrink,
    Lyrics,
    Online,
    Delay(u32),
    Power,
    Color,
    Persist,
    Clear,
    Folder,
    ConfigFile,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Search,
    Refresh,
    None,
    Startup,
    Change,
    Reset,
    Clear,
    Folder,
    ConfigFile,
}

fn targets(page: Page) -> Vec<(Control, Rect)> {
    use Control::*;
    let mut out = Vec::with_capacity(16);
    for (i, p) in PAGES.into_iter().enumerate() {
        out.push((Nav(p), rect(12., 87. + i as f32 * 44., 150., 38.)));
    }
    let toggle = |y: f32| rect(556., y - 16., 46., 32.);
    let group = |x: f32, y: f32, width: f32, i: usize| rect(x + width * i as f32, y, width, 32.);
    match page {
        General => {
            out.push((Startup, toggle(112.)));
            out.push((Fullscreen, toggle(206.)));
            out.push((Shrink, toggle(253.)));
            for (i, n) in SCALES.into_iter().enumerate() {
                out.push((Scale(n), group(382., 143., 54., i)))
            }
            for (i, n) in HOVER_DELAYS.into_iter().enumerate() {
                out.push((Hover(n), group(PAD, 316., (END - PAD) / 3., i)))
            }
            out.push((Reset, rect(451., 385., 147., 33.)));
        }
        Appearance => {
            out.push((Preview, PREVIEW));
            for (i, n) in DELAYS.into_iter().enumerate() {
                out.push((Delay(n), group(382., 286., 54., i)))
            }
            out.push((Power, toggle(351.)));
            for (i, shape) in [NotchShape::Attached, NotchShape::Floating]
                .into_iter()
                .enumerate()
            {
                out.push((Shape(shape), group(382., 196., 108., i)))
            }
            for (i, m) in [SurfaceMaterial::Obsidian, SurfaceMaterial::LiquidGlass]
                .into_iter()
                .enumerate()
            {
                out.push((Surface(m), group(382., 241., 108., i)))
            }
        }
        Music => out.extend([
            (Color, toggle(114.)),
            (Lyrics, toggle(166.)),
            (Online, toggle(218.)),
        ]),
        Shelf => {
            out.push((Persist, toggle(119.)));
            out.push((Clear, rect(476., 203., 122., 34.)));
            out.push((Folder, rect(438., 338., 160., 34.)));
        }
        Sky => {
            for (i, m) in [LocationMode::Auto, LocationMode::Manual]
                .into_iter()
                .enumerate()
            {
                out.push((Location(m), group(382., 91., 108., i)))
            }
            out.extend([
                (Pick, rect(PAD, 130., 270., 32.)),
                (Refresh, rect(504., 130., 94., 32.)),
                (Weather, toggle(203.)),
                (Effects, toggle(243.)),
                (Prayer, toggle(297.)),
            ]);
            for (i, m) in [PrayerMethod::Kemenag, PrayerMethod::Mwl, PrayerMethod::Isna]
                .into_iter()
                .enumerate()
            {
                out.push((Method(m), group(352., 322., 82., i)))
            }
            for (i, n) in REMINDERS.into_iter().enumerate() {
                out.push((Reminder(n), group(382., 363., 54., i)))
            }
        }
        Live => out.extend([
            (Usb, toggle(114.)),
            (Caps, toggle(166.)),
            (Bluetooth, toggle(218.)),
            (Agents, toggle(270.)),
        ]),
        About => out.push((ConfigFile, rect(453., 361., 145., 34.))),
    }
    out
}

pub struct View<'a> {
    pub cfg: &'a Config,
    pub status: &'a Status,
    pub media: &'a MediaState,
    pub city: Option<&'a City>,
    pub count: usize,
    pub startup: bool,
}
impl<'a> View<'a> {
    pub fn new(r: &'a Ribbon, startup: bool) -> Self {
        Self {
            city: r.state.sky.city.as_ref(),
            cfg: &r.state.config,
            status: &r.status,
            media: &r.media,
            count: r.shelf.entries.len(),
            startup,
        }
    }
}
#[derive(Default)]
pub struct Panel {
    pub page: Page,
    pub picker: bool,
    pub query: String,
    pub results: Option<Vec<City>>,
    pub searching: bool,
    confirm: Option<(Control, u64)>,
    moment: usize,
    preview_start: Option<u64>,
    next: u64,
}
impl Panel {
    pub fn on(page: Page) -> Self {
        Self {
            page,
            ..Self::default()
        }
    }
    pub fn invalidate(&mut self) {
        self.next = 0
    }
    pub fn shelf_changed(&mut self) {
        if self.page == Shelf {
            self.confirm = None;
            self.invalidate()
        }
    }
    fn controls(&self) -> Vec<(Control, Rect)> {
        if !self.picker {
            return targets(self.page);
        }
        let mut boxes = targets(self.page);
        boxes.retain(|(h, _)| matches!(h, Control::Nav(_)));
        boxes.extend([
            (Control::Search, rect(505., 94., 93., 34.)),
            (Control::Back, rect(504., 398., 94., 32.)),
        ]);
        let n = self.results.as_ref().map_or(CITIES.len(), Vec::len);
        for i in 0..n {
            let r = if self.results.is_some() {
                rect(PAD, 153. + i as f32 * 43., 382., 37.)
            } else {
                rect(
                    PAD + (i % 2) as f32 * 194.,
                    151. + (i / 2) as f32 * 34.,
                    188.,
                    30.,
                )
            };
            boxes.push((Control::Choose(i), r))
        }
        boxes
    }
    pub fn type_char(&mut self, ch: char) -> Action {
        if !self.picker {
            return Action::None;
        }
        self.invalidate();
        match ch {
            '\r' if !self.query.trim().is_empty() => {
                self.searching = true;
                return Action::Search;
            }
            '\u{1b}' => self.picker = false,
            '\u{8}' => {
                self.query.pop();
            }
            c if !c.is_control() && self.query.chars().count() < 60 => self.query.push(c),
            _ => return Action::None,
        }
        self.results = None;
        self.searching = false;
        Action::None
    }
    pub fn click(&mut self, cfg: &mut Config, count: usize, now: u64, x: f32, y: f32) -> Action {
        use Control::*;
        let Some((hit, _)) = self.controls().into_iter().find(|(_, r)| r.contains(x, y)) else {
            return Action::None;
        };
        self.invalidate();
        let confirmed = self
            .confirm
            .take()
            .is_some_and(|(armed, end)| hit == armed && now < end);
        match hit {
            Nav(page) => {
                self.picker = false;
                self.page = page;
                self.preview_start = None;
                return Action::None;
            }
            Shape(n) => cfg.notch_shape = n,
            Surface(m) => cfg.material = m,
            Location(m) => cfg.location_mode = m,
            Usb => cfg.usb_alerts ^= true,
            Caps => cfg.caps_alerts ^= true,
            Bluetooth => cfg.bluetooth_alerts ^= true,
            Agents => cfg.agent_monitor ^= true,
            Weather => cfg.weather_enabled ^= true,
            Effects => cfg.weather_effects ^= true,
            Prayer => cfg.prayer_enabled ^= true,
            Method(m) => cfg.prayer_method = m,
            Reminder(n) => cfg.prayer_reminder_mins = n,
            Pick => {
                self.picker = true;
                self.query.clear();
                self.results = None;
                self.searching = false;
                return Action::None;
            }
            Refresh => return Action::Refresh,
            Back => {
                self.picker = false;
                return Action::None;
            }
            Search => return self.type_char('\r'),
            Choose(i) => {
                let city = self
                    .results
                    .as_ref()
                    .map_or_else(|| City::curated(i), |v| v[i].clone());
                city.select(cfg);
                cfg.location_mode = LocationMode::Manual;
                self.picker = false;
            }
            Startup => return Action::Startup,
            Scale(n) => cfg.scale_percent = n,
            Fullscreen => cfg.hide_in_fullscreen ^= true,
            Hover(n) => cfg.hover_delay_ms = n,
            Clear if count == 0 => return Action::None,
            Reset | Clear if !confirmed => {
                self.confirm = Some((hit, now + 3500));
                return Action::None;
            }
            Reset => {
                *cfg = Config::default();
                return Action::Reset;
            }
            Clear => return Action::Clear,
            Preview => {
                self.replay(now);
                return Action::None;
            }
            Shrink => cfg.shrink_on_maximized ^= true,
            Lyrics => cfg.show_synced_lyrics ^= true,
            Online => cfg.online_album_art ^= true,
            Delay(n) => cfg.idle_delay_secs = n,
            Power => cfg.power_animations ^= true,
            Color => cfg.dynamic_album_color ^= true,
            Persist => cfg.persist_shelf ^= true,
            Folder => return Action::Folder,
            ConfigFile => return Action::ConfigFile,
        }
        Action::Change
    }
    pub fn replay(&mut self, now: u64) {
        self.moment = self.moment % 3 + 1;
        self.preview_start = Some(now);
        self.invalidate();
    }
    fn advance(&mut self, now: u64) {
        self.confirm = self.confirm.filter(|&(_, end)| now < end);
        self.next = self.confirm.map_or(NEVER, |(_, end)| end);
        if let Some(start) = self.preview_start {
            if now >= start + 1350 {
                self.preview_start = None
            } else {
                self.next = self.next.min((now + 16).min(start + 1350));
            }
        }
    }
}

/// The renderer releases its composition target before the owning HWND goes away.
pub struct ControlPanel {
    gpu: Option<Renderer>,
    pub window: Window,
    pub panel: Panel,
    pub frames: u64,
}
impl ControlPanel {
    pub fn new() -> Result<Self> {
        Ok(Self {
            gpu: None,
            window: Window::settings()?,
            panel: Panel::default(),
            frames: 0,
        })
    }
    pub fn update(&mut self, view: &View, now: u64) -> Result<u64> {
        if now >= self.panel.next {
            let scale = self.window.scale();
            if self.gpu.as_ref().is_none_or(|gpu| gpu.scale != scale) {
                self.gpu = None;
                self.gpu = Some(Renderer::new(self.window.hwnd, W, H, scale, false)?);
            }
            self.panel.advance(now);
            self.gpu
                .as_mut()
                .unwrap()
                .draw(false, |c| self.panel.draw(c, view, now))?;
            self.frames += 1;
        }
        Ok(self.panel.next)
    }
}

fn card(c: &Canvas, y: f32, h: f32) {
    let r = rect(X, y, RIGHT - X, h);
    c.fill(r, 15., rgb(0x131318), 1.);
    c.outline(r, 15., rgb(0xffffff), 0.07, c.px);
}
fn divider(c: &Canvas, y: f32) {
    c.line((PAD, y), (END, y), c.px, rgb(0xffffff), 0.075);
}
fn label(c: &mut Canvas, text: &str, y: f32) -> Result<()> {
    c.text(text, rect(PAD, y - 13., 200., 26.), 14, false, false, WHITE)
}
fn symbol(c: &Canvas, page: Page, center: (f32, f32), color: u32) -> Result<()> {
    let (x, y) = center;
    let ink = rgb(color);
    let line =
        |a: f32, b: f32, d: f32, e: f32| c.line((x + a, y + b), (x + d, y + e), 1.45, ink, 1.);
    let dot =
        |a: f32, b: f32, r: f32| c.fill(rect(x + a - r, y + b - r, r * 2., r * 2.), r, ink, 1.);
    match page {
        General => {
            for (u, v) in [(-2., -4.), (2., 4.)] {
                line(-7., v, u - 2., v);
                line(u + 2., v, 7., v);
                c.outline(rect(x + u - 2., y + v - 2., 4., 4.), 2., ink, 1., 1.45)
            }
        }
        Appearance => {
            line(-7., -2., 0., -6.);
            line(0., -6., 7., -2.);
            line(-7., -2., 0., 2.);
            line(0., 2., 7., -2.);
            line(-7., 2., 0., 6.);
            line(0., 6., 7., 2.);
        }
        Music => {
            line(-3.5, 4., -3.5, -4.);
            line(-3.5, -4., 6., -6.);
            line(6., -6., 6., 2.);
            dot(-5., 4., 2.35);
            dot(4.4, 2., 2.35);
        }
        Shelf => {
            line(-7., 1., -4.5, -5.5);
            line(-4.5, -5.5, 4.5, -5.5);
            line(4.5, -5.5, 7., 1.);
            let path = c.path((x - 7., y + 1.), true, |p| {
                for (a, b) in [
                    (-3., 1.),
                    (-2., 3.),
                    (2., 3.),
                    (3., 1.),
                    (7., 1.),
                    (7., 6.),
                    (-7., 6.),
                ] {
                    to(p, (x + a, y + b))
                }
            })?;
            c.stroke(&path, ink, 1., 1.45);
        }
        Sky => {
            c.outline(rect(x - 4., y - 4., 8., 8.), 4., ink, 1., 1.35);
            for i in 0..8 {
                let (s, d) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                line(s * 6., d * 6., s * 8., d * 8.)
            }
        }
        Live => {
            line(-8., 0., -4., 0.);
            line(-4., 0., -1., -6.);
            line(-1., -6., 2., 6.);
            line(2., 6., 5., 0.);
            line(5., 0., 8., 0.);
        }
        About => {
            c.outline(rect(x - 7., y - 7., 14., 14.), 7., ink, 1., 1.45);
            dot(0., -3., 0.95);
            line(0., 0., 0., 3.5);
        }
    }
    Ok(())
}
fn emblem(c: &Canvas, x: f32, y: f32, r: f32) -> Result<()> {
    let k = r / 16.5;
    let pt = |u: f32, v: f32| (x + u * k, y + v * k);
    let shield = c.path(pt(-31., -26.), true, |p| {
        to(p, pt(31., -26.));
        curve(p, pt(31., -21.), pt(27., -20.), pt(27., -14.));
        to(p, pt(27., 9.));
        curve(p, pt(27., 18.4), pt(19.4, 26.), pt(10., 26.));
        to(p, pt(-10., 26.));
        curve(p, pt(-19.4, 26.), pt(-27., 18.4), pt(-27., 9.));
        to(p, pt(-27., -14.));
        curve(p, pt(-27., -20.), pt(-31., -21.), pt(-31., -26.));
    })?;
    c.horizontal_fill(
        &shield,
        x - 31. * k,
        x + 31. * k,
        &[(0., rgb(0x101014), 1.), (1., rgb(0x060609), 1.)],
    )?;
    c.stroke(&shield, rgb(0x56565d), 1., (1.25 * k).max(c.px));
    kinetic::kubo(
        c,
        (x, y),
        r,
        motif::Pose::default(),
        0.,
        crate::core::power::Tone::Silver,
        rgb(WHITE),
    )
}

impl Panel {
    pub fn draw(&self, c: &mut Canvas, view: &View, now: u64) -> Result<()> {
        let cfg = view.cfg;
        c.fill(rect(0., 0., W, H), 0., rgb(0x0d0d10), 1.);
        c.fill(rect(0., 0., SIDE, H), 0., rgb(0x09090c), 1.);
        c.line((SIDE, 0.), (SIDE, H), c.px, rgb(WHITE), 0.09);
        emblem(c, 32., 40., 9.)?;
        c.text("Kubost", rect(56., 23., 65., 34.), 18, true, false, WHITE)?;
        c.fill(rect(120., 30., 38., 20.), 7., rgb(WHITE), 0.075);
        c.text(
            VERSION,
            rect(120., 30., 38., 20.),
            11,
            true,
            true,
            SECONDARY,
        )?;
        let (heading, desc) = self.page.heading();
        c.text(heading, rect(X, 17., 418., 36.), 24, true, false, WHITE)?;
        c.text(desc, rect(X, 51., 418., 22.), 13, false, false, SECONDARY)?;
        match self.page {
            General => {
                card(c, 88., 278.);
                for y in [135., 182., 229., 277.] {
                    divider(c, y)
                }
                for (name, y) in [
                    ("Start with Windows", 112.),
                    ("Notch scale", 159.),
                    ("Hide in fullscreen", 206.),
                    ("Shrink on maximized windows", 253.),
                    ("Hover open delay", 295.),
                ] {
                    label(c, name, y)?
                }
                card(c, 377., 49.);
                c.text(
                    "Restore original settings",
                    rect(PAD, 388., 226., 26.),
                    13,
                    false,
                    false,
                    SECONDARY,
                )?;
            }
            Appearance => {
                // A miniature bezel clips the real compact shell at its upper edge.
                c.fill(PREVIEW, 15., rgb(0x27282f), 1.);
                c.outline(PREVIEW, 15., rgb(WHITE), 0.09, c.px);
                let mut state = State::new(cfg.clone(), 1);
                let mut frame = state.step(12000, u64::from(cfg.idle_delay_secs) * 1000);
                let elapsed = self.preview_start.map(|start| now.saturating_sub(start));
                match self.moment {
                    1 => frame.pose = elapsed.map(motif::boot).unwrap_or_default(),
                    2 => {
                        frame.pose.headphones = 1.;
                        frame.tint = rgb(0xe2ab78);
                        if let Some(t) = elapsed {
                            frame.pose.listen(t, None);
                        }
                    }
                    3 => {
                        frame.sleep = 1.;
                        if let Some(t) = elapsed {
                            frame.pose.nap((t as f32 / 1350.).min(1.));
                        }
                    }
                    _ => {}
                }
                frame.pose.night = view.status.night();
                frame
                    .pose
                    .express(view.status.tone(), frame.power, frame.sleep);
                let scene = notch::Scene {
                    frame: &frame,
                    status: view.status,
                    media: view.media,
                    shelf: &FileShelf::default(),
                    tab: Tab::Shelf,
                    hover: None,
                    drag: false,
                };
                let scale = cfg.scale();
                notch::draw_at(
                    c,
                    &scene,
                    (PREVIEW.center().0 - CX * scale, PREVIEW.y),
                    scale,
                )?;
                c.text(
                    "Replay preview",
                    rect(X, 139., 418., 26.),
                    12,
                    true,
                    true,
                    0xc4c6d0,
                )?;
                card(c, 189., 185.);
                for y in [234., 279., 324.] {
                    divider(c, y)
                }
                label(c, "Notch shape", 212.)?;
                label(c, "Surface material", 257.)?;
                label(c, "Idle delay", 302.)?;
                label(c, "Power edge animations", 351.)?;
                card(c, 385., 48.);
                label(c, "Battery status", 409.)?;
                let (text, color) = match view.status.battery {
                    Some(n) => (
                        format!(
                            "{n}%  ·  {}",
                            if view.status.charging {
                                "Plugged in"
                            } else {
                                "On battery"
                            }
                        ),
                        view.status.color(),
                    ),
                    None => ("Unavailable".to_owned(), SECONDARY),
                };
                c.text(&text, rect(438., 396., 160., 26.), 13, true, true, color)?;
            }
            Music => {
                card(c, 88., 156.);
                for y in [140., 192.] {
                    divider(c, y)
                }
                label(c, "Dynamic album color", 114.)?;
                label(c, "Real-time synced lyrics", 166.)?;
                label(c, "Online album art fallback", 218.)?;
                c.text(
                    "Online lookups share track and artist with providers.",
                    rect(X + 3., 249., 415., 23.),
                    12,
                    false,
                    false,
                    SECONDARY,
                )?;
                card(c, 282., 121.);
                let m = view.media;
                let caption = if !m.has_session {
                    "Windows media session"
                } else if m.is_playing {
                    "Now playing"
                } else {
                    "Paused"
                };
                c.text(
                    caption,
                    rect(PAD, 287., 380., 27.),
                    13,
                    true,
                    false,
                    SECONDARY,
                )?;
                c.fill(rect(PAD, 321., 64., 64.), 14., rgb(WHITE), 0.067);
                c.transform(PAD + 32., 353., 1.75);
                symbol(c, Music, (0., 0.), WHITE)?;
                c.transform(0., 0., 1.);
                let track = if !m.has_session {
                    "Nothing playing"
                } else if m.title.is_empty() {
                    "Untitled track"
                } else {
                    &m.title
                };
                let artist = if m.has_session { &m.artist[..] } else { "" };
                c.text(
                    track,
                    rect(298., if artist.is_empty() { 337. } else { 323. }, 298., 32.),
                    18,
                    true,
                    false,
                    WHITE,
                )?;
                c.text(
                    artist,
                    rect(298., 354., 298., 24.),
                    14,
                    false,
                    false,
                    SECONDARY,
                )?;
                c.text(
                    "Browser profile labels are removed automatically.",
                    rect(X + 3., 413., 415., 26.),
                    13,
                    false,
                    false,
                    SECONDARY,
                )?;
            }
            Shelf => {
                card(c, 88., 62.);
                label(c, "Persist files across restarts", 119.)?;
                card(c, 164., 135.);
                let count = format!(
                    "{} {} pinned",
                    view.count,
                    if view.count == 1 { "file" } else { "files" }
                );
                c.text(&count, rect(PAD, 181., 232., 32.), 18, true, false, WHITE)?;
                let mode = if cfg.persist_shelf {
                    "Saved on this device"
                } else {
                    "This session only"
                };
                c.text(
                    mode,
                    rect(PAD, 214., 228., 25.),
                    13,
                    false,
                    false,
                    SECONDARY,
                )?;
                divider(c, 249.);
                c.text(
                    "Clearing the shelf keeps your files on disk.",
                    rect(PAD, 260., 382., 26.),
                    13,
                    false,
                    false,
                    SECONDARY,
                )?;
                card(c, 313., 84.);
                label(c, "Local storage", 345.)?;
                c.text(
                    "%APPDATA%\\kubost",
                    rect(PAD, 357., 196., 22.),
                    12,
                    false,
                    false,
                    SECONDARY,
                )?;
            }
            Sky if self.picker => {
                card(c, 82., 306.);
                c.fill(rect(PAD, 94., 277., 34.), 9., rgb(WHITE), 0.07);
                let prompt = if self.query.is_empty() {
                    "Type a city name…".into()
                } else {
                    format!("{}│", self.query)
                };
                c.text(
                    &prompt,
                    rect(PAD + 10., 94., 256., 34.),
                    13,
                    false,
                    false,
                    WHITE,
                )?;
                let msg = if self.searching {
                    "Searching…"
                } else if self.results.as_ref().is_some_and(Vec::is_empty) {
                    "No matches. Try another name."
                } else {
                    "Search sends the city to Open-Meteo."
                };
                c.text(msg, rect(PAD, 398., 282., 32.), 12, false, false, SECONDARY)?;
            }
            Sky => {
                card(c, 83., 88.);
                label(c, "Location", 107.)?;
                card(c, 179., 86.);
                divider(c, 223.);
                label(c, "Weather", 203.)?;
                label(c, "Weather effects", 243.)?;
                card(c, 273., 131.);
                divider(c, 317.);
                label(c, "Prayer times", 297.)?;
                label(c, "Method", 338.)?;
                label(c, "Reminder", 379.)?;
                c.text(
                    if cfg.location_mode == LocationMode::Auto {
                        "Automatic uses your IP. Weather shares coordinates."
                    } else {
                        "Manual location stays offline with weather off."
                    },
                    rect(X + 3., 411., 415., 25.),
                    12,
                    false,
                    false,
                    SECONDARY,
                )?;
            }
            Live => {
                card(c, 88., 208.);
                for (i, title) in [
                    "USB & Eject alerts",
                    "Caps Lock indicator",
                    "Bluetooth battery alerts",
                    "Coding agent monitor",
                ]
                .iter()
                .enumerate()
                {
                    let y = 114. + 52. * i as f32;
                    if i > 0 {
                        divider(c, y - 26.)
                    }
                    label(c, title, y)?;
                }
                card(c, 310., 116.);
                c.text(
                    "Local commands",
                    rect(PAD, 321., 382., 26.),
                    14,
                    true,
                    false,
                    WHITE,
                )?;
                for (i, text) in [
                    r#"kubost.exe --notify "Build ready" --tone success"#,
                    "kubost.exe --agent Codex --state working --step 3/5",
                ]
                .iter()
                .enumerate()
                {
                    c.text(
                        text,
                        rect(PAD, 351. + i as f32 * 26., 382., 24.),
                        13,
                        false,
                        false,
                        SECONDARY,
                    )?;
                }
            }
            About => {
                card(c, 88., 240.);
                emblem(c, 407., 150., 21.)?;
                c.text(
                    &format!("Kubost {VERSION}"),
                    rect(X, 197., 418., 34.),
                    22,
                    true,
                    true,
                    WHITE,
                )?;
                c.text(
                    "Pure-native Rust · Win32 · Direct2D & DirectComposition",
                    rect(X, 246., 418., 24.),
                    13,
                    false,
                    true,
                    SECONDARY,
                )?;
                c.text(
                    "Zero WebView2 · Optional online lookups · MIT License",
                    rect(X, 272., 418., 24.),
                    13,
                    false,
                    true,
                    SECONDARY,
                )?;
                card(c, 342., 72.);
                label(c, "Configuration file", 378.)?;
            }
        }
        for (hit, r) in self.controls() {
            use Control::*;
            match hit {
                Nav(page) => {
                    let active = page == self.page;
                    let color = if active { WHITE } else { SECONDARY };
                    if active {
                        c.fill(r, 12., rgb(WHITE), 0.085);
                        c.outline(r, 12., rgb(WHITE), 0.065, c.px);
                    }
                    symbol(c, page, (r.x + 20., r.center().1), color)?;
                    c.text(
                        page.heading().0,
                        rect(r.x + 39., r.y, r.w - 44., r.h),
                        14,
                        active,
                        false,
                        color,
                    )?;
                }
                Weather | Effects | Prayer | Startup | Fullscreen | Power | Color | Persist
                | Shrink | Lyrics | Online | Usb | Caps | Bluetooth | Agents => {
                    let on = match hit {
                        Usb => cfg.usb_alerts,
                        Caps => cfg.caps_alerts,
                        Bluetooth => cfg.bluetooth_alerts,
                        Agents => cfg.agent_monitor,
                        Weather => cfg.weather_enabled,
                        Effects => cfg.weather_effects,
                        Prayer => cfg.prayer_enabled,
                        Startup => view.startup,
                        Fullscreen => cfg.hide_in_fullscreen,
                        Shrink => cfg.shrink_on_maximized,
                        Lyrics => cfg.show_synced_lyrics,
                        Online => cfg.online_album_art,
                        Power => cfg.power_animations,
                        Color => cfg.dynamic_album_color,
                        _ => cfg.persist_shelf,
                    };
                    let (x, y) = r.center();
                    let track = rect(x - 19., y - 10.5, 38., 21.);
                    c.fill(track, 10.5, rgb(WHITE), if on { 0.94 } else { 0.08 });
                    c.outline(track, 10.5, rgb(WHITE), 0.16, c.px);
                    c.fill(
                        rect(x + if on { 1. } else { -16. }, y - 7.5, 15., 15.),
                        7.5,
                        if on { rgb(0x151518) } else { rgb(SECONDARY) },
                        1.,
                    );
                }
                Preview => {}
                Pick | Refresh | Search | Choose(_) | Back => {
                    let label = match hit {
                        Pick => {
                            let name = if cfg.location_mode == LocationMode::Manual {
                                &cfg.manual_city
                            } else {
                                view.city.map_or("Choose a city", |v| v.name.as_str())
                            };
                            format!("{name}    ›")
                        }
                        Refresh => "Refresh".into(),
                        Search => "Search".into(),
                        Back => "Back".into(),
                        Choose(i) => self.results.as_ref().map_or_else(
                            || CITIES[i].0.into(),
                            |v| {
                                format!(
                                    "{}   ·   {}   ({:.2}, {:.2})",
                                    v[i].name, v[i].timezone, v[i].lat, v[i].lon
                                )
                            },
                        ),
                        _ => unreachable!(),
                    };
                    c.fill(r, 9., rgb(WHITE), 0.067);
                    c.text(
                        &label,
                        r.inset(3.),
                        13,
                        true,
                        true,
                        if hit == Pick { 0x86ccff } else { WHITE },
                    )?;
                }
                Reset | Clear | Folder | ConfigFile => {
                    let armed = self
                        .confirm
                        .is_some_and(|(what, until)| hit == what && now < until);
                    let text = match hit {
                        Reset if armed => "Confirm reset?",
                        Reset => "Reset to defaults",
                        Clear if armed => "Confirm clear?",
                        Clear => "Clear shelf",
                        Folder => "Open config folder",
                        _ => "Open config.toml",
                    };
                    let disabled = hit == Clear && view.count == 0;
                    c.fill(r, 10., rgb(WHITE), if armed { 0.16 } else { 0.067 });
                    c.outline(r, 10., rgb(WHITE), 0.095, c.px);
                    c.text(
                        text,
                        r,
                        13,
                        true,
                        true,
                        if disabled { MUTED } else { WHITE },
                    )?;
                }
                _ => {
                    let (text, active, first) = match hit {
                        Shape(n) => (
                            format!("{n:?}"),
                            cfg.notch_shape == n,
                            n == NotchShape::Attached,
                        ),
                        Surface(m) => (
                            (if m == SurfaceMaterial::LiquidGlass {
                                "Liquid Glass"
                            } else {
                                "Obsidian"
                            })
                            .into(),
                            cfg.material == m,
                            m == SurfaceMaterial::Obsidian,
                        ),
                        Location(m) => (
                            (if m == LocationMode::Manual {
                                "Manual"
                            } else {
                                "Automatic"
                            })
                            .into(),
                            cfg.location_mode == m,
                            m == LocationMode::Auto,
                        ),
                        Method(m) => (
                            match m {
                                PrayerMethod::Kemenag => "Kemenag RI",
                                PrayerMethod::Mwl => "MWL",
                                PrayerMethod::Isna => "ISNA",
                            }
                            .into(),
                            cfg.prayer_method == m,
                            m == PrayerMethod::Kemenag,
                        ),
                        Reminder(n) => (
                            if n == 0 {
                                "Off".into()
                            } else {
                                format!("{n} min")
                            },
                            cfg.prayer_reminder_mins == n,
                            n == 0,
                        ),
                        Scale(n) => (format!("{n}%"), cfg.scale_percent == n, n == SCALES[0]),
                        Hover(n) => {
                            let mode = match n {
                                80 => "Fast",
                                120 => "Normal",
                                _ => "Calm",
                            };
                            (
                                format!("{mode}  {n}ms"),
                                cfg.hover_delay_ms == n,
                                n == HOVER_DELAYS[0],
                            )
                        }
                        Delay(n) => (format!("{n}s"), cfg.idle_delay_secs == n, n == DELAYS[0]),
                        _ => unreachable!(),
                    };
                    if first {
                        let track = rect(r.x, r.y, END - r.x, r.h);
                        c.fill(track, 10., rgb(WHITE), 0.045);
                        c.outline(track, 10., rgb(WHITE), 0.075, c.px);
                    }
                    if active {
                        c.fill(r.inset(2.5), 8., rgb(WHITE), 0.155);
                    }
                    c.text(
                        &text,
                        r,
                        12,
                        active,
                        true,
                        if active { WHITE } else { SECONDARY },
                    )?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::HWND;

    fn tap(p: &mut Panel, cfg: &mut Config, control: Control, now: u64, count: usize) -> Action {
        let (_, r) = targets(p.page)
            .into_iter()
            .find(|&(k, _)| k == control)
            .unwrap();
        let (x, y) = r.center();
        p.click(cfg, count, now, x, y)
    }
    #[test]
    fn all_seven_pages_have_disjoint_in_bounds_targets_and_navigation() {
        let mut panel = Panel::default();
        let mut cfg = Config::default();
        for (page, len) in PAGES.into_iter().zip([18, 17, 10, 10, 21, 11, 8]) {
            tap(&mut panel, &mut cfg, Control::Nav(page), 100, 2);
            assert_eq!(panel.page, page);
            let boxes = targets(page);
            assert_eq!(boxes.len(), len);
            for (i, (a, r)) in boxes.iter().enumerate() {
                assert!(r.x >= 0. && r.y >= 0. && r.x + r.w <= W && r.y + r.h <= H);
                for (b, other) in &boxes[i + 1..] {
                    assert!(!r.intersects(*other), "{page:?}: {a:?} intersects {b:?}");
                }
            }
        }
    }

    #[test]
    fn city_picker_accepts_manual_and_searched_results_without_overlapping_targets() {
        let mut p = Panel::on(Page::Sky);
        let mut cfg = Config::default();
        tap(&mut p, &mut cfg, Control::Pick, 0, 0);
        let check = |p: &Panel| {
            let boxes = p.controls();
            for (i, (a, r)) in boxes.iter().enumerate() {
                for (b, other) in &boxes[i + 1..] {
                    assert!(!r.intersects(*other), "{a:?} {b:?}")
                }
            }
        };
        check(&p);
        assert_eq!(p.click(&mut cfg, 0, 1, 240., 159.), Action::Change);
        assert_eq!(cfg.location_mode, LocationMode::Manual);
        tap(&mut p, &mut cfg, Control::Pick, 0, 0);
        for ch in "Test".chars() {
            assert_eq!(p.type_char(ch), Action::None)
        }
        assert_eq!(p.type_char('\r'), Action::Search);
        p.results = Some((1..6).map(City::curated).collect());
        check(&p);
        assert_eq!(p.click(&mut cfg, 0, 2, 240., 161.), Action::Change);
        assert_eq!(cfg.manual_city, "Jakarta");
        assert!(!p.picker)
    }
    #[test]
    fn reset_and_clear_require_independent_current_confirmations() {
        use Control::*;
        let mut p = Panel::default();
        let mut cfg = Config::default();
        let mut click = |control, t| tap(&mut p, &mut cfg, control, t, 1);
        assert_eq!(click(Scale(130), 0), Action::Change);
        assert_eq!(click(Reset, 1), Action::None);
        click(Nav(Shelf), 2);
        assert_eq!(click(Clear, 3), Action::None);
        assert_eq!(click(Clear, 3503), Action::None);
        assert_eq!(click(Clear, 3504), Action::Clear);
        click(Nav(General), 3600);
        assert_eq!(click(Reset, 3601), Action::None);
        assert_eq!(cfg.scale_percent, 130);
        assert_eq!(tap(&mut p, &mut cfg, Reset, 3610, 1), Action::Reset);
        assert_eq!(cfg, Config::default());
        tap(&mut p, &mut cfg, Nav(Shelf), 3700, 1);
        assert_eq!(tap(&mut p, &mut cfg, Clear, 3800, 0), Action::None);
        assert!(p.confirm.is_none());
        tap(&mut p, &mut cfg, Clear, 3900, 2);
        p.shelf_changed();
        assert_eq!(tap(&mut p, &mut cfg, Clear, 4000, 3), Action::None);
        p.advance(7500);
        assert_eq!(p.next, NEVER);
    }
    #[test]
    fn controls_apply_selected_values_and_dispatch_external_actions_only() {
        use Control::*;
        let mut p = Panel::default();
        let mut cfg = Config::default();
        for page in PAGES {
            tap(&mut p, &mut cfg, Nav(page), 500, 0);
            for (control, _) in targets(page) {
                if matches!(control, Nav(_) | Reset | Clear | Preview | Pick | Refresh) {
                    continue;
                }
                let result = tap(&mut p, &mut cfg, control, 500, 0);
                match control {
                    Startup => assert_eq!(result, Action::Startup),
                    Folder => assert_eq!(result, Action::Folder),
                    ConfigFile => assert_eq!(result, Action::ConfigFile),
                    _ => assert_eq!(result, Action::Change),
                }
            }
        }
        assert_eq!(cfg.scale_percent, 130);
        assert!(!cfg.agent_monitor && !cfg.usb_alerts && !cfg.caps_alerts && !cfg.bluetooth_alerts);
        assert!(cfg.show_synced_lyrics && !cfg.online_album_art && !cfg.shrink_on_maximized);
        assert_eq!(cfg.hover_delay_ms, 220);
        assert_eq!(cfg.idle_delay_secs, 30);
        assert!(
            !cfg.hide_in_fullscreen
                && !cfg.persist_shelf
                && !cfg.power_animations
                && !cfg.dynamic_album_color
        );
    }
    #[test]
    fn warp_draws_every_page_and_live_preview_returns_to_rest() -> Result<()> {
        let mut gpu = Renderer::new(HWND::default(), W, H, 1.25, true)?;
        let stride = gpu.width as usize;
        let mut panel = Panel::default();
        let mut cfg = Config::default();
        let status = Status {
            clock: "09:41".into(),
            battery: Some(100),
            charging: true,
        };
        let media = MediaState {
            has_session: true,
            title: "Track ".repeat(60),
            artist: "演奏者".repeat(100),
            ..Default::default()
        };
        let mut render = |panel: &mut Panel, config: &Config, now| {
            panel.advance(now);
            let view = View {
                city: None,
                cfg: config,
                count: 4,
                media: &media,
                status: &status,
                startup: true,
            };
            gpu.draw(true, |c| panel.draw(c, &view, now))
        };
        for page in PAGES {
            tap(&mut panel, &mut cfg, Control::Nav(page), 0, 4);
            let image = render(&mut panel, &cfg, 0)?;
            assert!(image.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
            assert_eq!(panel.next, NEVER);
        }
        tap(&mut panel, &mut cfg, Control::Nav(Appearance), 1, 4);
        let crop = |data: &[u8]| {
            (111..150)
                .flat_map(|y| {
                    data[(y * stride + 402) * 4..(y * stride + 615) * 4]
                        .iter()
                        .copied()
                })
                .collect::<Vec<_>>()
        };
        let mut samples = Vec::new();
        for i in 1..=3 {
            let start = i * 2000;
            tap(&mut panel, &mut cfg, Control::Preview, start, 4);
            let active = crop(&render(&mut panel, &cfg, start + 620)?);
            let settled = crop(&render(&mut panel, &cfg, start + 1350)?);
            assert_eq!(panel.next, NEVER);
            assert!(active != settled);
            assert!(settled
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[1] > 170 && px[2] < 85));
            assert!(!samples.contains(&settled));
            samples.push(settled);
        }
        Ok(())
    }
}
