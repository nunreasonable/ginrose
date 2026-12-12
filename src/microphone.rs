//! The microphone Roblox records from, and the environment that makes Rosemary
//! use the one chosen.
//!
//! Rosemary records through SDL, whose PipeWire backend lists no virtual
//! source: with a filter such as EasyEffects as the default, SDL takes the
//! first microphone it has, which can be a webcam's. ginrose-rosemary reads
//! `ROSEMARY_AUDIO_INPUT` and opens the device with that name instead, and
//! PipeWire routes it through the filter that reads from it. Ginrose asks the
//! same SDL for the names, so they match what Rosemary sees.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::process::Command;

const SDL: &CStr = c"libSDL3.so.0";
const INIT_AUDIO: u32 = 0x10;
/// Without it SDL's event subsystem, which audio starts, takes over SIGINT and
/// SIGTERM in Ginrose's own process.
const NO_SIGNAL_HANDLERS: &CStr = c"SDL_NO_SIGNAL_HANDLERS";

/// The names of the microphones SDL can open, in its order; empty when SDL or
/// its audio is not there.
pub fn list() -> Vec<String> {
    // SAFETY: a NUL-terminated name; the library stays loaded, as SDL expects.
    let sdl = unsafe { libc::dlopen(SDL.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if sdl.is_null() {
        return Vec::new();
    }
    let symbol = |name: &CStr| {
        // SAFETY: a loaded library and a NUL-terminated name.
        let address = unsafe { libc::dlsym(sdl, name.as_ptr()) };
        (!address.is_null()).then_some(address)
    };
    let (Some(set_hint), Some(init), Some(quit), Some(devices), Some(name_of), Some(free)) = (
        symbol(c"SDL_SetHint"),
        symbol(c"SDL_InitSubSystem"),
        symbol(c"SDL_QuitSubSystem"),
        symbol(c"SDL_GetAudioRecordingDevices"),
        symbol(c"SDL_GetAudioDeviceName"),
        symbol(c"SDL_free"),
    ) else {
        return Vec::new();
    };
    // SAFETY: the signatures of SDL 3's own declarations.
    unsafe {
        let set_hint: extern "C" fn(*const c_char, *const c_char) -> bool =
            std::mem::transmute(set_hint);
        let init: extern "C" fn(u32) -> bool = std::mem::transmute(init);
        let quit: extern "C" fn(u32) = std::mem::transmute(quit);
        let devices: extern "C" fn(*mut c_int) -> *mut u32 = std::mem::transmute(devices);
        let name_of: extern "C" fn(u32) -> *const c_char = std::mem::transmute(name_of);
        let free: extern "C" fn(*mut c_void) = std::mem::transmute(free);
        set_hint(NO_SIGNAL_HANDLERS.as_ptr(), c"1".as_ptr());
        if !init(INIT_AUDIO) {
            return Vec::new();
        }
        let mut count: c_int = 0;
        let ids = devices(&mut count);
        let mut names = Vec::new();
        if !ids.is_null() {
            for &id in std::slice::from_raw_parts(ids, count.max(0) as usize) {
                let name = name_of(id);
                if !name.is_null() {
                    names.push(CStr::from_ptr(name).to_string_lossy().into_owned());
                }
            }
            free(ids.cast());
        }
        quit(INIT_AUDIO);
        names
    }
}

/// Make Rosemary record from `chosen`, a name from [`list`]. Empty leaves the
/// choice to SDL.
pub fn environment(chosen: &str, command: &mut Command) {
    if !chosen.is_empty() {
        command.env("ROSEMARY_AUDIO_INPUT", chosen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_chosen_microphone_reaches_rosemary() {
        let set = |chosen: &str| {
            let mut command = Command::new("true");
            environment(chosen, &mut command);
            command
                .get_envs()
                .find(|(name, _)| *name == "ROSEMARY_AUDIO_INPUT")
                .and_then(|(_, value)| value.map(|v| v.to_string_lossy().into_owned()))
        };
        assert_eq!(set(""), None);
        assert_eq!(set("Built-in Audio"), Some("Built-in Audio".into()));
    }
}
