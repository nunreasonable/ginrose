//! The launcher's themes: a plant and four colors, each with a dark side and
//! a light one. Five come with Ginrose; the user's own are JSON files in
//! `themes/`, beside the settings. What a theme does to the window is in
//! `ui::theme`, and the drawing of the plants in `ui::plants`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::flavor::{self, Flavor};
use crate::paths;

/// Less contrast than this, and text is hard to read.
const READABLE: f64 = 4.6;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color(pub [u8; 3]);

impl Color {
    pub const BLACK: Color = Color([0; 3]);
    pub const WHITE: Color = Color([255; 3]);

    const fn new(hex: u32) -> Color {
        let [_, red, green, blue] = hex.to_be_bytes();
        Color([red, green, blue])
    }

    /// This color with `part` of `other` in it, from 0 to 1.
    fn mixed(self, other: Color, part: f64) -> Color {
        let mix = |i: usize| {
            let (from, to) = (f64::from(self.0[i]), f64::from(other.0[i]));
            (from + (to - from) * part).round() as u8
        };
        Color([mix(0), mix(1), mix(2)])
    }

    /// As WCAG counts it.
    fn luminance(self) -> f64 {
        let linear = |channel: u8| {
            let value = f64::from(channel) / 255.0;
            match value <= 0.04045 {
                true => value / 12.92,
                false => ((value + 0.055) / 1.055).powf(2.4),
            }
        };
        let [red, green, blue] = self.0.map(linear);
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    }

    fn contrast(self, other: Color) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

impl std::fmt::Display for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let [red, green, blue] = self.0;
        write!(f, "#{red:02X}{green:02X}{blue:02X}")
    }
}

impl std::str::FromStr for Color {
    type Err = String;

    fn from_str(text: &str) -> Result<Color, String> {
        text.strip_prefix('#')
            .filter(|hex| hex.len() == 6)
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(Color::new)
            .ok_or_else(|| format!("“{text}” is not a color such as #D9547F"))
    }
}

impl TryFrom<String> for Color {
    type Error = String;

    fn try_from(text: String) -> Result<Color, String> {
        text.parse()
    }
}

impl From<Color> for String {
    fn from(color: Color) -> String {
        color.to_string()
    }
}

/// The colors the user picks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Accent,
    Ground,
    Card,
    Stem,
}

/// A theme's colors on a dark desktop, or on a light one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Side {
    /// The Play button, the switches and the flowers.
    pub accent: Color,
    /// Behind everything.
    pub ground: Color,
    /// Behind the settings.
    pub card: Color,
    /// The bar's stem before it grows, and the branches.
    pub stem: Color,
    /// The accent as text. Worked out from the others when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<Color>,
    /// The roses' lines behind Play, softer than the accent. Worked out too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    petals: Option<Color>,
}

impl Side {
    const fn new(accent: u32, ground: u32, card: u32, stem: u32) -> Side {
        Side {
            accent: Color::new(accent),
            ground: Color::new(ground),
            card: Color::new(card),
            stem: Color::new(stem),
            text: None,
            petals: None,
        }
    }

    const fn with(mut self, text: u32, petals: u32) -> Side {
        self.text = Some(Color::new(text));
        self.petals = Some(Color::new(petals));
        self
    }

    /// Change one of the four, and work the others out again.
    pub fn set(&mut self, part: Part, color: Color) {
        *match part {
            Part::Accent => &mut self.accent,
            Part::Ground => &mut self.ground,
            Part::Card => &mut self.card,
            Part::Stem => &mut self.stem,
        } = color;
        if part != Part::Stem {
            self.text = None;
            self.petals = None;
        }
    }

    pub fn get(&self, part: Part) -> Color {
        match part {
            Part::Accent => self.accent,
            Part::Ground => self.ground,
            Part::Card => self.card,
            Part::Stem => self.stem,
        }
    }

    pub fn petals(&self) -> Color {
        self.petals
            .unwrap_or_else(|| self.accent.mixed(self.ground, 0.45))
    }

    /// Black or white, whichever reads best on the ground.
    fn far(&self) -> Color {
        let white = Color::WHITE.contrast(self.ground);
        match white > Color::BLACK.contrast(self.ground) {
            true => Color::WHITE,
            false => Color::BLACK,
        }
    }

