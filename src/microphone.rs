//! The microphone Roblox records from, and the environment that makes Rosemary
//! use the one chosen.
//!
//! Rosemary records through SDL, whose PipeWire backend lists no virtual
//! source: with a filter such as EasyEffects as the default, SDL takes the
//! first microphone it has, which can be a webcam's. ginrose-rosemary reads
//! `ROSEMARY_AUDIO_INPUT` and opens the device with that name instead, and
//! PipeWire routes it through the filter that reads from it. Ginrose asks the
//! same SDL for the names, so they match what Rosemary sees.

use std::ffi::{c_char, c_int, c_void};
use std::process::Command;

use crate::sdl;

const INIT_AUDIO: u32 = 0x10;

/// The names of the microphones SDL can open, in its order; empty when SDL or
/// its audio is not there.
pub fn list() -> Vec<String> {
    names().unwrap_or_default()
}

fn names() -> Option<Vec<String>> {
    let sdl = sdl::load()?;
    // SAFETY: the signatures of SDL 3's own declarations, and SDL's array of
    // `count` ids, freed once.
    unsafe {
        let init: extern "C" fn(u32) -> bool = sdl.function(c"SDL_InitSubSystem")?;
        let quit: extern "C" fn(u32) = sdl.function(c"SDL_QuitSubSystem")?;
        let devices: extern "C" fn(*mut c_int) -> *mut u32 =
            sdl.function(c"SDL_GetAudioRecordingDevices")?;
        let name_of: extern "C" fn(u32) -> *const c_char =
            sdl.function(c"SDL_GetAudioDeviceName")?;
        let free: extern "C" fn(*mut c_void) = sdl.function(c"SDL_free")?;
        if !init(INIT_AUDIO) {
            return None;
        }
        let mut count: c_int = 0;
        let ids = devices(&mut count);
        let mut names = Vec::new();
        if !ids.is_null() {
            let ids_of = std::slice::from_raw_parts(ids, count.max(0) as usize);
            names.extend(ids_of.iter().filter_map(|&id| sdl::text(name_of(id))));
            free(ids.cast());
        }
        quit(INIT_AUDIO);
        Some(names)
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
