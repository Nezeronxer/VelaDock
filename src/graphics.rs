use windows::Win32::{
    Foundation::*,
    Graphics::{
        Direct3D::*,
        Direct3D11::*,
        DirectComposition::*,
        Dxgi::{Common::*, *},
    },
};
use windows::core::{Interface, Result};
use winit::dpi::PhysicalSize;

pub mod glass;
pub struct Graphics {
    pub(crate) device: ID3D11Device,
    context: ID3D11DeviceContext,
    painter: egui_directx11::Renderer,
    pub adapter: String,
    pub software: bool,
}
pub struct Surface {
    swap: IDXGISwapChain1,
    size: (u32, u32),
    composition: Option<(
        IDCompositionDevice,
        IDCompositionTarget,
        IDCompositionVisual,
    )>,
    spare: Option<IDXGISwapChain1>,
}

impl Surface {
    pub fn transparent(&self) -> bool {
        self.composition.is_some()
    }
}

impl Graphics {
    pub fn new() -> Result<Self> {
        let mut last = windows::core::Error::from_thread();
        for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            let mut device = None;
            let mut context = None;
            unsafe {
                if let Err(e) = D3D11CreateDevice(
                    None,
                    driver,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                ) {
                    last = e;
                    continue;
                }
            }
            let device = device.unwrap();
            let painter = egui_directx11::Renderer::new(&device)?;
            let adapter = unsafe {
                device
                    .cast::<IDXGIDevice>()?
                    .GetAdapter()?
                    .cast::<IDXGIAdapter1>()?
                    .GetDesc1()?
            };
            let software = driver == D3D_DRIVER_TYPE_WARP
                || adapter.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0
                || (adapter.VendorId == 0x1414 && adapter.DeviceId == 0x8c);
            let name = String::from_utf16_lossy(&adapter.Description);
            return Ok(Self {
                device,
                context: context.unwrap(),
                painter,
                software,
                adapter: name.trim_end_matches('\0').into(),
            });
        }
        Err(last)
    }
    pub fn surface(&self, hwnd: HWND) -> Result<Surface> {
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
            ..Default::default()
        };
        unsafe {
            let factory: IDXGIFactory2 = self
                .device
                .cast::<IDXGIDevice>()?
                .GetAdapter()?
                .GetParent()?;
            // A premultiplied flip chain lets moving cards overlap the desktop without a CPU readback.
            let compose = || -> Result<Surface> {
                let dxgi: IDXGIDevice = self.device.cast()?;
                let dc: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
                dxgi.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(1)?;
                let flip = DXGI_SWAP_CHAIN_DESC1 {
                    Width: 1,
                    Height: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    Scaling: DXGI_SCALING_STRETCH,
                    ..desc
                };
                let swap = factory.CreateSwapChainForComposition(&self.device, &flip, None)?;
                let target = dc.CreateTargetForHwnd(hwnd, true)?;
                let visual = dc.CreateVisual()?;
                visual.SetContent(&swap)?;
                target.SetRoot(&visual)?;
                dc.Commit()?;
                Ok(Surface {
                    swap,
                    size: (1, 1),
                    composition: Some((dc, target, visual)),
                    spare: None,
                })
            };
            if let Ok(surface) = compose() {
                return Ok(surface);
            }
            let swap = factory.CreateSwapChainForHwnd(&self.device, hwnd, &desc, None, None)?;
            Ok(Surface {
                swap,
                size: (0, 0),
                composition: None,
                spare: None,
            })
        }
    }
    pub fn draw(
        &mut self,
        surface: &mut Surface,
        size: PhysicalSize<u32>,
        stage: bool,
        ctx: &egui::Context,
        out: egui_directx11::RendererOutput,
        glass: &mut crate::screen::Glass,
    ) -> Result<()> {
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        unsafe {
            if stage {
                let next = if let Some(spare) = surface.spare.take() {
                    spare
                } else {
                    let factory: IDXGIFactory2 = self
                        .device
                        .cast::<IDXGIDevice>()?
                        .GetAdapter()?
                        .GetParent()?;
                    let mut desc = surface.swap.GetDesc1()?;
                    desc.Width = size.width;
                    desc.Height = size.height;
                    factory.CreateSwapChainForComposition(&self.device, &desc, None)?
                };
                let desc = next.GetDesc1()?;
                surface.size = (desc.Width, desc.Height);
                surface.spare = Some(std::mem::replace(&mut surface.swap, next));
            }
            let resize = surface.size != (size.width, size.height);
            if resize {
                self.context.ClearState();
                surface.swap.ResizeBuffers(
                    0,
                    size.width,
                    size.height,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
                surface.size = (size.width, size.height);
            }
            let frame: ID3D11Texture2D = surface.swap.GetBuffer(0)?;
            let mut target = None;
            self.device
                .CreateRenderTargetView(&frame, None, Some(&mut target))?;
            let target = target.unwrap();
            self.context.ClearRenderTargetView(&target, &[0.; 4]);
            glass.paint(&frame);
            self.painter
                .render(&self.context, &target, ctx, out, ctx.pixels_per_point())?;
            surface
                .swap
                .Present(u32::from(!resize && !stage), DXGI_PRESENT(0))
                .ok()?;
            if stage && let Some((dc, _, visual)) = &surface.composition {
                visual.SetContent(&surface.swap)?;
                let _ = windows::Win32::Graphics::Dwm::DwmFlush();
                dc.Commit()?;
                // Do not retain a popup-sized pair of buffers after returning to the strip.
                if surface.spare.as_ref().is_some_and(|swap| {
                    swap.GetDesc1()
                        .is_ok_and(|d| d.Height > size.height.saturating_mul(2))
                }) {
                    surface.spare = None;
                }
            }
            Ok(())
        }
    }
}
