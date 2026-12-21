use super::*;
use windows::Win32::Graphics::{
    Direct2D::{Common::*, *},
    Gdi::*,
};
use windows_numerics::Vector2;

struct Source {
    size: [u32; 3],
    bitmap: ID2D1Bitmap1,
    surface: IDXGISurface1,
}
pub struct Effect {
    ctx: ID2D1DeviceContext,
    blur: ID2D1Effect,
    warp: ID2D1Effect,
    input: Option<Source>,
    point: Vector2,
}

fn format(alpha: D2D1_ALPHA_MODE, options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: alpha,
        },
        dpiX: 96.,
        dpiY: 96.,
        bitmapOptions: options,
        ..Default::default()
    }
}

impl Effect {
    pub fn new(device: &ID3D11Device) -> Result<Self> {
        unsafe {
            let ctx = D2D1CreateDevice(&device.cast::<IDXGIDevice>()?, None)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let blur = ctx.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as _,
                D2D1_PROPERTY_TYPE_ENUM,
                &D2D1_BORDER_MODE_HARD.0.to_ne_bytes(),
            )?;
            let saturation = ctx.CreateEffect(&CLSID_D2D1Saturation)?;
            saturation.SetValue(
                D2D1_SATURATION_PROP_SATURATION.0 as _,
                D2D1_PROPERTY_TYPE_FLOAT,
                &1.8f32.to_ne_bytes(),
            )?;
            saturation.SetInput(0, &blur.GetOutput()?, true);
            let warp = ctx.CreateEffect(&CLSID_D2D1DisplacementMap)?;
            warp.SetInput(0, &saturation.GetOutput()?, true);
            for (index, channel) in [
                (
                    D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT,
                    D2D1_CHANNEL_SELECTOR_R,
                ),
                (
                    D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT,
                    D2D1_CHANNEL_SELECTOR_G,
                ),
            ] {
                warp.SetValue(
                    index.0 as _,
                    D2D1_PROPERTY_TYPE_ENUM,
                    &channel.0.to_ne_bytes(),
                )?;
            }
            warp.SetValue(
                D2D1_PROPERTY_CACHED.0 as _,
                D2D1_PROPERTY_TYPE_BOOL,
                &1u32.to_ne_bytes(),
            )?;
            Ok(Self {
                ctx,
                blur,
                warp,
                input: None,
                point: Default::default(),
            })
        }
    }
    fn resize(&mut self, size: [u32; 3]) -> Result<()> {
        let [width, height, radius] = size;
        let pixels = veladock::motion::glass_map(width, height, radius).ok_or(E_INVALIDARG)?;
        let dimensions = D2D_SIZE_U { width, height };
        let mut props = format(D2D1_ALPHA_MODE_IGNORE, D2D1_BITMAP_OPTIONS_NONE);
        props.pixelFormat.format = DXGI_FORMAT_R8G8B8A8_UNORM;
        unsafe {
            let map = self.ctx.CreateBitmap(
                dimensions,
                Some(pixels.as_ptr().cast()),
                width * 4,
                &props,
            )?;
            let bitmap = self.ctx.CreateBitmap(
                dimensions,
                None,
                0,
                &format(
                    D2D1_ALPHA_MODE_IGNORE,
                    D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_GDI_COMPATIBLE,
                ),
            )?;
            let surface = bitmap.GetSurface()?.cast()?;
            let scale = height as f32 / 60.;
            self.blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as _,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(6.1 * scale).to_ne_bytes(),
            )?;
            self.warp.SetValue(
                D2D1_DISPLACEMENTMAP_PROP_SCALE.0 as _,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(16. * scale).to_ne_bytes(),
            )?;
            self.warp.SetInput(1, &map, true);
            self.input = Some(Source {
                size,
                bitmap,
                surface,
            });
        }
        Ok(())
    }
    pub fn grab(
        &mut self,
        origin: [i32; 2],
        offset: [i32; 2],
        size: [u32; 3],
        refresh: bool,
    ) -> Result<()> {
        let resize = self.input.as_ref().is_none_or(|s| s.size != size);
        self.point = Vector2::new(offset[0] as f32, offset[1] as f32);
        if resize {
            self.resize(size)?;
        }
        if !refresh && !resize {
            return Ok(());
        }
        let input = self.input.as_ref().ok_or(E_FAIL)?;
        unsafe {
            // Only the strip below the dock crosses the GDI/DXGI boundary.
            let dst = input.surface.GetDC(true)?;
            let src = GetDC(None);
            let copied = BitBlt(
                dst,
                0,
                0,
                size[0] as i32,
                size[1] as i32,
                Some(src),
                origin[0],
                origin[1],
                SRCCOPY | CAPTUREBLT,
            );
            ReleaseDC(None, src);
            input.surface.ReleaseDC(None)?;
            copied?;
            self.blur.SetInput(0, &input.bitmap, true);
        }
        Ok(())
    }
    pub fn paint(&self, frame: &ID3D11Texture2D) -> Result<()> {
        let [w, h, _] = self.input.as_ref().ok_or(E_FAIL)?.size;
        let props = format(
            D2D1_ALPHA_MODE_PREMULTIPLIED,
            D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        );
        unsafe {
            let target = self
                .ctx
                .CreateBitmapFromDxgiSurface(&frame.cast::<IDXGISurface>()?, Some(&props))?;
            let image = self.warp.GetOutput()?;
            self.ctx.SetTarget(&target);
            self.ctx.BeginDraw();
            let rect = D2D_RECT_F {
                left: 0.,
                top: 0.,
                right: w as f32,
                bottom: h as f32,
            };
            self.ctx.DrawImage(
                &image,
                Some(&self.point),
                Some(&rect),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            let r = self.ctx.EndDraw(None, None);
            self.ctx.SetTarget(None);
            r
        }
    }
}
