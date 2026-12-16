//! The launchers' own colors: briars and roses in two tones behind the first
//! tab, and the window's grounds, cards and accent to match. Rose for
//! Ginrose, azure for Ginrose Studio. In December Ginrose has snow on its
//! briars and on its logo.

use adw::prelude::*;

use crate::flavor;

/// The class a main window takes to wear these colors.
pub const MAIN: &str = "ginrose-main";

struct Theme {
    background: &'static [u8],
    ground: &'static str,
    card: &'static str,
    accent: &'static str,
    /// The accent as text on the ground, lighter so it reads.
    accent_text: &'static str,
}

const GINROSE: Theme = Theme {
    background: include_bytes!("../../assets/play-background.jpg"),
    ground: "#121114",
    card: "#1E1A20",
    accent: "#D9547F",
    accent_text: "#F07FA5",
};

const STUDIO: Theme = Theme {
    background: include_bytes!("../../assets/studio-background.jpg"),
    ground: "#0F1116",
    card: "#181C24",
    accent: "#2A74D8",
    accent_text: "#6FB4FF",
};

const DECEMBER_BACKGROUND: &[u8] = include_bytes!("../../assets/play-background-december.jpg");

/// Ginrose's winter look, on in December; Ginrose Studio keeps its own.
pub fn december() -> bool {
    !flavor::is_studio() && gtk::glib::DateTime::now_local().is_ok_and(|now| now.month() == 12)
}

fn background() -> &'static [u8] {
    match december() {
        true => DECEMBER_BACKGROUND,
        false => theme().background,
    }
}

/// The accent as red, green and blue from 0 to 1, for drawing.
pub fn accent_rgb() -> (f64, f64, f64) {
    let hex = theme().accent.trim_start_matches('#');
    let channel =
        |at: usize| f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or_default()) / 255.0;
    (channel(0), channel(2), channel(4))
}

fn theme() -> &'static Theme {
    match flavor::is_studio() {
        true => &STUDIO,
        false => &GINROSE,
    }
}

fn css(t: &Theme) -> String {
    let Theme {
        ground,
        card,
        accent,
        accent_text,
        ..
    } = t;
    format!(
        ".{MAIN} {{
            --window-bg-color: {ground};
            --view-bg-color: {ground};
            --headerbar-bg-color: {ground};
            --headerbar-backdrop-color: {ground};
            --headerbar-fg-color: #EDE6EA;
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

/// Once per process, before the first window.
pub fn load() {
    // The grounds above are dark whatever the desktop prefers, so the text
    // has to be light. A desktop that prefers light, or says nothing, as a
    // bare window manager does, would give dark text on them.
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css(theme()));
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// The page over the background picture, which covers it at any window size.
pub fn with_background(page: &impl IsA<gtk::Widget>) -> gtk::Widget {
    let overlay = gtk::Overlay::new();
    let bytes = gtk::glib::Bytes::from_static(background());
    if let Ok(texture) = gtk::gdk::Texture::from_bytes(&bytes) {
        let picture = gtk::Picture::for_paintable(&texture);
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.set_can_shrink(true);
        picture.set_can_target(false);
        overlay.set_child(Some(&picture));
    }
    overlay.add_overlay(page);
    overlay.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_flavor_has_a_background_gtk_can_read() {
        for background in [GINROSE.background, STUDIO.background, DECEMBER_BACKGROUND] {
            assert!(background.starts_with(&[0xFF, 0xD8, 0xFF]));
        }
    }
}
