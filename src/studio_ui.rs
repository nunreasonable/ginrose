//! Ginrose Studio's window, with a tab for each subject as Ginrose's: open
//! Studio and its folders, graphics, settings that take whatever the user
//! gives them, and the system.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use serde_json::Value;

use crate::config::Config;
use crate::setup::in_background;
use crate::ui::{Message, Shared, open_path, progress_area, receive, save, start};
use crate::{flags, launch, machine, paths, roblox, rosemary, studio};

/// The name the main window goes by, so a second `ginrose-studio` brings it
/// forward instead of opening another.
const MAIN: &str = "studio-main";

pub fn main_window(app: &adw::Application) {
    if let Some(window) = app.windows().into_iter().find(|w| w.widget_name() == MAIN) {
        window.present();
        return;
    }
    let config: Shared = Rc::new(RefCell::new(Config::load()));
    let toasts = adw::ToastOverlay::new();
    let stack = adw::ViewStack::new();
    let (system_page, controllers) = crate::ui::system::studio_page(&config, &toasts, app);
    let tabs: [(gtk::Widget, &str, &str, &str); 4] = [
        (
            studio_page(&config, &toasts, app),
            "studio",
            "Studio",
            "media-playback-start-symbolic",
        ),
        (
            crate::ui::graphics::studio_page(&config),
            "graphics",
            "Graphics",
            "video-display-symbolic",
        ),
        (
            advanced_page(&config, &toasts),
            "advanced",
            "Advanced",
            "applications-engineering-symbolic",
        ),
        (system_page, "system", "System", "emblem-system-symbolic"),
    ];
    for (page, name, title, icon) in &tabs {
        stack.add_titled_with_icon(page, Some(name), title, icon);
    }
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
    crate::ui::system::offer_update(&config, &toasts);
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Ginrose Studio")
        .default_width(760)
        .default_height(680)
        .content(&view)
        .build();
    window.set_widget_name(MAIN);
    window.add_css_class(crate::ui::theme::MAIN);
    crate::ui::controller::follow(&window, &controllers, |_| {});
    window.present();
}

fn describe() -> String {
    let studio = roblox::installed().map_or("Roblox Studio not installed yet".to_string(), |b| {
        format!("Roblox Studio {}", b.version)
    });
    let rosemary = match rosemary::kind(&Config::load()) {
        Some(kind) => format!("Rosemary {kind}"),
        None => "Rosemary not found".to_string(),
    };
    format!("{studio} · {rosemary}")
}

/// Open a folder of the prefix in the file manager. The prefix is made on the
/// first launch, and making its folders before that would leave Rosemary a
/// half-made one, so until then there is nothing to open.
fn open_folder(widget: &impl IsA<gtk::Widget>, toasts: &adw::ToastOverlay, folder: PathBuf) {
    if !paths::prefix().join("root").is_dir() {
        toasts.add_toast(adw::Toast::new(
            "Open Roblox Studio once first; its folders are made on the first launch",
        ));
        return;
    }
    if let Err(e) = std::fs::create_dir_all(&folder) {
        toasts.add_toast(adw::Toast::new(&e.to_string()));
        return;
    }
    open_path(widget, toasts, folder, false);
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Idle,
    /// Getting Studio ready, or stopping it: the button waits.
    Busy,
    Running,
}

fn show(button: &gtk::Button, state: State) {
    button.set_sensitive(state != State::Busy);
    let running = state == State::Running;
    button.set_label(if running {
        "Stop"
    } else {
        "Open Roblox Studio"
    });
    match running {
        true => {
            button.remove_css_class("suggested-action");
            button.add_css_class("destructive-action");
        }
        false => {
            button.remove_css_class("destructive-action");
            button.add_css_class("suggested-action");
        }
    }
}

