use std::ffi::c_void;
use std::sync::OnceLock;

use crate::fbdev::{
    sym, Egl, Ptr, EGL_ALPHA_SIZE, EGL_BLUE_SIZE, EGL_CONTEXT_CLIENT_VERSION, EGL_GREEN_SIZE,
    EGL_NONE, EGL_OPENGL_ES2_BIT, EGL_OPENGL_ES_API, EGL_RED_SIZE, EGL_RENDERABLE_TYPE,
    EGL_SURFACE_TYPE,
};
use crate::surface::{GfxError, Surface, OUT_H, OUT_W};

const EGL_PLATFORM_SURFACELESS_MESA: u32 = 0x31DD;
const EGL_PBUFFER_BIT: i32 = 0x0001;
const EGL_WIDTH: i32 = 0x3057;
const EGL_HEIGHT: i32 = 0x3056;

type GetPlatformDisplay = unsafe extern "C" fn(u32, Ptr, *const i32) -> Ptr;
type CreatePbufferSurface = unsafe extern "C" fn(Ptr, Ptr, *const i32) -> Ptr;
type DestroyContext = unsafe extern "C" fn(Ptr, Ptr) -> u32;
type DestroySurface = unsafe extern "C" fn(Ptr, Ptr) -> u32;

static EGL: OnceLock<Egl> = OnceLock::new();

pub struct HeadlessSurface {
    egl: &'static Egl,
    destroy_context: DestroyContext,
    destroy_surface: DestroySurface,
    display: Ptr,
    surface: Ptr,
    context: Ptr,
}

// GL entry points come from libEGL, so it stays loaded for the life of the process.
fn egl() -> Result<&'static Egl, GfxError> {
    if let Some(egl) = EGL.get() {
        return Ok(egl);
    }
    let loaded = Egl::load()?;
    Ok(EGL.get_or_init(|| loaded))
}

impl HeadlessSurface {
    pub fn new() -> Result<Self, GfxError> {
        let egl = egl()?;
        let null = std::ptr::null_mut();
        unsafe {
            let create_pbuffer: CreatePbufferSurface = sym(&egl.lib, "eglCreatePbufferSurface")?;
            let destroy_context: DestroyContext = sym(&egl.lib, "eglDestroyContext")?;
            let destroy_surface: DestroySurface = sym(&egl.lib, "eglDestroySurface")?;
            let platform = (egl.get_proc_address)(c"eglGetPlatformDisplayEXT".as_ptr());
            let display = match platform.is_null() {
                true => (egl.get_display)(null),
                false => std::mem::transmute::<*const c_void, GetPlatformDisplay>(platform)(
                    EGL_PLATFORM_SURFACELESS_MESA,
                    null,
                    std::ptr::null(),
                ),
            };
            if display.is_null() || (egl.initialize)(display, null.cast(), null.cast()) == 0 {
                return Err(GfxError::Context("no headless egl display".into()));
            }
            if (egl.bind_api)(EGL_OPENGL_ES_API) == 0 {
                return Err(GfxError::Context("egl refused opengl es".into()));
            }
            let attrs = [
                EGL_SURFACE_TYPE,
                EGL_PBUFFER_BIT,
                EGL_RENDERABLE_TYPE,
                EGL_OPENGL_ES2_BIT,
                EGL_RED_SIZE,
                8,
                EGL_GREEN_SIZE,
                8,
                EGL_BLUE_SIZE,
                8,
                EGL_ALPHA_SIZE,
                8,
                EGL_NONE,
            ];
            let mut config = null;
            let mut count = 0;
            if (egl.choose_config)(display, attrs.as_ptr(), &mut config, 1, &mut count) == 0
                || count == 0
            {
                return Err(GfxError::Context("no headless egl config".into()));
            }
            let size = [EGL_WIDTH, OUT_W as i32, EGL_HEIGHT, OUT_H as i32, EGL_NONE];
            let surface = create_pbuffer(display, config, size.as_ptr());
            let version = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
            let context = (egl.create_context)(display, config, null, version.as_ptr());
            if surface.is_null() || context.is_null() {
                return Err(GfxError::Context("headless egl surface or context".into()));
            }
            if (egl.make_current)(display, surface, surface, context) == 0 {
                return Err(GfxError::Context(
                    "could not make the context current".into(),
                ));
            }
            Ok(HeadlessSurface {
                egl,
                destroy_context,
                destroy_surface,
                display,
                surface,
                context,
            })
        }
    }
}

impl Surface for HeadlessSurface {
    fn make_current(&mut self) -> Result<(), GfxError> {
        match unsafe {
            (self.egl.make_current)(self.display, self.surface, self.surface, self.context)
        } {
            0 => Err(GfxError::Context("egl make current".into())),
            _ => Ok(()),
        }
    }

    fn window_size(&self) -> (u32, u32) {
        (OUT_W, OUT_H)
    }

    fn swap(&mut self) -> Result<(), GfxError> {
        unsafe { gl::Flush() };
        Ok(())
    }

    fn proc_address(&self, name: &str) -> *const c_void {
        let Ok(sym) = std::ffi::CString::new(name) else {
            return std::ptr::null();
        };
        unsafe { (self.egl.get_proc_address)(sym.as_ptr()) }
    }
}

impl Drop for HeadlessSurface {
    fn drop(&mut self) {
        let null = std::ptr::null_mut();
        unsafe {
            (self.egl.make_current)(self.display, null, null, null);
            (self.destroy_surface)(self.display, self.surface);
            (self.destroy_context)(self.display, self.context);
        }
    }
}
