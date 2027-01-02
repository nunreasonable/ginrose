//! Ginrose's window: the bar at the left, the search in the header, and a
//! page for each section.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};

use super::page::Page;
use super::rail::{self, Rail};
use super::search::{self, Place, Search};
use super::{
    Shared, appearance, controller, game, graphics, integrations, play, save, system, theme,
};
use crate::flavor;

/// Narrower than this, the bar at the left shows only icons.
const NARROW: &str = "max-width: 760sp";

struct Section {
    id: &'static str,
    name: &'static str,
    /// An SVG path, 20 by 20.
    icon: &'static str,
    /// None for Play, which has no settings.
    page: Option<Rc<Page>>,
}

fn section(
    id: &'static str,
    name: &'static str,
    icon: &'static str,
    lead: &str,
    groups: Vec<adw::PreferencesGroup>,
) -> Section {
    Section {
        id,
        name,
        icon,
        page: Some(Page::new(name, lead, groups)),
    }
}

/// The sections, and the row that names the controllers.
fn sections(
    config: &Shared,
    toasts: &adw::ToastOverlay,
    app: &adw::Application,
) -> (Vec<Section>, adw::ActionRow) {
    let [picture, frames] = graphics::sections(config);
    let (controls, controllers) = system::controls(config);
    let sections = vec![
        Section {
            id: "play",
            name: "Play",
            icon: "M6 4v12l10-6z",
            page: None,
        },
        section(
            "picture",
            "Picture",
            "M4 4h12a1.5 1.5 0 0 1 1.5 1.5v7a1.5 1.5 0 0 1-1.5 1.5h-12a1.5 1.5 0 0 1-1.5-1.5v-7a1.5 1.5 0 0 1 1.5-1.5zM7 17h6",
            "How the game looks, and what draws it.",
            picture,
        ),
        section(
            "frames",
            "Frame rate",
            "M4 15a7.5 7.5 0 1 1 12 0M10 11l3.5-4",
            "How many frames you see, and what the CPU does for them.",
            frames,
        ),
        section(
            "screen",
            "On screen",
            "M4 3.5h12a1.5 1.5 0 0 1 1.5 1.5v10a1.5 1.5 0 0 1-1.5 1.5h-12a1.5 1.5 0 0 1-1.5-1.5v-10a1.5 1.5 0 0 1 1.5-1.5zM5.5 6.5h4v3h-4z",
            "What Ginrose shows over the game.",
            vec![
                graphics::hud_group(config),
                integrations::region_group(config),
                graphics::mangohud_group(config),
            ],
        ),
        section(
            "controls",
            "Controls and sound",
            "M6 6h8a4 4 0 0 1 4 4c0 5-2.5 5-4.5 2.5h-7C4.5 15 2 15 2 10a4 4 0 0 1 4-4zM5.5 9.5h3M7 8v3M13 9.5h0.01",
            "Keyboard, mouse, controllers and microphone.",
            controls,
        ),
        section(
            "games",
            "Games and files",
            "M3 3h6v6h-6zM11 3h6v6h-6zM3 11h6v6h-6zM11 14h6M14 11v6",
            "Settings for one game, FastFlags and your own files.",
            game::groups(config, toasts),
        ),
        section(
            "links",
            "Discord and links",
            "M8 12a3.5 3.5 0 0 0 5 0l3-3a3.5 3.5 0 0 0-5-5l-1 1M12 8a3.5 3.5 0 0 0-5 0l-3 3a3.5 3.5 0 0 0 5 5l1-1",
            "What your friends see, and what opens Ginrose.",
            vec![
                integrations::discord_group(config, toasts),
                integrations::links_group(toasts),
            ],
        ),
        section(
            "appearance",
            "Appearance",
            "M10 3c3 3.5 5 5.8 5 8.5a5 5 0 0 1-10 0C5 8.8 7 6.5 10 3zM10 16.5v-6",
            "Colors, the plant that grows in the window, and your own CSS.",
            appearance::groups(config, toasts),
        ),
        section(
            "system",
            "System",
            "M3 6h6M13 6h4M3 14h3M10 14h7M13 6a2 2 0 1 1-4 0a2 2 0 1 1 4 0zM10 14a2 2 0 1 1-4 0a2 2 0 1 1 4 0z",
            "Updates, windows and help.",
            system::groups(config, toasts, app),
        ),
    ];
    (sections, controllers)
}

/// Every setting showing now, for the search.
fn places(sections: &[Section]) -> Vec<Place> {
    let mut places = Vec::new();
    for (section, of) in sections.iter().enumerate() {
        for (group, widget) in of
            .page
            .iter()
            .flat_map(|page| page.groups.iter().enumerate())
        {
            for row in search::rows(widget.upcast_ref()) {
                places.push(Place {
                    section,
                    section_name: of.name,
                    icon: of.icon,
                    group,
                    group_name: widget.title().into(),
                    row,
                });
            }
        }
    }
    places
}

