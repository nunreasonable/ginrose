//! The game controllers SDL can open, and what is held on them.

use std::ffi::{c_char, c_int, c_void};
use std::path::Path;

use crate::sdl;

const INIT_GAMEPAD: u32 = 0x2000;
/// SDL_EVENT_LAST
const ALL_EVENTS: u32 = 0xffff;
/// How far a stick must go to count, of 32767.
const STICK: i16 = 16000;

/// SDL_GamepadButton, up to the last one read here.
const BUTTONS: usize = 15;
const SOUTH: usize = 0;
const EAST: usize = 1;
const START: usize = 6;
const LEFT_SHOULDER: usize = 9;
const RIGHT_SHOULDER: usize = 10;
const DPAD_UP: usize = 11;
const DPAD_DOWN: usize = 12;
const DPAD_LEFT: usize = 13;
const DPAD_RIGHT: usize = 14;

/// Linux's BTN_GAMEPAD, the first button of every gamepad.
const BTN_GAMEPAD: usize = 0x130;

/// What a held button asks of the launcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    Press,
    Back,
    PreviousTab,
    NextTab,
    Play,
}

fn actions(buttons: &[bool; BUTTONS], x: i16, y: i16) -> Vec<Action> {
    [
        (Action::Up, buttons[DPAD_UP] || y < -STICK),
        (Action::Down, buttons[DPAD_DOWN] || y > STICK),
        (Action::Left, buttons[DPAD_LEFT] || x < -STICK),
        (Action::Right, buttons[DPAD_RIGHT] || x > STICK),
        (Action::Press, buttons[SOUTH]),
        (Action::Back, buttons[EAST]),
        (Action::PreviousTab, buttons[LEFT_SHOULDER]),
        (Action::NextTab, buttons[RIGHT_SHOULDER]),
        (Action::Play, buttons[START]),
    ]
    .into_iter()
    .filter_map(|(action, held)| held.then_some(action))
    .collect()
}

struct Functions {
    quit: extern "C" fn(u32),
    pump: extern "C" fn(),
    flush: extern "C" fn(u32, u32),
    list: extern "C" fn(*mut c_int) -> *mut u32,
    open: extern "C" fn(u32) -> *mut c_void,
    close: extern "C" fn(*mut c_void),
    name: extern "C" fn(*mut c_void) -> *const c_char,
    button: extern "C" fn(*mut c_void, c_int) -> bool,
    axis: extern "C" fn(*mut c_void, c_int) -> i16,
    free: extern "C" fn(*mut c_void),
}

/// SDL's gamepads, open until this is dropped.
pub struct Gamepads {
    sdl: Functions,
    open: Vec<(u32, *mut c_void)>,
}

impl Gamepads {
    pub fn new() -> Option<Gamepads> {
        let sdl = sdl::load()?;
        // The kernel's gamepads are enough here, and Roblox may be using the
        // raw device at this moment.
        sdl.hint(c"SDL_JOYSTICK_HIDAPI", c"0")?;
        // SAFETY: the signatures of SDL 3's own declarations.
        let (init, functions) = unsafe {
            let init: extern "C" fn(u32) -> bool = sdl.function(c"SDL_InitSubSystem")?;
            let functions = Functions {
                quit: sdl.function(c"SDL_QuitSubSystem")?,
                pump: sdl.function(c"SDL_PumpEvents")?,
                flush: sdl.function(c"SDL_FlushEvents")?,
                list: sdl.function(c"SDL_GetGamepads")?,
                open: sdl.function(c"SDL_OpenGamepad")?,
                close: sdl.function(c"SDL_CloseGamepad")?,
                name: sdl.function(c"SDL_GetGamepadName")?,
                button: sdl.function(c"SDL_GetGamepadButton")?,
                axis: sdl.function(c"SDL_GetGamepadAxis")?,
                free: sdl.function(c"SDL_free")?,
            };
            (init, functions)
        };
        if !init(INIT_GAMEPAD) {
            return None;
        }
        let mut gamepads = Gamepads {
            sdl: functions,
            open: Vec::new(),
        };
        gamepads.sync();
        Some(gamepads)
    }

    /// Read every gamepad again. True when one came or went. For the thread
    /// of the launcher's windows.
    pub fn refresh(&mut self) -> bool {
        // SDL looks for new gamepads only while it pumps events, which nobody
        // takes from its queue here.
        (self.sdl.pump)();
        (self.sdl.flush)(0, ALL_EVENTS);
        self.sync()
    }

