//! The Play tab.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use super::{Message, Shared, receive, start};
use crate::config::Config;
use crate::roblox;

pub fn page(config: &Shared, toasts: &adw::ToastOverlay, app: &adw::Application) -> gtk::Widget {
    let status = adw::StatusPage::builder().title("Ginrose").build();
    status.set_paintable(crate::setup::logo(128).paintable().as_ref());
    let describe = || {
        let roblox = roblox::installed().map_or("Roblox not installed yet".to_string(), |b| {
            format!("Roblox {}", b.version)
        });
        let rosemary = Config::load()
            .rosemary_path()
            .map_or("Rosemary not found".to_string(), |p| {
                format!("Rosemary: {}", p.display())
            });
        format!("{roblox}\n{rosemary}")
    };
    status.set_description(Some(&describe()));
    let button = gtk::Button::with_label("Play");
    button.add_css_class("suggested-action");
    button.add_css_class("pill");
    button.set_halign(gtk::Align::Center);
    let bar = gtk::ProgressBar::new();
    bar.set_visible(false);
    let line = gtk::Label::new(None);
    line.add_css_class("dim-label");
    line.set_wrap(true);
    let banners = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.set_halign(gtk::Align::Center);
    column.set_width_request(360);
    column.append(&button);
    column.append(&bar);
    column.append(&line);
    column.append(&banners);
    status.set_child(Some(&column));
    for warning in crate::machine::check(&config.borrow(), None) {
        let banner = adw::Banner::new(&format!("{}: {}", warning.title, warning.detail));
        banner.set_revealed(true);
        banners.append(&banner);
    }
    let config = config.clone();
    let toasts = toasts.clone();
    let app = app.clone();
    let page = status.clone();
    button.connect_clicked(move |button| {
        button.set_sensitive(false);
        bar.set_visible(true);
        let hold = Rc::new(RefCell::new(Some(app.hold())));
        let (button, bar, line, toasts, status) = (
            button.clone(),
            bar.clone(),
            line.clone(),
            toasts.clone(),
            page.clone(),
        );
        receive(
            start(config.borrow().clone(), None),
            move |message| match message {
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
                    status.set_description(Some(&describe()));
                }
                Message::Visible => {}
                Message::Failed(e) => {
                    bar.set_visible(false);
                    line.set_text(&e);
                    button.set_sensitive(true);
                    hold.borrow_mut().take();
                }
                Message::Exited => {
                    line.set_text("");
                    button.set_sensitive(true);
                    hold.borrow_mut().take();
                }
            },
        );
    });
    status.upcast()
}
