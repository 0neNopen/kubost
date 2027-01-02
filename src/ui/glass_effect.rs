//! Two compositor sprites. Never enable an HWND-wide blur policy.
use crate::core::state::Frame;
use std::{cell::Cell, sync::Mutex};
use windows::{
    core::{implement, Interface, Ref, Result, GUID, HSTRING, PCWSTR},
    Foundation::{IPropertyValue, PropertyValue},
    Graphics::{Effects::*, IGeometrySource2D, IGeometrySource2D_Impl},
    System::{DispatcherQueue, DispatcherQueueController},
    Win32::{
        Foundation::{E_INVALIDARG, E_POINTER, HWND},
        Graphics::{
            Direct2D::{Common::D2D1_BORDER_MODE_HARD, *},
            Dxgi::IDXGISwapChain1,
        },
        System::WinRT::{
            Composition::{ICompositorDesktopInterop, ICompositorInterop},
            Graphics::Direct2D::*,
            *,
        },
    },
    UI::Composition::{Desktop::DesktopWindowTarget, *},
};
use windows_numerics::{Matrix3x2, Vector2};

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Node {
    id: GUID,
    name: Mutex<HSTRING>,
    properties: Vec<IPropertyValue>,
    input: IGraphicsEffectSource,
}
impl IGraphicsEffectSource_Impl for Node_Impl {}
impl IGraphicsEffect_Impl for Node_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.lock().unwrap().clone())
    }
    fn SetName(&self, name: &HSTRING) -> Result<()> {
        *self.name.lock().unwrap() = name.clone();
        Ok(())
    }
}
impl IGraphicsEffectD2D1Interop_Impl for Node_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }
    fn GetNamedPropertyMapping(
        &self,
        name: &PCWSTR,
        index: *mut u32,
        mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        if name.is_null() || index.is_null() || mapping.is_null() {
            return Err(E_POINTER.into());
        }
        let names: &[&str] = if self.id == CLSID_D2D1GaussianBlur {
            &["StandardDeviation", "Optimization", "BorderMode"]
        } else {
            &["Saturation"]
        };
        // The ABI supplies a null-terminated name and two writable out pointers.
        unsafe {
            let name = name.to_string().map_err(|_| E_INVALIDARG)?;
            *index = names
                .iter()
                .position(|v| v.eq_ignore_ascii_case(&name))
                .ok_or(E_INVALIDARG)? as u32;
            *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.properties.len() as u32)
    }
    fn GetProperty(&self, i: u32) -> Result<IPropertyValue> {
        self.properties
            .get(i as usize)
            .cloned()
            .ok_or_else(|| E_INVALIDARG.into())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
    fn GetSource(&self, i: u32) -> Result<IGraphicsEffectSource> {
        if i != 0 {
            return Err(E_INVALIDARG.into());
        }
        Ok(self.input.clone())
    }
}

