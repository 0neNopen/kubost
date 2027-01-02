use super::glass_effect::Desktop;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

use windows::core::{w, Interface, Result, BOOL, HRESULT, PCWSTR};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
    D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1BitmapBrush1, ID2D1Device, ID2D1DeviceContext,
    ID2D1Factory1, ID2D1PathGeometry, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_ROUND,
    D2D1_DASH_STYLE_SOLID, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_LAYER_PARAMETERS1, D2D1_LINE_JOIN_ROUND, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES1,
    D2D1_STROKE_TRANSFORM_TYPE_NORMAL, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_9_1, D3D_FEATURE_LEVEL_9_3,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTypography,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_RANGE,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

macro_rules! pt {
    ($p:expr) => {{
        let (x, y) = $p;
        let mut v = D2D1_ELLIPSE::default().point;
        v.X = x;
        v.Y = y;
        v
    }};
}

macro_rules! identity_matrix {
    () => {{
        let mut m = D2D1_LAYER_PARAMETERS1::default().maskTransform;
        m.M11 = 1.0;
        m.M22 = 1.0;
        m
    }};
}

const BASE_DPI: f32 = 96.0;
struct GpuResources {
    brush: ID2D1SolidColorBrush,
    round_stroke: ID2D1StrokeStyle,
    target_bitmap: ID2D1Bitmap1,
    d2d_context: ID2D1DeviceContext,
    _d2d_device: ID2D1Device,
    presentation: Option<Presentation>,
    _dxgi_device: IDXGIDevice,
    _d3d_device: ID3D11Device,
}
// Track application-owned presentation targets, independent of driver caches.
use std::sync::atomic::{AtomicUsize, Ordering};
static LIVE_TARGETS: AtomicUsize = AtomicUsize::new(0);
pub fn live_targets() -> usize {
    LIVE_TARGETS.load(Ordering::Relaxed)
}
struct TargetLifetime;
impl Drop for TargetLifetime {
    fn drop(&mut self) {
        LIVE_TARGETS.fetch_sub(1, Ordering::Relaxed);
    }
}
struct Presentation {
    host: Host,
    swap_chain: IDXGISwapChain1,
    _lifetime: TargetLifetime,
}
enum Host {
    Overlay(Rc<Desktop>),
    Panel {
        _dcomp_visual: IDCompositionVisual,
        _dcomp_target: IDCompositionTarget,
        dcomp_device: IDCompositionDevice,
    },
}