    pub fn is_dark(&self) -> bool {
        self.far() == Color::WHITE
    }

    /// The text on the ground and on the cards.
    pub fn ink(&self) -> Color {
        self.far().mixed(self.accent, 0.09)
    }

    /// The accent as text, moved away from the ground until it reads.
    pub fn accent_text(&self) -> Color {
        self.text.unwrap_or_else(|| {
            let reads = |color: Color| {
                color.contrast(self.ground) >= READABLE && color.contrast(self.card) >= READABLE
            };
            (0..=10)
                .map(|step| self.accent.mixed(self.far(), f64::from(step) / 10.0))
                .find(|color| reads(*color))
                .unwrap_or(self.far())
        })
    }

    /// The text on the accent.
    pub fn on_accent(&self) -> Color {
        match Color::WHITE.contrast(self.accent) >= 3.4 {
            true => Color::WHITE,
            false => Color::BLACK.mixed(self.accent, 0.16),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Plant {
    Rose,
    Juniper,
    Lemon,
    Hibiscus,
    Sloe,
}

impl Plant {
    pub const ALL: [Plant; 5] = [
        Plant::Rose,
        Plant::Juniper,
        Plant::Lemon,
        Plant::Hibiscus,
        Plant::Sloe,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Plant::Rose => "Rose",
            Plant::Juniper => "Juniper",
            Plant::Lemon => "Lemon",
            Plant::Hibiscus => "Hibiscus",
            Plant::Sloe => "Sloe",
        }
    }

    /// What its theme looks like.
    pub fn about(self) -> &'static str {
        match self {
            Plant::Rose => "The one Ginrose comes with",
            Plant::Juniper => "Needles and blue berries",
            Plant::Lemon => "A tree in fruit",
            Plant::Hibiscus => "Wide flowers, tea red",
            Plant::Sloe => "White blossom on bare thorns",
        }
    }

    /// The theme with its name that comes with Ginrose. Rose is the color of
    /// each flavor: pink, azure for Ginrose Studio, purple for Arthemis.
    pub fn theme(self) -> Theme {
        let (dark, light) = match (self, flavor::current()) {
            (Plant::Rose, Flavor::Player) => (
                Side::new(0xD9547F, 0x000000, 0x1E1A20, 0x74384E).with(0xF07FA5, 0x77344E),
                Side::new(0xD9547F, 0xFFFFFF, 0xFAF3F6, 0xD3A0B2).with(0xB3305C, 0xC896AA),
            ),
            (Plant::Rose, Flavor::Studio) => (
                Side::new(0x2A74D8, 0x000000, 0x181C24, 0x2F5B8F).with(0x6FB4FF, 0x335B86),
                Side::new(0x2A74D8, 0xFFFFFF, 0xF1F5FB, 0xA0BFE3).with(0x1D5DB5, 0x84A0C0),
            ),
            (Plant::Rose, Flavor::Arthemis) => (
                Side::new(0x8A3CC4, 0x000000, 0x1A1420, 0x5B3780).with(0xC38BF0, 0x76326D),
                Side::new(0x8A3CC4, 0xFFFFFF, 0xF5F0FA, 0xC4A5DE).with(0x7428AE, 0xC694C0),
            ),
            (Plant::Juniper, _) => (
                Side::new(0x86A0F2, 0x0B2A24, 0x143B33, 0x4C937C),
                Side::new(0x3A57BD, 0xDCEDE5, 0xF1F9F5, 0x74AD97),
            ),
            (Plant::Lemon, _) => (
                Side::new(0xF6CF1E, 0x1F2B0B, 0x2E3D14, 0x759A3B),
                Side::new(0xF6CF1E, 0xE6F0BE, 0xF6FADF, 0x86A63F),
            ),
            (Plant::Hibiscus, _) => (
                Side::new(0xFFA582, 0x4B0B24, 0x651634, 0xA93E5B),
                Side::new(0xC5213F, 0xFFD9CF, 0xFFEFEA, 0xE3988C),
            ),
            (Plant::Sloe, _) => (
                Side::new(0xE6E8F3, 0x252B3F, 0x323950, 0x6F799D),
                Side::new(0x363D68, 0xDADFEA, 0xF0F2F8, 0x97A1BE),
            ),
        };
        Theme {
            id: self.name().to_lowercase(),
            name: self.name().into(),
            plant: self,
            picture: None,
            dark,
            light,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    /// The plant's name for one that comes with Ginrose, the name of its file
    /// for one of the user's.
    #[serde(skip)]
    pub id: String,
    pub name: String,
    pub plant: Plant,
    /// A file beside the theme's, shown behind Play in place of the plant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    pub dark: Side,
    pub light: Side,
}

/// Where the user's themes are.
pub fn dir() -> PathBuf {
    paths::config_dir().join("themes")
}

/// The user's own CSS, which goes on top of the theme.
pub fn css_file() -> PathBuf {
    paths::config_dir().join("custom.css")
}

fn read(id: &str) -> Result<Theme, String> {
    let bytes = std::fs::read(dir().join(id)).map_err(|e| e.to_string())?;
    let theme: Theme = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok(Theme {
        id: id.into(),
        ..theme
    })
}

/// The user's themes by their files' names, and what is wrong with the files
/// that are not themes.
pub fn own() -> (Vec<Theme>, Vec<String>) {
    let mut ids: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".json"))
        .collect();
    ids.sort();
    let (mut themes, mut wrong) = (Vec::new(), Vec::new());
    for id in ids {
        match read(&id) {
            Ok(theme) => themes.push(theme),
            Err(e) => wrong.push(format!("{id}: {e}")),
        }
    }
    (themes, wrong)
}

/// The theme called `id`, which may also be one of the user's without the
/// end of its file's name.
pub fn find(id: &str) -> Option<Theme> {
    let id = id.to_lowercase();
    Plant::ALL
        .into_iter()
        .map(Plant::theme)
        .chain(own().0)
        .find(|theme| {
            let own = theme.id.to_lowercase();
            own == id || own.strip_suffix(".json") == Some(&id)
        })
}

/// The one to wear. Ginrose Studio has only its own.
pub fn chosen(config: &Config) -> Theme {
    match flavor::is_studio() {
        true => Plant::Rose.theme(),
        false => find(&config.theme).unwrap_or_else(|| Plant::Rose.theme()),
    }
}

impl Theme {
    pub fn is_own(&self) -> bool {
        self.id.ends_with(".json")
    }

