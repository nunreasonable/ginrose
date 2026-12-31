//! Starting Roblox through Rosemary, and stopping one already running.
//!
//! Ginrose Studio starts Roblox Studio the same way, without the checks
//! Ginrose makes: no signature check, no prefix check, no filtering of the
//! user's environment. It never stops a running Studio to start another; a
//! second launch is handed to the first, as on a Mac.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::config::Config;
use crate::{
    flags, flavor, integrity, machine, overlay, paths, roblox, rosemary, settings, studio,
};

/// The build a Rosemary process with these arguments runs, when Ginrose
/// installed it, and whether the process only compiles it. Roblox starts its
/// helpers by their guest path, which reaches the host's files under
/// `/Volumes/Host`.
fn build_in(args: &[String], versions: &str) -> Option<(String, bool)> {
    let guest = format!("/Volumes/Host{versions}");
    let build = args.iter().find_map(|a| {
        let rest = a
            .strip_prefix(&guest)
            .or_else(|| a.strip_prefix(versions))?
            .trim_start_matches('/');
        Some(rest.split('/').next()?.to_string())
    })?;
    Some((build, args.get(1).is_some_and(|a| a == "aot")))
}

/// Process ids of the Rosemary processes running a build Ginrose installed,
/// with the build each runs. With `compiling`, also of the `rosemary aot` that
/// a run starts where Roblox is recompiled, as on ARM: it saves most of the
/// code it compiled for later runs only at its end, minutes later, so closing
/// Roblox must leave it alone.
fn ours(compiling: bool) -> Vec<(i32, String)> {
    let versions = paths::versions_dir().to_string_lossy().into_owned();
    crate::process::all()
        .into_iter()
        .filter_map(|p| {
            let (build, compiles) = build_in(&p.args, &versions)?;
            (compiling || !compiles).then_some((p.pid, build))
        })
        .filter(|(pid, _)| *pid as u32 != std::process::id())
        .collect()
}

pub fn running_builds() -> BTreeSet<String> {
    ours(false).into_iter().map(|(_, build)| build).collect()
}

/// Ask a running Roblox to quit, then make it.
pub fn stop_running() {
    stop_while(false, &|| true);
}

/// As [`stop_running`], and stop compiling it too: its files are about to go.
pub fn stop_all() {
    stop_while(true, &|| true);
}

