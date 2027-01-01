//! Synagy Code: one calm, native window for all your coding agents.
// Without a black window behind it.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod agents;
mod app;
mod asking;
mod changes;
mod config;
mod context;
mod edit;
mod film;
mod forms;
mod gfx;
mod guard;
mod host;
mod icons;
mod keeper;
mod keys;
mod known;
mod lang;
mod last;
mod lever;
mod links;
mod light;
mod sounds;
mod boost;
mod broker;
mod check;
mod limits;
mod pictures;
mod procs;
mod request;
mod measure;
mod models;
mod notify;
mod os;
mod parts;
mod runs;
mod safe;
mod secret;
mod find;
mod server;
mod session;
mod settings;
mod sherpa;
mod speech;
mod spring;
mod ssh;
mod talk;
mod term;
mod text;
mod theme;
mod tiny;
mod tools;
mod tree;
mod update;
mod vault;
mod view;
mod voice;
mod walls;
mod web;
mod wrap;

use glutin::config::ConfigTemplateBuilder;
use glutin::context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentContext, Version};
use glutin::display::GetGlDisplay;
use glutin::prelude::*;
use glutin::surface::{Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use raw_window_handle::HasWindowHandle;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::{Fullscreen, Window, WindowId};

const HELP: &str = "Synagy Code: one calm window for all your coding agents

Usage: scode [OPTIONS]        (syc is the same program)
       scode talk <COMMAND>   (or synagy-talk: the agents talk to each other)
       scode ask <QUESTION>   (a program asks you something in its session)
       scode secret <KEY>     (a key goes into its file, and not into the chat)
       scode vault            (Programs use a key from the vault without having it)

  --session <NAME>   A window with agents of its own, apart from the usual ones
  --stop             End all agents and the server that they run in
  update             Install the newest version without opening a window
  -V, --version      Print the version
  -h, --help         Print this help";

struct Gl {
    window: Arc<Window>,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
}

struct Main {
    proxy: EventLoopProxy<host::Msg>,
    session: Option<String>,
    gl: Option<Gl>,
    app: Option<app::App>,
    next: Option<Instant>,
    asked: bool,
    failed: Option<String>,
    frames: Option<(Instant, u32)>,
    last: Instant,
    /// The connection to the screen, and the window of the version before this one.
    wire: Vec<update::Wire>,
    before: Option<(update::Hold, update::Stood)>,
    /// What is new since the version that ran before.
    changes: Vec<&'static str>,
    /// Whether the window is maximized, or was when it closed. Desktops without title bars do not keep that themselves.
    large: bool,
    begun: Instant,
    shown: bool,
}

fn large_file() -> std::path::PathBuf {
    config::state().join("maximized")
}

impl Main {
    fn start(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let tiled = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| ["niri", "hyprland", "sway", "river"].iter().any(|t| d.to_lowercase().contains(t)));
        let mut attr = Window::default_attributes().with_title("Synagy Code").with_inner_size(LogicalSize::new(1440.0, 900.0)).with_min_inner_size(LogicalSize::new(380.0, 320.0)).with_decorations(!tiled);
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowAttributesExtWayland;
            use winit::platform::x11::WindowAttributesExtX11;
            attr = WindowAttributesExtWayland::with_name(attr, "synagy-code", "");
            attr = WindowAttributesExtX11::with_name(attr, "synagy-code", "synagy-code");
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            attr = attr.with_theme(Some(winit::window::Theme::Dark));
        }
        #[cfg(windows)]
        {
            // Windows does not make it smaller by itself where the screen has no room for it.
            if let Some(m) = el.primary_monitor() {
                let (room, scale) = (m.size(), m.scale_factor());
                let fit = |want: f64, room: u32, bars: f64| (want * scale).min(room as f64 - bars * scale).max(320.0 * scale) as u32;
                let size = PhysicalSize::new(fit(1440.0, room.width, 40.0), fit(900.0, room.height, 120.0));
                let (x, y) = (room.width.saturating_sub(size.width) / 2, room.height.saturating_sub(size.height) / 4);
                attr = attr.with_inner_size(size).with_position(PhysicalPosition::new(m.position().x + x as i32, m.position().y + y as i32));
            }
        }
        #[cfg(windows)]
        if let Some(i) = image::load_from_memory(os::ICON).ok().and_then(|i| winit::window::Icon::from_rgba(i.to_rgba8().into_raw(), i.width(), i.height()).ok()) {
            attr = attr.with_window_icon(Some(i));
        }
        if let Some((_, s)) = &self.before {
            // Windows never asks a hidden window to draw, and there the one before is gone already.
            attr = attr.with_visible(!cfg!(target_os = "linux")).with_maximized(s.max).with_fullscreen(s.full.then_some(Fullscreen::Borderless(None)));
            if s.size.0 > 0 && !s.max && !s.full {
                attr = attr.with_inner_size(PhysicalSize::new(s.size.0, s.size.1));
            }
            if let Some((x, y)) = s.at {
                attr = attr.with_position(PhysicalPosition::new(x, y));
            }
        }
        if tiled && self.before.is_none() {
            attr = attr.with_maximized(self.large);
        }
        let (window, config) = DisplayBuilder::new()
            .with_window_attributes(Some(attr))
            .build(el, ConfigTemplateBuilder::new().with_alpha_size(0), |l| l.reduce(|a, b| if b.num_samples() < a.num_samples() { b } else { a }).expect("a GL config"))
            .map_err(|e| e.to_string())?;
        let window = Arc::new(window.ok_or("no window")?);
        let raw = window.window_handle().map_err(|e| e.to_string())?.as_raw();
        let display = config.display();
        let core = ContextAttributesBuilder::new().with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3)))).build(Some(raw));
        let es = ContextAttributesBuilder::new().with_context_api(ContextApi::Gles(Some(Version::new(3, 0)))).build(Some(raw));
        let context = unsafe { display.create_context(&config, &core).or_else(|_| display.create_context(&config, &es)) }.map_err(|e| e.to_string())?;
        let attrs = window.build_surface_attributes(Default::default()).map_err(|e| e.to_string())?;
        let surface = unsafe { display.create_window_surface(&config, &attrs) }.map_err(|e| e.to_string())?;
        let context = context.make_current(&surface).map_err(|e| e.to_string())?;
        let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));
        let gl = unsafe { glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s)) };
        let gfx = gfx::Gfx::new(gl)?;
        let proxy = self.proxy.clone();
        let proxy = std::sync::Mutex::new(proxy);
        let send: host::Send = Arc::new(move |m| {
            let _ = proxy.lock().unwrap().send_event(m);
        });
        request::listen(self.session.clone(), send.clone());
        let safe = safe::Safe::new(self.session.as_deref(), send.clone());
        let mut app = app::App::new(gfx, config::Config::load(), host::Host::new(self.session.clone()), send);
        app.safe = safe;
        let (size, scale) = (window.inner_size(), window.scale_factor() as f32);
        app.bare = tiled;
        app.untold = std::mem::take(&mut self.changes);
        app.resize(size.width as f32 / scale, size.height as f32 / scale, scale);
        window.set_ime_allowed(true);
        window.request_redraw();
        self.app = Some(app);
        self.gl = Some(Gl { window, surface, context });
        Ok(())
    }

    fn draw(&mut self) {
        let (Some(gl), Some(app)) = (&self.gl, &mut self.app) else { return };
        self.asked = false;
        // The window of the version before stays in sight until this one can show the same.
        if self.before.is_some() {
            if !self.shown && !app.stands() && self.begun.elapsed() < Duration::from_secs(2) {
                app.tick();
                self.next = Some(Instant::now() + Duration::from_millis(8));
                return;
            }
            if self.shown {
                if let Some((_hold, stood)) = self.before.take() {
                    stood.widen();
                }
            } else {
                self.shown = true;
                app.settle();
                gl.window.set_visible(true);
            }
        }
        // Where the screen does not set the pace, this does: never more than 250 pictures a second.
        let soon = Instant::now() + Duration::from_millis(4);
        let (large, full) = (gl.window.is_maximized(), gl.window.fullscreen().is_some());
        app.zoomed = large || full;
        // At first the desktop has not answered yet.
        if app.bare && !full && large != self.large && self.begun.elapsed() > Duration::from_secs(1) {
            self.large = large;
            config::write(&large_file(), if large { "yes" } else { "no" });
        }
        let next = app.tick();
        app.paint();
        gl.window.set_cursor(app.pointer());
        gl.window.pre_present_notify();
        let _ = gl.surface.swap_buffers(&gl.context);
        let now = Instant::now();
        self.last = now;
        self.next = match next {
            _ if app.awake || self.before.is_some() => Some(soon),
            app::Next::Now => Some(soon),
            app::Next::In(s) => Some(now + Duration::from_secs_f32(s)),
            app::Next::Rest => None,
        };
        if let Some((from, n)) = &mut self.frames {
            *n += 1;
            if from.elapsed().as_secs_f32() >= 1.0 {
                eprintln!("frames {:.1}", *n as f32 / from.elapsed().as_secs_f32());
                (*from, *n) = (now, 0);
            }
        }
    }
}

