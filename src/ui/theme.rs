//! What the launcher wears: the theme's colors on every window, its plant or
//! picture behind the first page, and the user's own CSS on top. All of it
//! changes while the window is open, and follows the desktop's light or dark
//! preference. The themes themselves are in [`crate::themes`].

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Mutex;
use std::time::Duration;

use adw::prelude::*;
use gtk::cairo::{self, Context};
use gtk::{gdk, gio, glib};

use super::plants::{self, Palette};
use crate::config::Config;
use crate::flavor;
use crate::themes::{self, Color, Plant, Side, Theme};

/// The class a main window takes to wear these colors.
pub const MAIN: &str = "ginrose-main";

/// How long a size must stay before the picture is drawn for it again.
const SETTLE: Duration = Duration::from_millis(120);
const APPEAR_MS: u32 = 240;
/// No screen has more pixels than this on a side.
const MOST_PIXELS: f64 = 8192.0;

/// Read from the settings the first time. The performance panel asks for it
/// without a window.
static WORN: Mutex<Option<Theme>> = Mutex::new(None);

type Listener = Box<dyn Fn() -> bool>;

thread_local! {
    static COLORS: gtk::CssProvider = gtk::CssProvider::new();
    static OWN_CSS: gtk::CssProvider = gtk::CssProvider::new();
    static LISTENERS: RefCell<Vec<Listener>> = const { RefCell::new(Vec::new()) };
}

/// Ginrose's winter look, on in December; Ginrose Studio keeps its own.
pub fn december() -> bool {
    !flavor::is_studio() && glib::DateTime::now_local().is_ok_and(|now| now.month() == 12)
}

pub fn worn() -> Theme {
    let mut worn = WORN.lock().unwrap_or_else(|e| e.into_inner());
    worn.get_or_insert_with(|| themes::chosen(&Config::load()))
        .clone()
}

pub fn is_dark() -> bool {
    adw::StyleManager::default().is_dark()
}

/// Change into `theme`, in every window at once.
pub fn wear(theme: &Theme) {
    *WORN.lock().unwrap_or_else(|e| e.into_inner()) = Some(theme.clone());
    refresh();
}

fn refresh() {
    COLORS.with(|colors| colors.load_from_string(&css(worn().side(is_dark()))));
    // Out of the list while they run: one may add another.
    let mut listeners = LISTENERS.take();
    listeners.retain(|listener| listener());
    LISTENERS.with_borrow_mut(|added| {
        listeners.append(added);
        *added = listeners;
    });
}

/// Call `changed` each time the theme or its side changes, while `widget`
/// is there.
pub fn on_change<W: IsA<gtk::Widget>>(widget: &W, changed: impl Fn(&W) + 'static) {
    let widget = widget.downgrade();
    let listener: Listener = Box::new(move || match widget.upgrade() {
        Some(widget) => {
            changed(&widget);
            true
        }
        None => false,
    });
    LISTENERS.with_borrow_mut(|listeners| listeners.push(listener));
}

/// What GTK could not read in the user's CSS: the line, from 1, and why.
pub type Mistake = (u32, String);

/// Put the user's CSS on top of the theme, or nothing. GTK leaves out what it
/// cannot read and applies the rest.
pub fn set_own_css(css: &str) -> Vec<Mistake> {
    let mistakes = Rc::new(RefCell::new(Vec::new()));
    OWN_CSS.with(|provider| {
        let found = mistakes.clone();
        let watch = provider.connect_parsing_error(move |_, section, error| {
            let line = section.start_location().lines() as u32 + 1;
            found.borrow_mut().push((line, explain(error.message())));
        });
        provider.load_from_string(css);
        provider.disconnect(watch);
    });
    mistakes.take()
}

/// GTK's words, with what to write instead where a web page's CSS differs.
fn explain(message: &str) -> String {
    let message = message.trim_end_matches('.');
    let instead = [
        ("width", "min-width"),
        ("height", "min-height"),
        ("colour", "color"),
    ];
    match instead
        .iter()
        .find(|(wrong, _)| message.ends_with(&format!("named \"{wrong}\"")))
    {
        Some((_, right)) => format!("{message}. Use {right}."),
        None => format!("{message}."),
    }
}

