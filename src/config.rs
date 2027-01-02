use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::flavor::{self, Flavor};
use crate::paths;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The Rosemary binary to run Roblox with. Empty means the bundled one,
    /// then `rosemary` on PATH. Ginrose's Flatpak ignores it; Ginrose
    /// Studio's uses it.
    pub rosemary: String,
    /// The ginrose-rosemary release to keep, as its tag. Empty follows the
    /// newest one.
    pub rosemary_version: String,
    /// The frame cap written into Roblox's settings before each launch. Zero
    /// leaves Roblox's own setting alone; 9999 is uncapped.
    pub frame_cap: u32,
    /// Roblox's graphics level, 1 to 10. Zero leaves Roblox's own setting.
    pub quality: u8,
    pub vsync: bool,
    /// `ROSEMARY_METAL_PRESENTATION_MODE`.
    pub presentation: String,
    pub gamemode: bool,
    pub mangohud: bool,
    /// The GPU Roblox draws with, as `gpu` names it (`vendor:device[:n]`).
    /// Empty lets Rosemary choose.
    pub gpu: String,
    /// What Ginrose before 26.1 had instead of `gpu`: limit Vulkan to the
    /// NVIDIA driver. Read once, into `gpu`; see [`Config::migrate`].
    pub nvidia_only: bool,
    /// The microphone Roblox records from, by the name SDL gives it. Empty
    /// leaves it to SDL; see [`crate::microphone`].
    pub microphone: String,
    /// `ROSEMARY_ULOCK_SPINS`; this and the four after it are [`SWITCHES`].
    pub longer_spin: bool,
    /// `ROSEMARY_PLAIN_CTRL_CLICK`.
    pub ctrl_click_left: bool,
    /// `ROSEMARY_CONFINE_POINTER`.
    pub confine_pointer: bool,
    /// `ROSEMARY_DECORATIONS=server`.
    pub server_title_bar: bool,
    /// `ROSEMARY_METAL_RECORD_THREAD`.
    pub metal_thread: bool,
    /// `ROSEMARY_PIN_PERFORMANCE_CORES`.
    pub performance_cores: bool,
    /// `ROSEMARY_METAL_MAP_MIX_TO_FMIX`.
    pub fast_shader_math: bool,
    /// `ROSEMARY_SYMBOLS_BY_LAYOUT`.
    pub symbols_by_layout: bool,
    /// `ROSEMARY_WEBKIT_LARGE_STACK`.
    pub webkit_large_stack: bool,
    /// `ROSEMARY_METAL_RECORD_FEWER_RETAINS`.
    pub metal_fewer_retains: bool,
    /// `ROSEMARY_CONTROL_EDIT_KEYS`: Control-C/V/X/A/Z act as Command.
    pub control_edit_keys: bool,
    /// Keep a video wallpaper paused while Roblox runs, through mpvpaper's
    /// pause list.
    pub pause_wallpaper: bool,
    pub auto_update: bool,
    pub discord: Discord,
    /// FastFlags by name: Roblox's allowlist only for Ginrose, any for
    /// Ginrose Studio.
    pub flags: BTreeMap<String, Value>,
    pub profiles: Vec<Profile>,
    pub extra_env: BTreeMap<String, String>,
    /// Ginrose Studio's extra arguments for Studio, after the app.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub launch_args: Vec<String>,
    /// Ginrose Studio's command to start Rosemary through, such as
    /// `gamescope -f --`: its words, before Rosemary's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub launch_wrapper: Vec<String>,
    /// Show the server's region over a corner of the game.
    pub region_badge: bool,
    /// Where: one of `region::POSITIONS`.
    pub region_position: String,
    /// Show the performance panel over the game (`hud`).
    pub perf_hud: bool,
    /// Turn on NVIDIA Smooth Motion, the driver's own frame generation
    /// (`smooth_motion`).
    pub smooth_motion: bool,
    /// Use NVIDIA DLSS Frame Generation, once its library is downloaded
    /// (`dlss`).
    pub dlss_frame_generation: bool,
    /// Use AMD FSR's frame generation, instead of any other (`upscaler`).
    pub fsr_frame_generation: bool,
    /// Clean up the scene with NVIDIA DLSS, or with AMD FSR; one at most
    /// (`upscaler`).
    pub dlss_picture: bool,
    pub fsr_picture: bool,
    /// How the scene is drawn for either, by `upscaler::Mode::id`.
    pub dlss_mode: String,
    /// Frames shown for each one Roblox draws with it: 2, 3 or 4
    /// (`dlss::FRAMES`).
    pub dlss_frames: u32,
    /// Show Roblox on a screen in a VR headset too (`vr`).
    pub vr_screen: bool,
    /// How wide it is, in metres: one of `vr::WIDTHS`.
    pub vr_width: u32,
    /// How deep, in percent: one of `vr::DEPTHS`.
    pub vr_depth: u32,
    /// Where: one of `hud::POSITIONS`.
    pub perf_hud_position: String,
    /// The launcher's bar at the left shows the sections' names too.
    pub wide_bar: bool,
    /// The launcher's theme, by its name or its file's in `themes/`.
    pub theme: String,
    /// Whether `custom.css` goes on top of the theme.
    pub custom_css: bool,
    /// The first-run setup has been through to the end.
    pub setup_done: bool,
    /// Replace some of Roblox's files with the checked ones from
    /// `asset_overlay/` (see `overlay`). Ginrose only.
    pub overlay_enabled: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config::defaults_for(flavor::current())
    }
}