fn create_gpu_resources(
    hwnd: HWND,
    d2d_factory: &ID2D1Factory1,
    width_px: u32,
    height_px: u32,
    dpi_scale: f32,
    warp: bool,
    desktop: Option<Rc<Desktop>>,
) -> Result<GpuResources> {
    let d3d_device = create_d3d11_device(warp)?;
    let dxgi_device: IDXGIDevice = d3d_device.cast()?;
    let presentation = if hwnd.is_invalid() {
        None
    } else {
        let dxgi_adapter: IDXGIAdapter = unsafe { dxgi_device.GetAdapter()? };
        let dxgi_factory: IDXGIFactory2 = unsafe { dxgi_adapter.GetParent()? };

        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width_px,
            Height: height_px,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: BOOL(0),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };
        let swap_chain =
            unsafe { dxgi_factory.CreateSwapChainForComposition(&d3d_device, &desc, None)? };

        let host = if let Some(desktop) = desktop {
            desktop.attach(&swap_chain, width_px, height_px, dpi_scale)?;
            Host::Overlay(desktop)
        } else {
            let dcomp_device: IDCompositionDevice =
                unsafe { DCompositionCreateDevice(&dxgi_device)? };
            let target = unsafe { dcomp_device.CreateTargetForHwnd(hwnd, true)? };
            let visual = unsafe { dcomp_device.CreateVisual()? };
            unsafe {
                visual.SetContent(&swap_chain)?;
                target.SetRoot(&visual)?;
            }
            Host::Panel {
                _dcomp_visual: visual,
                _dcomp_target: target,
                dcomp_device,
            }
        };
        LIVE_TARGETS.fetch_add(1, Ordering::Relaxed);
        Some(Presentation {
            _lifetime: TargetLifetime,
            host,
            swap_chain,
        })
    };
    let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_device)? };
    let d2d_context = unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)? };
    let target_bitmap = if let Some(p) = &presentation {
        create_target_bitmap(&p.swap_chain, &d2d_context, dpi_scale)?
    } else {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96. * dpi_scale,
            dpiY: 96. * dpi_scale,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        unsafe {
            d2d_context.CreateBitmap(
                D2D_SIZE_U {
                    width: width_px,
                    height: height_px,
                },
                None,
                0,
                &props,
            )?
        }
    };
    unsafe {
        d2d_context.SetTarget(&target_bitmap);
        d2d_context.SetDpi(BASE_DPI * dpi_scale, BASE_DPI * dpi_scale);
        d2d_context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        d2d_context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    }

    let brush = unsafe { d2d_context.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)? };
    let round_props = D2D1_STROKE_STYLE_PROPERTIES1 {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        dashCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        miterLimit: 1.0,
        dashStyle: D2D1_DASH_STYLE_SOLID,
        dashOffset: 0.0,
        transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
    };
    let round_stroke: ID2D1StrokeStyle =
        unsafe { d2d_factory.CreateStrokeStyle(&round_props, None)? }.into();

    Ok(GpuResources {
        brush,
        round_stroke,
        target_bitmap,
        d2d_context,
        _d2d_device: d2d_device,
        presentation,
        _dxgi_device: dxgi_device,
        _d3d_device: d3d_device,
    })
}

fn create_d3d11_device(warp: bool) -> Result<ID3D11Device> {
    let feature_levels = [
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
        D3D_FEATURE_LEVEL_9_3,
        D3D_FEATURE_LEVEL_9_1,
    ];
    if !warp {
        let mut device: Option<ID3D11Device> = None;
        let hw_result = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
        };
        if hw_result.is_ok() {
            if let Some(dev) = device {
                return Ok(dev);
            }
        }
    }
    let mut warp_device: Option<ID3D11Device> = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&feature_levels),
            D3D11_SDK_VERSION,
            Some(&mut warp_device),
            None,
            None,
        )?;
    }
    warp_device.ok_or_else(|| windows::core::Error::from_hresult(HRESULT(0x8000_4005u32 as i32)))
}

fn create_target_bitmap(
    swap_chain: &IDXGISwapChain1,
    d2d_context: &ID2D1DeviceContext,
    dpi_scale: f32,
) -> Result<ID2D1Bitmap1> {
    let surface: IDXGISurface = unsafe { swap_chain.GetBuffer(0)? };
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: BASE_DPI * dpi_scale,
        dpiY: BASE_DPI * dpi_scale,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        ..Default::default()
    };
    unsafe { d2d_context.CreateBitmapFromDxgiSurface(&surface, Some(&props)) }
}

fn create_bgra_bitmap(
    ctx: &ID2D1DeviceContext,
    width: u32,
    height: u32,
    bgra_premul: &[u8],
) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: BASE_DPI,
        dpiY: BASE_DPI,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        ..Default::default()
    };
    unsafe {
        ctx.CreateBitmap(
            D2D_SIZE_U { width, height },
            Some(bgra_premul.as_ptr().cast()),
            width * 4,
            &props,
        )
    }
}

fn create_tabular_typography(dwrite: &IDWriteFactory) -> Result<IDWriteTypography> {
    let typography = unsafe { dwrite.CreateTypography()? };
    unsafe {
        typography.AddFontFeature(DWRITE_FONT_FEATURE {
            nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
            parameter: 1,
        })?;
    }
    Ok(typography)
}

