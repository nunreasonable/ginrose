//! The system's SDL 3, loaded when something first asks for it. Rosemary uses
//! the same library, so what Ginrose lists is what Roblox will see.

use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;

const LIBRARY: &CStr = c"libSDL3.so.0";
/// Without it SDL's event subsystem, which the others start, takes over SIGINT
/// and SIGTERM in Ginrose's own process.
const NO_SIGNAL_HANDLERS: &CStr = c"SDL_NO_SIGNAL_HANDLERS";

pub struct Sdl(usize);

/// SDL, or `None` when the system has none.
pub fn load() -> Option<&'static Sdl> {
    static SDL: OnceLock<Option<Sdl>> = OnceLock::new();
    SDL.get_or_init(|| {
        // SAFETY: a NUL-terminated name; the library stays loaded, as SDL
        // expects.
        let library = unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if library.is_null() {
            return None;
        }
        let sdl = Sdl(library as usize);
        sdl.hint(NO_SIGNAL_HANDLERS, c"1")?;
        Some(sdl)
    })
    .as_ref()
}

impl Sdl {
    /// The function `name`.
    ///
    /// # Safety
    ///
    /// `F` must be the `extern "C" fn` type SDL declares for `name`.
    pub unsafe fn function<F: Copy>(&self, name: &CStr) -> Option<F> {
        const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
        // SAFETY: a loaded library and a NUL-terminated name.
        let address = unsafe { libc::dlsym(self.0 as *mut c_void, name.as_ptr()) };
        // SAFETY: a function pointer of the caller's type, of the same size.
        (!address.is_null()).then(|| unsafe { std::mem::transmute_copy(&address) })
    }

    pub fn hint(&self, name: &CStr, value: &CStr) -> Option<()> {
        type SetHint = extern "C" fn(*const c_char, *const c_char) -> bool;
        // SAFETY: SDL_SetHint's own signature.
        let set: SetHint = unsafe { self.function(c"SDL_SetHint") }?;
        set(name.as_ptr(), value.as_ptr());
        Some(())
    }
}

/// A name SDL gave, or `None` for a null one.
///
/// # Safety
///
/// `name` must be null or a string SDL keeps for now.
pub unsafe fn text(name: *const c_char) -> Option<String> {
    // SAFETY: the caller's obligation.
    (!name.is_null()).then(|| unsafe { CStr::from_ptr(name).to_string_lossy().into_owned() })
}