/// Stop [`ours`], but send each signal only while `go_on` holds.
fn stop_while(compiling: bool, go_on: &dyn Fn() -> bool) {
    let pids: Vec<i32> = ours(compiling).into_iter().map(|(pid, _)| pid).collect();
    if pids.is_empty() || !go_on() {
        return;
    }
    for pid in &pids {
        unsafe_kill(*pid, 15);
    }
    for _ in 0..50 {
        if ours(compiling).is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !go_on() {
        return;
    }
    for (pid, _) in ours(compiling) {
        unsafe_kill(pid, 9);
    }
}

/// Names the newest Roblox launch, so that a launch which has ended does not
/// stop the Roblox a newer one started.
fn launch_marker() -> PathBuf {
    paths::runtime_dir().join("ginrose-launch")
}

fn is_newest_launch(token: &str) -> bool {
    std::fs::read_to_string(launch_marker()).is_ok_and(|newest| newest == token)
}

/// End what Roblox leaves running once its window is gone, however it was
/// closed. The menu bar helper stays on, as it does on a Mac, but here there is
/// no menu bar to quit it from. Nothing is stopped once a newer launch began.
pub fn end_helpers(launched: &str) {
    stop_while(false, &|| is_newest_launch(launched));
}

/// Close Roblox, download it again and put the prefix's system files back.
/// Ginrose checks them afterwards (`integrity::verify_installed`); Ginrose
/// Studio does not, as they are the user's to change again.
pub fn repair(progress: roblox::Progress) -> Result<roblox::Build, String> {
    let rosemary = Config::load().rosemary_path();
    if let Some(rosemary) = &rosemary {
        rosemary::starts(rosemary)?;
    }
    stop_all();
    let build = roblox::reinstall(progress)?;
    if let Some(rosemary) = rosemary
        && paths::prefix().join("root").is_dir()
    {
        progress("Putting the prefix's system files back", None);
        integrity::repair_prefix(&rosemary)
            .map_err(|e| format!("could not repair the prefix: {e}"))?;
    }
    Ok(build)
}

fn unsafe_kill(pid: i32, signal: i32) {
    let _ = crate::process::command("kill")
        .arg(format!("-{signal}"))
        .arg(pid.to_string())
        .stderr(Stdio::null())
        .status();
}

/// What a launch needs ready, prepared in order: Rosemary, Roblox, the prefix,
/// then the settings for the game being joined.
pub struct Prepared {
    pub rosemary: PathBuf,
    pub build: roblox::Build,
    /// The `Roblox.app` to run: the build's own, or the copy with the
    /// overlay's files.
    pub app: PathBuf,
    pub warnings: Vec<machine::Warning>,
    pub profile: Option<String>,
}

pub fn prepare(
    config: &Config,
    uri: Option<&str>,
    progress: roblox::Progress,
) -> Result<Prepared, String> {
    let rosemary = config.rosemary_path().ok_or_else(|| {
        format!(
            "Rosemary was not found. Set its path in Settings, or install one with `{} rosemary <path>`.",
            flavor::current().command()
        )
    })?;
    rosemary::starts(&rosemary)?;
    let warnings = machine::check(config, Some(&rosemary));
    if flavor::is_studio() {
        return prepare_studio(config, rosemary, warnings, progress);
    }
    let build = roblox::ensure(config.auto_update, progress)?;
    create_prefix(&rosemary, progress)?;
    if let Some(name) = config
        .extra_env
        .keys()
        .find(|name| !integrity::user_variable_allowed(name))
    {
        return Err(format!(
            "the extra environment variable {name} can load code into Roblox; remove it from Ginrose's config"
        ));
    }
    let effective = config.effective(uri.and_then(roblox::place_from_uri));
    settings::apply(effective.frame_cap, effective.quality);
    flags::write(&build.app(), &effective.flags)
        .map_err(|e| format!("could not write the FastFlags: {e}"))?;
    progress("Checking Roblox", None);
    integrity::client(&build.app()).map_err(|e| integrity::explain(&e))?;
    integrity::prefix(&rosemary, ours(false).is_empty()).map_err(|e| integrity::explain(&e))?;
    let mut warnings = warnings;
    let app = if config.overlay_enabled {
        progress("Checking the asset overlay", None);
        let (app, refused) = overlay::prepare(&build)?;
        if refused > 0 {
            warnings.push(machine::Warning {
                title: "Overlay files left out".into(),
                detail: format!(
                    "{refused} file(s) in asset_overlay were refused; Game, Asset overlay or `ginrose overlay check` says why"
                ),
            });
        }
        app
    } else {
        overlay::remove_play(&build);
        build.app()
    };
    Ok(Prepared {
        rosemary,
        app,
        build,
        warnings,
        profile: effective.profile,
    })
}

/// Studio's preparation: the build, the prefix and the flags, as given. While
/// a Studio runs, the launch goes to the build it runs, without updating:
/// Rosemary hands a launch to the running instance only when it names the
/// same app, and a new build is a different one.
fn prepare_studio(
    config: &Config,
    rosemary: PathBuf,
    warnings: Vec<machine::Warning>,
    progress: roblox::Progress,
) -> Result<Prepared, String> {
    let running = running_builds()
        .into_iter()
        .find_map(|upload| roblox::installed_upload(&upload));
    let build = match running {
        Some(build) => build,
        None => roblox::ensure(config.auto_update, progress)?,
    };
    create_prefix(&rosemary, progress)?;
    flags::write_all(&build.app(), &config.flags)
        .map_err(|e| format!("could not write the FastFlags: {e}"))?;
    Ok(Prepared {
        rosemary,
        app: build.app(),
        build,
        warnings,
        profile: None,
    })
}

fn create_prefix(rosemary: &Path, progress: roblox::Progress) -> Result<(), String> {
    if !paths::prefix().join("root").is_dir() {
        progress("Setting up the Rosemary prefix", None);
        let status = Command::new(rosemary)
            .args(["prefix", "create"])
            .arg(paths::prefix())
            .env("ROSEMARY_PREFIX_SETUP", "download")
            .stdin(Stdio::null())
            .status()
            .map_err(|e| format!("could not run Rosemary: {e}"))?;
        if !status.success() {
            return Err(format!("`rosemary prefix create` failed ({status})"));
        }
    }
    Ok(())
}

fn environment(config: &Config, command: &mut Command) {
    let studio = flavor::is_studio();
    // Ginrose passes on nothing that could load code into Roblox; for Studio
    // the environment it was started with is the user's to set.
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy();
        if !studio && (integrity::loads_code(&name) || name.starts_with("ROSEMARY_")) {
            command.env_remove(name.as_ref());
        }
    }
    command.env("ROSEMARY_PREFIX", paths::prefix());
    command.env("ROSEMARY_PREFIX_SETUP", "download");
    if !config.vsync {
        command.env("ROSEMARY_SWAP_INTERVAL", "0");
        // The Mac client paces itself to the refresh rate it is told.
        command.env("ROSEMARY_SCREEN_REFRESH_RATE", "9999");
    }
    if !config.presentation.is_empty() {
        command.env("ROSEMARY_METAL_PRESENTATION_MODE", &config.presentation);
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        command.env("SDL_VIDEO_DRIVER", "wayland");
    }
    crate::gpu::environment(&config.gpu, command);
    crate::microphone::environment(&config.microphone, command);
    for ((name, value), on) in crate::config::SWITCHES.iter().zip(config.switches()) {
        if on {
            command.env(name, value);
        }
    }
    if config.control_edit_keys {
        match studio {
            // Studio takes its shortcuts with Command on a Mac and Control on
            // Windows: tools, saving, and Ctrl-click to add to a selection.
            true => command.env("ROSEMARY_COMMAND_KEY", "ctrl"),
            false => command.env("ROSEMARY_CONTROL_EDIT_KEYS", "1"),
        };
    }
    crate::mangohud::environment(config, command);
    if !studio {
        crate::region::environment(config, command);
    }
    crate::hud::environment(config, command);
    crate::dlss::environment(config, command);
    crate::upscaler::environment(config, command);
    crate::smooth_motion::environment(config, command);
    crate::vr::environment(config, command);
    if paths::in_flatpak() {
        // Matches the client entry the package exports, for the window's icon.
        command.env("SDL_APP_ID", flavor::current().client_id());
    }
    // Last, so the user's own variables win over Ginrose's.
    command.envs(&config.extra_env);
}

