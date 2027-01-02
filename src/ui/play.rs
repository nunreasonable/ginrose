//! The Play section: what is installed, the button that starts Roblox and stops
//! it, and what would get in the way.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use super::{Message, Shared, open_path, receive, start, theme};
use crate::config::Config;
use crate::{launch, machine, paths, roblox, rosemary};

#[derive(Clone, Copy, PartialEq)]
enum State {
    Idle,
    /// Getting Roblox ready, or stopping it: the button waits.
    Busy,
    Running,
}

fn describe() -> String {
    let roblox = roblox::installed().map_or("Roblox not installed yet".to_string(), |b| {
        format!("Roblox {}", b.version)
    });
    let rosemary = match rosemary::kind(&Config::load()) {
        Some(kind) => format!("Rosemary {kind}"),
        None => "Rosemary not found".to_string(),
    };
    format!("{roblox} · {rosemary}")
}

fn show(button: &gtk::Button, state: State) {
    button.set_sensitive(state != State::Busy);
    let running = state == State::Running;
    button.set_label(if running { "Stop" } else { "Play" });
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

/// The page, and what starts Roblox as its button does, unless one runs.
pub fn page(
    config: &Shared,
    toasts: &adw::ToastOverlay,
    app: &adw::Application,
) -> (gtk::Widget, impl Fn() + use<>) {
    let status = adw::StatusPage::builder()
        .title(crate::flavor::current().name())
        .build();
    status.set_paintable(crate::setup::logo(128).paintable().as_ref());
    let button = gtk::Button::with_label("Play");
    button.add_css_class("pill");
    // Names for the user's CSS.
    button.add_css_class("play-button");
    button.set_halign(gtk::Align::Center);
    let (progress, bar, line) = super::progress_area();
    line.set_selectable(false);
    let banners = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let logs = gtk::Button::with_label("Open logs");
    logs.add_css_class("flat");
    logs.set_halign(gtk::Align::Center);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.set_halign(gtk::Align::Center);
    column.set_width_request(360);
    column.append(&button);
    column.append(&progress);
    column.append(&banners);
    column.append(&logs);
    status.set_child(Some(&column));
    let state = Rc::new(Cell::new(State::Idle));

    // Each time the page is shown: what is installed now, whether a Roblox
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
        logs.connect_clicked(move |logs| {
            let dir = paths::logs_dir();
            let _ = std::fs::create_dir_all(&dir);
            open_path(logs, &toasts, dir, false);
        });
    }

    let play = {
        let (button, state) = (button.clone(), state.clone());
        move || {
            if state.get() == State::Idle && launch::running_builds().is_empty() {
                button.emit_clicked();
            }
        }
    };
    let config = config.clone();
    let toasts = toasts.clone();
    let app = app.clone();
    let page = status.clone();
    let launches = Rc::new(Cell::new(0u32));
    button.connect_clicked(move |button| {
        let running = state.get() == State::Running;
        state.set(State::Busy);
        show(button, State::Busy);
        if running {
            let (button, line_done, state) = (button.clone(), line.clone(), state.clone());
            crate::setup::in_background(
                &bar,
                &line,
                |progress| {
                    progress("Stopping Roblox", None);
                    launch::stop_running();
                    Ok(())
                },
                move |_: Result<(), String>| {
                    line_done.set_text("");
                    state.set(State::Idle);
                    show(&button, State::Idle);
                },
            );
            return;
        }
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
                Message::Started(profile) => {
                    bar.set_visible(false);
                    line.set_text(&match profile {
                        Some(name) => format!("Roblox is running ({name} profile)"),
                        None => "Roblox is running".to_string(),
                    });
                    state.set(State::Running);
                    show(&button, State::Running);
                    page.set_description(Some(&describe()));
                }
                Message::Visible => {}
                Message::Failed(e) => ended(&e),
                Message::Exited => ended(""),
            },
        );
    });
    status.set_vexpand(true);
    let footer = theme::footer(true);
    footer.set_vexpand(false);
    footer.set_margin_top(0);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.add_css_class("play-page");
    page.append(&status);
    page.append(&footer);
    (theme::with_background(&page), play)
}