pub fn read_own_css() -> Option<String> {
    let bytes = std::fs::read(themes::css_file()).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The accent as red, green and blue from 0 to 1, for drawing on black.
pub fn accent_rgb() -> (f64, f64, f64) {
    let [red, green, blue] = worn()
        .dark
        .accent
        .0
        .map(|channel| f64::from(channel) / 255.0);
    (red, green, blue)
}

pub fn rgba(color: Color) -> gdk::RGBA {
    let [red, green, blue] = color.0.map(|channel| f32::from(channel) / 255.0);
    gdk::RGBA::new(red, green, blue, 1.0)
}

/// What the bar at the left is drawn with.
pub struct RailColors {
    pub plant: Plant,
    pub palette: Palette,
    pub stem: gdk::RGBA,
    pub bright: gdk::RGBA,
}

pub fn rail_colors() -> RailColors {
    let theme = worn();
    let side = theme.side(is_dark());
    RailColors {
        plant: theme.plant,
        palette: Palette::new(side),
        stem: rgba(side.stem),
        bright: rgba(side.accent_text()),
    }
}

fn css(side: &Side) -> String {
    let Side {
        accent,
        ground,
        card,
        stem,
        ..
    } = side;
    let (ink, accent_text, on_accent) = (side.ink(), side.accent_text(), side.on_accent());
    format!(
        ".{MAIN} {{
            --accent: {accent};
            --ground: {ground};
            --card: {card};
            --stem: {stem};
            --window-fg-color: {ink};
            --view-fg-color: {ink};
            --headerbar-fg-color: {ink};
            --card-fg-color: {ink};
            --popover-fg-color: {ink};
            --dialog-fg-color: {ink};
            --window-bg-color: {ground};
            --view-bg-color: {ground};
            --headerbar-bg-color: {ground};
            --headerbar-backdrop-color: {ground};
            --headerbar-shade-color: transparent;
            --card-bg-color: {card};
            --popover-bg-color: {card};
            --dialog-bg-color: {card};
            --accent-bg-color: {accent};
            --accent-fg-color: {on_accent};
            --accent-color: {accent_text};
        }}
        .{MAIN} viewswitcher button:hover {{ background-color: alpha({accent}, 0.12); }}
        .{MAIN} viewswitcher button:checked {{ background-color: alpha({accent}, 0.24); }}
        .{MAIN} .boxed-list row.activatable:hover,
        .{MAIN} .boxed-list row.activatable.has-open-popup {{
            background-color: alpha({accent}, 0.07);
        }}
        .{MAIN} .boxed-list row.activatable:active {{ background-color: alpha({accent}, 0.16); }}
        .ginrose-rail button {{ padding: 0; font-weight: normal; }}
        .ginrose-rail button:hover {{ background-color: alpha({accent}, 0.10); }}
        .ginrose-rail button:active {{ background-color: alpha({accent}, 0.20); }}
        .ginrose-rail button.group {{
            min-height: 30px;
            padding: 0 8px;
            color: alpha(var(--window-fg-color), 0.65);
        }}
        .ginrose-rail button.group.current {{ color: var(--window-fg-color); }}
        .ginrose-tag {{
            color: {accent_text};
            border: 1px solid {accent_text};
            border-radius: 20px;
            padding: 1px 9px;
            font-size: 0.85em;
        }}
        .ginrose-screen {{
            background: alpha(currentColor, 0.08);
            border-radius: 7px;
            padding: 5px;
        }}
        .ginrose-screen button {{
            min-width: 26px;
            min-height: 20px;
            padding: 0;
            border-radius: 3px;
        }}
        .ginrose-screen button:checked {{ background: {accent}; }}
        .ginrose-themes, .ginrose-themes > row {{ background: none; border-radius: 15px; padding: 0; }}
        .ginrose-themes flowboxchild {{ padding: 0; border-radius: 15px; }}
        .ginrose-themes flowboxchild:focus-visible {{
            outline: 2px solid alpha({accent_text}, 0.6);
            outline-offset: 2px;
        }}
        .ginrose-themes button {{ padding: 0; font-weight: normal; }}
        .ginrose-themes button, .ginrose-themes button:hover,
        .ginrose-themes button:active, .ginrose-themes button:checked {{ background: none; }}
        .ginrose-themes .shot {{
            border: 2px solid transparent;
            border-radius: 15px;
            padding: 3px;
        }}
        .ginrose-themes button:hover .shot {{ border-color: {stem}; }}
        .ginrose-themes button:checked .shot {{ border-color: {accent_text}; }}
        .ginrose-themes .shot > * {{ border-radius: 11px; }}
        .ginrose-themes .new {{
            border: 2px dashed {stem};
            border-radius: 12px;
            margin: 3px;
            color: {accent_text};
        }}
        .ginrose-themes button:hover .new {{ border-color: {accent_text}; }}
        .ginrose-css textview, .ginrose-css textview text {{ background: none; }}
        .{MAIN} row .subtitle link {{ color: inherit; }}"
    )
}

