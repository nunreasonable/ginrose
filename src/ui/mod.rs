use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::config::Config;
use crate::{butter, desktop, flavor, launch, presence, studio};

mod game;
mod play;
mod settings;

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
        let prepared = match launch::prepare(&config, uri.as_deref(), &progress) {
            Ok(prepared) => prepared,
            Err(e) => {
                let _ = tx.send(Message::Failed(e));
                return;
            }
        };
        for warning in &prepared.warnings {
            let _ = tx.send(Message::Warning(
                warning.title.clone(),
                warning.detail.clone(),
            ));
        }
        let child = match launch::spawn(&config, &prepared, uri.as_deref()) {
            Ok(child) => child,
            Err(e) => {
                let _ = tx.send(Message::Failed(e));
                return;
            }
        };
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

pub fn run(launch_uri: Option<String>, force_setup: bool) -> ExitCode {
    let app = adw::Application::builder()
        .application_id(desktop::app_id())
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let uri = Rc::new(launch_uri);
    app.connect_startup(|_| gtk::Window::set_default_icon_name(desktop::app_id()));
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
    app.connect_startup(|_| gtk::Window::set_default_icon_name(desktop::app_id()));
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

pub fn save(config: &Shared) {
    let _ = config.borrow().save();
}

fn main_window(app: &adw::Application) {
    let config: Shared = Rc::new(RefCell::new(Config::load()));
    let toasts = adw::ToastOverlay::new();
    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(
        &play::page(&config, &toasts, app),
        Some("play"),
        "Play",
        "media-playback-start-symbolic",
    );
    stack.add_titled_with_icon(
        &settings::page(&config, &toasts),
        Some("settings"),
        "Settings",
        "emblem-system-symbolic",
    );
    stack.add_titled_with_icon(
        &game::profiles_page(&config, &toasts),
        Some("profiles"),
        "Profiles",
        "view-list-symbolic",
    );
    stack.add_titled_with_icon(
        &game::mods_page(&config, &toasts),
        Some("mods"),
        "Mods",
        "applications-graphics-symbolic",
    );
    let switcher = adw::ViewSwitcher::builder()
        .stack(&stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&switcher));
    toasts.set_child(Some(&stack));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&toasts));
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Ginrose")
        .default_width(720)
        .default_height(640)
        .content(&view)
        .build();
    window.present();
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
pub const PRESENTATIONS: &[&str] = &["mailbox", "immediate", "fifo", "fifo_relaxed"];