fn create_text_format(
    dwrite: &IDWriteFactory,
    family: PCWSTR,
    size_dip: f32,
    weight: DWRITE_FONT_WEIGHT,
    text_align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
    paragraph_align: windows::Win32::Graphics::DirectWrite::DWRITE_PARAGRAPH_ALIGNMENT,
) -> Result<IDWriteTextFormat> {
    let format = unsafe {
        dwrite.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size_dip.max(6.0),
            w!(""),
        )?
    };
    unsafe {
        format.SetTextAlignment(text_align)?;
        format.SetParagraphAlignment(paragraph_align)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let sign = dwrite.CreateEllipsisTrimmingSign(&format)?;
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            delimiter: 0,
            delimiterCount: 0,
        };
        format.SetTrimming(&trimming, Some(&sign))?;
    }
    Ok(format)
}

use super::layout::Rect;
use crate::core::color::Rgb;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter3, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
    DXGI_QUERY_VIDEO_MEMORY_INFO,
};

pub fn rgb(n: u32) -> Rgb {
    [n >> 16, (n >> 8) & 255, n & 255].map(|c| c as f32 / 255.)
}
fn color([r, g, b]: Rgb, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r,
        g,
        b,
        a: a.clamp(0., 1.),
    }
}
fn bounds(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}
fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: bounds(r),
        radiusX: radius,
        radiusY: radius,
    }
}
pub const WHITE: u32 = 0xeff2f7;
pub const SECONDARY: u32 = 0xaaaab4;
pub const MUTED: u32 = 0x92929e;
pub const BLUE: u32 = 0x0a84ff;