/// Once per process, before the first window.
pub fn load() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let first = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
    COLORS.with(|colors| gtk::style_context_add_provider_for_display(&display, colors, first));
    OWN_CSS.with(|own| gtk::style_context_add_provider_for_display(&display, own, first + 1));
    refresh();
    if !flavor::is_studio() && Config::load().custom_css {
        set_own_css(&read_own_css().unwrap_or_default());
    }
    adw::StyleManager::default().connect_dark_notify(|_| refresh());
}

/// What a [`scene`] shows.
#[derive(Clone, PartialEq)]
pub struct Scene {
    pub theme: Theme,
    pub dark: bool,
    /// The theme's card, not what is behind Play.
    pub card: bool,
}

impl Scene {
    /// Drawn for exactly `width` by `height` pixels, and never stretched: thin
    /// lines and pictures alike lose their edges when GTK scales them.
    fn paint(&self, width: i32, height: i32) -> Option<gdk::Texture> {
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
        let side = self.theme.side(self.dark);
        {
            let cr = Context::new(&surface).ok()?;
            cr.set_source_color(&rgba(side.ground));
            cr.paint().ok()?;
            let size = (f64::from(width), f64::from(height));
            let picture = self.theme.picture_file();
            if picture.is_none_or(|path| draw_picture(&cr, &path, side, size).is_none()) {
                let art = match self.card {
                    true => plants::card(self.theme.plant),
                    false => plants::wall(self.theme.plant, december()),
                };
                cover(&cr, plants::size(art), size);
                plants::draw(&cr, art, &Palette::new(side)).ok()?;
            }
        }
        let stride = surface.stride() as usize;
        let pixels = glib::Bytes::from(&*surface.data().ok()?);
        // Cairo's pixels are words, so their bytes go by the machine's order.
        let format = match cfg!(target_endian = "little") {
            true => gdk::MemoryFormat::B8g8r8a8Premultiplied,
            false => gdk::MemoryFormat::A8r8g8b8Premultiplied,
        };
        Some(gdk::MemoryTexture::new(width, height, format, &pixels, stride).upcast())
    }
}

/// Scale and center what is `from` in size to fill `to`.
fn cover(cr: &Context, from: (f64, f64), to: (f64, f64)) {
    let scale = (to.0 / from.0).max(to.1 / from.1);
    cr.translate((to.0 - from.0 * scale) / 2.0, (to.1 - from.1 * scale) / 2.0);
    cr.scale(scale, scale);
}

/// The user's picture, with the ground over its middle so the text there
/// reads. None when the file is not a picture.
fn draw_picture(cr: &Context, path: &std::path::Path, side: &Side, size: (f64, f64)) -> Option<()> {
    let texture = gdk::Texture::from_filename(path).ok()?;
    let (width, height) = (texture.width(), texture.height());
    let mut pixels = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
    let stride = pixels.stride() as usize;
    texture.download(&mut pixels.data().ok()?, stride);
    cr.save().ok()?;
    cover(cr, (f64::from(width), f64::from(height)), size);
    cr.set_source_surface(&pixels, 0.0, 0.0).ok()?;
    cr.source().set_filter(cairo::Filter::Good);
    cr.paint().ok()?;
    cr.restore().ok()?;
    let (x, y) = (size.0 / 2.0, size.1 / 2.0);
    let veil = cairo::RadialGradient::new(x, y, 0.0, x, y, x.max(y));
    let [red, green, blue] = side.ground.0.map(|channel| f64::from(channel) / 255.0);
    veil.add_color_stop_rgba(0.0, red, green, blue, 0.72);
    veil.add_color_stop_rgba(0.45, red, green, blue, 0.5);
    veil.add_color_stop_rgba(1.0, red, green, blue, 0.0);
    cr.set_source(&veil).ok()?;
    cr.paint().ok()
}

