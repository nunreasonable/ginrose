use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::config::Config;
use crate::{butter, desktop, flavor, launch, presence, studio};

mod appearance;
pub mod controller;
mod game;
pub mod graphics;
pub mod integrations;
mod page;
mod plants;
mod play;
mod rail;
mod search;
mod shell;
pub mod system;
pub mod theme;

pub type Shared = Rc<RefCell<Config>>;

pub fn has_display() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some()
}

pub enum Message {
    Progress(String, Option<f64>),
    Warning(String, String),
    Started(Option<String>),
    /// Roblox's window is on screen, or it is taking too long to say so.
    Visible,
    Failed(String),
    Exited,
}

/// Prepare and start Roblox on a thread of its own, then follow it for Discord
/// until it closes (Studio: until it closes). Everything the window needs to
/// know arrives as messages.
pub fn start(config: Config, uri: Option<String>) -> mpsc::Receiver<Message> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let progress_tx = tx.clone();
        let progress = move |text: &str, fraction: Option<f64>| {
            let _ = progress_tx.send(Message::Progress(text.to_string(), fraction));
        };
        let failed = |e: String| {
            crate::diagnostic::remember_error(Some(&e));
            let _ = tx.send(Message::Failed(e));
        };
        let prepared = match launch::prepare(&config, uri.as_deref(), &progress) {
            Ok(prepared) => prepared,
            Err(e) => return failed(e),
        };
        for warning in &prepared.warnings {
            let _ = tx.send(Message::Warning(
                warning.title.clone(),
                warning.detail.clone(),
            ));
        }
        let child = match launch::spawn(&config, &prepared, uri.as_deref()) {
            Ok(child) => child,
            Err(e) => return failed(e),
        };
        crate::diagnostic::remember_error(None);
        let _ = tx.send(Message::Started(prepared.profile.clone()));
        let (visible_tx, log) = (tx.clone(), child.log.clone());
        std::thread::spawn(move || {
            launch::wait_for_window(&log, Duration::from_secs(20));
            let _ = visible_tx.send(Message::Visible);
        });
        if flavor::is_studio() {
            let mut child = child.child;
            let _ = child.wait();
            let _ = tx.send(Message::Exited);
            return;
        }
        let token = child.token;
        let child = RefCell::new(child.child);
        presence::follow(&config.discord, config.region_badge, &|| {
            !matches!(child.borrow_mut().try_wait(), Ok(Some(_)))
        });
        launch::end_helpers(&token);
        let _ = tx.send(Message::Exited);
    });
    rx
}

/// Deliver a thread's messages on the main loop, until the sender is gone.
pub fn receive(rx: mpsc::Receiver<Message>, mut handle: impl FnMut(Message) + 'static) {
    glib::timeout_add_local(Duration::from_millis(100), move || {
        loop {
            match rx.try_recv() {
                Ok(message) => handle(message),
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => return glib::ControlFlow::Break,
            }
        }
    });
}

/// Name the windows' icon, which only X11 needs: a Wayland compositor finds it
/// by the app id. Where one also takes an icon from the window, GTK 4.22 frees
/// its pictures twice as the window goes, which crashes the launcher. Empty,
/// not unset: GTK would fall back to the app id, and find the icon.
fn set_window_icon() {
    let wayland = gtk::gdk::Display::default().is_some_and(|d| d.backend().is_wayland());
    gtk::Window::set_default_icon_name(if wayland { "" } else { desktop::app_id() });
}