impl Config {
    /// Ginrose's defaults are a game's: uncapped frames, no VSync, GameMode.
    /// Studio is an editor that stays open for hours, so it keeps VSync and
    /// Rosemary's own presentation, and starts without GameMode.
    pub fn defaults_for(flavor: Flavor) -> Config {
        let player = Config {
            rosemary: String::new(),
            rosemary_version: String::new(),
            frame_cap: 9999,
            quality: 0,
            vsync: false,
            presentation: "mailbox".into(),
            gamemode: true,
            mangohud: false,
            gpu: String::new(),
            nvidia_only: false,
            microphone: String::new(),
            longer_spin: false,
            ctrl_click_left: false,
            confine_pointer: false,
            server_title_bar: false,
            metal_thread: false,
            performance_cores: false,
            fast_shader_math: false,
            symbols_by_layout: false,
            webkit_large_stack: false,
            metal_fewer_retains: false,
            control_edit_keys: true,
            pause_wallpaper: true,
            auto_update: true,
            discord: Discord::default(),
            flags: BTreeMap::new(),
            profiles: Vec::new(),
            extra_env: BTreeMap::new(),
            launch_args: Vec::new(),
            launch_wrapper: Vec::new(),
            region_badge: false,
            region_position: crate::region::DEFAULT_POSITION.to_string(),
            perf_hud: false,
            smooth_motion: false,
            dlss_frame_generation: false,
            fsr_frame_generation: false,
            dlss_picture: false,
            fsr_picture: false,
            dlss_mode: "native".into(),
            dlss_frames: 2,
            vr_screen: false,
            vr_width: crate::vr::DEFAULT_WIDTH,
            vr_depth: crate::vr::DEFAULT_DEPTH,
            perf_hud_position: crate::hud::DEFAULT_POSITION.to_string(),
            wide_bar: true,
            theme: "rose".into(),
            custom_css: false,
            setup_done: false,
            overlay_enabled: false,
        };
        match flavor {
            Flavor::Player | Flavor::Arthemis => player,
            Flavor::Studio => Config {
                frame_cap: 0,
                vsync: true,
                presentation: String::new(),
                gamemode: false,
                pause_wallpaper: false,
                discord: Discord {
                    enabled: false,
                    ..Discord::default()
                },
                ..player
            },
        }
    }
}

/// Ginrose's own Discord application, which every user shares: its name is
/// what follows "Playing", and it holds the `ginrose` art asset. An application
/// ID is public; it goes out in every handshake with the Discord client.
pub const DISCORD_APP_ID: &str = "1561397757900754975";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Discord {
    pub enabled: bool,
    /// A Discord application to use instead of Ginrose's own. Empty uses
    /// [`DISCORD_APP_ID`].
    pub app_id: String,
    /// Show which game, or only that Roblox is open.
    pub show_game: bool,
    pub buttons: bool,
    /// Let games set their own status through the BloxstrapRPC messages.
    pub game_status: bool,
    /// An art asset key uploaded to the Discord application, shown small.
    pub small_image: String,
    /// Name the operating system beside Ginrose's mark.
    pub show_os: bool,
}

