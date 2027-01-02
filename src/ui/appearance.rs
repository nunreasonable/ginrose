//! The Appearance section: the themes, the user's own and its colors, the
//! user's CSS, and the way back when one of them breaks the window.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::cairo;

use super::theme::{self, Mistake, Scene};
use super::{Shared, button_row, combo_row, group, save, switch_row};
use crate::themes::{self, Color, Part, Plant, Theme};

/// How tall a theme's card is: as wide as three are in the page.
const CARD: i32 = 128;
const EDITOR: i32 = 210;
const SETTLED: std::time::Duration = std::time::Duration::from_millis(60);
/// The space for the line numbers.
const GUTTER: i32 = 44;

const PARTS: [(Part, &str, &str); 4] = [
    (
        Part::Accent,
        "Accent",
        "The Play button, switches and flowers",
    ),
    (Part::Ground, "Ground", "Behind everything"),
    (Part::Card, "Cards", "Behind the settings"),
    (
        Part::Stem,
        "Stem",
        "The bar, before it grows, and the branches",
    ),
];

/// What the editor shows until the user writes something.
const SAMPLE: &str = "/* A rounder Play button, and calmer cards */
.play-button {
  border-radius: 14px;
  padding: 14px 64px;
}
.boxed-list {
  border-radius: 18px;
}
";

const NAMES: [(&str, &str); 6] = [
    (".play-button", "The Play button"),
    (".play-page", "The page it is on"),
    (".ginrose-rail", "The bar at the left"),
    (".boxed-list", "The boxes settings are in"),
    (".title-1", "Page titles"),
    (
        "var(--accent)",
        "A theme color; also --ground, --card and --stem",
    ),
];

/// A theme on the page. The user can change their own, so it is shared.
struct Card {
    theme: Rc<RefCell<Theme>>,
    button: gtk::ToggleButton,
    name: gtk::Label,
}

struct Look {
    config: Shared,
    toasts: adw::ToastOverlay,
    themes: gtk::FlowBox,
    cards: RefCell<Vec<Card>>,
    /// Under "Make your own".
    copied: RefCell<gtk::Label>,
    /// What is wrong with the files that are not themes.
    wrong: gtk::Label,
    place: gtk::Box,
    /// While the cards are put in, none of them is a choice of the user's.
    filling: Cell<bool>,
}

pub fn groups(config: &Shared, toasts: &adw::ToastOverlay) -> Vec<adw::PreferencesGroup> {
    vec![
        theme_group(config, toasts),
        css_group(config, toasts),
        way_back(),
    ]
}

fn small(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.add_css_class("dim-label");
    label.add_css_class("caption");
    label
}

fn theme_group(config: &Shared, toasts: &adw::ToastOverlay) -> adw::PreferencesGroup {
    let themes = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(true)
        .min_children_per_line(2)
        .max_children_per_line(3)
        .column_spacing(14)
        .row_spacing(16)
        .build();
    // A row, for the search to find it.
    let row = adw::PreferencesRow::builder()
        .title("Theme")
        .activatable(false)
        .child(&themes)
        .build();
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("ginrose-themes");
    list.append(&row);
    let wrong = small("");
    wrong.set_margin_top(12);
    let place = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let look = Rc::new(Look {
        config: config.clone(),
        toasts: toasts.clone(),
        themes,
        cards: RefCell::default(),
        copied: RefCell::default(),
        wrong,
        place,
        filling: Cell::new(false),
    });
    look.fill();
    let group = group(
        "Theme",
        "Each one has a dark and a light side, and follows your desktop.",
    );
    group.add(&list);
    group.add(&look.wrong);
    group.add(&look.place);
    // The rows are for the side on screen.
    let side = Cell::new(theme::is_dark());
    let of = Rc::downgrade(&look);
    theme::on_change(&group, move |_| {
        if let Some(look) = of.upgrade()
            && side.replace(theme::is_dark()) != theme::is_dark()
        {
            look.show_editor();
        }
    });
    // The page is what keeps it.
    group.connect_destroy(move |_| {
        let _ = &look;
    });
    group
}