pub fn run(launch_uri: Option<String>, force_setup: bool) -> ExitCode {
    let app = adw::Application::builder()
        .application_id(desktop::app_id())
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let uri = Rc::new(launch_uri);
    app.connect_startup(|_| {
        set_window_icon();
        theme::load();
    });
    app.connect_activate(move |app| match uri.as_ref() {
        Some(uri) => launch_window(app, uri.clone(), false),
        None if force_setup || !Config::load().setup_done => {
            let next = app.clone();
            crate::setup::window(app, move || main_window(&next));
        }
        None => main_window(app),
    });
    match app.run_with_args(&[] as &[&str]) {
        glib::ExitCode::SUCCESS => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// Ginrose Studio is one instance per user: a second `ginrose-studio`, as a
/// browser link starts one, passes its arguments to the first and exits.
/// That way a login link reaches the Rosemary prefix the running Studio is
/// in, which inside the Flatpak another sandbox would not see.
pub fn run_studio(args: Vec<String>) -> ExitCode {
    let app = adw::Application::builder()
        .application_id(desktop::app_id())
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    app.connect_startup(|_| {
        set_window_icon();
        theme::load();
    });
    app.connect_command_line(|app, line| {
        let args: Vec<String> = line
            .arguments()
            .iter()
            .skip(1)
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        match args.first().map(String::as_str) {
            Some("launch") => {
                let mut uri = args.get(1).cloned().unwrap_or_default();
                // A file named from another folder, by a second instance.
                if let studio::Target::Other(path) = studio::target(Some(&uri))
                    && std::path::Path::new(path).is_relative()
                    && let Some(cwd) = line.cwd()
                {
                    uri = cwd.join(path).to_string_lossy().into_owned();
                }
                // A login for a running Studio only hands it the link: no
                // window unless that fails.
                let quiet = matches!(studio::target(Some(&uri)), studio::Target::Login(_))
                    && !launch::running_builds().is_empty();
                launch_window(app, uri, quiet);
            }
            Some("setup") => {
                let next = app.clone();
                crate::setup::window(app, move || crate::studio_ui::main_window(&next));
            }
            _ if !Config::load().setup_done => {
                let next = app.clone();
                crate::setup::window(app, move || crate::studio_ui::main_window(&next));
            }
            _ => crate::studio_ui::main_window(app),
        }
        glib::ExitCode::SUCCESS
    });
    let mut argv = vec![flavor::current().command().to_string()];
    argv.extend(args);
    match app.run_with_args(&argv) {
        glib::ExitCode::SUCCESS => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// The splash a browser link opens: the logo while Roblox gets ready, gone the
/// moment Roblox's own window is up. Downloads show a progress bar in it. The
/// process stays after it closes, to keep Discord up to date (Studio: until
/// Studio closes). A `quiet` one only shows up if the launch fails.
fn launch_window(app: &adw::Application, uri: String, quiet: bool) {
    let config = Config::load();
    let client = flavor::current().client();
    let label = gtk::Label::new(Some(&format!("Starting {client}")));
    label.add_css_class("title-3");
    let spinner = adw::Spinner::new();
    spinner.set_size_request(24, 24);
    let bar = gtk::ProgressBar::new();
    bar.set_visible(false);
    let detail = gtk::Label::new(None);
    detail.set_wrap(true);
    detail.set_justify(gtk::Justification::Center);
    detail.add_css_class("dim-label");
    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.set_valign(gtk::Align::Center);
    content.set_margin_top(28);
    content.set_margin_bottom(28);
    content.set_margin_start(28);
    content.set_margin_end(28);
    content.append(&crate::setup::logo(96));
    content.append(&label);
    content.append(&spinner);
    content.append(&bar);
    content.append(&detail);
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(flavor::current().name())
        .default_width(340)
        .resizable(false)
        .content(&content)
        .build();
    if !quiet {
        window.present();
    }
    let hold = app.hold();
    let hold = Rc::new(RefCell::new(Some(hold)));
    let window_ref = window.clone();
    receive(start(config, Some(uri)), move |message| match message {
        Message::Progress(text, fraction) => {
            detail.set_text(&text);
            if let Some(f) = fraction {
                spinner.set_visible(false);
                bar.set_visible(true);
                bar.set_fraction(f);
            }
        }
        Message::Warning(..) => {}
        Message::Started(_) => {
            bar.set_visible(false);
            spinner.set_visible(true);
            detail.set_text("");
            label.set_text(&format!("Opening {client}"));
        }
        Message::Visible => window_ref.set_visible(false),
        Message::Failed(e) => {
            label.set_text(&format!("{client} could not start"));
            detail.set_text(&e);
            spinner.set_visible(false);
            bar.set_visible(false);
            window_ref.set_visible(true);
            hold.borrow_mut().take();
        }
        Message::Exited => {
            hold.borrow_mut().take();
            window_ref.close();
        }
    });
}

/// Run `work` on a thread and hand its result to `done` on the main loop.
pub fn on_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(T) + 'static,
) {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    let done = RefCell::new(Some(done));
    glib::timeout_add_local(Duration::from_millis(100), move || match rx.try_recv() {
        Ok(result) => {
            if let Some(done) = done.borrow_mut().take() {
                done(result);
            }
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(_) => glib::ControlFlow::Break,
    });
}

pub fn save(config: &Shared) {
    let _ = config.borrow().save();
}

pub fn main_window(app: &adw::Application) {
    let config: Shared = Rc::new(RefCell::new(Config::load()));
    let toasts = adw::ToastOverlay::new();
    shell::window(app, &config, &toasts).present();
    system::offer_update(&config, &toasts);
}

/// The switches' titles, subtitles and what is behind "Details", in the order
/// of [`crate::config::SWITCHES`]; the setup shows the first two too.
pub const SWITCH_TEXT: [(&str, &str, &str); crate::config::SWITCHES.len()] = [
    (
        "Wait longer before sleeping",
        "Recommended: more frames in games far above the refresh rate",
        "For a little more CPU use. Needs ginrose-rosemary built after December 3, 2026.",
    ),
    (
        "Control-click is a left click",
        "For games where Control crouches",
        "Otherwise a left click made while holding Control is a right click, as on a Mac.",
    ),
    (
        "Keep the pointer in the window",
        "The pointer cannot leave the window that has focus",
        "",
    ),
    (
        "Desktop's title bar",
        "Instead of Rosemary's Mac-style one",
        "",
    ),
    (
        "Translate Metal on its own thread",
        "Experimental: compare before keeping it",
        "Takes the work off the game's thread. Built after December 11, 2026, ginrose-rosemary \
         ran a busy game about 10% faster with it; older builds slowed most games down.",
    ),
    (
        "Keep the game on the performance cores",
        "For CPUs with performance and efficiency cores",
        "Such as Intel's 12th generation and later. Needs ginrose-rosemary built after \
         December 8, 2026.",
    ),
    (
        "Faster shader math",
        "A little less precise; most games look the same",
        "Trades floating point precision in shaders for speed. Turn it off before reporting a \
         drawing bug.",
    ),
    (
        "Symbol keys follow the keyboard layout",
        "The key that types / opens the chat",
        "Off, keys go by their place, as on a Mac: on ABNT2 that is the ; key. Needs \
         ginrose-rosemary built after December 9, 2026.",
    ),
    (
        "More stack for web windows",
        "For a web window that crashes as it opens",
        "Such as a sign-in page: it gets more room for its GPU setup. Needs ginrose-rosemary \
         built after December 11, 2026.",
    ),
    (
        "Fewer retains on the Metal thread",
        "Experimental: has not made a game faster yet",
        "With Metal on its own thread, skips retaining what a draw names again. Needs \
         ginrose-rosemary built after December 11, 2026.",
    ),
];

/// The switch for one of [`crate::config::SWITCHES`].
pub fn rosemary_switch(config: &Shared, index: usize) -> adw::SwitchRow {
    let (title, subtitle, more) = SWITCH_TEXT[index];
    let active = config.borrow().switches()[index];
    let config = config.clone();
    let row = switch_row(title, subtitle, active, move |on| {
        *config.borrow_mut().switches_mut()[index] = on;
        save(&config);
    });
    if !more.is_empty() {
        details(&row, more);
    }
    row
}

/// Keep `more` behind a "Details" link after the row's subtitle.
pub fn details(row: &impl IsA<adw::ActionRow>, more: &str) {
    let row = row.upcast_ref::<adw::ActionRow>();
    let short = row.subtitle().unwrap_or_default();
    // libadwaita has no call for the subtitle's label. Without it, no link.
    let label = search::inside::<gtk::Label>(row.upcast_ref(), &|l| l.has_css_class("subtitle"));
    let Some(label) = label else {
        row.set_subtitle(&format!("{short}. {more}"));
        return;
    };
    // A list's row takes its text as it is unless told otherwise.
    row.set_use_markup(true);
    let closed = format!("{short} <a href=\"details\">Details</a>");
    let open = format!("{short}\n{more} <a href=\"details\">Less</a>");
    row.set_subtitle(&closed);
    let row = row.downgrade();
    label.connect_activate_link(move |_, _| {
        if let Some(row) = row.upgrade() {
            row.set_subtitle(match row.subtitle().is_some_and(|text| text == closed) {
                true => &open,
                false => &closed,
            });
        }
        glib::Propagation::Stop
    });
}

/// A short remark beside a group's title.
pub fn tag(text: &str) -> gtk::Label {
    let tag = gtk::Label::new(Some(text));
    tag.set_valign(gtk::Align::Start);
    tag.add_css_class("ginrose-tag");
    tag
}

/// Where on the screen something goes: a small screen with a button for each
/// of [`crate::region::POSITIONS`], which `selected` and `set` index.
pub fn position_row(title: &str, selected: u32, set: impl Fn(u32) + 'static) -> adw::ActionRow {
    /// The positions as they are on a screen, by row and column.
    const LAID_OUT: [[&str; 3]; 2] = [
        ["top-left", "top", "top-right"],
        ["bottom-left", "bottom", "bottom-right"],
    ];
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle("Pick a place on the screen")
        .build();
    let screen = gtk::Grid::builder()
        .row_spacing(4)
        .column_spacing(4)
        .valign(gtk::Align::Center)
        .margin_top(8)
        .margin_bottom(8)
        .build();
    screen.add_css_class("ginrose-screen");
    let set = Rc::new(set);
    let mut first: Option<gtk::ToggleButton> = None;
    for (y, line) in LAID_OUT.iter().enumerate() {
        for (x, id) in line.iter().enumerate() {
            let positions = &crate::region::POSITIONS;
            let Some(index) = positions.iter().position(|(name, _)| name == id) else {
                continue;
            };
            let label = positions[index].1;
            let place = gtk::ToggleButton::builder().tooltip_text(label).build();
            place.update_property(&[gtk::accessible::Property::Label(label)]);
            place.set_group(first.as_ref());
            place.set_active(index as u32 == selected);
            let set = set.clone();
            place.connect_toggled(move |place| {
                if place.is_active() {
                    set(index as u32);
                }
            });
            screen.attach(&place, x as i32, y as i32, 1, 1);
            first.get_or_insert(place);
        }
    }
    row.add_suffix(&screen);
    row
}

/// A preferences group with a title.
pub fn group(title: &str, description: &str) -> adw::PreferencesGroup {
    adw::PreferencesGroup::builder()
        .title(title)
        .description(description)
        .build()
}

/// An action row with one button at its end.
pub fn button_row(title: &str, subtitle: &str, label: &str) -> (adw::ActionRow, gtk::Button) {
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(subtitle)
        .build();
    let button = gtk::Button::with_label(label);
    button.set_valign(gtk::Align::Center);
    row.add_suffix(&button);
    (row, button)
}

/// A progress bar with a line of text under it, both hidden until used.
pub fn progress_area() -> (gtk::Box, gtk::ProgressBar, gtk::Label) {
    let bar = gtk::ProgressBar::new();
    bar.set_visible(false);
    let line = gtk::Label::new(None);
    line.add_css_class("dim-label");
    line.set_wrap(true);
    line.set_selectable(true);
    line.set_visible(false);
    line.connect_label_notify(|line| line.set_visible(!line.text().is_empty()));
    let area = gtk::Box::new(gtk::Orientation::Vertical, 6);
    area.set_margin_top(6);
    area.append(&bar);
    area.append(&line);
    (area, bar, line)
}

/// Open a file or folder with the desktop's program for it. `ask` lets the
/// user pick the program: a `.json` often opens in a browser by default.
pub fn open_path(
    widget: &impl IsA<gtk::Widget>,
    toasts: &adw::ToastOverlay,
    path: std::path::PathBuf,
    ask: bool,
) {
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)));
    launcher.set_always_ask(ask);
    let toasts = toasts.clone();
    launcher.launch(
        widget.root().and_downcast::<gtk::Window>().as_ref(),
        None::<&gio::Cancellable>,
        move |result| {
            if let Err(e) = result
                && !e.matches(gtk::DialogError::Dismissed)
            {
                toasts.add_toast(adw::Toast::new(&path.display().to_string()));
            }
        },
    );
}

pub fn switch_row(
    title: &str,
    subtitle: &str,
    active: bool,
    set: impl Fn(bool) + 'static,
) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder()
        .title(title)
        .subtitle(subtitle)
        .active(active)
        .build();
    row.connect_active_notify(move |row| set(row.is_active()));
    row
}

