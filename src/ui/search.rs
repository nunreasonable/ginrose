//! The search over the settings: it reads the rows themselves, so a new
//! setting is found without being listed here.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib, pango};

use super::rail;

const MOST: usize = 8;

/// Other words people use for a setting, by its title. The first ones count
/// a little more.
const KNOWN_AS: &[(&str, &str)] = &[
    ("GPU", "graphics card video nvidia amd intel"),
    ("Graphics quality", "level low high ultra slider fps"),
    ("Upscaler", "fsr dlss sharp blurry resolution dlaa xess fps"),
    ("Mode", "resolution scale fps performance balanced"),
    (
        "Show Roblox in the headset",
        "vr quest openxr virtual reality",
    ),
    ("Screen width", "vr size"),
    ("Depth", "vr 3d"),
    ("Frame cap", "fps limit unlock max 60 144 240"),
    (
        "Frame pacing",
        "vsync tearing lag input delay latency sync mailbox",
    ),
    (
        "Generator",
        "frame generation fsr dlss smooth motion framegen double fps",
    ),
    ("Frames", "multi frame generation dlss 2x 3x 4x"),
    ("GameMode", "cpu performance feral"),
    ("Wait longer before sleeping", "cpu spin fps"),
    (
        "Keep the game on the performance cores",
        "cpu intel p-cores e-cores pin",
    ),
    ("Faster shader math", "shaders precision gpu"),
    (
        "Translate Metal on its own thread",
        "cpu multithread record",
    ),
    ("Fewer retains on the Metal thread", "cpu"),
    (
        "Show the performance panel",
        "fps counter hud overlay stats temperature",
    ),
    ("Panel position", "corner hud place"),
    ("Show the server's region", "country location ping where"),
    ("Region position", "corner place"),
    ("MangoHud", "fps counter overlay stats hud"),
    (
        "Control for copy and paste",
        "ctrl command shortcut clipboard",
    ),
    (
        "Symbol keys follow the keyboard layout",
        "abnt2 slash chat semicolon",
    ),
    ("Control-click is a left click", "crouch ctrl right mouse"),
    (
        "Keep the pointer in the window",
        "mouse lock confine cursor second monitor",
    ),
    ("Controllers", "gamepad joystick xbox playstation dualsense"),
    ("Microphone", "mic voice chat audio input headset sound"),
    ("Game link or place ID", "profile per game add"),
    ("Anti-aliasing samples", "msaa edges"),
    (
        "Theme",
        "color colour dark light skin rose juniper lemon hibiscus sloe",
    ),
    ("Plant", "flower rose juniper lemon hibiscus sloe"),
    ("Accent", "color colour theme"),
    ("Ground", "color colour theme background"),
    ("Cards", "color colour theme boxes"),
    ("Stem", "color colour theme bar"),
    ("Picture behind Play", "background image wallpaper"),
    ("Use my CSS", "quickcss style theme custom font"),
    (
        "Turn the theme off from a terminal",
        "broken reset css command",
    ),
    (
        "Use my files",
        "asset overlay mods cursor skybox font death sound",
    ),
    ("Folder", "asset overlay mods"),
    ("Check the files", "asset overlay mods"),
    ("Show on Discord", "rich presence rpc status activity"),
    ("Show the game", "presence privacy"),
    ("Let games set their status", "bloxstrap rpc"),
    ("Open Roblox links with Ginrose", "browser default website"),
    ("Update automatically", "version upgrade"),
    ("Installed", "repair verify reinstall update roblox"),
    (
        "Desktop's title bar",
        "window decorations buttons close minimize",
    ),
    ("More stack for web windows", "sign in login crash webkit"),
    ("Pause video wallpaper", "mpvpaper background"),
    ("Diagnostic", "bug report issue"),
    ("Logs", "crash bug error"),
    ("Settings file", "config json backup"),
    ("Uninstall", "remove delete"),
];

/// Where a row is, as the search needs to know it.
pub struct Place {
    pub section: usize,
    pub section_name: &'static str,
    pub icon: &'static str,
    pub group: usize,
    pub group_name: String,
    pub row: adw::PreferencesRow,
}

struct Text<'a> {
    title: &'a str,
    known_as: &'a str,
    group: &'a str,
    section: &'a str,
    subtitle: &'a str,
}