impl Discord {
    pub fn application(&self) -> &str {
        match self.app_id.trim() {
            "" => DISCORD_APP_ID,
            own => own,
        }
    }
}

impl Default for Discord {
    fn default() -> Self {
        Discord {
            enabled: true,
            app_id: String::new(),
            show_game: true,
            buttons: true,
            game_status: true,
            small_image: "ginrose".into(),
            show_os: false,
        }
    }
}

/// Settings that replace the defaults for one game.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub place_id: u64,
    pub name: String,
    /// Zero keeps the default.
    pub quality: u8,
    /// Zero keeps the default.
    pub frame_cap: u32,
    /// Merged over the default flags; a null value removes one.
    pub flags: BTreeMap<String, Value>,
}

/// The Rosemary settings Ginrose has a switch for: the variable and the value
/// an on switch gives it. Ginrose before 26.1 kept them in `extra_env`.
pub const SWITCHES: [(&str, &str); 10] = [
    ("ROSEMARY_ULOCK_SPINS", "10000"),
    ("ROSEMARY_PLAIN_CTRL_CLICK", "1"),
    ("ROSEMARY_CONFINE_POINTER", "1"),
    ("ROSEMARY_DECORATIONS", "server"),
    ("ROSEMARY_METAL_RECORD_THREAD", "1"),
    ("ROSEMARY_PIN_PERFORMANCE_CORES", "1"),
    ("ROSEMARY_METAL_MAP_MIX_TO_FMIX", "1"),
    ("ROSEMARY_SYMBOLS_BY_LAYOUT", "1"),
    ("ROSEMARY_WEBKIT_LARGE_STACK", "1"),
    ("ROSEMARY_METAL_RECORD_FEWER_RETAINS", "1"),
];

impl Config {
    pub fn load() -> Config {
        let mut config: Config = std::fs::read(paths::config_file())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        config.migrate(flavor::current(), crate::gpu::list);
        config
    }

    /// The switches' settings, in the order of [`SWITCHES`].
    pub fn switches(&self) -> [bool; SWITCHES.len()] {
        [
            self.longer_spin,
            self.ctrl_click_left,
            self.confine_pointer,
            self.server_title_bar,
            self.metal_thread,
            self.performance_cores,
            self.fast_shader_math,
            self.symbols_by_layout,
            self.webkit_large_stack,
            self.metal_fewer_retains,
        ]
    }

    pub fn switches_mut(&mut self) -> [&mut bool; SWITCHES.len()] {
        [
            &mut self.longer_spin,
            &mut self.ctrl_click_left,
            &mut self.confine_pointer,
            &mut self.server_title_bar,
            &mut self.metal_thread,
            &mut self.performance_cores,
            &mut self.fast_shader_math,
            &mut self.symbols_by_layout,
            &mut self.webkit_large_stack,
            &mut self.metal_fewer_retains,
        ]
    }

    /// Bring settings an older Ginrose wrote up to date. A switch kept in
    /// `extra_env` with its value becomes its field (Ginrose only: Ginrose
    /// Studio shows `extra_env` as it is). "NVIDIA only" becomes the NVIDIA
    /// GPU, once one is there to choose: while it is away, as in a virtual
    /// machine, it waits.
    fn migrate(&mut self, flavor: Flavor, gpus: impl FnOnce() -> Vec<crate::gpu::Gpu>) {
        if flavor != Flavor::Studio {
            let set: Vec<bool> = SWITCHES
                .iter()
                .map(|(name, value)| self.extra_env.get(*name).is_some_and(|v| v == value))
                .collect();
            for (i, on) in self.switches_mut().into_iter().enumerate() {
                *on |= set[i];
            }
            for ((name, _), set) in SWITCHES.iter().zip(set) {
                if set {
                    self.extra_env.remove(*name);
                }
            }
        }
        if !self.nvidia_only {
            return;
        }
        if !self.gpu.is_empty() {
            self.nvidia_only = false;
        } else if let Some(nvidia) = gpus().into_iter().find(|g| g.driver == "nvidia") {
            self.gpu = nvidia.id;
            self.nvidia_only = false;
        }
    }