pub fn combo_row(
    title: &str,
    subtitle: &str,
    items: &[&str],
    selected: u32,
    set: impl Fn(u32) + 'static,
) -> adw::ComboRow {
    let row = adw::ComboRow::builder()
        .title(title)
        .subtitle(subtitle)
        .model(&gtk::StringList::new(items))
        .selected(selected)
        .build();
    row.connect_selected_notify(move |row| set(row.selected()));
    row
}

/// The Rosemary builds Butter has installed, to use one without looking for
/// its binary; nothing when Butter has none.
pub fn butter_row(current: &str, pick: impl Fn(String) + 'static) -> Option<adw::ComboRow> {
    let runners = butter::runners();
    if runners.is_empty() {
        return None;
    }
    let mut items = vec!["Choose one".to_string()];
    items.extend(runners.iter().map(|r| r.label()));
    let items: Vec<&str> = items.iter().map(String::as_str).collect();
    let selected = runners
        .iter()
        .position(|r| r.executable.as_os_str() == current)
        .map_or(0, |i| i as u32 + 1);
    let row = combo_row(
        "Rosemary from Butter",
        "A runner Butter installed",
        &items,
        selected,
        move |i| {
            if let Some(runner) = (i as usize).checked_sub(1).and_then(|i| runners.get(i)) {
                pick(runner.executable.to_string_lossy().into_owned());
            }
        },
    );
    Some(row)
}

pub const QUALITIES: &[&str] = &[
    "Roblox's own",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "10",
];