/// How well `text` answers every one of `words`; nothing when it misses one.
fn score(words: &[String], text: &Text) -> Option<u32> {
    let begins = |text: &str, word: &str| {
        let text = text.to_lowercase();
        let mut parts = text.split(|c: char| !c.is_alphanumeric());
        u32::from(parts.any(|part| part.starts_with(word))) * 2
    };
    // "hud" finds MangoHud. Elsewhere it would find "mic" in "semicolon", and
    // a short word is inside too many others.
    let inside_title = |word: &str| {
        let long = word.chars().count() > 2;
        u32::from(long && text.title.to_lowercase().contains(word)) * 5
    };
    let mut total = 0;
    for word in words {
        let first = text.known_as.starts_with(word.as_str());
        let best = [
            begins(text.title, word) * 5,
            inside_title(word),
            begins(text.known_as, word) * 3 + u32::from(first) * 2,
            begins(text.group, word) * 3,
            begins(text.section, word) * 2,
            begins(text.subtitle, word),
        ]
        .into_iter()
        .max()
        .filter(|best| *best > 0)?;
        total += best;
    }
    Some(total)
}

fn words(query: &str) -> Vec<String> {
    query
        .to_lowercase()
        .split_whitespace()
        .map(String::from)
        .collect()
}

/// The first widget inside `widget` that `wanted` accepts.
pub fn inside<T: IsA<gtk::Widget>>(widget: &gtk::Widget, wanted: &dyn Fn(&T) -> bool) -> Option<T> {
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = current.downcast_ref::<T>().filter(|w| wanted(w)) {
            return Some(found.clone());
        }
        if let Some(found) = inside(&current, wanted) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

/// The rows showing inside `widget`, not those inside a row.
pub fn rows(widget: &gtk::Widget) -> Vec<adw::PreferencesRow> {
    let mut found = Vec::new();
    let mut child = widget.first_child();
    while let Some(current) = child {
        if current.is_visible() {
            match current.downcast_ref::<adw::PreferencesRow>() {
                Some(row) => found.push(row.clone()),
                None => found.extend(rows(&current)),
            }
        }
        child = current.next_sibling();
    }
    found
}

/// What a row is set to now, in short.
fn value(row: &adw::PreferencesRow) -> String {
    if let Some(combo) = row.downcast_ref::<adw::ComboRow>() {
        let item = combo.selected_item().and_downcast::<gtk::StringObject>();
        return item.map(|item| item.string().into()).unwrap_or_default();
    }
    if let Some(entry) = row.downcast_ref::<adw::EntryRow>() {
        return entry.text().into();
    }
    let row = row.upcast_ref();
    let switch = inside::<gtk::Switch>(row, &|_| true);
    if switch.as_ref().is_some_and(|switch| !switch.is_active()) {
        return "Off".into();
    }
    if let Some(number) = inside::<gtk::SpinButton>(row, &|_| true) {
        return number.text().into();
    }
    if switch.is_some() {
        return "On".into();
    }
    inside::<gtk::ToggleButton>(row, &|toggle| toggle.is_active())
        .and_then(|toggle| toggle.tooltip_text())
        .map(String::from)
        .unwrap_or_default()
}

/// A row's text without its markup.
fn plain(row: &adw::PreferencesRow, text: &str) -> String {
    match row.uses_markup().then(|| pango::parse_markup(text, '\0')) {
        Some(Ok((_, text, _))) => text.into(),
        _ => text.into(),
    }
}

fn find(places: Vec<Place>, query: &str) -> Vec<(Place, String)> {
    let words = words(query);
    let mut found: Vec<(u32, Place, String)> = places
        .into_iter()
        .filter_map(|place| {
            let title = plain(&place.row, &place.row.title());
            let subtitle = place
                .row
                .downcast_ref::<adw::ActionRow>()
                .and_then(|row| row.subtitle())
                .map(|text| plain(&place.row, &text))
                .unwrap_or_default();
            let known_as = KNOWN_AS
                .iter()
                .find(|(of, _)| *of == title)
                .map_or("", |(_, words)| words);
            let text = Text {
                title: &title,
                known_as,
                group: &place.group_name,
                section: place.section_name,
                subtitle: &subtitle,
            };
            Some((score(&words, &text)?, place, title))
        })
        .collect();
    found.sort_by_key(|(score, ..)| std::cmp::Reverse(*score));
    found.truncate(MOST);
    found
        .into_iter()
        .map(|(_, place, title)| (place, title))
        .collect()
}

/// The words found in `title`, as bold text in the accent.
fn marked(title: &str, words: &[String]) -> pango::AttrList {
    let attributes = pango::AttrList::new();
    let color = super::theme::rail_colors().bright;
    let part = |channel: f32| (channel * 65535.0) as u16;
    let lower = title.to_ascii_lowercase();
    for word in words {
        for (at, _) in lower.match_indices(word.as_str()) {
            for mut attribute in [
                pango::AttrInt::new_weight(pango::Weight::Bold).upcast(),
                pango::AttrColor::new_foreground(
                    part(color.red()),
                    part(color.green()),
                    part(color.blue()),
                )
                .upcast(),
            ] {
                attribute.set_start_index(at as u32);
                attribute.set_end_index((at + word.len()) as u32);
                attributes.insert(attribute);
            }
        }
    }
    attributes
}

fn result_row(place: &Place, title: &str, words: &[String]) -> gtk::ListBoxRow {
    let label = |text: &str| {
        let label = gtk::Label::new(Some(text));
        label.set_xalign(0.0);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label
    };
    let name = label(title);
    name.set_attributes(Some(&marked(title, words)));
    let path = label(&format!(
        "{} \u{203a} {}",
        place.section_name, place.group_name
    ));
    path.set_css_classes(&["dim-label", "caption"]);
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.append(&name);
    texts.append(&path);
    let set = label(&value(&place.row));
    set.set_css_classes(&["dim-label", "caption"]);
    set.set_max_width_chars(18);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let icon = rail::icon(place.icon);
    icon.add_css_class("accent");
    line.append(&icon);
    line.append(&texts);
    line.append(&set);
    // The focus stays in the search while a result is clicked.
    gtk::ListBoxRow::builder()
        .child(&line)
        .focusable(false)
        .build()
}

pub struct Search {
    pub entry: gtk::SearchEntry,
    popover: gtk::Popover,
    list: gtk::ListBox,
    note: gtk::Label,
    found: RefCell<Vec<Place>>,
    places: Box<dyn Fn() -> Vec<Place>>,
    /// The section of the result picked now, or none.
    hint: Box<dyn Fn(Option<usize>)>,
    open: Box<dyn Fn(&Place)>,
}

impl Search {
    pub fn new(
        places: impl Fn() -> Vec<Place> + 'static,
        hint: impl Fn(Option<usize>) + 'static,
        open: impl Fn(&Place) + 'static,
    ) -> Rc<Search> {
        let entry = gtk::SearchEntry::builder()
            .placeholder_text("Search settings (Ctrl+F)")
            .hexpand(true)
            .build();
        let list = gtk::ListBox::new();
        list.set_focusable(false);
        list.add_css_class("navigation-sidebar");
        let note = gtk::Label::new(None);
        note.set_wrap(true);
        note.set_xalign(0.0);
        note.add_css_class("dim-label");
        for side in [gtk::Widget::set_margin_start, gtk::Widget::set_margin_end] {
            side(note.upcast_ref(), 12);
        }
        note.set_margin_top(10);
        note.set_margin_bottom(10);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&note);
        column.append(&list);
        let popover = gtk::Popover::builder()
            .child(&column)
            .autohide(false)
            .has_arrow(false)
            .position(gtk::PositionType::Bottom)
            .build();
        popover.set_offset(0, 6);
        popover.set_parent(&entry);
        let search = Rc::new(Search {
            entry,
            popover,
            list,
            note,
            found: RefCell::default(),
            places: Box::new(places),
            hint: Box::new(hint),
            open: Box::new(open),
        });
        search.connect();
        search
    }

    fn connect(self: &Rc<Self>) {
        // Each signal, with what it does to a search that is still there.
        let on = |act: fn(&Rc<Search>)| {
            let search = Rc::downgrade(self);
            move || {
                if let Some(search) = search.upgrade() {
                    act(&search);
                }
            }
        };
        let entry = &self.entry;
        let changed = on(|search| search.update());
        entry.connect_changed(move |_| changed());
        let picked = on(|search| search.open_picked());
        entry.connect_activate(move |_| picked());
        let clear = on(|search| {
            search.entry.set_text("");
            search.close();
            if let Some(window) = search.entry.root().and_downcast::<gtk::Window>() {
                gtk::prelude::GtkWindowExt::set_focus(&window, None::<&gtk::Widget>);
            }
        });
        entry.connect_stop_search(move |_| clear());
        let popover = self.popover.clone();
        entry.connect_destroy(move |_| popover.unparent());

        let focus = gtk::EventControllerFocus::new();
        let leave = on(|search| search.close());
        focus.connect_leave(move |_| leave());
        entry.add_controller(focus);
        // Not with the focus, which GTK also gives it on its own, as when the
        // window changes size.
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let clicked = on(|search| search.update());
        click.connect_pressed(move |_, _, _, _| clicked());
        entry.add_controller(click);

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (up, down) = (on(|search| search.step(-1)), on(|search| search.step(1)));
        keys.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Up => up(),
                gdk::Key::Down => down(),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        entry.add_controller(keys);

        let clicked = on(|search| search.open_picked());
        self.list.connect_row_activated(move |list, row| {
            list.select_row(Some(row));
            clicked();
        });
        let selected = on(|search| {
            let found = search.found.borrow();
            let picked = search.list.selected_row();
            let place = picked.and_then(|row| found.get(row.index() as usize));
            (search.hint)(place.map(|place| place.section));
        });
        self.list.connect_row_selected(move |_, _| selected());
    }

    fn update(&self) {
        let words = words(&self.entry.text());
        // Before the rows go: taking one away picks none.
        self.found.borrow_mut().clear();
        self.list.remove_all();
        let found = match words.is_empty() {
            true => Vec::new(),
            false => find((self.places)(), &self.entry.text()),
        };
        self.list.set_visible(!found.is_empty());
        self.note.set_visible(found.is_empty());
        self.note.set_text(&match words.is_empty() {
            true => "Type what you want to change, such as fps, mic or crouch".into(),
            false => format!(
                "No setting matches \u{201c}{}\u{201d}. Try a shorter word",
                self.entry.text()
            ),
        });
        for (place, title) in &found {
            let row = result_row(place, title, &words);
            let motion = gtk::EventControllerMotion::new();
            let (list, hovered) = (self.list.downgrade(), row.downgrade());
            motion.connect_motion(move |_, _, _| {
                if let (Some(list), Some(row)) = (list.upgrade(), hovered.upgrade())
                    && !row.is_selected()
                {
                    list.select_row(Some(&row));
                }
            });
            row.add_controller(motion);
            self.list.append(&row);
        }
        self.found
            .replace(found.into_iter().map(|(place, _)| place).collect());
        self.list.select_row(self.list.row_at_index(0).as_ref());
        self.popover.set_size_request(self.entry.width(), -1);
        if self.entry.is_mapped() {
            self.popover.popup();
            // Already open, it would keep the height of a longer list.
            self.popover.present();
        }
    }

    /// Put the cursor in the search, and say what it is for.
    pub fn ask(&self) {
        self.entry.grab_focus();
        self.update();
    }

    pub fn close(&self) {
        self.popover.popdown();
        (self.hint)(None);
    }

    fn step(&self, by: i32) {
        let count = self.found.borrow().len() as i32;
        if count == 0 {
            return;
        }
        let at = self.list.selected_row().map_or(0, |row| row.index());
        let next = (at + by).rem_euclid(count);
        self.list.select_row(self.list.row_at_index(next).as_ref());
    }

    fn open_picked(&self) {
        let Some(row) = self.list.selected_row() else {
            return;
        };
        let place = {
            let mut found = self.found.borrow_mut();
            let at = row.index() as usize;
            if at >= found.len() {
                return;
            }
            found.swap_remove(at)
        };
        self.entry.set_text("");
        self.close();
        (self.open)(&place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(query: &str, title: &str) -> Option<u32> {
        let known_as = KNOWN_AS.iter().find(|(of, _)| *of == title);
        score(
            &words(query),
            &Text {
                title,
                known_as: known_as.map_or("", |(_, words)| words),
                group: "Group",
                section: "Section",
                subtitle: "",
            },
        )
    }

    #[test]
    fn people_find_settings_by_their_own_words() {
        assert!(of("crouch", "Control-click is a left click").is_some());
        assert!(of("mic", "Microphone").is_some());
        assert!(of("crouch", "Microphone").is_none());
        assert!(of("hud", "MangoHud").is_some());
        // Not from the middle of "semicolon".
        assert!(of("mic", "Symbol keys follow the keyboard layout").is_none());
    }

    #[test]
    fn the_frame_cap_is_first_for_fps() {
        let best = KNOWN_AS.iter().max_by_key(|(title, _)| of("fps", title));
        let cap = of("fps", "Frame cap");
        assert_eq!(best.and_then(|(title, _)| of("fps", title)), cap);
        assert!(cap > of("fps", "Mode"));
    }

    #[test]
    fn every_word_has_to_match() {
        assert!(of("frame cap", "Frame cap").is_some());
        assert!(of("frame banana", "Frame cap").is_none());
        // Two letters have to begin a word.
        assert!(of("ap", "Frame cap").is_none());
    }
}
