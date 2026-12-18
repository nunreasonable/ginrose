//! The launchers' own colors: briars and roses behind the first tab, and the
//! window's cards and accent to match, on a black ground when the desktop
//! prefers dark and a white one when it prefers light. Rose for Ginrose,
//! azure for Ginrose Studio, purple bending to wine for Ginrose Arthemis. In
//! December Ginrose and Ginrose Arthemis have snow on their briars.

use adw::prelude::*;

use crate::flavor::{self, Flavor};

/// The class a main window takes to wear these colors.
pub const MAIN: &str = "ginrose-main";

/// What changes between the dark look and the light one.
struct Scheme {
    background: &'static [u8],
    /// The December background; `None` keeps `background` all year.
    december: Option<&'static [u8]>,
    card: &'static str,
    /// The accent as text on the ground, so it reads on black or on white.
    accent_text: &'static str,
}

struct Theme {
    accent: &'static str,
    dark: Scheme,
    light: Scheme,
}

const GINROSE: Theme = Theme {
    accent: "#D9547F",
    dark: Scheme {
        background: include_bytes!("../../assets/play-background-dark.jpg"),
        december: Some(include_bytes!(
            "../../assets/play-background-december-dark.jpg"
        )),
        card: "#1E1A20",
        accent_text: "#F07FA5",
    },
    light: Scheme {
        background: include_bytes!("../../assets/play-background-light.jpg"),
        december: Some(include_bytes!(
            "../../assets/play-background-december-light.jpg"
        )),
        card: "#FAF3F6",
        accent_text: "#B3305C",
    },
};

const STUDIO: Theme = Theme {
    accent: "#2A74D8",
    dark: Scheme {
        background: include_bytes!("../../assets/studio-background-dark.jpg"),
        december: None,
        card: "#181C24",
        accent_text: "#6FB4FF",
    },
    light: Scheme {
        background: include_bytes!("../../assets/studio-background-light.jpg"),
        december: None,
        card: "#F1F5FB",
        accent_text: "#1D5DB5",
    },
};

const ARTHEMIS: Theme = Theme {
    accent: "#8A3CC4",
    dark: Scheme {
        background: include_bytes!("../../assets/arthemis-background-dark.jpg"),
        december: Some(include_bytes!(
            "../../assets/arthemis-background-december-dark.jpg"
        )),
        card: "#1A1420",
        accent_text: "#C38BF0",
    },
    light: Scheme {
        background: include_bytes!("../../assets/arthemis-background-light.jpg"),
        december: Some(include_bytes!(
            "../../assets/arthemis-background-december-light.jpg"
        )),
        card: "#F5F0FA",
        accent_text: "#7428AE",
    },
};

/// Ginrose's winter look, on in December; Ginrose Studio keeps its own.
pub fn december() -> bool {
    !flavor::is_studio() && gtk::glib::DateTime::now_local().is_ok_and(|now| now.month() == 12)
}

fn theme() -> &'static Theme {
    match flavor::current() {
        Flavor::Player => &GINROSE,
        Flavor::Studio => &STUDIO,
        Flavor::Arthemis => &ARTHEMIS,
    }
}

fn dark() -> bool {
    adw::StyleManager::default().is_dark()
}

fn scheme(theme: &Theme, dark: bool) -> &Scheme {
    match dark {
        true => &theme.dark,
        false => &theme.light,
    }
}

fn background(dark: bool) -> &'static [u8] {
    let scheme = scheme(theme(), dark);
    match scheme.december {
        Some(winter) if december() => winter,
        _ => scheme.background,
    }
}

/// The accent as red, green and blue from 0 to 1, for drawing.
pub fn accent_rgb() -> (f64, f64, f64) {
    let hex = theme().accent.trim_start_matches('#');
    let channel =
        |at: usize| f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or_default()) / 255.0;
    (channel(0), channel(2), channel(4))
}

fn css(theme: &Theme, dark: bool) -> String {
    let accent = theme.accent;
    let Scheme {
        card, accent_text, ..
    } = scheme(theme, dark);
    let ground = match dark {
        true => "#000000",
        false => "#FFFFFF",
    };
    format!(
        ".{MAIN} {{
            --window-bg-color: {ground};
            --view-bg-color: {ground};
            --headerbar-bg-color: {ground};
            --headerbar-backdrop-color: {ground};
            --headerbar-shade-color: transparent;
            --card-bg-color: {card};
            --popover-bg-color: {card};
            --dialog-bg-color: {card};
            --accent-bg-color: {accent};
            --accent-fg-color: #FFFFFF;
            --accent-color: {accent_text};
        }}
        .{MAIN} viewswitcher button:hover {{ background-color: alpha({accent}, 0.12); }}
        .{MAIN} viewswitcher button:checked {{ background-color: alpha({accent}, 0.24); }}"
    )
}

/// Once per process, before the first window. The colors follow the
/// desktop's light or dark preference, also when it changes.
pub fn load() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css(theme(), dark()));
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    adw::StyleManager::default().connect_dark_notify(move |manager| {
        provider.load_from_string(&css(theme(), manager.is_dark()));
    });
}

fn show_background(picture: &gtk::Picture, dark: bool) {
    let bytes = gtk::glib::Bytes::from_static(background(dark));
    if let Ok(texture) = gtk::gdk::Texture::from_bytes(&bytes) {
        picture.set_paintable(Some(&texture));
    }
}

/// The page over the background picture, which covers it at any window size.
pub fn with_background(page: &impl IsA<gtk::Widget>) -> gtk::Widget {
    let overlay = gtk::Overlay::new();
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_can_shrink(true);
    picture.set_can_target(false);
    show_background(&picture, dark());
    let weak = picture.downgrade();
    adw::StyleManager::default().connect_dark_notify(move |manager| {
        if let Some(picture) = weak.upgrade() {
            show_background(&picture, manager.is_dark());
        }
    });
    overlay.set_child(Some(&picture));
    overlay.add_overlay(page);
    overlay.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_flavor_has_backgrounds_gtk_can_read() {
        for theme in [&GINROSE, &STUDIO, &ARTHEMIS] {
            for scheme in [&theme.dark, &theme.light] {
                for background in [Some(scheme.background), scheme.december]
                    .into_iter()
                    .flatten()
                {
                    assert!(background.starts_with(&[0xFF, 0xD8, 0xFF]));
                }
            }
        }
    }

    #[test]
    fn the_ground_is_black_in_dark_and_white_in_light() {
        assert!(css(&ARTHEMIS, true).contains("--window-bg-color: #000000;"));
        assert!(css(&ARTHEMIS, false).contains("--window-bg-color: #FFFFFF;"));
        assert!(css(&ARTHEMIS, false).contains("--accent-color: #7428AE;"));
    }
}
