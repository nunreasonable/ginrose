use std::io::Write;
use std::process::ExitCode;

use crate::flavor::{self, Flavor};
use crate::{config, desktop, integrity, launch, overlay, paths, presence, roblox, themes, ui};

const USAGE: &str = "usage: ginrose [command]

  (none)                  open the launcher (the setup, on the first run)
  setup                   run the setup again
  launch [link]           start Roblox, joining the game a roblox-player: or roblox: link names
  update                  download the current Roblox if it is not installed
  verify [Roblox.app]     check that Roblox and the prefix are exactly as signed
  repair                  download a clean Roblox and put the prefix's system files back
  rosemary <path>         copy a Rosemary binary into Ginrose and use it
  install-desktop [--default]
                          add menu entries; --default also opens Roblox links with Ginrose
  uninstall-desktop       remove the menu entries
  theme [name]            list the launcher's themes, or change to one
  theme off               go back to the first theme, without custom CSS
  status                  a diagnostic: the system, GPUs, Rosemary, Roblox and settings
  --version               print Ginrose's version
  overlay check           check the files in asset_overlay and say which Roblox would get";

const STUDIO_USAGE: &str = "usage: ginrose-studio [command]

  (none)                  open the launcher (the setup, on the first run)
  setup                   run the setup again
  launch [link or file]   start Roblox Studio, opening a roblox-studio: or
                          roblox-studio-auth: link or a place file; a running
                          Studio is handed the link instead
  update                  download the current Roblox Studio if it is not installed
  repair                  download a clean Roblox Studio and put the prefix's system files back
  rosemary <path>         copy a Rosemary binary into Ginrose Studio and use it
  install-desktop [--default]
                          add menu entries; --default also opens Studio links with Ginrose Studio
  uninstall-desktop       remove the menu entries
  status                  a diagnostic: the system, GPUs, Rosemary, Studio and settings
  --version               print Ginrose Studio's version";

fn usage() -> String {
    match flavor::current() {
        Flavor::Player => USAGE.to_string(),
        Flavor::Arthemis => USAGE.replacen("ginrose", "ginrose-arthemis", 1),
        Flavor::Studio => STUDIO_USAGE.to_string(),
    }
}

fn print_progress(text: &str, fraction: Option<f64>) {
    match fraction {
        Some(f) => eprint!("\r{text} {:3.0}%   ", f * 100.0),
        None => eprintln!("{text}"),
    }
}

fn command() -> &'static str {
    flavor::current().command()
}

fn cli_launch(uri: Option<String>) -> ExitCode {
    let config = config::Config::load();
    let prepared = match launch::prepare(&config, uri.as_deref(), &print_progress) {
        Ok(prepared) => prepared,
        Err(e) => {
            crate::diagnostic::remember_error(Some(&e));
            eprintln!("\n{}: {e}", command());
            return ExitCode::FAILURE;
        }
    };
    eprintln!();
    for warning in &prepared.warnings {
        eprintln!("{}: {}: {}", command(), warning.title, warning.detail);
    }
    let child = match launch::spawn(&config, &prepared, uri.as_deref()) {
        Ok(child) => child,
        Err(e) => {
            crate::diagnostic::remember_error(Some(&e));
            eprintln!("{}: {e}", command());
            return ExitCode::FAILURE;
        }
    };
    crate::diagnostic::remember_error(None);
    if flavor::is_studio() {
        // No Discord for Studio: wait for it, or for the hand-off to the
        // Studio already running.
        let mut child = child.child;
        return match child.wait() {
            Ok(status) if status.success() => ExitCode::SUCCESS,
            _ => ExitCode::FAILURE,
        };
    }
    let token = child.token;
    let child = std::cell::RefCell::new(child.child);
    presence::follow(&config.discord, config.region_badge, &|| {
        !matches!(child.borrow_mut().try_wait(), Ok(Some(_)))
    });
    launch::end_helpers(&token);
    ExitCode::SUCCESS
}