/// Hand Roblox to GameMode, through its portal inside the Flatpak.
fn register_with_gamemode(pid: u32) {
    use gtk::gio;
    use gtk::prelude::ToVariant;
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
        return;
    };
    let (name, path, interface) = match paths::in_flatpak() {
        true => (
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.GameMode",
        ),
        false => (
            "com.feralinteractive.GameMode",
            "/com/feralinteractive/GameMode",
            "com.feralinteractive.GameMode",
        ),
    };
    let _ = bus.call_sync(
        Some(name),
        path,
        interface,
        "RegisterGame",
        Some(&(pid as i32,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        2000,
        None::<&gio::Cancellable>,
    );
}

pub struct Launched {
    pub child: Child,
    /// Rosemary's and Roblox's output, which says when the window is up.
    pub log: PathBuf,
    /// This launch's name in the launch marker; see [`end_helpers`].
    pub token: String,
}

/// Rosemary, through `wrapper` when there is one, started so that a crashing
/// helper leaves no core file. FreeBSD writes `%N.core` into the process's
/// working folder, which for Roblox's helpers is inside the signed bundle, and
/// the next launch then refuses it.
fn rosemary_command(rosemary: &Path, wrapper: &[String]) -> Command {
    let mut words: Vec<&std::ffi::OsStr> = wrapper.iter().map(std::ffi::OsStr::new).collect();
    words.push(rosemary.as_os_str());
    let mut command = if cfg!(target_os = "freebsd") {
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("ulimit -c 0; exec \"$0\" \"$@\"")
            .arg(words[0]);
        command
    } else {
        Command::new(words[0])
    };
    command.args(&words[1..]);
    command
}

pub fn spawn(config: &Config, prepared: &Prepared, uri: Option<&str>) -> Result<Launched, String> {
    let token = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    // Only Studio takes a wrapper: Ginrose runs nothing it has not checked.
    let wrapper: &[String] = match flavor::is_studio() {
        true => &config.launch_wrapper,
        false => &[],
    };
    let mut command = rosemary_command(&prepared.rosemary, wrapper);
    command.arg("run");
    if flavor::is_studio() {
        let (new_instance, args) = studio::arguments(&studio::target(uri), &config.launch_args);
        if new_instance {
            command.arg("--new-instance");
        }
        command.arg(prepared.build.app()).args(args);
    } else {
        // Before stopping the Roblox running now, so the launch that started it
        // sees that it was replaced and leaves this one alone.
        let _ = std::fs::write(launch_marker(), &token);
        stop_running();
        roblox::forget_enrolled_channel();
        command.arg(&prepared.app);
        if let Some(uri) = uri.filter(|u| !u.is_empty()) {
            command.arg("-protocolString").arg(uri);
        }
    }
    environment(config, &mut command);
    let (log, path) = open_log()?;
    command
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log);
    let child = command
        .spawn()
        .map_err(|e| format!("could not start {}: {e}", flavor::current().client()))?;
    if config.gamemode {
        register_with_gamemode(child.id());
    }
    crate::hud::start(config, child.id());
    Ok(Launched {
        child,
        log: path,
        token,
    })
}

