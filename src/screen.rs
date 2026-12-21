use egui::{
    Color32, ColorImage, Context, Mesh, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use std::{mem::size_of, path::PathBuf, ptr, time::Instant};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};

fn pixels([x, y, right, bottom]: [i32; 4]) -> Option<image::RgbaImage> {
    let (w, h) = (right - x, bottom - y);
    if w < 1 || h < 1 || i64::from(w) * i64::from(h) > 40_000_000 {
        return None;
    }
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let mut bits = ptr::null_mut();
        let bitmap = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let src = GetDC(None);
        let dst = CreateCompatibleDC(Some(src));
        let old = SelectObject(dst, bitmap.into());
        let ok = BitBlt(dst, 0, 0, w, h, Some(src), x, y, SRCCOPY | CAPTUREBLT).is_ok();
        let _ = GdiFlush();
        let mut data = if ok {
            std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as _).to_vec()
        } else {
            vec![]
        };
        SelectObject(dst, old);
        let _ = DeleteDC(dst);
        ReleaseDC(None, src);
        let _ = DeleteObject(bitmap.into());
        for px in data.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            px[3] = 255;
        }
        image::RgbaImage::from_raw(w as _, h as _, data)
    }
}
pub fn folder() -> PathBuf {
    veladock::known_folder(&FOLDERID_Screenshots).unwrap_or_else(|_| {
        PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
            .join(r"Pictures\Screenshots")
    })
}
#[derive(Clone, Copy, PartialEq)]
pub enum Capture {
    Screen,
    Window,
    Area,
}

pub fn grab(hwnd: HWND, bounds: [i32; 4]) -> Result<image::RgbaImage, String> {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
        let _ = windows::Win32::Graphics::Dwm::DwmFlush();
    }
    let img = pixels(bounds);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    img.ok_or("Не удалось захватить экран".into())
}
pub fn save(ctx: &Context, img: &image::RgbaImage) -> Result<PathBuf, String> {
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = dir.join(
        chrono::Local::now()
            .format("VelaDock-%Y%m%d-%H%M%S-%3f.png")
            .to_string(),
    );
    img.save(&name).map_err(|e| e.to_string())?;
    ctx.copy_image(ColorImage::from_rgba_unmultiplied(
        [img.width() as _, img.height() as _],
        img,
    ));
    Ok(name)
}

pub enum Selection {
    Cancel,
    Save(image::RgbaImage),
}

pub struct Picker {
    pixels: image::RgbaImage,
    texture: TextureHandle,
    windows: Option<Vec<Rect>>,
    origin: Option<egui::Pos2>,
}
impl Picker {
    pub fn new(ctx: &Context, img: image::RgbaImage, kind: Capture, b: [i32; 4]) -> Self {
        let texture = ctx.load_texture(
            "select-shot",
            ColorImage::from_rgba_unmultiplied([img.width() as _, img.height() as _], &img),
            TextureOptions::LINEAR,
        );
        let windows = (kind == Capture::Window).then(|| {
            crate::shell::windows()
                .into_iter()
                .filter_map(|app| unsafe {
                    use windows::Win32::Graphics::Dwm::*;
                    if IsIconic(app.handle).as_bool() {
                        return None;
                    }
                    let mut rect = RECT::default();
                    if DwmGetWindowAttribute(
                        app.handle,
                        DWMWA_EXTENDED_FRAME_BOUNDS,
                        ptr::from_mut(&mut rect).cast(),
                        size_of::<RECT>() as _,
                    )
                    .is_err()
                    {
                        GetWindowRect(app.handle, &mut rect).ok()?;
                    }
                    Some(Rect::from_min_max(
                        pos2((rect.left - b[0]) as _, (rect.top - b[1]) as _),
                        pos2((rect.right - b[0]) as _, (rect.bottom - b[1]) as _),
                    ))
                })
                .collect()
        });
        Self {
            pixels: img,
            texture,
            windows,
            origin: None,
        }
    }
    pub fn show(&mut self, ctx: &Context) -> Option<Selection> {
        use egui::{Align2, CursorIcon, FontId, Key, LayerId, Stroke, StrokeKind};
        if ctx.input(|i| i.key_pressed(Key::Escape) || i.pointer.secondary_clicked()) {
            return Some(Selection::Cancel);
        }
        let panel = ctx.screen_rect();
        let scale = ctx.pixels_per_point();
        let p = ctx.layer_painter(LayerId::background());
        let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        p.image(self.texture.id(), panel, uv, Color32::WHITE);
        p.rect_filled(panel, 0, Color32::from_black_alpha(114));
        ctx.set_cursor_icon(if self.windows.is_some() {
            CursorIcon::PointingHand
        } else {
            CursorIcon::Crosshair
        });
        let pos = ctx.input(|i| i.pointer.interact_pos());
        let mut selection = None;
        if let Some(pos) = pos {
            if ctx.input(|i| i.pointer.primary_pressed()) {
                self.origin = Some(pos);
            }
            selection = if let Some(windows) = &self.windows {
                windows
                    .iter()
                    .find(|r| r.contains(pos * scale))
                    .map(|r| Rect::from_min_max(r.min / scale, r.max / scale))
            } else {
                self.origin.map(|a| Rect::from_two_pos(a, pos))
            };
        }
        if let Some(r) = selection
            .map(|r| r.intersect(panel))
            .filter(|r| r.is_positive())
        {
            p.with_clip_rect(r)
                .image(self.texture.id(), panel, uv, Color32::WHITE);
            p.rect_stroke(r, 0, Stroke::new(1_f32, Color32::WHITE), StrokeKind::Inside);
            if self.origin.is_some() && ctx.input(|i| i.pointer.primary_released()) {
                let (width, height) = self.pixels.dimensions();
                let x = ((r.left() * scale) as u32).min(width);
                let y = ((r.top() * scale) as u32).min(height);
                let w = ((r.right() * scale).ceil() as u32)
                    .min(width)
                    .saturating_sub(x);
                let h = ((r.bottom() * scale).ceil() as u32)
                    .min(height)
                    .saturating_sub(y);
                if w > 1 && h > 1 {
                    return Some(Selection::Save(
                        image::imageops::crop_imm(&self.pixels, x, y, w, h).to_image(),
                    ));
                }
            }
        }
        if ctx.input(|i| i.pointer.primary_released()) {
            self.origin = None;
        }
        let label = if self.windows.is_some() {
            "Выберите окно     •     Esc для отмены"
        } else {
            "Выделите область     •     Esc для отмены"
        };
        let center = panel.center_bottom() - vec2(0., 34.);
        p.rect_filled(
            Rect::from_center_size(center, vec2(336., 34.)),
            17,
            Color32::from_black_alpha(210),
        );
        p.text(
            center,
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(14.),
            Color32::WHITE,
        );
        None
    }
}

