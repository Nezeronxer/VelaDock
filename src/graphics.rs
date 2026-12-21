use windows::Win32::{
    Foundation::*,
    Graphics::{
        Direct3D::*,
        Direct3D11::*,
        Dxgi::{Common::*, *},
    },
};
use windows::core::Result;
use winit::window::Window;

pub struct Graphics {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap: IDXGISwapChain,
    painter: egui_directx11::Renderer,
    pub warp: bool,
    size: (u32, u32),
}

impl Graphics {
    pub fn new(hwnd: HWND) -> Result<Self> {
        let mut last = windows::core::Error::from_thread();
        for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            let mut device = None;
            let mut context = None;
            let mut swap = None;
            let desc = DXGI_SWAP_CHAIN_DESC {
                BufferDesc: DXGI_MODE_DESC {
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    ..Default::default()
                },
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                OutputWindow: hwnd,
                Windowed: true.into(),
                SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
                ..Default::default()
            };
            unsafe {
                if let Err(e) = D3D11CreateDeviceAndSwapChain(
                    None,
                    driver,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_FLAG(0),
                    None,
                    D3D11_SDK_VERSION,
                    Some(&desc),
                    Some(&mut swap),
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
            return Ok(Self {
                device,
                context: context.unwrap(),
                swap: swap.unwrap(),
                painter,
                warp: driver == D3D_DRIVER_TYPE_WARP,
                size: (0, 0),
            });
        }
        Err(last)
    }
    pub fn draw(
        &mut self,
        window: &Window,
        ctx: &egui::Context,
        out: egui_directx11::RendererOutput,
    ) -> Result<()> {
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        unsafe {
            if self.size != (size.width, size.height) {
                self.context.ClearState();
                self.swap.ResizeBuffers(
                    0,
                    size.width,
                    size.height,
                    DXGI_FORMAT_UNKNOWN,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )?;
                self.size = (size.width, size.height);
            }
            let frame: ID3D11Texture2D = self.swap.GetBuffer(0)?;
            let mut target = None;
            self.device
                .CreateRenderTargetView(&frame, None, Some(&mut target))?;
            let target = target.unwrap();
            self.context
                .ClearRenderTargetView(&target, &[0.055, 0.07, 0.095, 1.]);
            self.painter
                .render(&self.context, &target, ctx, out, ctx.pixels_per_point())?;
            self.swap.Present(1, DXGI_PRESENT(0)).ok()
        }
    }
}