pub fn window(
    app: &adw::Application,
    config: &Shared,
    toasts: &adw::ToastOverlay,
) -> adw::ApplicationWindow {
    let (play_page, play) = play::page(config, toasts, app);
    let (sections, controllers) = sections(config, toasts, app);
    let sections = Rc::new(sections);
    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::SlideUpDown)
        .transition_duration(240)
        .hexpand(true)
        .build();
    for section in sections.iter() {
        let page = section.page.as_ref();
        let widget = page.map_or(&play_page, |page| page.widget.upcast_ref());
        stack.add_named(widget, Some(section.id));
    }

    let entries: Vec<rail::Entry> = sections
        .iter()
        .map(|section| rail::Entry {
            name: section.name,
            icon: section.icon,
            groups: section
                .page
                .iter()
                .flat_map(|page| &page.groups)
                .map(|group| group.title().into())
                .collect(),
        })
        .collect();
    // The section on screen, by its place in the list.
    let current = {
        let sections = sections.clone();
        move |stack: &gtk::Stack| {
            let name = stack.visible_child_name().unwrap_or_default();
            sections.iter().position(|section| section.id == name)
        }
    };
    let rail = {
        let (to_section, to_group) = (stack.clone(), stack.clone());
        let (of_section, of_group) = (sections.clone(), sections.clone());
        let current = current.clone();
        Rail::new(
            &entries,
            config.borrow().wide_bar,
            move |i| to_section.set_visible_child_name(of_section[i].id),
            move |i| {
                let page = current(&to_group).and_then(|at| of_group[at].page.as_ref());
                if let Some(page) = page {
                    page.show_group(i);
                }
            },
        )
    };
    {
        let (rail, sections) = (rail.clone(), sections.clone());
        let current = current.clone();
        stack.connect_visible_child_name_notify(move |stack| {
            let Some(at) = current(stack) else { return };
            if let Some(page) = &sections[at].page {
                page.reset();
            }
            rail.set_open(at);
        });
    }
    for (i, section) in sections.iter().enumerate() {
        if let Some(page) = &section.page {
            let (rail, stack, current) = (rail.clone(), stack.clone(), current.clone());
            page.connect_scrolled(move |group| {
                if current(&stack) == Some(i) {
                    rail.set_group(group);
                }
            });
        }
    }

    let search = {
        let (all, of, hinted, stack) = (
            sections.clone(),
            sections.clone(),
            rail.clone(),
            stack.clone(),
        );
        let opened = rail.clone();
        Search::new(
            move || places(&all),
            move |section| hinted.set_hint(section),
            move |place| {
                stack.set_visible_child_name(of[place.section].id);
                if let Some(page) = &of[place.section].page {
                    page.find(place.group, &place.row);
                    opened.set_group(place.group);
                }
            },
        )
    };

    let toggle = gtk::Button::from_icon_name("sidebar-show-symbolic");
    toggle.set_tooltip_text(Some("Show or hide the names (F9)"));
    let header = adw::HeaderBar::new();
    header.pack_start(&toggle);
    header.set_title_widget(Some(
        &adw::Clamp::builder()
            .maximum_size(440)
            .child(&search.entry)
            .hexpand(true)
            .build(),
    ));
    header.set_centering_policy(adw::CenteringPolicy::Strict);
    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.append(&rail.widget);
    toasts.set_child(Some(&stack));
    body.append(toasts);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    if flavor::is_arthemis() {
        let banner = adw::Banner::new(
            "Ginrose Arthemis runs unstable test builds. NOT RECOMMENDED FOR USE: for playing, use Ginrose",
        );
        banner.set_revealed(true);
        view.add_top_bar(&banner);
    }
    view.set_content(Some(&body));
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(flavor::current().name())
        .default_width(980)
        .default_height(720)
        .width_request(420)
        .height_request(360)
        .content(&view)
        .build();
    window.add_css_class(theme::MAIN);

    // A click beside the results closes them.
    let click = gtk::GestureClick::new();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let search = search.clone();
        click.connect_pressed(move |_, _, _, _| search.close());
    }
    body.add_controller(click);

    let narrow = adw::Breakpoint::new(
        adw::BreakpointCondition::parse(NARROW).expect("the condition is a valid one"),
    );
    {
        let rail = rail.clone();
        narrow.connect_apply(move |_| rail.set_wide(false));
    }
    {
        let (rail, config) = (rail.clone(), config.clone());
        narrow.connect_unapply(move |_| rail.set_wide(config.borrow().wide_bar));
    }
    window.add_breakpoint(narrow);
    {
        let (rail, config, of) = (rail.clone(), config.clone(), window.downgrade());
        toggle.connect_clicked(move |_| {
            let wide = !rail.is_wide();
            rail.set_wide(wide);
            // In a narrow window it is open for now only.
            if of
                .upgrade()
                .is_some_and(|w| w.current_breakpoint().is_none())
            {
                config.borrow_mut().wide_bar = wide;
                save(&config);
            }
        });
    }

    let keys = gtk::ShortcutController::new();
    keys.set_scope(gtk::ShortcutScope::Global);
    let on_key = |key, modifiers, act: Box<dyn Fn()>| {
        keys.add_shortcut(gtk::Shortcut::new(
            Some(gtk::KeyvalTrigger::new(key, modifiers)),
            Some(gtk::CallbackAction::new(move |_, _| {
                act();
                glib::Propagation::Stop
            })),
        ));
    };
    {
        let search = search.clone();
        on_key(
            gdk::Key::f,
            gdk::ModifierType::CONTROL_MASK,
            Box::new(move || search.ask()),
        );
    }
    on_key(
        gdk::Key::F9,
        gdk::ModifierType::empty(),
        Box::new(move || toggle.emit_clicked()),
    );
    window.add_controller(keys);
    {
        let of = window.downgrade();
        controller::follow(&window, &controllers, move |action| {
            if let Some(window) = of.upgrade() {
                controller::act(window.upcast_ref(), &stack, &play, action);
            }
        });
    }
    // Not the search: its results would cover the first page at the start.
    gtk::prelude::GtkWindowExt::set_focus(&window, None::<&gtk::Widget>);
    window
}