fn frost(compositor: &Compositor, scale: f32) -> Result<CompositionEffectBrush> {
    let key = HSTRING::from("Backdrop");
    let blur: IGraphicsEffectSource = Node {
        id: CLSID_D2D1GaussianBlur,
        name: Mutex::new("Frost".into()),
        properties: vec![
            PropertyValue::CreateSingle(14. * scale)?.cast()?,
            PropertyValue::CreateUInt32(D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED.0 as u32)?
                .cast()?,
            PropertyValue::CreateUInt32(D2D1_BORDER_MODE_HARD.0 as u32)?.cast()?,
        ],
        input: CompositionEffectSourceParameter::Create(&key)?.cast()?,
    }
    .into();
    let saturation: IGraphicsEffect = Node {
        id: CLSID_D2D1Saturation,
        name: Mutex::new("Vibrancy".into()),
        properties: vec![PropertyValue::CreateSingle(1.12)?.cast()?],
        input: blur,
    }
    .into();
    let brush = compositor.CreateEffectFactory(&saturation)?.CreateBrush()?;
    brush.SetSourceParameter(&key, &compositor.CreateBackdropBrush()?)?;
    Ok(brush)
}

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Shell {
    path: ID2D1PathGeometry,
    matrix: Matrix3x2,
}
impl IGeometrySource2D_Impl for Shell_Impl {}
impl IGeometrySource2DInterop_Impl for Shell_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        unsafe {
            self.path
                .GetFactory()?
                .CreateTransformedGeometry(&self.path, &self.matrix)?
                .cast()
        }
    }
    fn TryGetGeometryUsingFactory(&self, factory: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        // A different D2D factory cannot consume our resource directly.
        let factory = factory.ok()?;
        unsafe {
            let path = factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            self.path.Stream(&sink)?;
            sink.Close()?;
            factory
                .CreateTransformedGeometry(&path, &self.matrix)?
                .cast()
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Profile([f32; 7]);
impl Profile {
    fn new(f: &Frame, scale: f32) -> Self {
        Self([f.w, f.h, f.panel, f.floating, f.lean, offset(f), scale])
    }
}
pub(super) fn offset(f: &Frame) -> f32 {
    f.top - f.slide * (f.h + f.top)
}

fn clip(
    c: &Compositor,
    path: &ID2D1PathGeometry,
    scale: f32,
    y: f32,
) -> Result<CompositionGeometricClip> {
    let source: IGeometrySource2D = Shell {
        path: path.clone(),
        matrix: Matrix3x2 {
            M11: scale,
            M22: scale,
            M32: y * scale,
            ..Default::default()
        },
    }
    .into();
    let path = CompositionPath::Create(&source)?;
    let geometry = c.CreatePathGeometryWithPath(&path)?;
    c.CreateGeometricClipWithGeometry(&geometry)
}

struct Queue(Option<DispatcherQueueController>);
impl Queue {
    fn current() -> Result<Self> {
        if DispatcherQueue::GetForCurrentThread().is_ok() {
            return Ok(Self(None));
        }
        let options = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        Ok(Self(Some(unsafe {
            CreateDispatcherQueueController(options)?
        })))
    }
}
impl Drop for Queue {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let Some(ctl) = self.0.take() else { return };
        let Ok(shutdown) = ctl.ShutdownQueueAsync() else {
            return;
        };
        let start = std::time::Instant::now();
        // This STA owns the queue. Let its shutdown callbacks drain before OLE exits.
        unsafe {
            let mut msg = MSG::default();
            while shutdown
                .Status()
                .is_ok_and(|s| s == windows_future::AsyncStatus::Started)
                && start.elapsed().as_secs() < 2
            {
                if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        PostQuitMessage(msg.wParam.0 as i32);
                        break;
                    }
                    DispatchMessageW(&msg);
                } else {
                    MsgWaitForMultipleObjectsEx(None, 20, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
        }
    }
}

/// Survives DPI and device rebuilds so a second target never binds the same HWND.
pub(super) struct Desktop {
    target: DesktopWindowTarget,
    foreground: SpriteVisual,
    backdrop: SpriteVisual,
    compositor: Compositor,
    _queue: Queue,
    last: Cell<Option<Profile>>,
    hidden: Cell<bool>,
    visible: Cell<bool>,
    effect: Cell<Option<bool>>,
    scale: Cell<f32>,
}
impl Desktop {
    pub fn new(hwnd: HWND) -> Result<Self> {
        let queue = Queue::current()?;
        let c = Compositor::new()?;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, true)? };
        let root = c.CreateContainerVisual()?;
        let backdrop = c.CreateSpriteVisual()?;
        backdrop.SetIsVisible(false)?;
        let foreground = c.CreateSpriteVisual()?;
        root.Children()?.InsertAtBottom(&backdrop)?;
        root.Children()?.InsertAtTop(&foreground)?;
        target.SetRoot(&root)?;
        Ok(Self {
            target,
            foreground,
            backdrop,
            compositor: c,
            _queue: queue,
            last: Cell::new(None),
            hidden: Cell::new(false),
            visible: Cell::new(false),
            effect: Cell::new(None),
            scale: Cell::new(1.),
        })
    }
    pub fn attach(&self, chain: &IDXGISwapChain1, w: u32, h: u32, scale: f32) -> Result<()> {
        self.hide()?;
        self.last.set(None);
        self.scale.set(scale);
        self.effect.set(None);
        let size = Vector2 {
            X: w as f32,
            Y: h as f32,
        };
        self.backdrop.SetSize(size)?;
        self.foreground.SetSize(size)?;
        let interop: ICompositorInterop = self.compositor.cast()?;
        let surface = unsafe { interop.CreateCompositionSurfaceForSwapChain(chain)? };
        self.foreground
            .SetBrush(&self.compositor.CreateSurfaceBrushWithSurface(&surface)?)
    }
    /// Read back the installed clip, never pixels from the desktop.
    pub fn bound_geometry(&self, factory: &ID2D1Factory1) -> Result<ID2D1Geometry> {
        if !self.backdrop.IsVisible()? {
            return Err(windows::Win32::Foundation::E_FAIL.into());
        }
        let clip: CompositionGeometricClip = self.backdrop.Clip()?.cast()?;
        let geom: CompositionPathGeometry = clip.Geometry()?.cast()?;
        unsafe {
            geom.Path()?
                .cast::<IGeometrySource2DInterop>()?
                .TryGetGeometryUsingFactory(factory)
        }
    }
    #[cfg(test)]
    pub fn is_visible(&self) -> bool {
        self.backdrop.IsVisible().unwrap()
    }
    pub fn hide(&self) -> Result<()> {
        if self.visible.get() {
            self.backdrop.SetIsVisible(false)?;
            self.visible.set(false);
        }
        Ok(())
    }
    pub fn set_hidden(&self, hidden: bool) -> Result<()> {
        self.hidden.set(hidden);
        if hidden {
            self.hide()?
        }
        Ok(())
    }
    pub fn update(&self, f: &Frame, path: &ID2D1PathGeometry) -> Result<bool> {
        if self.hidden.get() || !f.glass || f.slide >= 1. || f.h < 0.5 {
            self.hide()?;
            return Ok(false);
        }
        let scale = self.scale.get();
        if self.effect.get().is_none() {
            self.effect.set(Some(
                frost(&self.compositor, scale)
                    .and_then(|b| self.backdrop.SetBrush(&b))
                    .is_ok(),
            ));
        }
        if self.effect.get() != Some(true) {
            return Ok(false);
        }
        let key = Profile::new(f, scale);
        if self.last.get() != Some(key) {
            let applied = clip(&self.compositor, path, scale, offset(f))
                .and_then(|g| self.backdrop.SetClip(&g));
            if applied.is_err() {
                self.hide()?;
                self.effect.set(Some(false));
                return Ok(false);
            }
            self.last.set(Some(key));
        }
        if !self.visible.get() {
            self.backdrop.SetIsVisible(true)?;
            self.visible.set(true);
        }
        Ok(true)
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        let _ = self.target.SetRoot(None);
        let _ = self.target.Close();
        let _ = self.compositor.Close();
    }
}