    /// The settings as the file holds them now. Unlike `load`, a file that is
    /// not valid JSON is an error, so that what was written in it by hand is
    /// not saved over; no file at all is the defaults.
    pub fn read() -> Result<Config, String> {
        read_from(&paths::config_file())
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = paths::config_file();
        std::fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }

    pub fn profile(&self, place_id: u64) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.place_id == place_id)
    }

    /// The settings a launch of `place_id` runs with: the defaults, with that
    /// game's profile over them.
    pub fn effective(&self, place_id: Option<u64>) -> Effective {
        let mut effective = Effective {
            quality: self.quality,
            frame_cap: self.frame_cap,
            flags: self.flags.clone(),
            profile: None,
        };
        if let Some(profile) = place_id.and_then(|id| self.profile(id)) {
            if profile.quality != 0 {
                effective.quality = profile.quality;
            }
            if profile.frame_cap != 0 {
                effective.frame_cap = profile.frame_cap;
            }
            for (name, value) in &profile.flags {
                match value {
                    Value::Null => effective.flags.remove(name),
                    _ => effective.flags.insert(name.clone(), value.clone()),
                };
            }
            effective.profile = Some(profile.name.clone());
        }
        effective
    }

    pub fn rosemary_path(&self) -> Option<PathBuf> {
        if flavor::is_studio() {
            return self.studio_rosemary();
        }
        if let Some(path) = paths::shipped_rosemary() {
            return path.is_file().then_some(path);
        }
        if !self.rosemary.is_empty() {
            let path = PathBuf::from(&self.rosemary);
            return path.is_file().then_some(path);
        }
        let bundled = paths::bundled_rosemary();
        if bundled.is_file() {
            return Some(bundled);
        }
        std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join("rosemary"))
                .find(|candidate| candidate.is_file())
        })
    }
}

impl Config {
    /// Ginrose Studio runs any Rosemary it is pointed at, even from inside the
    /// Flatpak: the one chosen, then one copied into it, then the one it
    /// comes with, then PATH's.
    fn studio_rosemary(&self) -> Option<PathBuf> {
        if !self.rosemary.is_empty() {
            let path = PathBuf::from(&self.rosemary);
            return path.is_file().then_some(path);
        }
        [Some(paths::bundled_rosemary()), paths::shipped_rosemary()]
            .into_iter()
            .flatten()
            .find(|path| path.is_file())
            .or_else(|| {
                std::env::split_paths(&std::env::var_os("PATH")?)
                    .map(|dir| dir.join("rosemary"))
                    .find(|candidate| candidate.is_file())
            })
    }
}

