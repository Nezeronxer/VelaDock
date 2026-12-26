use egui::{
    Color32, ColorImage, Context, Mesh, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use std::{mem::size_of, path::PathBuf, ptr, sync::Arc, time::Instant};
use veladock::i18n::tr;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub(crate) fn pixels([x, y, right, bottom]: [i32; 4]) -> Option<image::RgbaImage> {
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

impl Glass {
    pub fn grab(&mut self, hwnd: HWND, bounds: [i32; 4]) -> Result<image::RgbaImage, String> {
        // Keeping keyboard focus here prevents the previous editor's caret appearing in OCR.
        unsafe {
            let exclude = !self.excluded
                && crate::shell::windows_build() >= 19041
                && SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok();
            let hide = !exclude && !self.excluded;
            if hide {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            let _ = windows::Win32::Graphics::Dwm::DwmFlush();
            let img = pixels(bounds);
            if exclude {
                self.excluded = SetWindowDisplayAffinity(hwnd, WDA_NONE).is_err();
            }
            if hide {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            img.ok_or(tr("Не удалось захватить экран").into())
        }
    }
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
            tr("Выберите окно     •     Esc для отмены")
        } else {
            tr("Выделите область     •     Esc для отмены")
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

fn recognize(file: &str) -> Result<String, String> {
    use windows::{
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
    };
    let path = std::path::Path::new(file);
    if !crate::shell::local_path(file)
        || path.parent() != Some(&folder())
        || !path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("VelaDock-"))
        || !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= (160 << 20))
    {
        return Err(tr("Снимок недоступен").into());
    }
    let err = |e: windows::core::Error| e.to_string();
    let max = OcrEngine::MaxImageDimension().map_err(err)?.min(10_000);
    let mut reader = image::ImageReader::open(path).map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(192 << 20);
    limits.max_image_height = Some(20_000);
    limits.max_image_width = limits.max_image_height;
    reader.limits(limits);
    let img = reader.decode().map_err(|e| e.to_string())?;
    let gray = if img.width().max(img.height()) > max {
        img.thumbnail(max, max).into_luma8()
    } else {
        img.into_luma8()
    };
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| {
            let lang = OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?;
            OcrEngine::TryCreateFromLanguage(&lang)
        })
        .map_err(|_| tr("В настройках языка Windows добавьте распознавание текста"))?;
    let writer = DataWriter::new().map_err(err)?;
    writer.WriteBytes(&gray).map_err(err)?;
    let buffer = writer.DetachBuffer().map_err(err)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Gray8,
        gray.width() as _,
        gray.height() as _,
    )
    .map_err(err)?;
    let read = engine.RecognizeAsync(&bitmap).and_then(|op| op.join());
    let _ = bitmap.Close();
    let lines = read.and_then(|v| v.Lines()).map_err(err)?;
    let text = lines
        .into_iter()
        .filter_map(|l| l.Text().ok().map(|s| s.to_string()))
        .collect::<Vec<_>>()
        .join("\r\n");
    if text.trim().is_empty() {
        Err(tr("Текст на снимке не найден").into())
    } else {
        Ok(text)
    }
}

pub fn ocr(file: String) -> std::sync::mpsc::Receiver<Result<String, String>> {
    use windows::Win32::System::Com::*;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            return;
        }
        let _ = tx.send(recognize(&file));
        unsafe { CoUninitialize() };
    });
    rx
}

#[derive(Default)]
pub struct Glass {
    pub origin: Option<[i32; 2]>,
    image: Option<TextureHandle>,
    last: Option<Instant>,
    previous: Vec<u8>,
    excluded: bool,
    stable: u8,
    direct: Option<crate::graphics::glass::Effect>,
    pub mode: Option<i32>,
    prepared: bool,
    mesh: Option<(Rect, Arc<Mesh>)>,
}
impl Glass {
    pub fn prepare(&mut self, device: &ID3D11Device, active: bool) {
        self.prepared = false;
        if !active {
            self.direct = None;
        } else if self.direct.is_none() && self.mode.unwrap_or(0) == 0 {
            match crate::graphics::glass::Effect::new(device) {
                Ok(effect) => self.direct = Some(effect),
                Err(e) => self.mode = Some(e.code().0),
            }
        }
    }
    pub fn paint(&mut self, frame: &ID3D11Texture2D) {
        if self.prepared
            && let Some(fx) = &self.direct
        {
            if let Err(e) = fx.paint(frame) {
                self.mode = Some(e.code().0);
                self.direct = None;
                self.last = None;
            } else {
                self.mode = Some(0);
            }
        }
    }
    pub fn interval(&self, saver: bool) -> u64 {
        if saver {
            return 350;
        }
        if self.direct.is_some() {
            return 66;
        }
        if self.stable > 8 { 220 } else { 50 }
    }
    pub fn render(
        &mut self,
        ui: &Ui,
        h: HWND,
        r: Rect,
        active: bool,
        radius: u8,
        saver: bool,
    ) -> bool {
        self.prepared = false;
        if crate::shell::windows_build() < 19041 {
            return false;
        }
        if active != self.excluded {
            let affinity = if active {
                WDA_EXCLUDEFROMCAPTURE
            } else {
                WDA_NONE
            };
            if unsafe { SetWindowDisplayAffinity(h, affinity) }.is_err() {
                return false;
            }
            self.excluded = active;
            self.last = None;
            self.image = None;
            self.mesh = None;
            self.previous = Vec::new();
            self.stable = 0;
            if active {
                let _ = unsafe { windows::Win32::Graphics::Dwm::DwmFlush() };
            }
        }
        if !active {
            return false;
        }
        let refresh = self
            .last
            .is_none_or(|t| t.elapsed().as_millis() >= self.interval(saver) as u128);
        let scale = ui.ctx().pixels_per_point();
        let offset = [
            (r.left() * scale).round() as i32,
            (r.top() * scale).round() as i32,
        ];
        let w = (r.width() * scale).round() as u32;
        let height = (r.height() * scale).round() as u32;
        let [left, top] = if let Some(origin) = self.origin {
            origin
        } else {
            let mut bounds = RECT::default();
            if unsafe { GetWindowRect(h, &mut bounds) }.is_err() {
                return false;
            }
            [bounds.left, bounds.top]
        };
        let x = left + offset[0];
        let y = top + offset[1];
        if refresh {
            self.last = Some(Instant::now());
        }
        if let Some(fx) = &mut self.direct {
            let size = [w, height, (f32::from(radius) * scale).round() as u32];
            match fx.grab([x, y], offset, size, refresh) {
                Ok(()) => {
                    self.prepared = true;
                    return true;
                }
                Err(e) => {
                    self.mode = Some(e.code().0);
                    self.direct = None;
                }
            }
        }
        if refresh || self.image.is_none() {
            let Some(img) = pixels([x, y, x + w as i32, y + height as i32]) else {
                return false;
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
        let Some(texture) = &self.image else {
            return false;
        };
        if self.mesh.as_ref().is_none_or(|(area, _)| *area != r) {
            self.mesh = Some((r, Arc::new(mesh(r, texture.id()))));
        }
        if let Some((_, mesh)) = &self.mesh {
            ui.painter().add(mesh.clone());
        }
        true
    }
}
fn mesh(r: Rect, id: egui::TextureId) -> Mesh {
    let mut mesh = Mesh::with_texture(id);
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
    mesh
}