impl Look {
    /// Put in a card for each theme, and the rows of the worn one.
    fn fill(self: &Rc<Self>) {
        self.filling.set(true);
        self.themes.remove_all();
        self.cards.take();
        let (own, wrong) = themes::own();
        for theme in Plant::ALL.into_iter().map(Plant::theme).chain(own) {
            self.add_card(theme);
        }
        self.add_new();
        self.wrong.set_text(&match wrong.is_empty() {
            true => String::new(),
            false => format!(
                "Ginrose cannot read these theme files:\n{}",
                wrong.join("\n")
            ),
        });
        self.wrong.set_visible(!wrong.is_empty());
        self.filling.set(false);
        self.show_editor();
    }

    fn insert(&self, button: &gtk::Button) {
        let child = gtk::FlowBoxChild::new();
        child.set_child(Some(button));
        // The arrows move between what is in a flow box, not inside it.
        button.set_focusable(false);
        let button = button.clone();
        child.connect_activate(move |_| button.emit_clicked());
        self.themes.append(&child);
    }

    fn add_card(self: &Rc<Self>, theme: Theme) {
        let about = match theme.is_own() {
            true => "Yours",
            false => theme.plant.about(),
        };
        let name = gtk::Label::new(Some(&theme.name));
        let worn = theme::worn().id == theme.id;
        let theme = Rc::new(RefCell::new(theme));
        let shot = {
            let theme = theme.clone();
            theme::scene(CARD, move || Scene {
                theme: theme.borrow().clone(),
                dark: theme::is_dark(),
                card: true,
            })
        };
        shot.set_overflow(gtk::Overflow::Hidden);
        let button = gtk::ToggleButton::new();
        button.set_child(Some(&card(&shot, &name, &small(about))));
        button.add_css_class("flat");
        button.set_tooltip_text(Some(&theme.borrow().name));
        button.set_active(worn);
        {
            let cards = self.cards.borrow();
            button.set_group(cards.first().map(|card| &card.button));
        }
        {
            let (look, theme) = (Rc::downgrade(self), theme.clone());
            button.connect_toggled(move |button| {
                if let Some(look) = look.upgrade()
                    && button.is_active()
                    && !look.filling.get()
                {
                    look.choose(&theme.borrow().clone());
                }
            });
        }
        self.insert(button.upcast_ref());
        self.cards.borrow_mut().push(Card {
            theme,
            button,
            name,
        });
    }