fn cli_verify() -> ExitCode {
    let (ok, lines) = integrity::verify_installed();
    for line in lines {
        println!("{line}");
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn cli_repair() -> ExitCode {
    match launch::repair(&print_progress) {
        Ok(build) => eprintln!(
            "\n{} {} is installed again",
            flavor::current().client(),
            build.version
        ),
        Err(e) => {
            eprintln!("\n{}: {e}", command());
            return ExitCode::FAILURE;
        }
    }
    match flavor::is_studio() {
        true => ExitCode::SUCCESS,
        false => cli_verify(),
    }
}

fn cli_rosemary(source: Option<&String>) -> ExitCode {
    let Some(source) = source else {
        eprintln!("{}", usage());
        return ExitCode::FAILURE;
    };
    let target = paths::bundled_rosemary();
    let tmp = target.with_extension("new");
    let result = std::fs::create_dir_all(target.parent().unwrap())
        .and_then(|_| std::fs::copy(source, &tmp))
        .and_then(|_| std::fs::rename(&tmp, &target))
        .and_then(|_| {
            crate::rosemary::set_source("custom");
            let mut config = config::Config::load();
            config.rosemary.clear();
            config.save()
        });
    match result {
        Ok(()) => {
            eprintln!("Rosemary installed at {}", target.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}: {e}", command());
            ExitCode::FAILURE
        }
    }
}

fn cli_overlay() -> ExitCode {
    let Some(build) = roblox::installed() else {
        eprintln!("ginrose: Roblox is not installed");
        return ExitCode::FAILURE;
    };
    if let Err(e) = integrity::client(&build.app()) {
        eprintln!("ginrose: {}", integrity::explain(&e));
        return ExitCode::FAILURE;
    }
    let manifest = match overlay::scan(&build.app(), &build.upload) {
        Ok(manifest) => manifest,
        Err(e) => {
            eprintln!("ginrose: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("folder:   {}", paths::asset_overlay().display());
    for path in manifest.accepted.keys() {
        println!("accepted: {path}");
    }
    for (path, reason) in &manifest.refused {
        println!("refused:  {path}: {reason}");
    }
    if !config::Config::load().overlay_enabled {
        println!("note:     the overlay is off; turn it on in Games and files, Your own files");
    }
    if manifest.refused.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn cli_status() -> ExitCode {
    print!("{}", crate::diagnostic::report());
    ExitCode::SUCCESS
}

pub fn main() -> ExitCode {
    paths::program();
    let code = run();
    crate::update::restart_if_asked();
    // No exit handlers: NVIDIA's driver may still be compiling a shader for a
    // window just closed, and crashes when its own handler ends under it.
    let _ = std::io::stdout().flush();
    unsafe { libc::_exit(i32::from(code != ExitCode::SUCCESS)) }
}

fn run() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let studio = flavor::is_studio();
    match args.first().map(String::as_str) {
        None if studio => ui::run_studio(Vec::new()),
        Some("setup") if studio => ui::run_studio(args),
        None => ui::run(None, false),
        Some("setup") => ui::run(None, true),
        // A link from the browser opens a small window while Roblox gets ready.
        Some("launch") if std::env::var_os("GINROSE_NO_WINDOW").is_none() && ui::has_display() => {
            match studio {
                true => ui::run_studio(args),
                false => ui::run(Some(args.get(1).cloned().unwrap_or_default()), false),
            }
        }
        Some("launch") => cli_launch(args.get(1).cloned()),
        Some("update") => match roblox::ensure(true, &print_progress) {
            Ok(build) => {
                eprintln!(
                    "\n{} {} is installed",
                    flavor::current().client(),
                    build.version
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("\n{}: {e}", command());
                ExitCode::FAILURE
            }
        },
        Some("verify") if !studio => match args.get(1) {
            Some(app) => match integrity::client(std::path::Path::new(app)) {
                Ok(()) => {
                    println!("{app}: as Roblox signed it");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    println!("{app}: modified: {e}");
                    ExitCode::FAILURE
                }
            },
            None => cli_verify(),
        },
        Some("repair") => cli_repair(),
        Some("rosemary") if paths::shipped_rosemary().is_some() && !studio => {
            eprintln!("ginrose: this package runs only the Rosemary it comes with");
            ExitCode::FAILURE
        }
        Some("rosemary") => cli_rosemary(args.get(1)),
        Some("install-desktop") => match desktop::install(args.iter().any(|a| a == "--default")) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{}: {e}", command());
                ExitCode::FAILURE
            }
        },
        Some("uninstall-desktop") => {
            desktop::uninstall();
            ExitCode::SUCCESS
        }
        Some("theme") if !studio => match themes::cli(args.get(1).map(String::as_str)) {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{}: {e}", command());
                ExitCode::FAILURE
            }
        },
        Some("status") => cli_status(),
        Some("--version") => {
            println!("{} {}", flavor::current().name(), crate::update::version());
            ExitCode::SUCCESS
        }
        Some("overlay") if !studio && args.get(1).map(String::as_str) == Some("check") => {
            cli_overlay()
        }
        // The child process that checks one overlay file; see `overlay`.
        Some("overlay-scan") if !studio && args.len() == 3 => {
            overlay::scan_child(std::path::Path::new(&args[1]), &args[2])
        }
        _ => {
            eprintln!("{}", usage());
            ExitCode::FAILURE
        }
    }
}