    pub fn side(&self, dark: bool) -> &Side {
        if dark { &self.dark } else { &self.light }
    }

    pub fn side_mut(&mut self, dark: bool) -> &mut Side {
        if dark {
            &mut self.dark
        } else {
            &mut self.light
        }
    }

    /// Where its picture is. A theme may come from someone else: only a file
    /// beside it counts.
    pub fn picture_file(&self) -> Option<PathBuf> {
        let name = std::path::Path::new(self.picture.as_ref()?).file_name()?;
        Some(dir().join(name))
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(dir())?;
        let path = dir().join(&self.id);
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }

    /// A theme of the user's that starts as this one, saved.
    pub fn copy(&self) -> std::io::Result<Theme> {
        let name = match self.is_own() {
            true => format!("Copy of {}", self.name),
            false => format!("My {}", self.name.to_lowercase()),
        };
        let stem: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect();
        let id = std::iter::once(format!("{stem}.json"))
            .chain((2..).map(|n| format!("{stem}-{n}.json")))
            .find(|id| !dir().join(id).exists())
            .unwrap_or_default();
        let mut theme = Theme {
            id,
            name,
            picture: None,
            ..self.clone()
        };
        theme.save()?;
        if let Some(picture) = self.picture_file() {
            theme.set_picture(&picture)?;
        }
        Ok(theme)
    }

    /// Keep a copy of the picture at `path` beside the theme.
    pub fn set_picture(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        let stem = self.id.trim_end_matches(".json");
        let kind = path.extension().unwrap_or_default().to_string_lossy();
        let name = format!("{stem}-picture.{}", kind.to_lowercase());
        if path != dir().join(&name) {
            self.remove_picture();
            std::fs::create_dir_all(dir())?;
            std::fs::copy(path, dir().join(&name))?;
        }
        self.picture = Some(name);
        self.save()
    }

    /// Forget the picture, and remove the copy of it.
    pub fn remove_picture(&mut self) {
        let stem = self.id.trim_end_matches(".json");
        if let Some(path) = self.picture_file()
            && self
                .picture
                .as_ref()
                .is_some_and(|name| name.starts_with(&format!("{stem}-picture.")))
        {
            let _ = std::fs::remove_file(path);
        }
        self.picture = None;
    }