pub fn recent() -> Vec<String> {
    let mut paths: Vec<_> = std::fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|s| s.is_file())
                && e.file_name().to_string_lossy().starts_with("VelaDock-")
                && e.path()
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("png") || s.eq_ignore_ascii_case("jpg"))
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    paths.sort_unstable_by_key(|p| std::cmp::Reverse(p.0));
    paths
        .into_iter()
        .take(3)
        .map(|(_, p)| p.to_string_lossy().into_owned())
        .collect()
}

#[derive(Default)]
pub struct Glass {
    image: Option<TextureHandle>,
    last: Option<Instant>,
    previous: Vec<u8>,
    excluded: bool,
    stable: u8,
}
impl Glass {
    pub fn interval(&self, saver: bool) -> u64 {
        if saver {
            return 350;
        }
        if self.stable > 8 { 220 } else { 50 }
    }
    pub fn render(&mut self, ui: &Ui, h: HWND, r: Rect, active: bool, tint: u8, saver: bool) {
        if crate::shell::windows_build() < 19041 {
            return;
        }
        if active != self.excluded {
            let affinity = if active {
                WDA_EXCLUDEFROMCAPTURE
            } else {
                WDA_NONE
            };
            if unsafe { SetWindowDisplayAffinity(h, affinity) }.is_err() {
                return;
            }
            self.excluded = active;
            self.last = None;
            self.image = None;
            self.previous.clear();
            self.stable = 0;
            return;
        }
        if !active {
            return;
        }
        if self
            .last
            .is_none_or(|t| t.elapsed().as_millis() >= self.interval(saver) as u128)
        {
            self.last = Some(Instant::now());
            let mut bounds = RECT::default();
            if unsafe { GetWindowRect(h, &mut bounds) }.is_err() {
                return;
            }
            let scale = ui.ctx().pixels_per_point();
            let x = bounds.left + (r.left() * scale).round() as i32;
            let y = bounds.top + (r.top() * scale).round() as i32;
            let Some(img) = pixels([
                x,
                y,
                x + (r.width() * scale).round() as i32,
                y + (r.height() * scale).round() as i32,
            ]) else {
                return;
            };
            if img.as_raw() != &self.previous {
                self.stable = 0;
                let im =
                    ColorImage::from_rgba_unmultiplied([img.width() as _, img.height() as _], &img);
                if let Some(tex) = &mut self.image {
                    tex.set(im, TextureOptions::LINEAR)
                } else {
                    self.image = Some(ui.ctx().load_texture(
                        "backdrop",
                        im,
                        TextureOptions::LINEAR,
                    ));
                }
                self.previous = img.into_raw();
            } else {
                self.stable = self.stable.saturating_add(1);
            }
        }
        let Some(texture) = &self.image else { return };
        let mut mesh = Mesh::with_texture(texture.id());
        let cols = (r.width() / 10.).ceil().max(4.) as u32;
        for y in 0..=12 {
            for x in 0..=cols {
                let (u, v) = (x as f32 / cols as f32, y as f32 / 12.);
                let pt = r.min + vec2(u * r.width(), v * r.height());
                let bend = |n: f32| {
                    let z = 2. * n - 1.;
                    z * (1. - z.abs()).powi(2)
                };
                let uv = pos2(u + bend(u) * 0.15, v + bend(v) * 0.65);
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: pt,
                    uv,
                    color: Color32::WHITE,
                });
                if x > 0 && y > 0 {
                    let i = y * (cols + 1) + x;
                    mesh.add_triangle(i - cols - 2, i - 1, i);
                    mesh.add_triangle(i - cols - 2, i, i - cols - 1);
                }
            }
        }
        ui.painter().add(mesh);
        ui.painter().rect_filled(
            r,
            0,
            Color32::from_rgba_unmultiplied(18, 28, 38, tint.saturating_mul(2)),
        );
    }
}
