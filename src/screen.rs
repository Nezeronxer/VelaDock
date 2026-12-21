use egui::{
    Color32, ColorImage, Context, Mesh, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use std::{mem::size_of, path::PathBuf, ptr, time::Instant};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::Com::CoTaskMemFree,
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
    unsafe {
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Screenshots, KF_FLAG_DEFAULT, None) {
            let path = p.to_string();
            CoTaskMemFree(Some(p.as_ptr().cast()));
            if let Ok(path) = path {
                return path.into();
            }
        }
    }
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(r"Pictures\Screenshots")
}
pub fn capture(
    ctx: &Context,
    hwnd: HWND,
    bounds: [i32; 4],
    window: Option<HWND>,
) -> Result<PathBuf, String> {
    let mut b = bounds;
    if let Some(h) = window {
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(h, &mut r).map_err(|e| e.to_string())?;
        }
        b = [
            b[0].max(r.left),
            b[1].max(r.top),
            b[2].min(r.right),
            b[3].min(r.bottom),
        ];
    }
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
        let _ = windows::Win32::Graphics::Dwm::DwmFlush();
    }
    let img = pixels(b);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNA);
    }
    let img = img.ok_or("Не удалось захватить экран")?;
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
        &img,
    ));
    Ok(name)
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
    pub fn interval(&self) -> u64 {
        if self.stable > 8 { 220 } else { 50 }
    }
    pub fn render(&mut self, ui: &Ui, h: HWND, r: Rect, active: bool, tint: u8) {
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
            .is_none_or(|t| t.elapsed().as_millis() >= self.interval() as u128)
        {
            self.last = Some(Instant::now());
            let mut bounds = RECT::default();
            if unsafe { GetWindowRect(h, &mut bounds) }.is_err() {
                return;
            }
            let Some(img) = pixels([bounds.left, bounds.top, bounds.right, bounds.bottom]) else {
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
