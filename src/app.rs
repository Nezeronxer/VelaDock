use crate::{graphics::Graphics, shell, ui::Dock};
use std::{
    error::Error,
    time::{Duration, Instant},
};
use veladock::Settings;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    platform::windows::{IconExtWindows, WindowAttributesExtWindows},
    window::{Icon, Window, WindowId, WindowLevel},
};

struct View {
    area: shell::WorkArea,
    surface: crate::graphics::Surface,
    window: Window,
    input: egui_winit::State,
    glass: crate::screen::Glass,
    bounds: [i32; 4],
    last: [i32; 15],
    deferred: bool,
    visible: bool,
    repaint: Instant,
    frame_interval: Duration,
    born: Instant,
    reveal: veladock::motion::Tween,
    width: veladock::motion::Tween,
    sliding: bool,
}
struct Frame {
    _events: Option<shell::apps::ShellEvents>,
    views: Vec<View>,
    active: usize,
    graphics: Graphics,
    ctx: egui::Context,
    dock: Dock,
    next: Instant,
    follow: Option<(usize, Instant)>,
}
#[derive(Default)]
struct Runner(Option<Frame>);
pub fn run() -> Result<(), Box<dyn Error>> {
    use winit::platform::windows::EventLoopBuilderExtWindows;
    let _energy = shell::watch_saver();
    let flash = shell::apps::watch_flash();
    let event_loop = EventLoop::builder()
        .with_msg_hook(move |msg| {
            // winit passes a pointer to the current MSG, valid only for this callback.
            let msg = unsafe { &*msg.cast() };
            flash(msg);
            crate::voice::hotkey(msg)
        })
        .build()?;
    let mut runner = Runner::default();
    event_loop.run_app(&mut runner)?;
    Ok(())
}
fn set_fonts(ctx: &egui::Context) {
    use std::{
        fs::File,
        os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    };
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ},
        System::{Memory::*, SystemInformation::GetWindowsDirectoryW},
    };
    // These four read-only mappings live as long as egui's static font references.
    type Font = (File, &'static [u8]);
    static FONTS: std::sync::LazyLock<[Option<Font>; 4]> = std::sync::LazyLock::new(|| {
        let mut path = [0; 260];
        let n = unsafe { GetWindowsDirectoryW(Some(&mut path)) } as usize;
        let read = |name: &str| {
            if n == 0 || n >= path.len() {
                return None;
            }
            let folder =
                std::path::PathBuf::from(String::from_utf16(&path[..n]).ok()?).join("Fonts");
            let file = File::options()
                .read(true)
                .share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0)
                .open(folder.join(name))
                .ok()?;
            let len = usize::try_from(file.metadata().ok()?.len()).ok()?;
            if len == 0 || len > isize::MAX as usize {
                return None;
            }
            // The retained file denies writes. Closing the mapping handle leaves its view valid.
            unsafe {
                let map = CreateFileMappingW(
                    HANDLE(file.as_raw_handle()),
                    None,
                    PAGE_READONLY,
                    0,
                    0,
                    None,
                )
                .ok()?;
                let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, len);
                let _ = CloseHandle(map);
                if view.Value.is_null() {
                    return None;
                }
                Some((
                    file,
                    std::slice::from_raw_parts(view.Value.cast::<u8>(), len),
                ))
            }
        };
        [
            read("segoeui.ttf"),
            read("seguisym.ttf"),
            read("seguisb.ttf"),
            read("SegoeIcons.ttf").or_else(|| read("segmdl2.ttf")),
        ]
    });
    let mut fonts = egui::FontDefinitions::default();
    let mut chain = fonts.families[&egui::FontFamily::Proportional].clone();
    for (name, data) in ["ui", "symbol", "semibold", "icons"]
        .into_iter()
        .zip(FONTS.iter())
    {
        if let Some((_, bytes)) = data {
            fonts
                .font_data
                .insert(name.into(), egui::FontData::from_static(bytes).into());
        }
        match name {
            "ui" if data.is_some() => chain.insert(0, name.into()),
            "symbol" if data.is_some() => chain.push(name.into()),
            "semibold" | "icons" => {
                let mut family = chain.clone();
                if data.is_some() {
                    family.insert(0, name.into());
                }
                fonts
                    .families
                    .insert(egui::FontFamily::Name(name.into()), family);
            }
            _ => {}
        }
    }
    fonts.families.insert(egui::FontFamily::Proportional, chain);
    ctx.set_fonts(fonts);
}
fn viewport_id(index: usize) -> egui::ViewportId {
    if index == 0 {
        egui::ViewportId::ROOT
    } else {
        egui::ViewportId::from_hash_of(("screen", index))
    }
}
impl View {
    fn new(
        el: &ActiveEventLoop,
        ctx: &egui::Context,
        graphics: &Graphics,
        index: usize,
    ) -> Result<Self, Box<dyn Error>> {
        let window = el.create_window(
            Window::default_attributes()
                .with_title(if index == 0 {
                    "VelaDock".to_owned()
                } else {
                    format!("VelaDock • {}", index + 1)
                })
                .with_inner_size(PhysicalSize::new(860, 66))
                .with_window_icon(Icon::from_resource(1, None).ok())
                .with_decorations(false)
                .with_skip_taskbar(true)
                .with_no_redirection_bitmap(true)
                .with_resizable(false)
                .with_visible(false)
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_undecorated_shadow(false),
        )?;

        let input = egui_winit::State::new(
            ctx.clone(),
            viewport_id(index),
            &window,
            Some(window.scale_factor() as _),
            None,
            None,
        );

        Ok(Self {
            area: Default::default(),
            surface: graphics.surface(shell::hwnd(&window))?,
            window,
            input,
            glass: Default::default(),
            bounds: [0; 4],
            last: [-1; 15],
            deferred: false,
            visible: false,
            repaint: Instant::now(),
            frame_interval: Duration::from_secs_f64(1. / 60.),
            born: Instant::now(),
            reveal: veladock::motion::Tween::new(1.),
            width: veladock::motion::Tween::new(0.),
            sliding: false,
        })
    }
    fn place(&mut self, m: &winit::monitor::MonitorHandle, dock: &mut Dock, active: bool) {
        self.frame_interval = Duration::from_secs_f64(
            1000.
                / f64::from(
                    m.refresh_rate_millihertz()
                        .unwrap_or(60_000)
                        .clamp(30_000, 240_000),
                ),
        );
        if dock.saver {
            self.frame_interval = self.frame_interval.max(Duration::from_secs_f64(1. / 30.));
        }
        let p = m.position();
        let sz = m.size();
        let scale = m.scale_factor() as f32;
        let (sw, sh) = (sz.width as i32, sz.height as i32);
        self.bounds = [p.x, p.y, p.x + sw, p.y + sh];
        let hwnd = shell::hwnd(&self.window);
        let screen = (sw as f32 / scale).max(1.);
        if active {
            dock.hwnd = hwnd;
            dock.bounds = self.bounds;
            dock.screen_width = screen;
        }
        let popup = active && !dock.page.is_empty();
        let picking = active && dock.picker.is_some();
        let strip =
            ((dock.width_for(screen) * scale).ceil() as i32).min(if dock.cfg.style.full_width {
                sw
            } else {
                sw - 8
            });
        let resizing = !dock.changing_size()
            && self.last[2] > 0
            && dock.animate
            && self.last[6].abs() == (dock.height() * scale).round() as i32;
        let current = self.width.update(
            self.born.elapsed().as_secs_f64(),
            strip as f32,
            if resizing { 0.25 } else { 0. },
            veladock::motion::Curve(0.25, 0.1, 0.25, 1.),
        );
        let strip = current.round().min(sw as f32) as i32;
        if current != self.width.goal() || dock.changing_size() {
            self.repaint = self.repaint.min(Instant::now() + self.frame_interval);
        }
        let size = if !popup {
            egui::Vec2::ZERO
        } else if dock.page == "preview"
            && let Some(size) = dock.single_preview_size()
        {
            size
        } else {
            egui::vec2(dock.popup_width(), dock.popup_height())
        };
        let panel = ((size.x * scale).round() as i32).min(sw - 8);
        let anchor = if matches!(
            dock.page.as_str(),
            "widgets" | "settings" | "options" | "Wallpaper Gallery"
        ) {
            None
        } else {
            dock.anchor.map(|x| (x * scale).round() as i32)
        };
        let raised = if active && !picking && (!popup || dock.hold_icons()) {
            dock.raised.map(|n| (n * scale).round() as i32)
        } else {
            [0; 3]
        };
        let lift_icons = raised[2] > 0 && self.surface.transparent();
        let strip = if lift_icons {
            (strip + (dock.lens.extra * scale).round() as i32).min(sw)
        } else {
            strip
        };
        let [mut left, mut width, mut start, panel_left] =
            dock.cfg.style.place(sw, strip, panel, anchor);
        if lift_icons && !popup {
            // Resize the swap chain once per hover. The window region follows the visible row.
            start = left;
            width = sw;
            left = 0;
        }
        if active {
            dock.geometry = [start, strip, panel_left, panel].map(|n| n as f32 / scale);
        }
        let height = (((dock.height() + if popup { size.y + 8. } else { 0. }) * scale).ceil()
            as i32)
            .min(sh - 120)
            .max(32);
        let height = if lift_icons {
            height + raised[2]
        } else {
            height
        };
        let x = p.x + left;
        let lift = (dock.cfg.lift as f32 * scale) as i32;
        let y = if dock.cfg.top {
            p.y + lift
        } else {
            p.y + sh
                - height
                - lift
                - if dock.taskbar_mode() == 0 {
                    (48. * scale) as i32
                } else {
                    0
                }
        };
        let alpha = if dock.cfg.theme == 1 && !popup {
            (dock.cfg.opacity as u32 * 255 / 100) as u8
        } else {
            255
        };
        let bar = (dock.height() * scale).round() as i32 * if dock.cfg.top { 1 } else { -1 };
        let edge = if dock.cfg.autohide || dock.cfg.style.float {
            0
        } else {
            bar.signum() * ((f32::from(dock.cfg.height()) * scale).round() as i32 + lift + 3)
        };
        self.area.reserve(hwnd, self.bounds, edge);
        let (x, y, width, height, alpha, panel, bar) = if picking {
            (p.x, p.y, sw, sh, 255, 0, 0)
        } else {
            (x, y, width, height, alpha, panel, bar)
        };
        let mouse = shell::cursor();
        let near = mouse.x >= x + start - 5
            && mouse.x <= x + start + strip + 5
            && (p.y..p.y + sh).contains(&mouse.y)
            && if dock.cfg.top {
                mouse.y
                    < if self.visible {
                        y + height + 10
                    } else {
                        p.y + 3
                    }
            } else {
                mouse.y > if self.visible { y - 10 } else { p.y + sh - 4 }
            };
        let fullscreen = !popup && !picking && shell::fullscreen(self.bounds);
        let show = popup
            || picking
            || (!fullscreen
                && (!dock.cfg.autohide
                    || near
                    || (active && dock.dragging())
                    || shell::desktop_foreground(dock.cfg.style.desktop)
                    || dock.recording.is_some()
                    || !dock.alarm.is_empty()));
        let smooth = dock.animate
            && dock.cfg.autohide
            && !picking
            && !popup
            && !fullscreen
            && self.last[2] > 0;
        let secs = if !smooth {
            0.
        } else if show {
            0.2
        } else {
            0.18
        };
        let t = self.reveal.update(
            self.born.elapsed().as_secs_f64(),
            f32::from(show),
            secs,
            if show {
                veladock::motion::OUT
            } else {
                veladock::motion::IN
            },
        );
        self.sliding = t != f32::from(show);
        let visible = show || self.sliding;
        let travel = if dock.cfg.top {
            p.y - height - y
        } else {
            p.y + sh - y
        };
        let y = if self.sliding {
            y + (travel as f32 * (1. - t)).round() as i32
        } else {
            y
        };
        let gap = (8. * scale).round() as i32 + raised[2];
        let radius = if picking {
            0
        } else {
            (2. * f32::from(dock.cfg.style.radius) * scale).round() as i32
        };
        let key = [
            x,
            y,
            width,
            height,
            alpha as i32,
            panel,
            bar,
            strip,
            start,
            panel_left,
            gap,
            radius,
            raised[0],
            raised[1],
            raised[2],
        ];
        if key != self.last {
            let resize = key[2..4] != self.last[2..4];
            let moving = visible && key[..2] != self.last[..2];
            let region = key[2..] != self.last[2..];
            // Keep the previous frame visible until the new popup or icon row is ready.
            self.deferred = self.visible
                && visible
                && self.surface.transparent()
                && !picking
                && self.last[6] != 0
                && (self.deferred
                    || resize && (panel != self.last[5] || raised[2] != self.last[14])
                    || popup && dock.page == "preview" && (resize || panel_left != self.last[9]));
            self.last = key;
            if self.deferred {
                self.window.request_redraw();
            } else {
                self.position(resize, moving, region);
            }
            if !visible {
                self.last[0] = i32::MIN;
            }
        }
        if visible != self.visible {
            // Revealing the bar at a screen edge must leave focus in the active application.
            use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNA, ShowWindow};
            unsafe {
                let _ = ShowWindow(hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
            }
            self.visible = visible;
            if visible {
                self.window.request_redraw();
            }
        }
    }
    fn position(&mut self, resize: bool, moving: bool, region: bool) {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let [
            x,
            y,
            width,
            height,
            alpha,
            panel,
            bar,
            strip,
            start,
            panel_left,
            gap,
            radius,
            a,
            b,
            c,
        ] = self.last;
        let hwnd = shell::hwnd(&self.window);
        if resize || moving {
            let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
            if !moving {
                flags |= SWP_NOMOVE;
            }
            if !resize {
                flags |= SWP_NOSIZE;
            }
            if unsafe { SetWindowPos(hwnd, None, x, y, width, height, flags) }.is_err() {
                self.last = [-1; 15];
                return;
            }
        }
        if region {
            shell::round(
                hwnd,
                width,
                height,
                radius,
                (!self.surface.transparent()).then_some(alpha as u8),
                (panel, strip, start, panel_left, gap, [a, b, c]),
                bar,
            );
        }
    }
    fn pointer(&self) -> egui::Pos2 {
        let scale = self.window.scale_factor() as f32;
        if !self.deferred {
            return shell::client_cursor(shell::hwnd(&self.window), scale);
        }
        // A pending resize paints at the next origin before Windows moves the HWND.
        let p = shell::cursor();
        egui::pos2(
            (p.x - self.last[0]) as f32 / scale,
            (p.y - self.last[1]) as f32 / scale,
        )
    }
}
impl Frame {
    fn new(el: &ActiveEventLoop) -> Result<Self, Box<dyn Error>> {
        let path = shell::home().join("settings.json");
        let fresh = !path.try_exists()?;
        let mut cfg = Settings::load(&path)?;
        if fresh {
            cfg.compact_islands();
            cfg.mode = 2;
        }
        veladock::i18n::set_english(cfg.english);
        let graphics = Graphics::new()?;
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        ctx.options_mut(|o| {
            o.zoom_with_keyboard = false;
            o.preload_font_glyphs = false;
        });
        set_fonts(&ctx);
        let root = View::new(el, &ctx, &graphics, 0)?;
        let mut dock = Dock::new(cfg, shell::hwnd(&root.window));
        dock.taskbar.watch_session(shell::hwnd(&root.window))?;
        if fresh && let Some(m) = root.window.available_monitors().next() {
            dock.fit_initial_layout(m.size().width as f32 / m.scale_factor() as f32);
        }
        dock.backend = format!(
            "{} · {}",
            if graphics.software { "CPU" } else { "GPU" },
            graphics.adapter
        );
        let mut frame = Self {
            _events: shell::apps::ShellEvents::listen(shell::hwnd(&root.window)),
            views: vec![root],
            active: 0,
            ctx,
            graphics,
            dock,
            next: Instant::now(),
            follow: None,
        };
        frame.layout(el);
        Ok(frame)
    }