impl ApplicationHandler<host::Msg> for Main {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gl.is_none() {
            if let Err(e) = self.start(el) {
                self.failed = Some(e);
                el.exit();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, m: host::Msg) {
        if let Some(a) = &mut self.app {
            a.message(m);
            if let (Some(token), Some(gl)) = (a.raise.take(), &self.gl) {
                os::raise(&gl.window, &token);
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if el.exiting() {
            return;
        }
        if let (Some(gl), Some(app)) = (&self.gl, &mut self.app) {
            if app.change {
                // Windows comes by here once more on the way out.
                app.change = false;
                let w = &gl.window;
                let stood = update::Stood { full: w.fullscreen().is_some(), max: w.is_maximized(), size: w.inner_size().into(), at: w.outer_position().ok().map(Into::into), width: app.w };
                app.leave();
                notify::clear();
                #[cfg(target_os = "linux")]
                app.safe.hand_over();
                update::change(&self.wire, &stood);
                return el.exit();
            }
        }
        let (Some(gl), Some(app)) = (&self.gl, &self.app) else { return };
        let due = self.next.map_or(app.awake, |n| n <= Instant::now()) || (app.awake && self.last.elapsed() > Duration::from_millis(4));
        if due && !self.asked {
            self.asked = true;
            gl.window.request_redraw();
        }
        el.set_control_flow(match self.next {
            Some(n) if !self.asked => ControlFlow::WaitUntil(if app.awake { n.min(self.last + Duration::from_millis(4)) } else { n }),
            None if app.awake && !self.asked => ControlFlow::WaitUntil(self.last + Duration::from_millis(4)),
            _ => ControlFlow::Wait,
        });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let (Some(gl), Some(app)) = (&self.gl, &mut self.app) else { return };
        let scale = app.scale;
        let resize = |app: &mut app::App, s: PhysicalSize<u32>, k: f32| {
            if let (Some(w), Some(h)) = (NonZeroU32::new(s.width), NonZeroU32::new(s.height)) {
                gl.surface.resize(&gl.context, w, h);
                app.resize(s.width as f32 / k, s.height as f32 / k, k);
                app.fold();
                app.arrange(true);
            }
        };
        match e {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => resize(app, s, scale),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => resize(app, gl.window.inner_size(), scale_factor as f32),
            WindowEvent::RedrawRequested => return self.draw(),
            WindowEvent::Focused(f) => {
                app.window_focus = f;
                app.focus_changed();
            }
            WindowEvent::ModifiersChanged(m) => {
                app.mods = m.state();
                app.wake();
            }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } if event.state == ElementState::Pressed => {
                let digit = match event.physical_key {
                    PhysicalKey::Code(c) => [KeyCode::Digit0, KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9].iter().position(|d| *d == c).map(|d| d as u8),
                    _ => None,
                };
                let text = event.text.as_ref().map(|t| t.to_string());
                app.key(&event.logical_key, &event.key_without_modifiers(), digit, text.as_deref());
                app.key_at = std::time::Instant::now();
            }
            WindowEvent::Ime(Ime::Commit(t)) => {
                app.commit(&t);
                app.key_at = std::time::Instant::now();
            }
            WindowEvent::CursorMoved { position, .. } => app.moved(position.x as f32 / scale, position.y as f32 / scale),
            WindowEvent::CursorLeft { .. } => {
                if matches!(app.drag, app::Drag::None) {
                    app.moved(-1.0, -1.0);
                }
            }
            WindowEvent::MouseInput { state, button: b @ (MouseButton::Left | MouseButton::Right), .. } => {
                if state == ElementState::Pressed { app.press(b == MouseButton::Right) } else { app.release() }
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(_, y) => app.scroll(y, true),
                MouseScrollDelta::PixelDelta(p) => app.scroll(p.y as f32 / scale, false),
            },
            WindowEvent::DroppedFile(p) if app.check.is_some() => app.check_drop(p),
            WindowEvent::DroppedFile(p) => app.message(host::Msg::Attach(p)),
            _ => {}
        }
        match app.wish.take() {
            Some(app::Wish::Move) => {
                let _ = gl.window.drag_window();
            }
            Some(app::Wish::Zoom) if gl.window.fullscreen().is_some() => gl.window.set_fullscreen(None),
            Some(app::Wish::Zoom) => gl.window.set_maximized(!gl.window.is_maximized()),
            None => {}
        }
    }
}

fn main() {
    os::console();
    os::path();
    update::program();
    if std::env::args().nth(1).as_deref() == Some("server") {
        let name = std::env::args().skip_while(|a| a != "--session").nth(1);
        if let Err(e) = server::run(name) {
            eprintln!("scode server: {e}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("talk") {
        std::process::exit(talk::run(&std::env::args().skip(2).collect::<Vec<_>>()));
    }
    let own = |f: fn(&[String]) -> i32| std::process::exit(f(&std::env::args().skip(2).collect::<Vec<_>>()));
    match std::env::args().nth(1).as_deref() {
        Some("ask") => own(request::ask),
        Some("secret") => own(request::secret),
        Some("vault") => own(keeper::command),
        Some("keeper") => own(keeper::run),
        _ => {}
    }
    let before = update::arrive();
    let (mut session, mut stop) = (None, false);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => return println!("{HELP}"),
            "-V" | "--version" => return println!("Synagy Code {}", update::MINE),
            "--session" => session = args.next(),
            "--stop" => stop = true,
            "update" => std::process::exit(update::command(&args.collect::<Vec<_>>())),
            s => {
                if let Some(n) = s.strip_prefix("--session=") {
                    session = Some(n.into());
                } else {
                    eprintln!("scode: unknown option {s}\n\n{HELP}");
                    std::process::exit(2);
                }
            }
        }
    }
    if stop {
        // No server means that nothing runs.
        let _ = host::Host::new(session).ask("stop", serde_json::json!({}));
        return;
    }
    let changes = changes::unseen(before.is_some());
    let other = update::wires();
    let el = match EventLoop::<host::Msg>::with_user_event().build() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("scode: no display found: {e}");
            std::process::exit(1);
        }
    };
    let wire = update::wires().into_iter().filter(|s| !other.contains(s)).collect();
    let frames = std::env::var_os("SCODE_FRAMES").map(|_| (Instant::now(), 0));
    let mut m = Main { proxy: el.create_proxy(), session, gl: None, app: None, next: None, asked: false, failed: None, frames, last: Instant::now(), wire, before, changes, large: std::fs::read_to_string(large_file()).is_ok_and(|t| t.trim() == "yes"), begun: Instant::now(), shown: !cfg!(target_os = "linux") };
    let r = el.run_app(&mut m);
    notify::clear();
    if let Some(e) = m.failed.or(r.err().map(|e| e.to_string())) {
        eprintln!("scode: {e}");
        std::process::exit(1);
    }
}