/// Close Studio from the button, after asking: unsaved work in it is lost.
fn ask_to_stop(button: &gtk::Button, stop: impl Fn() + 'static) {
    let dialog = adw::AlertDialog::new(
        Some("Stop Roblox Studio?"),
        Some("Studio closes at once, and changes it has not saved are lost."),
    );
    dialog.add_responses(&[("cancel", "Cancel"), ("stop", "Stop")]);
    dialog.set_response_appearance("stop", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.connect_response(None, move |_, response| {
        if response == "stop" {
            stop();
        }
    });
    dialog.present(button.root().as_ref());
}

fn studio_page(config: &Shared, toasts: &adw::ToastOverlay, app: &adw::Application) -> gtk::Widget {
    let status = adw::StatusPage::builder().title("Ginrose Studio").build();
    status.set_paintable(crate::setup::logo(128).paintable().as_ref());
    let button = gtk::Button::with_label("Open Roblox Studio");
    button.add_css_class("pill");
    button.set_halign(gtk::Align::Center);
    let (progress, bar, line) = progress_area();
    line.set_selectable(false);

    let folders = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    folders.set_halign(gtk::Align::Center);
    let plugins = gtk::Button::with_label("Plugins folder");
    let documents = gtk::Button::with_label("Documents");
    let logs = gtk::Button::with_label("Open logs");
    for b in [&plugins, &documents, &logs] {
        b.add_css_class("flat");
        folders.append(b);
    }
    plugins.set_tooltip_text(Some("Where Studio loads your local plugins from"));
    documents.set_tooltip_text(Some(
        "The prefix's Documents folder, with Studio's autosaves",
    ));

    let banners = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.set_halign(gtk::Align::Center);
    column.set_width_request(380);
    column.append(&button);
    column.append(&progress);
    column.append(&folders);
    column.append(&banners);
    column.append(&crate::ui::system::uninstall_button(toasts, app));
    status.set_child(Some(&column));
    let state = Rc::new(Cell::new(State::Idle));

    // Each time the tab is shown: what is installed now, whether a Studio
    // started elsewhere is running, and the warnings for the settings as
    // they are now.
    {
        let (config, button, banners, state) = (
            config.clone(),
            button.clone(),
            banners.clone(),
            state.clone(),
        );
        status.connect_map(move |status| {
            status.set_description(Some(&describe()));
            if state.get() != State::Busy {
                state.set(match launch::running_builds().is_empty() {
                    true => State::Idle,
                    false => State::Running,
                });
            }
            show(&button, state.get());
            while let Some(child) = banners.first_child() {
                banners.remove(&child);
            }
            for warning in machine::check(&config.borrow(), None) {
                let banner = adw::Banner::new(&format!("{}: {}", warning.title, warning.detail));
                banner.set_revealed(true);
                banners.append(&banner);
            }
        });
    }
    {
        let toasts = toasts.clone();
        plugins.connect_clicked(move |b| open_folder(b, &toasts, paths::studio_plugins()));
    }
    {
        let toasts = toasts.clone();
        documents.connect_clicked(move |b| open_folder(b, &toasts, paths::guest_documents()));
    }
    {
        let toasts = toasts.clone();
        logs.connect_clicked(move |b| {
            let dir = paths::logs_dir();
            let _ = std::fs::create_dir_all(&dir);
            open_path(b, &toasts, dir, false);
        });
    }

    let config = config.clone();
    let toasts = toasts.clone();
    let app = app.clone();
    let page = status.clone();
    let launches = Rc::new(Cell::new(0u32));
    button.connect_clicked(move |button| {
        if state.get() == State::Running {
            let (bar, line, state) = (bar.clone(), line.clone(), state.clone());
            let target = button.clone();
            ask_to_stop(button, move || {
                state.set(State::Busy);
                show(&target, State::Busy);
                let (button, line_done, state) = (target.clone(), line.clone(), state.clone());
                in_background(
                    &bar,
                    &line,
                    |progress| {
                        progress("Stopping Roblox Studio", None);
                        launch::stop_running();
                        Ok(())
                    },
                    move |_: Result<(), String>| {
                        line_done.set_text("");
                        state.set(State::Idle);
                        show(&button, State::Idle);
                    },
                );
            });
            return;
        }
        state.set(State::Busy);
        show(button, State::Busy);
        bar.set_visible(true);
        // A launch stopped from here may say it ended after the next began.
        launches.set(launches.get() + 1);
        let this = launches.get();
        let current = {
            let launches = launches.clone();
            move || launches.get() == this
        };
        let hold = Rc::new(RefCell::new(Some(app.hold())));
        let (bar, line, toasts, page) = (bar.clone(), line.clone(), toasts.clone(), page.clone());
        let ended = {
            let (bar, line, button, state) =
                (bar.clone(), line.clone(), button.clone(), state.clone());
            let current = current.clone();
            move |text: &str| {
                hold.borrow_mut().take();
                if !current() {
                    return;
                }
                bar.set_visible(false);
                line.set_text(text);
                state.set(State::Idle);
                show(&button, State::Idle);
            }
        };
        let (button, state) = (button.clone(), state.clone());
        receive(
            start(config.borrow().clone(), None),
            move |message| match message {
                _ if !current() && !matches!(message, Message::Failed(_) | Message::Exited) => {}
                Message::Progress(text, fraction) => {
                    line.set_text(&text);
                    match fraction {
                        Some(f) => bar.set_fraction(f),
                        None => bar.pulse(),
                    }
                }
                Message::Warning(title, text) => {
                    toasts.add_toast(adw::Toast::new(&format!("{title}: {text}")))
                }
                Message::Started(_) => {
                    bar.set_visible(false);
                    line.set_text("Roblox Studio is running");
                    state.set(State::Running);
                    show(&button, State::Running);
                    page.set_description(Some(&describe()));
                }
                Message::Visible => {}
                Message::Failed(e) => ended(&e),
                // Studio closed; another started from a link may still run.
                Message::Exited => ended(""),
            },
        );
    });
    crate::ui::theme::with_background(&status)
}

/// A group of `name = value` rows, each with a button that removes it, kept
/// in step with the config by `refresh`.
struct KeyedList {
    group: adw::PreferencesGroup,
    rows: RefCell<Vec<adw::ActionRow>>,
    items: Box<dyn Fn() -> Vec<(String, String)>>,
    remove: Rc<dyn Fn(&str)>,
}

impl KeyedList {
    fn refresh(&self) {
        for row in self.rows.borrow_mut().drain(..) {
            self.group.remove(&row);
        }
        for (name, value) in (self.items)() {
            let row = adw::ActionRow::builder()
                .title(&name)
                .subtitle(&value)
                .use_markup(false)
                .subtitle_selectable(true)
                .build();
            let delete = gtk::Button::from_icon_name("user-trash-symbolic");
            delete.set_valign(gtk::Align::Center);
            delete.add_css_class("flat");
            delete.set_tooltip_text(Some("Remove"));
            let (remove, group, row_ref) = (self.remove.clone(), self.group.clone(), row.clone());
            delete.connect_clicked(move |_| {
                remove(&name);
                group.remove(&row_ref);
            });
            row.add_suffix(&delete);
            self.group.add(&row);
            self.rows.borrow_mut().push(row);
        }
    }
}

fn flag_text(value: &Value) -> String {
    match value {
        Value::String(text) => format!("\"{text}\""),
        other => other.to_string(),
    }
}

fn advanced_page(config: &Shared, toasts: &adw::ToastOverlay) -> gtk::Widget {
    let page = adw::PreferencesPage::new();

    // FastFlags.
    let flags_group = adw::PreferencesGroup::builder()
        .title("FastFlags")
        .description("Any flag, written as given into Studio's ClientAppSettings.json before each launch; Studio reads it as it starts")
        .build();
    let paste = gtk::Button::with_label("Paste JSON");
    paste.set_valign(gtk::Align::Center);
    paste.add_css_class("flat");
    paste.set_tooltip_text(Some("Add every flag of a JSON list on the clipboard"));
    flags_group.set_header_suffix(Some(&paste));
    let add_flag = adw::EntryRow::builder()
        .title("Add a flag: Name=Value")
        .show_apply_button(true)
        .build();
    flags_group.add(&add_flag);
    let flag_list = Rc::new(KeyedList {
        group: flags_group.clone(),
        rows: RefCell::default(),
        items: Box::new({
            let config = config.clone();
            move || {
                config
                    .borrow()
                    .flags
                    .iter()
                    .map(|(name, value)| (name.clone(), flag_text(value)))
                    .collect()
            }
        }),
        remove: Rc::new({
            let config = config.clone();
            move |name: &str| {
                config.borrow_mut().flags.remove(name);
                save(&config);
            }
        }),
    });
    flag_list.refresh();
    let add_flags = {
        let (config, flag_list) = (config.clone(), flag_list.clone());
        move |new: BTreeMap<String, Value>| {
            config.borrow_mut().flags.extend(new);
            save(&config);
            flag_list.refresh();
        }
    };
    {
        let (toasts, add_flags) = (toasts.clone(), add_flags.clone());
        add_flag.connect_apply(move |entry| match flags::parse_entry(&entry.text()) {
            Some((name, value)) => {
                entry.set_text("");
                add_flags(BTreeMap::from([(name, value)]));
            }
            None => toasts.add_toast(adw::Toast::new("Write it as Name=Value")),
        });
    }
    {
        let toasts = toasts.clone();
        paste.connect_clicked(move |button| {
            let (toasts, add_flags) = (toasts.clone(), add_flags.clone());
            button
                .clipboard()
                .read_text_async(None::<&gio::Cancellable>, move |result| {
                    let text = result
                        .ok()
                        .flatten()
                        .map(|t| t.to_string())
                        .unwrap_or_default();
                    match flags::parse_json(&text) {
                        Ok(new) => {
                            let count = new.len();
                            add_flags(new);
                            toasts.add_toast(adw::Toast::new(&format!("Added {count} flags")));
                        }
                        Err(e) => toasts.add_toast(adw::Toast::new(&format!("Clipboard: {e}"))),
                    }
                });
        });
    }
    page.add(&flags_group);

    // Environment.
    let env_group = adw::PreferencesGroup::builder()
        .title("Environment")
        .description("Set for Rosemary and Studio after Ginrose Studio's own variables, so these win. Nothing is filtered: ROSEMARY_*, DYLD_*, LD_* and Vulkan layers all go through")
        .build();
    let add_var = adw::EntryRow::builder()
        .title("Add a variable: NAME=value")
        .show_apply_button(true)
        .build();
    env_group.add(&add_var);
    let env_list = Rc::new(KeyedList {
        group: env_group.clone(),
        rows: RefCell::default(),
        items: Box::new({
            let config = config.clone();
            move || {
                config
                    .borrow()
                    .extra_env
                    .iter()
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect()
            }
        }),
        remove: Rc::new({
            let config = config.clone();
            move |name: &str| {
                config.borrow_mut().extra_env.remove(name);
                save(&config);
            }
        }),
    });
    env_list.refresh();
    {
        let (config, toasts) = (config.clone(), toasts.clone());
        add_var.connect_apply(move |entry| {
            let text = entry.text();
            match text.split_once('=') {
                Some((name, value))
                    if !name.trim().is_empty() && !name.trim().contains(['=', '\0']) =>
                {
                    config
                        .borrow_mut()
                        .extra_env
                        .insert(name.trim().to_string(), value.to_string());
                    save(&config);
                    entry.set_text("");
                    env_list.refresh();
                }
                _ => toasts.add_toast(adw::Toast::new("Write it as NAME=value")),
            }
        });
    }
    page.add(&env_group);

    // Launch wrapper.
    let wrapper_group = adw::PreferencesGroup::builder()
        .title("Launch wrapper")
        .description("A command Rosemary is started through, such as gamescope -f -- or prime-run. Split like a shell would; blank starts Rosemary directly")
        .build();
    let wrapper = adw::EntryRow::builder()
        .title("Command")
        .text(studio::join_args(&config.borrow().launch_wrapper))
        .show_apply_button(true)
        .build();
    {
        let (config, toasts) = (config.clone(), toasts.clone());
        wrapper.connect_apply(move |row| match studio::split_args(&row.text()) {
            Ok(list) => {
                config.borrow_mut().launch_wrapper = list;
                save(&config);
                toasts.add_toast(adw::Toast::new("Saved; it takes effect on the next launch"));
            }
            Err(e) => toasts.add_toast(adw::Toast::new(&e)),
        });
    }
    wrapper_group.add(&wrapper);
    page.add(&wrapper_group);

    // Launch arguments.
    let args_group = adw::PreferencesGroup::builder()
        .title("Launch arguments")
        .description("Passed to Studio after the app, split like a shell would")
        .build();
    let args = adw::EntryRow::builder()
        .title("Arguments")
        .text(studio::join_args(&config.borrow().launch_args))
        .show_apply_button(true)
        .build();
    {
        let (config, toasts) = (config.clone(), toasts.clone());
        args.connect_apply(move |row| match studio::split_args(&row.text()) {
            Ok(list) => {
                config.borrow_mut().launch_args = list;
                save(&config);
                toasts.add_toast(adw::Toast::new("Saved; it takes effect on the next launch"));
            }
            Err(e) => toasts.add_toast(adw::Toast::new(&e)),
        });
    }
    args_group.add(&args);
    page.add(&args_group);

    page.upcast()
}