    fn layout(&mut self, el: &ActiveEventLoop) {
        self.dock.step_height();
        let monitors = self.views[0]
            .window
            .available_monitors()
            .collect::<Vec<_>>();
        if monitors.is_empty() {
            return;
        }
        self.dock.monitors = monitors.len();
        let all = self.dock.cfg.style.display == 1;
        let count = if all { monitors.len() } else { 1 };
        while self.views.len() < count {
            match View::new(el, &self.ctx, &self.graphics, self.views.len()) {
                Ok(v) => self.views.push(v),
                Err(e) => {
                    self.dock.cfg.style.display = 0;
                    self.views.truncate(1);
                    self.active = 0;
                    shell::show_error(&e.to_string());
                    return;
                }
            }
        }
        self.views.truncate(count);
        if self.active >= count {
            self.active = 0;
            self.dock.dismiss();
        }
        if self.dock.cfg.monitor >= monitors.len() {
            self.dock.cfg.monitor = 0;
        }
        if self.dock.cfg.style.display == 2
            && !self.dock.cfg.style.locked
            && self.dock.page.is_empty()
            && self.dock.picker.is_none()
        {
            let p = shell::cursor();
            let dest = monitors
                .iter()
                .position(|m| {
                    let o = m.position();
                    let size = m.size();
                    p.x >= o.x
                        && p.x < o.x + size.width as i32
                        && if self.dock.cfg.top {
                            (o.y..o.y + 4).contains(&p.y)
                        } else {
                            let bottom = o.y + size.height as i32;
                            (bottom - 4..bottom).contains(&p.y)
                        }
                })
                .filter(|&i| i != self.dock.cfg.monitor);
            if let Some(i) = dest {
                match self.follow {
                    Some((id, at)) if id == i => {
                        if at.elapsed().as_millis() > 350 {
                            self.dock.cfg.monitor = i;
                            self.follow = None;
                        }
                    }
                    _ => self.follow = Some((i, Instant::now())),
                }
            } else {
                self.follow = None;
            }
        } else {
            self.follow = None;
        }
        for (i, v) in self.views.iter_mut().enumerate() {
            let mon = &monitors[if all { i } else { self.dock.cfg.monitor }];
            v.place(mon, &mut self.dock, i == self.active);
        }
        let keep = !all && monitors.len() > 1 && self.dock.cfg.style.keep_taskbar;
        self.dock.taskbar.limit_to(keep.then_some(self.dock.bounds));
    }