    fn add_new(self: &Rc<Self>) {
        let plus = gtk::Image::from_icon_name("list-add-symbolic");
        plus.set_pixel_size(24);
        plus.set_size_request(-1, CARD);
        plus.add_css_class("new");
        let copied = small("");
        let button = gtk::Button::new();
        let name = gtk::Label::new(Some("Make your own"));
        button.set_child(Some(&card(&plus, &name, &copied)));
        button.add_css_class("flat");
        self.copied.replace(copied);
        let look = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            let Some(look) = look.upgrade() else { return };
            match theme::worn().copy() {
                Ok(theme) => {
                    look.choose(&theme);
                    look.fill();
                    look.focus_worn();
                }
                Err(e) => look.say(&format!("The theme could not be saved: {e}")),
            }
        });
        self.insert(&button);
    }

    fn say(&self, text: &str) {
        self.toasts.add_toast(adw::Toast::new(text));
    }

    /// Once the new cards have their places, so the page scrolls to it.
    fn focus_worn(self: &Rc<Self>) {
        let look = Rc::downgrade(self);
        gtk::glib::timeout_add_local_once(SETTLED, move || {
            let Some(look) = look.upgrade() else { return };
            let worn = theme::worn().id;
            for card in look.cards.borrow().iter() {
                if card.theme.borrow().id == worn
                    && let Some(place) = card.button.parent()
                {
                    place.grab_focus();
                }
            }
        });
    }

    fn choose(self: &Rc<Self>, theme: &Theme) {
        self.config.borrow_mut().theme = theme.id.clone();
        save(&self.config);
        theme::wear(theme);
        self.show_editor();
    }

    /// Change the worn theme, which is the user's, in its file, on its card
    /// and in the window.
    fn change(&self, change: impl FnOnce(&mut Theme)) {
        let mut theme = theme::worn();
        change(&mut theme);
        if let Err(e) = theme.save() {
            self.say(&format!("The theme could not be saved: {e}"));
        }
        for card in self.cards.borrow().iter() {
            if card.theme.borrow().id == theme.id {
                card.name.set_text(&theme.name);
                card.button.set_tooltip_text(Some(&theme.name));
                card.theme.replace(theme.clone());
            }
        }
        theme::wear(&theme);
    }

    /// The rows that change the worn theme, when it is the user's.
    fn show_editor(self: &Rc<Self>) {
        let theme = theme::worn();
        self.copied
            .borrow()
            .set_text(&format!("Starts as a copy of {}", theme.name));
        while let Some(child) = self.place.first_child() {
            self.place.remove(&child);
        }
        if !theme.is_own() {
            return;
        }
        let side = if theme::is_dark() { "dark" } else { "light" };
        let rows = group(
            "",
            &format!(
                "You are changing the {side} side. Text picks its own shade, so it stays \
                 readable on any color."
            ),
        );
        rows.set_margin_top(18);
        rows.add(&self.name_row(&theme));
        rows.add(&self.plant_row(&theme));
        for (part, title, about) in PARTS {
            rows.add(&self.color_row(&theme, part, title, about));
        }
        rows.add(&self.picture_row(&theme));
        rows.add(&self.file_row(&theme));
        self.place.append(&rows);
    }

    fn name_row(self: &Rc<Self>, theme: &Theme) -> adw::EntryRow {
        let row = adw::EntryRow::builder()
            .title("Name")
            .text(&theme.name)
            .build();
        let look = self.clone();
        row.connect_changed(move |row| {
            let text = row.text();
            let name = match text.trim() {
                "" => "My theme",
                name => name,
            };
            look.change(|theme| theme.name = name.into());
        });
        row
    }

    fn plant_row(self: &Rc<Self>, theme: &Theme) -> adw::ComboRow {
        let at = Plant::ALL.iter().position(|plant| *plant == theme.plant);
        let look = self.clone();
        combo_row(
            "Plant",
            "Grows on the bar and behind Play",
            &Plant::ALL.map(Plant::name),
            at.unwrap_or_default() as u32,
            move |index| {
                if let Some(plant) = Plant::ALL.get(index as usize) {
                    look.change(|theme| theme.plant = *plant);
                }
            },
        )
    }

    fn color_row(
        self: &Rc<Self>,
        theme: &Theme,
        part: Part,
        title: &str,
        about: &str,
    ) -> adw::ActionRow {
        let now = theme.side(theme::is_dark()).get(part);
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(about)
            .build();
        let dialog = gtk::ColorDialog::builder()
            .title(title)
            .with_alpha(false)
            .build();
        let well = gtk::ColorDialogButton::new(Some(dialog));
        well.set_rgba(&theme::rgba(now));
        well.set_valign(gtk::Align::Center);
        well.update_property(&[gtk::accessible::Property::Label(title)]);
        let code = gtk::Entry::builder()
            .text(now.to_string())
            .max_length(7)
            .width_chars(8)
            .max_width_chars(8)
            .valign(gtk::Align::Center)
            .build();
        let label = format!("{title}, as a code");
        code.update_property(&[gtk::accessible::Property::Label(&label)]);
        let set = {
            let look = self.clone();
            move |color: Color| {
                let dark = theme::is_dark();
                if theme::worn().side(dark).get(part) != color {
                    look.change(|theme| theme.side_mut(dark).set(part, color));
                }
            }
        };
        {
            let (code, set) = (code.clone(), set.clone());
            well.connect_rgba_notify(move |well| {
                let rgba = well.rgba();
                let color = Color(
                    [rgba.red(), rgba.green(), rgba.blue()]
                        .map(|channel| (channel * 255.0).round() as u8),
                );
                // Not while the code is typed, which may be in small letters.
                if code.text().parse() != Ok(color) {
                    code.set_text(&color.to_string());
                }
                set(color);
            });
        }
        {
            let well = well.clone();
            code.connect_changed(move |code| match code.text().parse::<Color>() {
                Ok(color) => {
                    code.remove_css_class("error");
                    well.set_rgba(&theme::rgba(color));
                }
                Err(_) => code.add_css_class("error"),
            });
        }
        row.add_suffix(&well);
        row.add_suffix(&code);
        row
    }

    fn picture_row(self: &Rc<Self>, theme: &Theme) -> adw::ActionRow {
        let (about, label) = match theme.picture {
            Some(_) => ("Covers the plant", "Remove"),
            None => ("None: the plant is drawn there", "Choose a picture"),
        };
        let has = theme.picture.is_some();
        let (row, button) = button_row("Picture behind Play", about, label);
        let look = self.clone();
        button.connect_clicked(move |button| {
            if has {
                look.change(Theme::remove_picture);
                look.show_editor();
                return;
            }
            let pictures = gtk::FileFilter::new();
            pictures.set_name(Some("Pictures"));
            pictures.add_mime_type("image/*");
            let dialog = gtk::FileDialog::builder()
                .title("Choose a picture")
                .default_filter(&pictures)
                .build();
            let window = button.root().and_downcast::<gtk::Window>();
            let look = look.clone();
            dialog.open(
                window.as_ref(),
                None::<&gtk::gio::Cancellable>,
                move |file| {
                    if let Some(path) = file.ok().and_then(|file| file.path()) {
                        look.set_picture(&path);
                    }
                },
            );
        });
        row
    }

    fn set_picture(self: &Rc<Self>, path: &std::path::Path) {
        if gtk::gdk::Texture::from_filename(path).is_err() {
            self.say("That file is not a picture Ginrose can read. Try a PNG or a JPEG.");
            return;
        }
        let mut result = Ok(());
        self.change(|theme| result = theme.set_picture(path));
        if let Err(e) = result {
            self.say(&format!("The picture could not be copied: {e}"));
        }
        self.show_editor();
    }

    fn file_row(self: &Rc<Self>, theme: &Theme) -> adw::ActionRow {
        let (row, folder) = button_row(
            "Theme file",
            "Send it to a friend, or keep it in your dotfiles",
            "Show in folder",
        );
        let delete = gtk::Button::with_label("Delete theme");
        delete.set_valign(gtk::Align::Center);
        row.add_suffix(&delete);
        let path = themes::dir().join(&theme.id);
        folder.connect_clicked(move |button| {
            let file = gtk::gio::File::for_path(&path);
            gtk::FileLauncher::new(Some(&file)).open_containing_folder(
                button.root().and_downcast::<gtk::Window>().as_ref(),
                None::<&gtk::gio::Cancellable>,
                |_| {},
            );
        });
        let look = self.clone();
        let theme = theme.name.clone();
        delete.connect_clicked(move |button| {
            let dialog = adw::AlertDialog::new(
                Some(&format!("Delete {theme}?")),
                Some("Its file and its picture are deleted. This cannot be undone."),
            );
            dialog.add_responses(&[("cancel", "Cancel"), ("delete", "Delete theme")]);
            dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
            dialog.set_default_response(Some("cancel"));
            let look = look.clone();
            dialog.connect_response(Some("delete"), move |_, _| {
                let theme = theme::worn();
                let plant = theme.plant;
                if let Err(e) = theme.delete() {
                    look.say(&format!("The theme could not be deleted: {e}"));
                }
                look.choose(&plant.theme());
                look.fill();
                look.focus_worn();
            });
            dialog.present(Some(button));
        });
        row
    }
}