    pub fn delete(mut self) -> std::io::Result<()> {
        self.remove_picture();
        std::fs::remove_file(dir().join(&self.id))
    }
}

/// How this launcher is called in a terminal.
fn command() -> String {
    match paths::in_flatpak() {
        true => format!("flatpak run {}", crate::desktop::app_id()),
        false => flavor::current().command().into(),
    }
}

/// What to type when a theme or the CSS leaves the window unusable.
pub fn off_command() -> String {
    format!("{} theme off", command())
}

/// `ginrose theme`: the themes there are, another one, or none.
pub fn cli(name: Option<&str>) -> Result<String, String> {
    let mut config = Config::read()?;
    let now = chosen(&config);
    let save = |config: &Config| config.save().map_err(|e| e.to_string());
    match name {
        None => {
            let (own, wrong) = own();
            let themes = Plant::ALL.into_iter().map(Plant::theme).chain(own);
            let mut lines: Vec<String> = themes
                .map(|theme| {
                    let mark = if theme.id == now.id { '*' } else { ' ' };
                    format!("{mark} {}", theme.id.trim_end_matches(".json"))
                })
                .collect();
            let css = if config.custom_css { "on" } else { "off" };
            lines.push(format!("custom CSS is {css}"));
            lines.extend(wrong);
            Ok(lines.join("\n"))
        }
        Some("off") => {
            config.theme = Plant::Rose.theme().id;
            config.custom_css = false;
            save(&config)?;
            let mut text = "Theme and custom CSS are off. Your files were not changed.".to_string();
            if now.id != config.theme {
                let id = now.id.trim_end_matches(".json");
                text += &format!("\nUse the theme again with: {} theme {id}", command());
            }
            Ok(text)
        }
        Some(name) => {
            let theme = find(name).ok_or_else(|| {
                format!(
                    "there is no theme called {name}; “{} theme” lists them",
                    command()
                )
            })?;
            let text = format!("The theme is {} the next time Ginrose opens.", theme.name);
            config.theme = theme.id;
            save(&config)?;
            Ok(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_reads_as_it_is_written() {
        assert_eq!("#d9547F".parse::<Color>().unwrap().to_string(), "#D9547F");
        for wrong in ["D9547F", "#D95", "#GG0000", "red", ""] {
            assert!(wrong.parse::<Color>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn text_reads_on_every_side_of_every_theme() {
        for theme in Plant::ALL.map(Plant::theme) {
            for side in [&theme.dark, &theme.light] {
                for (text, on, least) in [
                    (side.ink(), side.ground, 7.0),
                    (side.ink(), side.card, 7.0),
                    (side.accent_text(), side.ground, 4.5),
                    (side.accent_text(), side.card, 4.5),
                    (side.on_accent(), side.accent, 3.4),
                ] {
                    assert!(text.contrast(on) >= least, "{}: {text} on {on}", theme.name);
                }
            }
        }
    }

    #[test]
    fn text_reads_on_a_ground_without_contrast() {
        let gray = Side::new(0x808080, 0x808080, 0x808080, 0x808080);
        assert!(gray.accent_text().contrast(gray.ground) >= READABLE);
        assert!(!gray.is_dark());
    }

    #[test]
    fn a_theme_file_keeps_only_what_it_needs() {
        let theme = Plant::Juniper.theme();
        let text = serde_json::to_string(&theme).unwrap();
        assert!(
            !text.contains("picture")
                && !text.contains("\"text\"")
                && !text.contains("petals")
                && !text.contains("id")
        );
        let read: Theme = serde_json::from_str(&text).unwrap();
        assert_eq!((read.plant, read.dark), (theme.plant, theme.dark));
        assert!(serde_json::from_str::<Theme>(&text.replace("#86A0F2", "blue")).is_err());
    }

    #[test]
    fn a_picture_is_only_ever_beside_the_theme() {
        let mut theme = Plant::Sloe.theme();
        theme.picture = Some("../../.ssh/picture.png".into());
        assert_eq!(theme.picture_file(), Some(dir().join("picture.png")));
        theme.picture = Some("..".into());
        assert_eq!(theme.picture_file(), None);
    }
}