type Fonts = HashMap<(u32, bool, bool), IDWriteTextFormat>;
struct Image {
    brush: ID2D1BitmapBrush1,
    width: f32,
    height: f32,
}
pub struct Renderer {
    gpu: GpuResources,
    d2d: ID2D1Factory1,
    dwrite: IDWriteFactory,
    tabular: IDWriteTypography,
    fonts: Fonts,
    images: HashMap<PathBuf, Image>,
    pub scale: f32,
    pub width: u32,
    pub height: u32,
}
impl Renderer {
    pub fn new(hwnd: HWND, w: f32, h: f32, scale: f32, warp: bool) -> Result<Self> {
        Self::create(hwnd, w, h, scale, warp, None)
    }
    pub(super) fn overlay(hwnd: HWND, scale: f32, desktop: Rc<Desktop>) -> Result<Self> {
        Self::create(
            hwnd,
            super::layout::WIDTH,
            super::layout::HEIGHT,
            scale,
            false,
            Some(desktop),
        )
    }
    fn create(
        hwnd: HWND,
        w: f32,
        h: f32,
        scale: f32,
        warp: bool,
        desktop: Option<Rc<Desktop>>,
    ) -> Result<Self> {
        let width = (w * scale).ceil() as u32;
        let height = (h * scale).ceil() as u32;
        let d2d = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dwrite = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let tabular = create_tabular_typography(&dwrite)?;
        let gpu = create_gpu_resources(hwnd, &d2d, width, height, scale, warp, desktop)?;
        Ok(Self {
            gpu,
            d2d,
            dwrite,
            tabular,
            fonts: HashMap::new(),
            images: HashMap::new(),
            scale,
            width,
            height,
        })
    }
    pub fn upload(&mut self, key: PathBuf, w: u32, h: u32, bytes: &[u8]) -> Result<()> {
        if !(1..=512).contains(&w)
            || !(1..=512).contains(&h)
            || bytes.len() != w as usize * h as usize * 4
        {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        let bitmap = create_bgra_bitmap(&self.gpu.d2d_context, w, h, bytes)?;
        let brush = unsafe {
            self.gpu
                .d2d_context
                .CreateBitmapBrush(&bitmap, None, None)?
        };
        unsafe {
            brush.SetInterpolationMode1(D2D1_INTERPOLATION_MODE_LINEAR);
        }
        self.images.insert(
            key,
            Image {
                brush,
                width: w as f32,
                height: h as f32,
            },
        );
        Ok(())
    }
    pub fn retain(&mut self, keep: impl Fn(&Path) -> bool) {
        self.images.retain(|p, _| keep(p))
    }
    pub fn has(&self, path: &Path) -> bool {
        self.images.contains_key(path)
    }
    pub fn image_count(&self) -> usize {
        self.images.len()
    }
    pub fn adapter_name(&self) -> Result<String> {
        let desc = unsafe { self.gpu._dxgi_device.GetAdapter()?.GetDesc()? };
        Ok(String::from_utf16_lossy(&desc.Description)
            .trim_end_matches('\0')
            .to_owned())
    }
    pub fn memory(&self) -> Result<[u64; 2]> {
        unsafe {
            let adapter: IDXGIAdapter3 = self.gpu._dxgi_device.GetAdapter()?.cast()?;
            let mut usage = [0; 2];
            for (i, segment) in [
                DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
                DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
            ]
            .into_iter()
            .enumerate()
            {
                let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                adapter.QueryVideoMemoryInfo(0, segment, &mut info)?;
                usage[i] = info.CurrentUsage;
            }
            Ok(usage)
        }
    }
    /// Readback is requested by the isolated renderer checks only, before Present.
    fn snapshot(&self) -> Result<Vec<u8>> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: self.gpu.target_bitmap.GetPixelFormat(),
                dpiX: 96.,
                dpiY: 96.,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let bitmap = self.gpu.d2d_context.CreateBitmap(
                self.gpu.target_bitmap.GetPixelSize(),
                None,
                0,
                &props,
            )?;
            bitmap.CopyFromBitmap(None, &self.gpu.target_bitmap, None)?;
            let map = bitmap.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut pixels = Vec::with_capacity((self.width * self.height * 4) as usize);
            for y in 0..self.height {
                pixels.extend_from_slice(std::slice::from_raw_parts(
                    map.bits.add((y * map.pitch) as usize),
                    self.width as usize * 4,
                ));
            }
            bitmap.Unmap()?;
            Ok(pixels)
        }
    }
    /// Drive the clip through WinRT, read its actual geometry back and rasterize it
    /// at physical resolution. Compare with a separate drawing of the DIP path.
    pub fn check_glass_mask(
        &mut self,
        f: &crate::core::state::Frame,
        foreground: &[u8],
    ) -> Result<usize> {
        let Some(Host::Overlay(d)) = self.gpu.presentation.as_ref().map(|p| &p.host) else {
            return Err(windows::Win32::Foundation::E_FAIL.into());
        };
        let geometry = d.bound_geometry(&self.d2d)?;
        let scale = self.scale;
        let mask = self.draw(true, |c| {
            c.transform(0., 0., 1. / scale);
            unsafe { c.ctx.FillGeometry(&geometry, c.brush(rgb(WHITE), 1.), None) }
            Ok(())
        })?;
        let reference = self.draw(true, |c| {
            c.transform(0., super::glass_effect::offset(f), 1.);
            let shape = super::notch::silhouette(c, f)?;
            unsafe { c.ctx.FillGeometry(&shape, c.brush(rgb(WHITE), 1.), None) }
            Ok(())
        })?;
        assert_eq!(foreground.len(), reference.len());
        assert!(mask.as_chunks::<4>().0.iter().any(|p| p[3] == 255));
        let count = mask
            .as_chunks::<4>()
            .0
            .iter()
            .zip(reference.as_chunks::<4>().0.iter())
            .zip(foreground.as_chunks::<4>().0.iter())
            .filter(|((a, b), paint)| {
                (b[3] == 0 && (a[3] != 0 || paint[3] != 0)) || (b[3] == 255 && a[3] == 0)
            })
            .count();
        Ok(count)
    }
    pub fn draw(
        &mut self,
        capture: bool,
        paint: impl FnOnce(&mut Canvas) -> Result<()>,
    ) -> Result<Vec<u8>> {
        let ctx = &self.gpu.d2d_context;
        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&identity_matrix!());
            ctx.Clear(Some(&D2D1_COLOR_F::default()));
        }
        let result = paint(&mut Canvas {
            gpu: &self.gpu,
            ctx,
            factory: &self.d2d,
            dwrite: &self.dwrite,
            tabular: &self.tabular,
            fonts: &mut self.fonts,
            images: &self.images,
            alpha: 1.,
            translucent: false,
            capture,
            px: 1. / self.scale,
        });
        let end = unsafe { ctx.EndDraw(None, None) };
        result?;
        end?;
        let pixels = if capture {
            self.snapshot()?
        } else {
            Vec::new()
        };
        if let Some(p) = &self.gpu.presentation {
            unsafe {
                p.swap_chain.Present(1, DXGI_PRESENT(0)).ok()?;
                if let Host::Panel { dcomp_device, .. } = &p.host {
                    dcomp_device.Commit()?;
                }
            }
        }
        Ok(pixels)
    }
}
pub struct Canvas<'a> {
    gpu: &'a GpuResources,
    ctx: &'a ID2D1DeviceContext,
    factory: &'a ID2D1Factory1,
    dwrite: &'a IDWriteFactory,
    tabular: &'a IDWriteTypography,
    fonts: &'a mut Fonts,
    images: &'a HashMap<PathBuf, Image>,
    pub alpha: f32,
    pub translucent: bool,
    capture: bool,
    pub px: f32,
}
impl Canvas<'_> {
    pub fn transform(&self, x: f32, y: f32, scale: f32) {
        let mut matrix = identity_matrix!();
        matrix.M11 = scale;
        matrix.M22 = scale;
        matrix.M31 = x;
        matrix.M32 = y;
        unsafe {
            self.ctx.SetTransform(&matrix);
        }
    }
    fn brush(&self, c: Rgb, opacity: f32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.gpu.brush.SetColor(&color(c, opacity * self.alpha));
        }
        &self.gpu.brush
    }
    pub fn fill(&self, r: Rect, radius: f32, c: Rgb, a: f32) {
        unsafe {
            self.ctx
                .FillRoundedRectangle(&rounded(r, radius), self.brush(c, a))
        }
    }
    pub fn outline(&self, r: Rect, radius: f32, c: Rgb, a: f32, width: f32) {
        unsafe {
            self.ctx
                .DrawRoundedRectangle(&rounded(r, radius), self.brush(c, a), width, None)
        }
    }
    pub fn line(&self, start: (f32, f32), end: (f32, f32), width: f32, c: Rgb, a: f32) {
        unsafe {
            self.ctx.DrawLine(
                pt!(start),
                pt!(end),
                self.brush(c, a),
                width,
                &self.gpu.round_stroke,
            )
        }
    }
    pub fn path(
        &self,
        start: (f32, f32),
        closed: bool,
        build: impl FnOnce(&ID2D1GeometrySink),
    ) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(
                pt!(start),
                if closed {
                    D2D1_FIGURE_BEGIN_FILLED
                } else {
                    D2D1_FIGURE_BEGIN_HOLLOW
                },
            );
            build(&s);
            s.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            s.Close()?;
            Ok(g.into())
        }
    }
    pub fn polygon(&self, points: &[(f32, f32)], c: Rgb, a: f32) -> Result<()> {
        let g = self.path(points[0], true, |s| {
            for &p in &points[1..] {
                unsafe { s.AddLine(pt!(p)) }
            }
        })?;
        unsafe { self.ctx.FillGeometry(&g, self.brush(c, a), None) }
        Ok(())
    }
    pub fn stroke(&self, g: &ID2D1PathGeometry, c: Rgb, a: f32, width: f32) {
        unsafe {
            self.ctx
                .DrawGeometry(g, self.brush(c, a), width, &self.gpu.round_stroke)
        }
    }
    fn gradient(
        &self,
        first: D2D1_COLOR_F,
        last: D2D1_COLOR_F,
    ) -> Result<ID2D1GradientStopCollection> {
        unsafe {
            ID2D1RenderTarget::CreateGradientStopCollection(
                self.ctx,
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: first,
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: last,
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )
        }
    }
    /// Fill one geometry with nonuniform color stops. A single brush keeps
    /// adjacent opacity bands free of antialiasing seams.
    pub fn horizontal_fill(
        &self,
        path: &ID2D1PathGeometry,
        left: f32,
        right: f32,
        stops: &[(f32, Rgb, f32)],
    ) -> Result<()> {
        self.linear(path, (left, 0.), (right, 0.), stops, false)
    }
    pub fn linear(
        &self,
        path: &ID2D1PathGeometry,
        start: (f32, f32),
        end: (f32, f32),
        stops: &[(f32, Rgb, f32)],
        stroke: bool,
    ) -> Result<()> {
        let stops: Vec<_> = stops
            .iter()
            .map(|&(position, ink, alpha)| D2D1_GRADIENT_STOP {
                position,
                color: color(ink, alpha * self.alpha),
            })
            .collect();
        unsafe {
            let stops = ID2D1RenderTarget::CreateGradientStopCollection(
                self.ctx,
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let brush = self.ctx.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: pt!(start),
                    endPoint: pt!(end),
                },
                None,
                &stops,
            )?;
            if stroke {
                self.ctx
                    .DrawGeometry(path, &brush, 1.65, &self.gpu.round_stroke)
            } else {
                self.ctx.FillGeometry(path, &brush, None)
            }
        }
        Ok(())
    }
    pub fn surface(
        &mut self,
        f: &crate::core::state::Frame,
        path: &ID2D1PathGeometry,
        draw: impl FnOnce(&mut Self, bool) -> Result<()>,
    ) -> Result<()> {
        let live = match self.gpu.presentation.as_ref().map(|p| &p.host) {
            Some(Host::Overlay(d)) => d.update(f, path)? && !self.capture,
            _ => false,
        };
        if !f.glass {
            return draw(self, false);
        }
        // Clip even the outside half of the rim, glints and transition content.
        let geometry = path.cast()?;
        let mut layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F {
                left: -1e5,
                top: -1e5,
                right: 1e5,
                bottom: 1e5,
            },
            geometricMask: std::mem::ManuallyDrop::new(Some(geometry)),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: identity_matrix!(),
            opacity: 1.,
            ..Default::default()
        };
        unsafe {
            self.ctx.PushLayer(&layer, None);
            std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
        }
        let result = draw(self, live);
        unsafe { self.ctx.PopLayer() }
        result
    }
    pub fn liquid(&self, path: &ID2D1PathGeometry, h: f32, live: bool) -> Result<()> {
        let smoke = if live { 0.31 } else { 0.42 };
        self.linear(
            path,
            (0., 0.),
            (0., h),
            &[
                (0., rgb(0xd8e8ff), 0.24),
                (0.08, rgb(0x101724), smoke - 0.04),
                (0.5, rgb(0x060b14), smoke),
                (0.92, rgb(0x0f1724), smoke - 0.02),
                (1., rgb(0x9bb4d4), 0.20),
            ],
            false,
        )?;
        self.stroke(path, rgb(0xffffff), 0.30, 1.);
        self.linear(
            path,
            (0., 0.),
            (0., h),
            &[
                (0., rgb(0xffffff), 0.48),
                (0.14, rgb(0xc4e4ff), 0.12),
                (1., rgb(0xffffff), 0.04),
            ],
            true,
        )
    }
    pub fn glass(&self, path: &ID2D1PathGeometry, h: f32) -> Result<()> {
        unsafe {
            let stops = self.gradient(color(rgb(0x070709), 1.), color(rgb(0x121216), 1.))?;
            let brush = self.ctx.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: pt!((0., 0.)),
                    endPoint: pt!((0., h)),
                },
                None,
                &stops,
            )?;
            self.ctx.FillGeometry(path, &brush, None);
            Ok(())
        }
    }
    pub fn wash(
        &self,
        path: &ID2D1PathGeometry,
        center: (f32, f32),
        radius: f32,
        c: Rgb,
        a: f32,
    ) -> Result<()> {
        unsafe {
            let stops = self.gradient(color(c, a * self.alpha), color(c, 0.))?;
            let brush = self.ctx.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: pt!(center),
                    radiusX: radius,
                    radiusY: radius,
                    ..Default::default()
                },
                None,
                &stops,
            )?;
            self.ctx.FillGeometry(path, &brush, None);
            Ok(())
        }
    }
    pub fn clipped(&mut self, r: Rect, draw: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        unsafe {
            self.ctx
                .PushAxisAlignedClip(&bounds(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        let result = draw(self);
        unsafe {
            self.ctx.PopAxisAlignedClip();
        }
        result
    }
    pub fn text(
        &mut self,
        text: &str,
        r: Rect,
        size: u32,
        bold: bool,
        center: bool,
        c: u32,
    ) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let c = if self.translucent {
            match c {
                SECONDARY => 0xd6dbe5,
                MUTED => 0xc7cfdd,
                _ => c,
            }
        } else {
            c
        };
        let key = (size, bold, center);
        if let std::collections::hash_map::Entry::Vacant(e) = self.fonts.entry(key) {
            e.insert(create_text_format(
                self.dwrite,
                w!("Segoe UI"),
                size as f32,
                if bold {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_REGULAR
                },
                if center {
                    DWRITE_TEXT_ALIGNMENT_CENTER
                } else {
                    DWRITE_TEXT_ALIGNMENT_LEADING
                },
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            )?);
        }
        let wide: Vec<_> = text.encode_utf16().collect();
        unsafe {
            let layout = self
                .dwrite
                .CreateTextLayout(&wide, &self.fonts[&key], r.w, r.h)?;
            if text.bytes().any(|x| x.is_ascii_digit()) {
                layout.SetTypography(
                    self.tabular,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: wide.len() as u32,
                    },
                )?;
            }
            // Give the glyphs local contrast over light wallpaper without
            // adding an opaque plate to the entire glass surface.
            if self.translucent {
                let d = self.px.max(0.55);
                for (dx, dy) in [(-d, 0.), (d, 0.), (0., -d), (0., d)] {
                    self.ctx.DrawTextLayout(
                        pt!((r.x + dx, r.y + dy)),
                        &layout,
                        self.brush(rgb(0x071021), 0.37),
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
            }
            self.ctx.DrawTextLayout(
                pt!((r.x, r.y)),
                &layout,
                self.brush(rgb(c), 1.),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }
    pub fn image(&self, key: &Path, r: Rect, radius: f32) -> Result<bool> {
        let Some(image) = self.images.get(key) else {
            return Ok(false);
        };
        // A single brush keeps the bitmap alive. Center-crop in local coordinates,
        // then let the rounded primitive supply antialiasing without a mask layer.
        let scale = (r.w / image.width).max(r.h / image.height);
        let mut transform = identity_matrix!();
        transform.M11 = scale;
        transform.M22 = scale;
        transform.M31 = r.x + (r.w - image.width * scale) * 0.5;
        transform.M32 = r.y + (r.h - image.height * scale) * 0.5;
        unsafe {
            image.brush.SetTransform(&transform);
            image.brush.SetOpacity(self.alpha.clamp(0., 1.));
            self.ctx
                .FillRoundedRectangle(&rounded(r, radius), &image.brush);
        }
        Ok(true)
    }
}
pub fn to(s: &ID2D1GeometrySink, p: (f32, f32)) {
    unsafe { s.AddLine(pt!(p)) }
}
pub fn curve(s: &ID2D1GeometrySink, a: (f32, f32), b: (f32, f32), c: (f32, f32)) {
    unsafe {
        s.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: pt!(a),
            point2: pt!(b),
            point3: pt!(c),
        })
    }
}

/// An open lower rim travels from left to right, counterclockwise in screen space.
pub fn lower_arc(s: &ID2D1GeometrySink, end: (f32, f32), radius: f32) {
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
    };
    let mut arc = D2D1_ARC_SEGMENT {
        point: pt!(end),
        sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_SMALL,
        ..Default::default()
    };
    arc.size.width = radius;
    arc.size.height = radius;
    unsafe { s.AddArc(&arc) }
}