/// What is inside a theme's button: its picture over its name.
fn card(shot: &impl IsA<gtk::Widget>, name: &gtk::Label, about: &gtk::Label) -> gtk::Box {
    let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    frame.add_css_class("shot");
    shot.set_hexpand(true);
    frame.append(shot);
    name.set_xalign(0.0);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    name.add_css_class("heading");
    for label in [name, about] {
        label.set_margin_start(5);
        label.set_margin_end(5);
        // A long one must not ask for a wider card.
        label.set_max_width_chars(12);
    }
    name.set_margin_top(6);
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // Three in a line in a wide page, two in a narrow one.
    card.set_size_request(138, -1);
    card.append(&frame);
    card.append(name);
    card.append(about);
    card
}

fn css_group(config: &Shared, toasts: &adw::ToastOverlay) -> adw::PreferencesGroup {
    let text = gtk::TextView::builder()
        .monospace(true)
        .accepts_tab(false)
        .top_margin(12)
        .bottom_margin(12)
        .left_margin(4)
        .right_margin(12)
        .build();
    text.update_property(&[gtk::accessible::Property::Label("Custom CSS")]);
    let buffer = text.buffer();
    buffer.set_text(&theme::read_own_css().unwrap_or_else(|| SAMPLE.into()));
    let mistakes: Rc<RefCell<Vec<Mistake>>> = Rc::default();
    let numbers = line_numbers(&text, &mistakes);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&text)
        .height_request(EDITOR)
        .hexpand(true)
        .build();
    {
        let numbers = numbers.clone();
        scroll
            .vadjustment()
            .connect_value_changed(move |_| numbers.queue_draw());
    }
    let editor = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    editor.append(&numbers);
    editor.append(&scroll);

    let status = small("");
    status.set_hexpand(true);
    status.set_accessible_role(gtk::AccessibleRole::Status);
    let names = gtk::ToggleButton::with_label("Names you can use");
    names.add_css_class("flat");
    names.set_valign(gtk::Align::Center);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.set_margin_start(14);
    line.set_margin_end(8);
    line.set_margin_top(4);
    line.set_margin_bottom(4);
    line.append(&status);
    line.append(&names);
    let code = gtk::Box::new(gtk::Orientation::Vertical, 0);
    code.add_css_class("card");
    code.add_css_class("ginrose-css");
    code.set_overflow(gtk::Overflow::Hidden);
    code.set_margin_top(10);
    code.append(&editor);
    code.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    code.append(&line);

    let apply = {
        let (config, buffer, numbers) = (config.clone(), buffer.clone(), numbers.clone());
        Rc::new(move || {
            let css = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            let on = config.borrow().custom_css;
            let found = theme::set_own_css(if on { &css } else { "" });
            status.set_text(&describe(on, &css, &found));
            editor.set_opacity(if on { 1.0 } else { 0.5 });
            mistakes.replace(found);
            numbers.queue_draw();
        })
    };
    apply();
    let keep = {
        let (buffer, toasts) = (buffer.clone(), toasts.clone());
        move || {
            let css = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            let path = themes::css_file();
            let kept = std::fs::create_dir_all(path.parent().unwrap())
                .and_then(|_| std::fs::write(&path, css.as_str()));
            if let Err(e) = kept {
                toasts.add_toast(adw::Toast::new(&format!("The CSS could not be saved: {e}")));
            }
        }
    };
    {
        let (apply, keep) = (apply.clone(), keep.clone());
        buffer.connect_changed(move |_| {
            keep();
            apply();
        });
    }
    let on = config.borrow().custom_css;
    let switch = {
        let config = config.clone();
        switch_row("Use my CSS", &in_home(&themes::css_file()), on, move |on| {
            config.borrow_mut().custom_css = on;
            save(&config);
            if on {
                keep();
            }
            apply();
        })
    };
    let revealer = gtk::Revealer::builder().child(&names_grid()).build();
    names
        .bind_property("active", &revealer, "reveal-child")
        .build();
    let group = group(
        "Custom CSS",
        "Goes on top of the theme as you type. It is GTK's CSS, which has fewer properties \
         than a web page's.",
    );
    group.add(&switch);
    group.add(&code);
    group.add(&revealer);
    group
}

