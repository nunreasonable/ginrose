//! The first-run setup: Rosemary, Roblox, the GPU, Discord, Rosemary's own
//! settings and the desktop, one page each, then the launcher. Ginrose Studio's has the
//! same pages for Roblox Studio, without Discord and Rosemary's settings, which
//! its Advanced tab has.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::config::Config;
use crate::flavor::Flavor;
use crate::{desktop, flavor, integrity, paths, roblox, rosemary};

const LOGO: &[u8] = include_bytes!("../assets/icons/256.png");
/// The logo with snow and a hat, for the launcher in December; the app icon
/// stays the same.
const DECEMBER_LOGO: &[u8] = include_bytes!("../assets/ginrose-december.png");
const ARTHEMIS_LOGO: &[u8] = include_bytes!("../assets/arthemis-icons/256.png");
const STUDIO_LOGO: &[u8] = include_bytes!("../assets/studio-icons/256.png");
const STUDIO_WORDMARK: &[u8] = include_bytes!("../assets/ginrose-studio-wordmark.png");

fn image(bytes: &'static [u8]) -> gtk::Image {
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)).ok();
    gtk::Image::from_paintable(texture.as_ref())
}

pub fn logo(size: i32) -> gtk::Image {
    let image = image(match flavor::current() {
        Flavor::Studio => STUDIO_LOGO,
        Flavor::Arthemis => ARTHEMIS_LOGO,
        Flavor::Player if crate::ui::theme::december() => DECEMBER_LOGO,
        Flavor::Player => LOGO,
    });
    image.set_pixel_size(size);
    image
}

/// Ginrose Studio's mark with "STUDIO" under it, for its welcome page.
pub fn studio_wordmark(height: i32) -> gtk::Picture {
    let picture = match gdk::Texture::from_bytes(&glib::Bytes::from_static(STUDIO_WORDMARK)) {
        Ok(texture) => gtk::Picture::for_paintable(&texture),
        Err(_) => gtk::Picture::new(),
    };
    picture.set_can_shrink(true);
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_size_request(-1, height);
    picture
}

fn page(title: &str, text: &str) -> (gtk::Box, gtk::Box) {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 18);
    outer.set_valign(gtk::Align::Center);
    outer.set_margin_start(36);
    outer.set_margin_end(36);
    outer.set_margin_top(24);
    outer.set_margin_bottom(24);
    let heading = gtk::Label::new(Some(title));
    heading.add_css_class("title-1");
    let body = gtk::Label::new(Some(text));
    body.set_wrap(true);
    body.set_justify(gtk::Justification::Center);
    body.add_css_class("dim-label");
    outer.append(&heading);
    outer.append(&body);
    let inner = gtk::Box::new(gtk::Orientation::Vertical, 12);
    inner.set_halign(gtk::Align::Center);
    inner.set_width_request(380);
    outer.append(&inner);
    (outer, inner)
}

/// Run `work` on a thread, showing its progress in `bar` and `line`, and call
/// `done` with its result on the main loop.
pub fn in_background<T: Send + 'static>(
    bar: &gtk::ProgressBar,
    line: &gtk::Label,
    work: impl FnOnce(&dyn Fn(&str, Option<f64>)) -> Result<T, String> + Send + 'static,
    done: impl FnOnce(Result<T, String>) + 'static,
) {
    enum Step<T> {
        Progress(String, Option<f64>),
        Done(Result<T, String>),
    }
    let (tx, rx) = mpsc::channel::<Step<T>>();
    std::thread::spawn(move || {
        let progress_tx = tx.clone();
        let result = work(&move |text: &str, fraction: Option<f64>| {
            let _ = progress_tx.send(Step::Progress(text.to_string(), fraction));
        });
        let _ = tx.send(Step::Done(result));
    });
    bar.set_visible(true);
    let (bar, line) = (bar.clone(), line.clone());
    let done = RefCell::new(Some(done));
    glib::timeout_add_local(Duration::from_millis(100), move || {
        loop {
            match rx.try_recv() {
                Ok(Step::Progress(text, fraction)) => {
                    line.set_text(&text);
                    match fraction {
                        Some(f) => bar.set_fraction(f),
                        None => bar.pulse(),
                    }
                }
                Ok(Step::Done(result)) => {
                    bar.set_visible(false);
                    if let Some(done) = done.borrow_mut().take() {
                        done(result);
                    }
                    return glib::ControlFlow::Break;
                }
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(_) => return glib::ControlFlow::Break,
            }
        }
    });
}