/// Something drawn that fills the space it gets, at least `height` tall. It
/// is drawn on a thread, again when its size or what `show` gives changes.
pub fn scene(height: i32, show: impl Fn() -> Scene + 'static) -> gtk::Overlay {
    let space = gtk::DrawingArea::new();
    space.set_content_height(height);
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_can_target(false);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&space));
    overlay.add_overlay(&picture);

    let draw = {
        let (picture, drawn) = (picture.downgrade(), RefCell::new(None));
        // A slow drawing may end after a later one.
        let latest = Rc::new(Cell::new(0u32));
        move |space: &gtk::DrawingArea| {
            let scale = space
                .native()
                .and_then(|native| native.surface())
                .map_or(1.0, |surface| surface.scale());
            let pixels = |side: i32| (f64::from(side) * scale).round().min(MOST_PIXELS) as i32;
            let (width, height) = (pixels(space.width()), pixels(space.height()));
            let wanted = Some((show(), width, height));
            if width < 1 || height < 1 || *drawn.borrow() == wanted {
                return;
            }
            drawn.replace(wanted.clone());
            latest.set(latest.get() + 1);
            let (this, latest, picture) = (latest.get(), latest.clone(), picture.clone());
            glib::spawn_future_local(async move {
                let paint = move || wanted.and_then(|(scene, w, h)| scene.paint(w, h));
                let painted = gio::spawn_blocking(paint).await;
                if let (Ok(Some(texture)), Some(picture)) = (painted, picture.upgrade())
                    && latest.get() == this
                {
                    appear(&picture);
                    picture.set_paintable(Some(&texture));
                }
            });
        }
    };
    let draw = Rc::new(draw);
    {
        let draw = draw.clone();
        on_change(&space, move |space| draw(space));
    }
    {
        let draw = draw.clone();
        space.connect_scale_factor_notify(move |space| draw(space));
    }
    let waiting = Rc::new(Cell::new(0u32));
    space.connect_resize(move |space, _, _| {
        waiting.set(waiting.get() + 1);
        let (this, waiting, draw) = (waiting.get(), waiting.clone(), draw.clone());
        let space = space.downgrade();
        // Nothing to keep on screen until the first one: draw it at once.
        let wait = if this == 1 { Duration::ZERO } else { SETTLE };
        glib::timeout_add_local_once(wait, move || {
            if let Some(space) = space.upgrade()
                && waiting.get() == this
            {
                draw(&space);
            }
        });
    });
    overlay
}

/// Fade in a picture that shows nothing yet.
fn appear(picture: &gtk::Picture) {
    if picture.paintable().is_none() {
        let target = adw::PropertyAnimationTarget::new(picture, "opacity");
        adw::TimedAnimation::new(picture, 0.0, 1.0, APPEAR_MS, target).play();
    }
}

/// The page over the plant or the picture of the theme.
pub fn with_background(page: &impl IsA<gtk::Widget>) -> gtk::Widget {
    let overlay = scene(0, || Scene {
        theme: worn(),
        dark: is_dark(),
        card: false,
    });
    overlay.add_overlay(page);
    overlay.upcast()
}

/// Who makes Ginrose, for the end of each page. `on_background` is for one
/// over [`with_background`], which has white snow in December.
pub fn footer(on_background: bool) -> adw::Clamp {
    let picture = gtk::Picture::new();
    picture.set_opacity(0.8);
    // Its least size: in a page that scrolls it would shrink to nothing.
    picture.set_size_request(148, 36);
    picture.set_can_target(false);
    picture.set_alternative_text(Some("Powered by Ginrose devs"));
    let show = move |picture: &gtk::Picture| {
        let theme = worn();
        let on_snow = on_background
            && december()
            && theme.plant == Plant::Rose
            && theme.picture_file().is_none();
        let logo: &'static [u8] = match theme.side(is_dark()).is_dark() && !on_snow {
            true => include_bytes!("../../assets/ginrose-devs-dark.png"),
            false => include_bytes!("../../assets/ginrose-devs-light.png"),
        };
        if let Ok(texture) = gdk::Texture::from_bytes(&glib::Bytes::from_static(logo)) {
            picture.set_paintable(Some(&texture));
        }
    };
    show(&picture);
    on_change(&picture, show);
    // The picture is larger, for screens that draw at twice the size.
    adw::Clamp::builder()
        .maximum_size(148)
        .tightening_threshold(148)
        .child(&picture)
        .valign(gtk::Align::End)
        .vexpand(true)
        .margin_top(44)
        .margin_bottom(22)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_theme_keeps_black_in_dark_and_white_in_light() {
        let rose = Plant::Rose.theme();
        assert!(css(&rose.dark).contains("--window-bg-color: #000000;"));
        assert!(css(&rose.light).contains("--window-bg-color: #FFFFFF;"));
        assert!(css(&rose.light).contains("--accent-color: #B3305C;"));
    }

    #[test]
    fn a_scene_is_drawn_at_the_size_asked_for() {
        for card in [true, false] {
            let scene = Scene {
                theme: Plant::Lemon.theme(),
                dark: true,
                card,
            };
            let texture = scene.paint(321, 123).unwrap();
            assert_eq!((texture.width(), texture.height()), (321, 123));
        }
    }

    #[test]
    fn a_mistake_says_what_to_write_instead() {
        assert_eq!(
            explain("No property named \"width\""),
            "No property named \"width\". Use min-width."
        );
        assert_eq!(explain("Expected a color."), "Expected a color.");
    }
}