fn describe(on: bool, css: &str, mistakes: &[Mistake]) -> String {
    match mistakes {
        _ if !on => "Off. What you wrote is kept.".into(),
        [] if css.trim().is_empty() => "Nothing written yet.".into(),
        [] => "Applied and saved.".into(),
        [(line, why), more @ ..] => {
            let more = match more.len() {
                0 => String::new(),
                count => format!(" And {count} more."),
            };
            format!("Line {line}: {why}{more} The rest is applied.")
        }
    }
}

/// The path with the home folder as `~`.
fn in_home(path: &std::path::Path) -> String {
    let home = std::env::var_os("HOME").unwrap_or_default();
    match path.strip_prefix(&home) {
        Ok(rest) if !home.is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

/// The numbers beside `text`'s lines, those with a mistake in the accent.
fn line_numbers(text: &gtk::TextView, mistakes: &Rc<RefCell<Vec<Mistake>>>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(GUTTER);
    let (text, mistakes) = (text.downgrade(), mistakes.clone());
    area.set_draw_func(move |area, cr, _, height| {
        let Some(text) = text.upgrade() else { return };
        let bright = theme::rail_colors().bright;
        // In pixels, as cairo wants it and the text has it.
        let font = text.pango_context().font_description();
        let size = font.map_or(13.0, |font| {
            let size = f64::from(font.size()) / f64::from(gtk::pango::SCALE);
            if font.is_size_absolute() {
                size
            } else {
                size * 96.0 / 72.0
            }
        });
        cr.set_font_size(size);
        let mut line = text.buffer().start_iter();
        loop {
            let (top, tall) = text.line_yrange(&line);
            let (_, y) = text.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, top);
            if y > height {
                break;
            }
            let number = line.line() as u32 + 1;
            let wrong = mistakes.borrow().iter().any(|(at, _)| *at == number);
            let (weight, color) = match wrong {
                true => (cairo::FontWeight::Bold, bright),
                false => (cairo::FontWeight::Normal, area.color().with_alpha(0.55)),
            };
            cr.select_font_face("monospace", cairo::FontSlant::Normal, weight);
            cr.set_source_color(&color);
            let label = number.to_string();
            if let Ok(extents) = cr.text_extents(&label) {
                let x = f64::from(GUTTER) - 12.0 - extents.x_advance();
                cr.move_to(x, f64::from(y) + f64::from(tall) / 2.0 + size * 0.36);
                let _ = cr.show_text(&label);
            }
            if !line.forward_line() {
                break;
            }
        }
    });
    area
}

fn names_grid() -> gtk::Grid {
    let grid = gtk::Grid::builder()
        .column_spacing(18)
        .row_spacing(4)
        .margin_top(12)
        .margin_start(14)
        .build();
    for (row, (name, about)) in NAMES.into_iter().enumerate() {
        let code = gtk::Label::new(Some(name));
        code.set_xalign(0.0);
        code.set_selectable(true);
        code.add_css_class("monospace");
        code.add_css_class("caption");
        grid.attach(&code, 0, row as i32, 1, 1);
        grid.attach(&small(about), 1, row as i32, 1, 1);
    }
    grid
}

fn way_back() -> adw::PreferencesGroup {
    let command = themes::off_command();
    let (row, copy) = button_row(
        "Turn the theme off from a terminal",
        &format!("{command} goes back to Rose, without CSS. Your files stay."),
        "Copy command",
    );
    copy.connect_clicked(move |copy| {
        copy.clipboard().set_text(&command);
        copy.set_label("Copied");
        let copy = copy.downgrade();
        gtk::glib::timeout_add_seconds_local_once(2, move || {
            if let Some(copy) = copy.upgrade() {
                copy.set_label("Copy command");
            }
        });
    });
    let group = group("If the window breaks", "");
    group.add(&row);
    group
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_under_the_css_says_what_happened() {
        let mistake = || (3, "Expected a color.".to_string());
        assert!(describe(false, "x", &[mistake()]).starts_with("Off."));
        assert_eq!(describe(true, " \n", &[]), "Nothing written yet.");
        assert_eq!(describe(true, "a{}", &[]), "Applied and saved.");
        assert_eq!(
            describe(true, "a{}", &[mistake(), mistake()]),
            "Line 3: Expected a color. And 1 more. The rest is applied."
        );
    }
}