pub fn window(app: &adw::Application, finished: impl Fn() + 'static) {
    let config = Rc::new(RefCell::new(Config::load()));
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);

    let studio = flavor::is_studio();
    let arthemis = flavor::is_arthemis();
    // A Rosemary that comes with Ginrose is the one to run; downloads are not.
    let shipped = paths::shipped_rosemary().is_some();

    // Welcome.
    let (welcome, inner) = match studio {
        false if arthemis => page(
            "Welcome to Ginrose Arthemis",
            "Ginrose Arthemis is the testing launcher: it runs the newest, unstable builds of Ginrose and its Rosemary before anyone else gets them. It can break, crash or lose settings, so it is not recommended for use. For playing, use Ginrose.",
        ),
        false => page(
            "Welcome to Ginrose",
            "Ginrose runs the official macOS Roblox client on Linux through Rosemary, keeps it up to date and shows your games on Discord. The client itself is never modified.",
        ),
        true => page(
            "Welcome to Ginrose Studio",
            "Ginrose Studio runs the official macOS Roblox Studio on Linux through Rosemary and keeps it up to date. What runs and how is up to you: any Rosemary, any FastFlag, any environment variable.",
        ),
    };
    match studio {
        false => welcome.prepend(&logo(128)),
        true => welcome.prepend(&studio_wordmark(180)),
    }
    let _ = inner;
    stack.add_named(&welcome, Some("welcome"));

    // Rosemary.
    let (rosemary_page, inner) = match (studio, shipped) {
        (false, _) if arthemis => page(
            "Rosemary",
            "Rosemary is what runs macOS programs on Linux. Ginrose Arthemis runs only the builds of Ginrose's own: Arthemis, from the dev_unstable branch, with everything new; or Nikkhea, from dev_production, with what already worked in Arthemis.",
        ),
        (false, _) => page(
            "Rosemary",
            "Rosemary is what runs macOS programs on Linux. ginrose-rosemary is Ginrose's own: it has the fixes that are not in the official one yet, more frames and the GPU choice, but needs SDL 3.4 and a recent distro. The official one runs anywhere. You can also use one you have.",
        ),
        (true, false) => page(
            "Rosemary",
            "Rosemary is what runs macOS programs on Linux. Use one you have, or download one. ginrose-rosemary has the fixes Studio needs (drag and drop between its panels, video, a quiet idle loop) but needs SDL 3.4 and a recent distro; the official one runs anywhere.",
        ),
        (true, true) => page(
            "Rosemary",
            "Rosemary is what runs macOS programs on Linux. Ginrose Studio comes with ginrose-rosemary, which has the fixes Studio needs. You can choose another binary instead, here or later in Settings; it has to run on this system, inside the Flatpak if Studio is one.",
        ),
    };
    let found = gtk::Label::new(None);
    found.set_wrap(true);
    let describe_found = {
        let found = found.clone();
        let config = config.clone();
        move || match config.borrow().rosemary_path() {
            Some(path) => found.set_markup(&format!(
                "Using <b>{}</b>",
                glib::markup_escape_text(&path.to_string_lossy())
            )),
            None => found.set_text("No Rosemary found yet"),
        }
    };
    describe_found();
    let choose = gtk::Button::with_label("Choose a Rosemary binary…");
    // Ginrose Arthemis's two buttons are its two channels.
    let (first, second) = match arthemis {
        true => (rosemary::Source::Arthemis, rosemary::Source::Dev),
        false => (rosemary::Source::Ginrose, rosemary::Source::Official),
    };
    let fetch_fork = gtk::Button::with_label(match arthemis {
        true => "Download Arthemis (dev_unstable)",
        false => "Download ginrose-rosemary (recommended)",
    });
    fetch_fork.add_css_class("suggested-action");
    let fetch = gtk::Button::with_label(match arthemis {
        true => "Download Nikkhea (dev_production)",
        false => "Download the official Rosemary",
    });
    let bar = gtk::ProgressBar::new();
    bar.set_visible(false);
    let line = gtk::Label::new(None);
    line.add_css_class("dim-label");
    line.set_wrap(true);
    // Butter's runners, as a list beside the file chooser. Ginrose's Flatpak
    // only runs its own Rosemary.
    let butter = gtk::ListBox::new();
    butter.add_css_class("boxed-list");
    butter.set_selection_mode(gtk::SelectionMode::None);
    butter.set_visible(false);
    if (studio || !shipped) && !arthemis {
        let config = config.clone();
        let describe_found = describe_found.clone();
        let current = config.borrow().rosemary.clone();
        if let Some(row) = crate::ui::butter_row(&current, move |text| {
            config.borrow_mut().rosemary = text;
            let _ = config.borrow().save();
            describe_found();
        }) {
            butter.append(&row);
            butter.set_visible(true);
        }
    }
    for widget in [
        found.upcast_ref::<gtk::Widget>(),
        choose.upcast_ref(),
        butter.upcast_ref(),
        fetch_fork.upcast_ref(),
        fetch.upcast_ref(),
        bar.upcast_ref(),
        line.upcast_ref(),
    ] {
        inner.append(widget);
    }
    if shipped {
        fetch.set_visible(false);
        fetch_fork.set_visible(false);
    }
    if arthemis {
        choose.set_visible(false);
    }
    // The official Rosemary is released only as a Linux AppImage; Ginrose's
    // build is released for FreeBSD too. Neither runs on OpenBSD yet.
    if cfg!(target_os = "freebsd") && !arthemis {
        fetch.set_visible(false);
    }
    if cfg!(target_os = "openbsd") {
        fetch.set_visible(false);
        fetch_fork.set_visible(false);
        line.set_text("Rosemary does not run on OpenBSD yet, so Roblox cannot be played here.");
    }
    {
        let config = config.clone();
        let describe_found = describe_found.clone();
        choose.connect_clicked(move |button| {
            let dialog = gtk::FileDialog::builder().title("Choose Rosemary").build();
            let config = config.clone();
            let describe_found = describe_found.clone();
            let window = button.root().and_downcast::<gtk::Window>();
            dialog.open(window.as_ref(), None::<&gio::Cancellable>, move |result| {
                if let Ok(file) = result
                    && let Some(path) = file.path()
                {
                    config.borrow_mut().rosemary = path.to_string_lossy().into_owned();
                    let _ = config.borrow().save();
                    describe_found();
                }
            });
        });
    }
    for (button, source) in [(fetch.clone(), second), (fetch_fork.clone(), first)] {
        let config = config.clone();
        let describe_found = describe_found.clone();
        let (bar, line) = (bar.clone(), line.clone());
        let both = [fetch.clone(), fetch_fork.clone()];
        button.connect_clicked(move |_| {
            for b in &both {
                b.set_sensitive(false);
            }
            let config = config.clone();
            let describe_found = describe_found.clone();
            let (both, line_done) = (both.clone(), line.clone());
            in_background(
                &bar,
                &line,
                move |progress| rosemary::download(source, None, progress),
                move |result| {
                    for b in &both {
                        b.set_sensitive(true);
                    }
                    match result {
                        Ok(_) => {
                            config.borrow_mut().rosemary.clear();
                            let _ = config.borrow().save();
                            line_done.set_text("Rosemary is ready");
                        }
                        Err(e) => line_done.set_text(&e),
                    }
                    describe_found();
                },
            );
        });
    }
    stack.add_named(&rosemary_page, Some("rosemary"));

    // Roblox.
    let (roblox_page, inner) = match studio {
        false => page(
            "Roblox",
            "Ginrose downloads the macOS client straight from Roblox (about 150 MB). You can also skip this; it downloads on the first Play.",
        ),
        true => page(
            "Roblox Studio",
            "Ginrose Studio downloads the macOS Roblox Studio straight from Roblox (about 600 MB, 1.1 GB unpacked). You can also skip this; it downloads the first time you open Studio.",
        ),
    };
    let client = flavor::current().client();
    let get = gtk::Button::with_label(&format!("Download {client} now"));
    get.add_css_class("suggested-action");
    let bar = gtk::ProgressBar::new();
    bar.set_visible(false);
    let line = gtk::Label::new(
        roblox::installed()
            .map(|b| format!("{client} {} is installed", b.version))
            .as_deref(),
    );
    line.add_css_class("dim-label");
    line.set_wrap(true);
    inner.append(&get);
    inner.append(&bar);
    inner.append(&line);
    {
        let (bar, line) = (bar.clone(), line.clone());
        get.connect_clicked(move |button| {
            button.set_sensitive(false);
            let (button, line_done) = (button.clone(), line.clone());
            in_background(
                &bar,
                &line,
                |progress| roblox::ensure(true, progress),
                move |result| {
                    button.set_sensitive(true);
                    line_done.set_text(&match result {
                        Ok(build) => format!("{client} {} is installed", build.version),
                        Err(e) => e,
                    });
                },
            );
        });
    }
    stack.add_named(&roblox_page, Some("roblox"));

    // Graphics, only when there is a GPU to choose. The choice is read at the
    // end, as the other pages' are.
    let (graphics_page, inner) = page(
        "Graphics",
        "This machine has more than one GPU. Automatic lets Rosemary choose, a dedicated GPU first; you can change it later in Graphics.",
    );
    let saved = config.borrow().gpu.clone();
    let gpu = Rc::new(RefCell::new(saved.clone()));
    let group = adw::PreferencesGroup::new();
    {
        let gpu = gpu.clone();
        group.add(&crate::ui::graphics::gpu_row(&saved, move |id| {
            *gpu.borrow_mut() = id.to_string()
        }));
    }
    inner.append(&group);
    stack.add_named(&graphics_page, Some("graphics"));
    let many_gpus = !studio && crate::gpu::list().len() > 1;

    // Discord.
    let (discord_page, inner) = page(
        "Discord",
        "Show the game you are in on your Discord profile, with its icon and how long you have been playing. Discord has to be open for it to appear.",
    );
    let group = adw::PreferencesGroup::new();
    let enabled = adw::SwitchRow::builder()
        .title("Show on Discord")
        .active(config.borrow().discord.enabled)
        .build();
    group.add(&enabled);
    inner.append(&group);
    stack.add_named(&discord_page, Some("discord"));

    // Server region.
    let (region_page, inner) = page(
        "Server region",
        "Show where the Roblox server you join is, for a few seconds over the game. Finding them asks ipinfo.io about the server's address, which also lets ipinfo.io see yours. It works with Ginrose's own Rosemary.",
    );
    let group = adw::PreferencesGroup::new();
    let region = adw::SwitchRow::builder()
        .title("Show the server's region")
        .active(config.borrow().region_badge)
        .build();
    let position = adw::ComboRow::builder()
        .title("Position")
        .model(&gtk::StringList::new(
            &crate::region::POSITIONS.map(|(_, label)| label),
        ))
        .selected(crate::region::position_index(
            &config.borrow().region_position,
        ))
        .build();
    group.add(&region);
    group.add(&position);
    inner.append(&group);
    stack.add_named(&region_page, Some("region"));

    // Advanced: Rosemary's settings, by switch or in the settings file. The
    // file can change under the setup while it is open in an editor, so the
    // setup reads it again before each change and on each page, and never
    // saves over a file it cannot read.
    let (advanced_page, inner) = page(
        "Advanced",
        "Optional. Rosemary settings that stay off unless asked for, and take effect the next time Roblox opens. Later they are in System, Input and window, and in Graphics, Performance. Any other setting Rosemary allows goes in the settings file, under extra_env.",
    );
    let group = adw::PreferencesGroup::new();
    let switches: Vec<adw::SwitchRow> = crate::ui::SWITCH_TEXT
        .iter()
        .map(|(title, subtitle)| {
            let row = adw::SwitchRow::builder()
                .title(*title)
                .subtitle(*subtitle)
                .build();
            group.add(&row);
            row
        })
        .collect();
    let file_row = adw::ActionRow::builder()
        .title("Settings file")
        .subtitle(paths::config_file().to_string_lossy())
        .subtitle_selectable(true)
        .build();
    let edit = gtk::Button::with_label("Edit");
    edit.set_valign(gtk::Align::Center);
    file_row.add_suffix(&edit);
    group.add(&file_row);
    let status = gtk::Label::new(None);
    status.set_wrap(true);
    status.add_css_class("error");
    inner.append(&group);
    inner.append(&status);
    // A switch is on when the file has its variable set to its value. A switch
    // that already shows what the last good read of the file holds has nothing
    // to change, which is also what keeps setting it from here from looping.
    let set_in = |config: &Config, index: usize| config.switches()[index];
    let reread = {
        let (config, switches, status) = (config.clone(), switches.clone(), status.clone());
        move || -> bool {
            match Config::read() {
                Ok(read) => {
                    let refused: Vec<&str> = read
                        .extra_env
                        .keys()
                        .filter(|name| !integrity::user_variable_allowed(name))
                        .map(String::as_str)
                        .collect();
                    status.set_text(&match refused.as_slice() {
                        [] => String::new(),
                        names => format!(
                            "Roblox will not open while the settings file has {}: Ginrose does not pass on what can load code into Roblox, or Rosemary settings that are its own to set.",
                            names.join(", ")
                        ),
                    });
                    *config.borrow_mut() = read;
                    for (index, row) in switches.iter().enumerate() {
                        row.set_active(set_in(&config.borrow(), index));
                    }
                    true
                }
                Err(e) => {
                    status.set_text(&format!("{e}. Nothing is saved until it is fixed."));
                    false
                }
            }
        }
    };
    for (index, row) in switches.iter().enumerate() {
        let (config, status, reread) = (config.clone(), status.clone(), reread.clone());
        row.connect_active_notify(move |row| {
            if row.is_active() == set_in(&config.borrow(), index) {
                return;
            }
            let saved = Config::read()
                .map_err(|e| format!("{e}. Nothing is saved until it is fixed."))
                .and_then(|mut read| {
                    *read.switches_mut()[index] = row.is_active();
                    read.save()
                        .map_err(|e| format!("Could not save the settings: {e}"))
                });
            match saved {
                // The other switches show what was in the file too.
                Ok(()) => {
                    reread();
                }
                Err(e) => {
                    status.set_text(&e);
                    row.set_active(set_in(&config.borrow(), index));
                }
            }
        });
    }
    {
        let (config, status) = (config.clone(), status.clone());
        edit.connect_clicked(move |button| {
            // The file is there to open even before anything was saved.
            if !paths::config_file().exists()
                && let Err(e) = config.borrow().save()
            {
                status.set_text(&format!("Could not save the settings: {e}"));
                return;
            }
            // Asked each time: .json often opens in a browser by default.
            let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(paths::config_file())));
            launcher.set_always_ask(true);
            let status = status.clone();
            launcher.launch(
                button.root().and_downcast::<gtk::Window>().as_ref(),
                None::<&gio::Cancellable>,
                move |result| {
                    if let Err(e) = result
                        && !e.matches(gtk::DialogError::Dismissed)
                    {
                        status.set_text(&format!("Could not open the settings file: {e}"));
                    }
                },
            );
        });
    }
    stack.add_named(&advanced_page, Some("advanced"));

    // Desktop.
    let (desktop_page, inner) = match studio {
        false => page(
            "Almost done",
            "Ginrose adds itself to your app menu. It can also open the Play buttons on roblox.com.",
        ),
        true => page(
            "Almost done",
            "Ginrose Studio adds itself to your app menu. It can also open \"Edit in Studio\" on roblox.com, and has to for Studio's browser login to come back to it.",
        ),
    };
    let group = adw::PreferencesGroup::new();
    let links = adw::SwitchRow::builder()
        .title(match studio {
            false => "Open Roblox links with Ginrose",
            true => "Open Studio links with Ginrose Studio",
        })
        .subtitle("Takes them over from whatever opens them now")
        .active(true)
        .build();
    if crate::paths::in_flatpak() {
        let hint = gtk::Label::new(Some(match studio {
            false => {
                "If another app opens the Play buttons on roblox.com, run this once in a terminal to hand them to Ginrose:"
            }
            true => {
                "If another app opens Studio's links, run this once in a terminal to hand them to Ginrose Studio:"
            }
        }));
        hint.set_wrap(true);
        hint.set_xalign(0.0);
        let command = gtk::Label::new(Some(&desktop::host_default_command()));
        command.set_selectable(true);
        command.set_wrap(true);
        command.set_xalign(0.0);
        command.add_css_class("monospace");
        inner.append(&hint);
        inner.append(&command);
    } else {
        group.add(&links);
        inner.append(&group);
    }
    stack.add_named(&desktop_page, Some("desktop"));

    let mut pages: Vec<&str> = match (studio, shipped) {
        (true, _) => vec!["welcome", "rosemary", "roblox", "desktop"],
        (false, true) => vec![
            "welcome", "roblox", "discord", "region", "advanced", "desktop",
        ],
        (false, false) => vec![
            "welcome", "rosemary", "roblox", "discord", "region", "advanced", "desktop",
        ],
    };
    if many_gpus {
        let after_roblox = pages.iter().position(|p| *p == "roblox").unwrap() + 1;
        pages.insert(after_roblox, "graphics");
    }
    let pages = Rc::new(pages);
    let index = Rc::new(Cell::new(0usize));
    let back = gtk::Button::with_label("Back");
    let next = gtk::Button::with_label("Next");
    next.add_css_class("suggested-action");
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    header.pack_start(&back);
    header.pack_end(&next);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&stack));
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(format!("Set up {}", flavor::current().name()))
        .default_width(560)
        .default_height(560)
        .content(&view)
        .build();
    let show = {
        let (stack, back, next, index) = (stack.clone(), back.clone(), next.clone(), index.clone());
        let (reread, pages) = (reread.clone(), pages.clone());
        move || {
            let i = index.get();
            // Whatever was written in the file meanwhile is kept.
            if !studio {
                reread();
            }
            stack.set_visible_child_name(pages[i]);
            back.set_sensitive(i > 0);
            next.set_label(if i + 1 == pages.len() {
                "Finish"
            } else {
                "Next"
            });
        }
    };
    show();
    {
        let (index, show) = (index.clone(), show.clone());
        back.connect_clicked(move |_| {
            index.set(index.get().saturating_sub(1));
            show();
        });
    }
    let finished = Rc::new(finished);
    {
        let window = window.clone();
        next.connect_clicked(move |_| {
            if index.get() + 1 < pages.len() {
                index.set(index.get() + 1);
                show();
                return;
            }
            if !studio && !reread() {
                index.set(pages.iter().position(|p| *p == "advanced").unwrap());
                show();
                return;
            }
            {
                let mut c = config.borrow_mut();
                c.discord.enabled = enabled.is_active();
                c.region_badge = region.is_active();
                c.region_position = crate::region::position_name(position.selected()).to_string();
                if many_gpus && *gpu.borrow() != c.gpu {
                    c.gpu = gpu.borrow().clone();
                    c.nvidia_only = false;
                }
                c.setup_done = true;
            }
            let _ = config.borrow().save();
            if let Err(e) = desktop::install(links.is_active()) {
                eprintln!("{}: {e}", flavor::current().command());
            }
            window.close();
            finished();
        });
    }
    window.present();
}
