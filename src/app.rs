use crate::{graphics::Graphics, shell, ui::Dock};
use std::{
    error::Error,
    time::{Duration, Instant},
};
use veladock::Settings;
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    platform::windows::WindowAttributesExtWindows,
    window::{Window, WindowId, WindowLevel},
};

struct Frame {
    area: shell::WorkArea,
    window: Window,
    graphics: Graphics,
    input: egui_winit::State,
    ctx: egui::Context,
    dock: Dock,
    bounds: [i32; 4],
    last: [i32; 12],
    visible: bool,
    next: Instant,
    repaint: Instant,
}
#[derive(Default)]
struct Runner(Option<Frame>);
pub fn run() -> Result<(), Box<dyn Error>> {
    use winit::platform::windows::EventLoopBuilderExtWindows;
    let event_loop = EventLoop::builder()
        .with_msg_hook(|msg| {
            // winit passes a pointer to the current MSG, valid only for this callback.
            unsafe { crate::voice::hotkey(&*msg.cast()) }
        })
        .build()?;
    let mut runner = Runner::default();
    event_loop.run_app(&mut runner)?;
    Ok(())
}
impl Frame {
    fn new(el: &ActiveEventLoop) -> Result<Self, Box<dyn Error>> {
        let cfg = Settings::load(&shell::home().join("settings.json"))?;
        let window = el.create_window(
            Window::default_attributes()
                .with_title("VelaDock")
                .with_inner_size(PhysicalSize::new(860, 66))
                .with_decorations(false)
                .with_skip_taskbar(true)
                .with_resizable(false)
                .with_visible(false)
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_undecorated_shadow(false),
        )?;
        let hwnd = shell::hwnd(&window);
        let graphics = Graphics::new(hwnd)?;
        let ctx = egui::Context::default();
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut fonts = egui::FontDefinitions::default();
        for (name, file) in [("ui", "segoeui.ttf"), ("symbol", "seguisym.ttf")] {
            if let Ok(bytes) = std::fs::read(
                std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default())
                    .join("Fonts")
                    .join(file),
            ) {
                fonts
                    .font_data
                    .insert(name.into(), egui::FontData::from_owned(bytes).into());
                let f = fonts
                    .families
                    .get_mut(&egui::FontFamily::Proportional)
                    .unwrap();
                if name == "ui" {
                    f.insert(0, name.into());
                } else {
                    f.push(name.into())
                }
            }
        }
        let mut strong = fonts.families[&egui::FontFamily::Proportional].clone();
        let path = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default())
            .join("Fonts")
            .join("seguisb.ttf");
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("semibold".into(), egui::FontData::from_owned(bytes).into());
            strong.insert(0, "semibold".into());
        }
        fonts
            .families
            .insert(egui::FontFamily::Name("semibold".into()), strong);
        ctx.set_fonts(fonts);
        let input = egui_winit::State::new(
            ctx.clone(),
            ctx.viewport_id(),
            &window,
            Some(window.scale_factor() as _),
            None,
            None,
        );
        let mut frame = Self {
            area: shell::WorkArea::default(),
            window,
            graphics,
            input,
            ctx,
            dock: Dock::new(cfg, hwnd),
            bounds: [0; 4],
            last: [-1; 12],
            visible: false,
            next: Instant::now(),
            repaint: Instant::now(),
        };
        frame.dock.warp = frame.graphics.warp;
        frame.layout();
        Ok(frame)
    }

    fn layout(&mut self) {
        let monitors = self.window.available_monitors().collect::<Vec<_>>();
        self.dock.monitors = monitors.len();
        let Some(m) = monitors
            .get(self.dock.cfg.monitor)
            .cloned()
            .or_else(|| self.window.primary_monitor())
        else {
            return;
        };
        let p = m.position();
        let sz = m.size();
        let scale = m.scale_factor() as f32;
        let (sw, sh) = (sz.width as i32, sz.height as i32);
        self.bounds = [p.x, p.y, p.x + sw, p.y + sh];
        self.dock.bounds = self.bounds;
        self.dock.screen_width = (sw as f32 / scale).max(1.);
        let dock = &self.dock;
        let popup = !dock.page.is_empty();
        let strip = ((dock.width() * scale).ceil() as i32).min(if dock.cfg.style.full_width {
            sw
        } else {
            sw - 8
        });
        let panel = if popup {
            ((dock.popup_width() * scale).round() as i32).min(sw - 8)
        } else {
            0
        };
        let anchor = if matches!(dock.page.as_str(), "widgets" | "settings") {
            None
        } else {
            dock.anchor.map(|x| (x * scale).round() as i32)
        };
        let [left, width, start, panel_left] = dock.cfg.style.place(sw, strip, panel, anchor);
        self.dock.geometry = [start, strip, panel_left, panel].map(|n| n as f32 / scale);
        let dock = &self.dock;
        let height = (((dock.height() + if popup { dock.popup_height() + 8. } else { 0. }) * scale)
            .ceil() as i32)
            .min(sh - 120)
            .max(32);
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
            bar + bar.signum() * (lift + 3)
        };
        self.area.reserve(dock.hwnd, self.bounds, edge);
        let (x, y, width, height, alpha, panel, bar) = if dock.picker.is_some() {
            (p.x, p.y, sw, sh, 255, 0, 0)
        } else {
            (x, y, width, height, alpha, panel, bar)
        };
        let gap = (8. * scale).round() as i32;
        let radius = if dock.picker.is_some() {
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
        ];
        if key != self.last {
            let _ = self
                .window
                .request_inner_size(PhysicalSize::new(width as u32, height as u32));
            self.window.set_outer_position(PhysicalPosition::new(x, y));
            shell::round(
                dock.hwnd,
                width,
                height,
                radius,
                alpha,
                (panel, strip, start, panel_left, gap),
                bar,
            );
            self.last = key;
        }
        let mouse = shell::cursor();
        let near = mouse.x >= x - 5
            && mouse.x <= x + width + 5
            && mouse.y >= p.y
            && mouse.y < p.y + sh
            && if dock.cfg.top {
                mouse.y < y + height + 10
            } else {
                mouse.y > y - 10
            };
        let visible = popup
            || dock.picker.is_some()
            || (!shell::fullscreen(self.bounds)
                && (!dock.cfg.autohide
                    || near
                    || shell::desktop_foreground(dock.cfg.style.desktop)
                    || dock.recording.is_some()
                    || !dock.alarm.is_empty()));
        if visible != self.visible {
            self.window.set_visible(visible);
            self.visible = visible;
            if visible {
                self.window.request_redraw();
            }
        }
    }
    fn pointer(&self) -> egui::Pos2 {
        let p = shell::cursor();
        let scale = self.window.scale_factor() as f32;
        let origin = self.window.inner_position().unwrap_or_default();
        egui::pos2(
            (p.x - origin.x) as f32 / scale,
            (p.y - origin.y) as f32 / scale,
        )
    }
    fn render(&mut self, el: &ActiveEventLoop) {
        let input = self.input.take_egui_input(&self.window);
        let out = self.ctx.run(input, |ctx| self.dock.ui(ctx));
        let delay = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|o| o.repaint_delay)
            .unwrap_or(Duration::MAX);
        self.repaint =
            Instant::now() + delay.clamp(Duration::from_millis(15), Duration::from_secs(1));
        let (paint, platform, _) = egui_directx11::split_output(out);
        self.input.handle_platform_output(&self.window, platform);
        if let Err(e) = self.graphics.draw(&self.window, &self.ctx, paint) {
            let _ = self.dock.taskbar.apply(0);
            shell::show_error(&e.to_string());
            el.exit();
            return;
        }
        if self.dock.quit {
            el.exit();
        } else {
            self.layout();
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
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(f) = self.0.as_mut() else { return };
        let response = f.input.on_window_event(&f.window, &event);
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Moved(p) if p.x != f.last[0] || p.y != f.last[1] => {
                f.last[0] = i32::MIN;
                f.next = Instant::now();
            }
            // egui-winit marks RedrawRequested itself as repaintable. Rendering schedules its own deadline.
            WindowEvent::RedrawRequested => return f.render(el),
            WindowEvent::HoveredFile(_) => f.dock.file_hover(true),
            WindowEvent::HoveredFileCancelled => f.dock.file_hover(false),
            WindowEvent::DroppedFile(path) => f
                .dock
                .drop_file(f.pointer(), path.to_string_lossy().into_owned()),
            WindowEvent::Focused(false)
                if f.dock.page != "preview"
                    && shell::pid(shell::foreground()) != std::process::id() =>
            {
                f.dock.dismiss()
            }
            _ => {}
        }
        if response.repaint {
            f.window.request_redraw();
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(f) = self.0.as_mut() else { return };
        if Instant::now() >= f.next {
            if f.dock.file_hovering() {
                f.dock.external_hover(f.pointer());
            }
            let changed = f.dock.tick();
            f.layout();
            let busy = f.ctx.is_using_pointer();
            let glass = f.dock.cfg.theme == 0
                && f.visible
                && f.dock.page.is_empty()
                && f.dock.picker.is_none();
            if f.visible && (changed || busy || glass || f.dock.page == "preview") {
                f.window.request_redraw();
            }
            f.next = Instant::now()
                + Duration::from_millis(if busy {
                    32
                } else if glass {
                    f.dock.glass.interval()
                } else if f.dock.cfg.autohide || f.dock.page == "preview" {
                    100
                } else {
                    200
                });
        }
        if f.visible && Instant::now() >= f.repaint {
            f.repaint = Instant::now() + Duration::from_secs(1);
            f.window.request_redraw();
        }
        el.set_control_flow(ControlFlow::WaitUntil(if f.visible {
            f.next.min(f.repaint)
        } else {
            f.next
        }));
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.0.take();
    }
}
