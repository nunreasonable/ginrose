//! A report on this machine and the launcher's settings, for a bug report:
//! `ginrose status` prints it and the launcher copies it. It holds no
//! tokens, and no path with the user's name: the home folder shows as `~`.

use crate::config::{Config, SWITCHES};
use crate::flavor::{self, Flavor};
use crate::gamepad::{self, Gamepads};
use crate::{desktop, gpu, launch, machine, paths, presence, roblox, rosemary, themes};

/// The release this is, as its tag names it.
const VERSION: &str = include_str!("../VERSION");

/// Keep a launch's error for the report, or forget it once a launch worked.
pub fn remember_error(error: Option<&str>) {
    let path = paths::last_error();
    match error {
        Some(error) => {
            let _ = std::fs::create_dir_all(path.parent().unwrap());
            let _ = std::fs::write(&path, error);
        }
        None => {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn kernel() -> String {
    let out = crate::process::command("uname").arg("-sr").output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn system(lines: &mut Vec<String>) {
    let flavor = flavor::current();
    lines.push(format!("ginrose:  {} {}", flavor.name(), VERSION.trim()));
    lines.push(format!("system:   {}, {}", presence::os_name(), kernel()));
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    lines.push(format!("desktop:  {desktop} ({session})"));
    if flavor != Flavor::Studio {
        lines.push(format!("openxr:   {}", crate::vr::describe()));
    }
    if paths::in_flatpak() {
        lines.push("flatpak:  yes".into());
    }
    let names = Gamepads::new().map(|gamepads| gamepads.names());
    lines.push(format!(
        "gamepads: {}",
        gamepad::describe(&names.unwrap_or_default(), &gamepad::unreadable())
    ));
}

fn gpus(config: &Config, lines: &mut Vec<String>) {
    let gpus = gpu::list();
    for gpu in &gpus {
        lines.push(format!(
            "gpu:      {} {} ({}, {})",
            gpu.id, gpu.name, gpu.driver, gpu.pci
        ));
    }
    if gpus.is_empty() {
        lines.push("gpu:      none found".into());
    }
    let in_vms = machine::gpus_in_vms();
    if !in_vms.is_empty() {
        lines.push(format!("in a VM:  {}", in_vms.join(", ")));
    }
    let chosen = match config.gpu.as_str() {
        "" => "automatic".to_string(),
        id if gpus.iter().any(|g| g.id == id) => id.to_string(),
        id => format!("{id} (not found)"),
    };
    lines.push(format!("chosen:   {chosen}"));
    for (manifest, library) in gpu::all_icds() {
        lines.push(format!("vulkan:   {} ({library})", manifest.display()));
    }
}

fn installed(config: &Config, lines: &mut Vec<String>) {
    let flavor = flavor::current();
    lines.push(match config.rosemary_path() {
        Some(path) => format!(
            "rosemary: {} {} ({})",
            rosemary::kind_of(&path),
            rosemary::version(&path).unwrap_or_else(|| "version unknown".into()),
            path.display()
        ),
        None => "rosemary: not found".into(),
    });
    let client = match flavor {
        Flavor::Player | Flavor::Arthemis => "roblox:  ",
        Flavor::Studio => "studio:  ",
    };
    lines.push(format!(
        "{client} {}",
        roblox::installed().map_or("not installed".into(), |b| format!(
            "{} ({})",
            b.version, b.upload
        ))
    ));
    lines.push(format!(
        "links:    {}",
        match desktop::is_default() {
            true => format!("opened by {}", flavor.name()),
            false => "opened by another program".to_string(),
        }
    ));
    let running = launch::running_builds();
    if !running.is_empty() {
        let running: Vec<String> = running.into_iter().collect();
        lines.push(format!("running:  {}", running.join(", ")));
    }
    if flavor == Flavor::Studio {
        lines.push(format!("prefix:   {}", paths::prefix().display()));
        lines.push(format!("plugins:  {}", paths::studio_plugins().display()));
    }
    lines.push(format!("logs:     {}", paths::logs_dir().display()));
}

/// The settings that change how Roblox runs. Of the extra environment only
/// the names: a value could be anything.
fn settings(config: &Config, lines: &mut Vec<String>) {
    lines.push(format!(
        "frames:   cap {}, quality {}, vsync {}, presentation {}",
        config.frame_cap,
        config.quality,
        on_off(config.vsync),
        match config.presentation.as_str() {
            "" => "Rosemary's own",
            mode => mode,
        }
    ));
    lines.push(format!(
        "options:  gamemode {}, mangohud {}, control keys {}, auto update {}, overlay {}, discord {}, region {}, performance panel {}, VR screen {}",
        on_off(config.gamemode),
        on_off(config.mangohud),
        on_off(config.control_edit_keys),
        on_off(config.auto_update),
        on_off(config.overlay_enabled),
        on_off(config.discord.enabled),
        on_off(config.region_badge),
        on_off(config.perf_hud),
        on_off(config.vr_screen),
    ));
    let switches: Vec<&str> = SWITCHES
        .iter()
        .zip(config.switches())
        .filter(|(_, on)| *on)
        .map(|((name, _), _)| *name)
        .collect();
    let names: Vec<&str> = config.extra_env.keys().map(String::as_str).collect();
    for (label, list) in [("switches", switches), ("env", names)] {
        if !list.is_empty() {
            lines.push(format!("{:10}{}", format!("{label}:"), list.join(", ")));
        }
    }
    // Only the program's name: the rest of a command line could be anything.
    if let Some(program) = config.launch_wrapper.first() {
        let name = std::path::Path::new(program)
            .file_name()
            .map_or(program.clone(), |n| n.to_string_lossy().into_owned());
        lines.push(format!(
            "wrapper:  {name}, {} word(s) after it",
            config.launch_wrapper.len() - 1
        ));
    }
    if !flavor::is_studio() {
        // Not the name of one of the user's, which could be anything.
        let theme = themes::chosen(config);
        lines.push(format!(
            "theme:    {}, custom CSS {}",
            if theme.is_own() {
                "the user's own"
            } else {
                &theme.id
            },
            on_off(config.custom_css)
        ));
    }
    lines.push(format!(
        "flags:    {}, {} game profile(s)",
        config.flags.len(),
        config.profiles.len()
    ));
}

/// The report, as text. It runs Rosemary to ask its version, so it takes a
/// moment: the launcher makes it on a thread.
pub fn report() -> String {
    let config = Config::load();
    let mut lines = Vec::new();
    system(&mut lines);
    gpus(&config, &mut lines);
    installed(&config, &mut lines);
    settings(&config, &mut lines);
    for warning in machine::check(&config, None) {
        lines.push(format!("warning:  {}: {}", warning.title, warning.detail));
    }
    if let Ok(error) = std::fs::read_to_string(paths::last_error()) {
        lines.push(format!("error:    {}", error.trim()));
    }
    let home = paths::home_dir().to_string_lossy().into_owned();
    let user = std::env::var("USER").unwrap_or_default();
    redact(&(lines.join("\n") + "\n"), &home, &user)
}

/// `text` with `home` as `~`, and any other path part that is the user's
/// name, as in the prefix's `Users/<name>`, as `<user>`.
fn redact(text: &str, home: &str, user: &str) -> String {
    let home = home.trim_end_matches('/');
    let mut text = text.to_string();
    if home.len() > 1 {
        text = text
            .replace(&format!("{home}/"), "~/")
            .replace(&format!("{home}\n"), "~\n")
            .replace(&format!("{home})"), "~)");
    }
    if user.is_empty() {
        return text;
    }
    let mut out = String::new();
    for (i, part) in text.split('/').enumerate() {
        if i > 0 {
            out.push('/');
        }
        match part.strip_prefix(user) {
            Some(rest) if rest.is_empty() || rest.starts_with([')', '\n', ' ', ',']) => {
                out.push_str("<user>");
                out.push_str(rest);
            }
            _ => out.push_str(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_folder_and_user_name_are_left_out() {
        let text = "rosemary: custom (/home/rodrigo/.local/share/ginrose/rosemary/rosemary)\nprefix:   /home/rodrigo/.local/share/ginrose/prefix/root/Users/rodrigo/Library\nlogs:     /home/rodrigo\nerror:    could not read /home/rodrigo2/x: rodrigo was here\nplugins:  /data/rodrigo\n";
        let clean = redact(text, "/home/rodrigo", "rodrigo");
        assert_eq!(
            clean,
            "rosemary: custom (~/.local/share/ginrose/rosemary/rosemary)\nprefix:   ~/.local/share/ginrose/prefix/root/Users/<user>/Library\nlogs:     ~\nerror:    could not read /home/rodrigo2/x: rodrigo was here\nplugins:  /data/<user>\n"
        );
        assert_eq!(redact("/x/y\n", "/", ""), "/x/y\n");
    }

    #[test]
    fn the_report_names_the_release() {
        assert!(VERSION.trim().split('.').count() == 4);
    }
}