    fn sync(&mut self) -> bool {
        let mut count = 0;
        let list = (self.sdl.list)(&mut count);
        if list.is_null() {
            return false;
        }
        // SAFETY: SDL's array of `count` ids, freed once.
        let ids = unsafe { std::slice::from_raw_parts(list, count.max(0) as usize) }.to_vec();
        (self.sdl.free)(list.cast());
        let before: Vec<u32> = self.open.iter().map(|(id, _)| *id).collect();
        let close = self.sdl.close;
        self.open.retain(|&(id, pad)| {
            let stays = ids.contains(&id);
            if !stays {
                close(pad);
            }
            stays
        });
        for id in ids {
            if !before.contains(&id) {
                let pad = (self.sdl.open)(id);
                if !pad.is_null() {
                    self.open.push((id, pad));
                }
            }
        }
        !self.open.iter().map(|(id, _)| id).eq(&before)
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub fn names(&self) -> Vec<String> {
        self.open
            .iter()
            // SAFETY: SDL keeps the name while the gamepad is open.
            .map(|&(_, pad)| unsafe { sdl::text((self.sdl.name)(pad)) })
            .map(|name| name.unwrap_or_else(|| "Unnamed controller".into()))
            .collect()
    }

    /// What is held on any gamepad, as of the last [`Self::refresh`].
    pub fn held(&self) -> Vec<Action> {
        let mut held = Vec::new();
        for &(_, pad) in &self.open {
            let buttons = std::array::from_fn(|i| (self.sdl.button)(pad, i as c_int));
            for action in actions(&buttons, (self.sdl.axis)(pad, 0), (self.sdl.axis)(pad, 1)) {
                if !held.contains(&action) {
                    held.push(action);
                }
            }
        }
        held
    }
}

impl Drop for Gamepads {
    fn drop(&mut self) {
        for &(_, pad) in &self.open {
            (self.sdl.close)(pad);
        }
        (self.sdl.quit)(INIT_GAMEPAD);
    }
}

/// Whether sysfs's list of an input device's keys, words in hexadecimal with
/// the last ones first, has a gamepad's.
fn has_gamepad_buttons(keys: &str) -> bool {
    let bits = usize::BITS as usize;
    keys.split_whitespace()
        .rev()
        .nth(BTN_GAMEPAD / bits)
        .and_then(|word| usize::from_str_radix(word, 16).ok())
        .is_some_and(|word| word >> (BTN_GAMEPAD % bits) & 1 == 1)
}

/// The controllers that are connected but that the system does not let this
/// user open, so neither Ginrose nor Roblox can read them.
pub fn unreadable() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir("/sys/class/input") else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("event"))
        .filter(|entry| {
            let keys = entry.path().join("device/capabilities/key");
            std::fs::read_to_string(keys).is_ok_and(|keys| has_gamepad_buttons(&keys))
        })
        .filter(|entry| {
            std::fs::File::open(Path::new("/dev/input").join(entry.file_name())).is_err()
        })
        .map(|entry| {
            std::fs::read_to_string(entry.path().join("device/name"))
                .map_or("Unnamed controller".into(), |name| name.trim().to_string())
        })
        .collect();
    names.sort();
    names
}

/// One line on the controllers there are, for the launcher and the report.
pub fn describe(names: &[String], unreadable: &[String]) -> String {
    let mut parts = names.to_vec();
    parts.extend(
        unreadable
            .iter()
            .map(|name| format!("{name} (the system does not let Ginrose read it)")),
    );
    match parts.is_empty() {
        true => "None connected".into(),
        false => parts.join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_and_the_left_stick_become_actions() {
        let none = [false; BUTTONS];
        assert_eq!(actions(&none, 0, 0), []);
        assert_eq!(actions(&none, 4000, -4000), [], "a stick at rest drifts");
        assert_eq!(actions(&none, 0, i16::MIN), [Action::Up]);
        assert_eq!(actions(&none, i16::MAX, 0), [Action::Right]);
        let mut held = none;
        held[SOUTH] = true;
        held[DPAD_DOWN] = true;
        assert_eq!(actions(&held, 0, i16::MAX), [Action::Down, Action::Press]);
    }

    #[test]
    fn a_gamepad_is_told_from_a_keyboard_by_its_keys() {
        // An Xbox controller's and a keyboard's, from sysfs on 64 bits.
        if usize::BITS == 64 {
            assert!(has_gamepad_buttons("7cdb000000000000 0 0 0 0"));
            assert!(!has_gamepad_buttons(
                "1000000000007 ff9f207ac14057ff febeffdfffefffff fffffffffffffffe"
            ));
        }
        assert!(!has_gamepad_buttons("0"));
        assert!(!has_gamepad_buttons(""));
    }

    #[test]
    fn a_controller_that_cannot_be_read_is_named_with_the_reason() {
        assert_eq!(describe(&[], &[]), "None connected");
        assert_eq!(
            describe(&["Pad A".into()], &["Pad B".into()]),
            "Pad A, Pad B (the system does not let Ginrose read it)"
        );
    }
}