fn read_from(path: &std::path::Path) -> Result<Config, String> {
    let mut config: Config = match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("{} is not valid JSON: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    config.migrate(flavor::current(), crate::gpu::list);
    Ok(config)
}

pub struct Effective {
    pub quality: u8,
    pub frame_cap: u32,
    pub flags: BTreeMap<String, Value>,
    pub profile: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_overrides_and_removes_flags() {
        let mut config = Config::default();
        config
            .flags
            .insert("FIntDebugForceMSAASamples".into(), Value::from(1));
        config
            .flags
            .insert("FIntFRMMaxGrassDistance".into(), Value::from(0));
        config.profiles.push(Profile {
            place_id: 42,
            name: "Test".into(),
            quality: 3,
            frame_cap: 0,
            flags: BTreeMap::from([
                ("FIntDebugForceMSAASamples".into(), Value::from(4)),
                ("FIntFRMMaxGrassDistance".into(), Value::Null),
            ]),
        });
        let plain = config.effective(None);
        assert_eq!(plain.quality, 0);
        assert_eq!(plain.flags.len(), 2);
        let game = config.effective(Some(42));
        assert_eq!(game.quality, 3);
        assert_eq!(game.frame_cap, 9999);
        assert_eq!(
            game.flags.get("FIntDebugForceMSAASamples"),
            Some(&Value::from(4))
        );
        assert!(!game.flags.contains_key("FIntFRMMaxGrassDistance"));
        assert_eq!(game.profile.as_deref(), Some("Test"));
    }

    #[test]
    fn the_player_defaults_and_file_stay_as_they_were() {
        let player = Config::default();
        assert_eq!(player.frame_cap, 9999);
        assert!(!player.vsync && player.gamemode && player.discord.enabled);
        assert_eq!(player.presentation, "mailbox");
        let saved = serde_json::to_value(&player).unwrap();
        assert!(saved.get("launch_args").is_none());
        assert!(saved.get("launch_wrapper").is_none());
    }

    #[test]
    fn a_file_written_wrong_by_hand_is_an_error_not_the_defaults() {
        let dir = std::env::temp_dir().join(format!("ginrose-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        assert!(read_from(&path).is_ok());
        std::fs::write(&path, r#"{"extra_env": {"ROSEMARY_STATS": "1"}}"#).unwrap();
        assert_eq!(read_from(&path).unwrap().extra_env["ROSEMARY_STATS"], "1");
        std::fs::write(&path, r#"{"extra_env": {"ROSEMARY_STATS": "1",}}"#).unwrap();
        assert!(read_from(&path).unwrap_err().contains("not valid JSON"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn gpus() -> Vec<crate::gpu::Gpu> {
        let gpu = |id: &str, driver: &str| crate::gpu::Gpu {
            id: id.into(),
            pci: String::new(),
            name: String::new(),
            driver: driver.into(),
        };
        vec![gpu("8086:4680", "i915"), gpu("10de:2d04", "nvidia")]
    }

    /// A file as Ginrose 26.0.7 wrote it, with the setup's switches on.
    const OLD: &str = r#"{"frame_cap": 240, "nvidia_only": true, "extra_env": {
        "ROSEMARY_ULOCK_SPINS": "10000", "ROSEMARY_CONFINE_POINTER": "1",
        "ROSEMARY_DECORATIONS": "client", "ROSEMARY_STATS": "1"}}"#;

    #[test]
    fn an_old_file_keeps_its_settings() {
        let mut config: Config = serde_json::from_str(OLD).unwrap();
        config.migrate(Flavor::Player, gpus);
        assert_eq!(config.frame_cap, 240);
        assert_eq!(
            config.switches(),
            [
                true, false, true, false, false, false, false, false, false, false
            ]
        );
        // A value the switch does not set stays the user's own.
        assert_eq!(config.extra_env.len(), 2);
        assert_eq!(config.extra_env["ROSEMARY_DECORATIONS"], "client");
        assert_eq!(config.extra_env["ROSEMARY_STATS"], "1");
        assert_eq!(config.gpu, "10de:2d04");
        assert!(!config.nvidia_only);
        // Done once: choosing "Automatic" afterwards stays so.
        config.gpu.clear();
        config.migrate(Flavor::Player, gpus);
        assert_eq!(config.gpu, "");
    }

    #[test]
    fn nvidia_only_waits_for_the_nvidia_gpu() {
        let mut config: Config = serde_json::from_str(OLD).unwrap();
        config.migrate(Flavor::Player, || gpus().into_iter().take(1).collect());
        assert!(config.gpu.is_empty() && config.nvidia_only);
        config.migrate(Flavor::Player, gpus);
        assert_eq!(config.gpu, "10de:2d04");
    }

    #[test]
    fn studio_keeps_its_extra_environment() {
        let mut config: Config = serde_json::from_str(OLD).unwrap();
        config.migrate(Flavor::Studio, gpus);
        assert_eq!(config.switches(), [false; SWITCHES.len()]);
        assert_eq!(config.extra_env.len(), 4);
        assert_eq!(config.gpu, "10de:2d04");
    }

    #[test]
    fn a_new_file_lets_rosemary_choose() {
        let mut config = Config::default();
        config.migrate(Flavor::Player, || panic!("no GPU lookup needed"));
        assert!(config.gpu.is_empty() && !config.nvidia_only);
        assert_eq!(config.switches(), [false; SWITCHES.len()]);
    }

    #[test]
    fn studio_defaults_suit_an_editor() {
        let studio = Config::defaults_for(Flavor::Studio);
        assert!(studio.vsync && !studio.gamemode && !studio.discord.enabled);
        assert_eq!(studio.frame_cap, 0);
        assert!(studio.presentation.is_empty());
        assert!(studio.control_edit_keys && studio.auto_update);
    }
}