/// Wait until Roblox has drawn its first frame, which is when its window is
/// on screen, or until `limit`. False when the limit came first.
pub fn wait_for_window(log: &Path, limit: Duration) -> bool {
    use std::io::Read;
    let deadline = std::time::Instant::now() + limit;
    let mut seen = String::new();
    let mut offset = 0usize;
    while std::time::Instant::now() < deadline {
        if let Ok(mut file) = std::fs::File::open(log) {
            let mut bytes = Vec::new();
            if file.read_to_end(&mut bytes).is_ok() && bytes.len() > offset {
                // Keep a little of the last read, in case the line was split.
                let start = offset.saturating_sub(64);
                seen = String::from_utf8_lossy(&bytes[start..]).into_owned();
                offset = bytes.len();
                if seen.contains("resizing main framebuffer") {
                    return true;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = seen;
    false
}

fn open_log() -> Result<(std::fs::File, PathBuf), String> {
    let dir = paths::logs_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    prune_logs(&dir);
    let path = dir.join(format!("roblox-{stamp}.log"));
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    Ok((file, path))
}

/// Keep the newest twenty logs.
fn prune_logs(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut logs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    logs.sort();
    while logs.len() > 20 {
        let _ = std::fs::remove_file(logs.remove(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(command: &Command) -> Vec<String> {
        std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn compiling_roblox_is_told_from_running_it() {
        let found = |line: &str| {
            let args: Vec<String> = line.split(' ').map(str::to_string).collect();
            build_in(&args, "/home/a/ginrose/versions")
        };
        let app = "/home/a/ginrose/versions/version-1/Roblox.app";
        let player = format!("{app}/Contents/MacOS/RobloxPlayer");
        let build = |compiles| Some(("version-1".to_string(), compiles));
        assert_eq!(found(&format!("rosemary run {app}")), build(false));
        assert_eq!(
            found(&format!("rosemary /Volumes/Host{player}Helper --x")),
            build(false)
        );
        // What Rosemary's `aot::spawn` runs.
        assert_eq!(
            found(&format!(
                "/app/bin/rosemary aot --detach --refresh --deadline 600 {player}"
            )),
            build(true)
        );
        assert_eq!(found("rosemary aot /opt/Other.app"), None);
    }

    #[test]
    fn a_wrapper_goes_before_rosemary() {
        let rosemary = Path::new("/opt/rosemary");
        let wrapper = ["gamescope".to_string(), "-f".into(), "--".into()];
        let plain = words(&rosemary_command(rosemary, &[]));
        let wrapped = words(&rosemary_command(rosemary, &wrapper));
        let tail = |all: &[String]| all.iter().position(|w| w == "/opt/rosemary").unwrap();
        // Without a wrapper Rosemary is the last word; with one, it follows it.
        assert_eq!(tail(&plain), plain.len() - 1);
        assert_eq!(
            wrapped[tail(&wrapped) - 3..],
            ["gamescope", "-f", "--", "/opt/rosemary"]
        );
        assert!(!plain.iter().any(|w| w == "gamescope"));
    }
}