    fn pass(&mut self, idx: usize) -> egui::FullOutput {
        let active = idx == self.active;
        let count = self.views.len();
        let view = &mut self.views[idx];
        let mut input = view.input.take_egui_input(&view.window);
        let [x, y, w, h, ..] = view.last;
        view.glass.origin = view.deferred.then_some([x, y]);
        self.dock.frame_pointer = view.pointer();
        if view.deferred {
            let scale = view.window.scale_factor() as f32;
            input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w as f32, h as f32) / scale,
            ));
            input
                .events
                .push(egui::Event::PointerMoved(self.dock.frame_pointer));
        }
        self.dock.composed = view.surface.transparent();
        view.glass.prepare(
            &self.graphics.device,
            self.dock.composed && self.dock.live_glass() && (!active || self.dock.picker.is_none()),
        );
        if active {
            self.dock.glass_mode = view.glass.mode;
        }
        self.ctx.run(input, |ctx| {
            if idx == 0 {
                for child in 1..count {
                    ctx.show_viewport_deferred(viewport_id(child), Default::default(), |_, _| {});
                }
            }
            if active {
                self.dock.ui(ctx, &mut view.glass);
            } else {
                self.dock
                    .mirror(ctx, &mut view.glass, shell::hwnd(&view.window));
            }
        })
    }
    fn render(&mut self, idx: usize, el: &ActiveEventLoop) {
        let started = Instant::now();
        let before = self.views[idx].last;
        let mut out = self.pass(idx);
        if self.dock.quit {
            el.exit();
            return;
        }
        if idx == self.active {
            self.layout(el);
        }
        // A click can replace a tall popup with a short strip. Never present the old menu in it.
        let idx = idx.min(self.views.len() - 1);
        if before[2..] != self.views[idx].last[2..] {
            out.append(self.pass(idx));
        }
        let view = &mut self.views[idx];
        let delay = out
            .viewport_output
            .get(&viewport_id(idx))
            .map(|o| o.repaint_delay)
            .unwrap_or(Duration::MAX);
        view.repaint = started + delay.clamp(view.frame_interval, Duration::from_secs(1));
        let (paint, platform, _) = egui_directx11::split_output(out);
        view.input.handle_platform_output(&view.window, platform);
        let size = if view.deferred {
            winit::dpi::PhysicalSize::new(view.last[2] as u32, view.last[3] as u32)
        } else {
            view.window.inner_size()
        };
        if let Err(e) = self.graphics.draw(
            &mut view.surface,
            size,
            view.deferred,
            &self.ctx,
            paint,
            &mut view.glass,
        ) {
            let _ = self.dock.taskbar.apply(0);
            shell::show_error(&e.to_string());
            el.exit();
        } else {
            if view.deferred {
                view.deferred = false;
                view.position(true, true, true);
            }
            if idx == self.active {
                self.dock.present_previews();
            }
        }
    }
}
impl ApplicationHandler for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.0.is_some() {
            return;
        }
        match Frame::new(el) {
            Ok(f) => self.0 = Some(f),
            Err(e) => {
                shell::show_error(&e.to_string());
                el.exit()
            }
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(f) = self.0.as_mut() else { return };
        let Some(idx) = f.views.iter().position(|v| v.window.id() == id) else {
            return;
        };
        if idx != f.active
            && f.dock.picker.is_none()
            && matches!(
                event,
                WindowEvent::CursorEntered { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::HoveredFile(_)
                    | WindowEvent::DroppedFile(_)
                    | WindowEvent::Focused(true)
            )
        {
            f.dock.dismiss();
            f.views[f.active].window.request_redraw();
            f.active = idx;
            f.layout(el);
            if idx >= f.views.len() {
                return;
            }
            f.views[idx].window.request_redraw();
        }
        let view = &mut f.views[idx];
        // After a resize or re-entry the button event can precede the new client coordinates.
        if let WindowEvent::CursorEntered { device_id }
        | WindowEvent::MouseInput { device_id, .. } = event
        {
            let p = view.pointer();
            let _ = view.input.on_window_event(
                &view.window,
                &WindowEvent::CursorMoved {
                    device_id,
                    position: winit::dpi::LogicalPosition::new(p.x, p.y)
                        .to_physical(view.window.scale_factor()),
                },
            );
        }
        let response = view.input.on_window_event(&view.window, &event);
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Moved(p)
                if !view.deferred && (p.x != view.last[0] || p.y != view.last[1]) =>
            {
                view.last[0] = i32::MIN;
                f.next = Instant::now();
            }
            // Preserve very short clicks on sliders even when release precedes WM_PAINT.
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                button: winit::event::MouseButton::Left,
                ..
            } if view.visible => return f.render(idx, el),
            WindowEvent::RedrawRequested => return f.render(idx, el),
            WindowEvent::HoveredFile(_) if idx == f.active => f.dock.file_hover(true),
            WindowEvent::HoveredFileCancelled => f.dock.file_hover(false),
            WindowEvent::DroppedFile(path) if idx == f.active => f
                .dock
                .drop_file(view.pointer(), path.to_string_lossy().into_owned()),
            WindowEvent::Focused(false)
                if idx == f.active
                    && f.dock.page != "preview"
                    && shell::pid(shell::foreground()) != std::process::id() =>
            {
                f.dock.dismiss()
            }
            _ => {}
        }
        if response.repaint {
            view.window.request_redraw();
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(f) = self.0.as_mut() else { return };
        if Instant::now() >= f.next {
            if f.dock.file_hovering() {
                f.dock.external_hover(f.views[f.active].pointer());
            }
            let changed = f.dock.tick();
            f.layout(el);
            let busy = f.ctx.is_using_pointer() || f.dock.file_hovering();
            let mut delay = if busy {
                32
            } else if f.dock.cfg.autohide
                || f.dock.cfg.style.display == 2
                || f.dock.page == "preview"
            {
                if f.dock.cfg.autohide { 50 } else { 100 }
            } else {
                200
            };
            for (idx, view) in f.views.iter().enumerate() {
                if !view.visible {
                    continue;
                }
                let glass = f.dock.live_glass() && (idx != f.active || f.dock.picker.is_none());
                if glass && (idx != f.active || f.dock.page.is_empty()) {
                    delay = delay.min(view.glass.interval(f.dock.saver));
                }
                if changed || glass || (idx == f.active && (busy || f.dock.page == "preview")) {
                    view.window.request_redraw();
                }
            }
            f.next = Instant::now() + Duration::from_millis(delay);
        }
        if let Some(t) = f
            .views
            .iter()
            .filter(|v| v.sliding)
            .map(|v| v.frame_interval)
            .min()
        {
            f.next = f.next.min(Instant::now() + t);
        }
        let mut until = f.next;
        for view in &mut f.views {
            if !view.visible {
                continue;
            }
            if Instant::now() >= view.repaint {
                view.repaint = Instant::now() + Duration::from_secs(1);
                view.window.request_redraw();
            }
            until = until.min(view.repaint);
        }
        el.set_control_flow(ControlFlow::WaitUntil(until));
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.0.take();
    }
}
