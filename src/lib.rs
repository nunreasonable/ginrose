//! Ginrose and Ginrose Studio. Both binaries are this library with a different
//! [`Flavor`]; see `flavor.rs`.

mod butter;
mod cli;
mod config;
mod desktop;
mod diagnostic;
mod discord;
mod dlss;
mod flags;
mod flavor;
mod gamepad;
mod gpu;
mod hud;
mod integrity;
mod launch;
mod machine;
mod mangohud;
mod microphone;
mod overlay;
mod paths;
mod presence;
mod process;
mod region;
mod roblox;
mod rosemary;
mod sdl;
mod settings;
mod setup;
mod smooth_motion;
mod studio;
mod studio_ui;
mod themes;
mod ui;
mod uninstall;
mod update;
mod upscaler;
mod vr;

pub use flavor::Flavor;

/// Run as `flavor`, with the process's arguments.
pub fn main(flavor: Flavor) -> std::process::ExitCode {
    flavor::set(flavor);
    cli::main()
}
