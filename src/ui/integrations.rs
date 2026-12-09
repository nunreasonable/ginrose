//! The Integrations tab: Discord, the server's region and the browser's
//! Roblox links.

use adw::prelude::*;

use super::{Shared, combo_row, group, save, switch_row};
use crate::{desktop, flavor};

fn discord_group(config: &Shared, toasts: &adw::ToastOverlay) -> adw::PreferencesGroup {
    let c = config.borrow().discord.clone();
    let discord = group(
        "Discord",
        "Shows the game you are in on your Discord profile",
    );
    let shared = config.clone();
    discord.add(&switch_row("Show on Discord", "", c.enabled, move |on| {
        shared.borrow_mut().discord.enabled = on;
        save(&shared);
    }));
    let id = adw::EntryRow::builder()
        .title("Own application ID (optional)")
        .text(&c.app_id)
        .show_apply_button(true)
        .build();
    {
        let config = config.clone();
        let toasts = toasts.clone();
        id.connect_apply(move |row| {
            config.borrow_mut().discord.app_id = row.text().trim().to_string();
            save(&config);
            toasts.add_toast(adw::Toast::new("Saved; it takes effect on the next launch"));
        });
    }
    discord.add(&id);
    type Field = fn(&mut crate::config::Discord) -> &mut bool;
    let switches: [(&str, &str, bool, Field); 4] = [
        (
            "Show the game",
            "Name, creator and icon; off shows only Roblox",
            c.show_game,
            |d| &mut d.show_game,
        ),
        ("Game page button", "", c.buttons, |d| &mut d.buttons),
        (
            "Show the operating system",
            "Over Ginrose's mark, such as \"Ginrose on Fedora Linux\"",
            c.show_os,
            |d| &mut d.show_os,
        ),
        (
            "Let games set their status",
            "BloxstrapRPC messages from the game",
            c.game_status,
            |d| &mut d.game_status,
        ),
    ];
    for (title, subtitle, active, field) in switches {
        let shared = config.clone();
        discord.add(&switch_row(title, subtitle, active, move |on| {
            *field(&mut shared.borrow_mut().discord) = on;
            save(&shared);
        }));
    }
    discord
}

fn region_group(config: &Shared) -> adw::PreferencesGroup {
    let c = config.borrow().clone();
    let region = group(
        "Server region",
        "Where the server you join is, for a few seconds over the game. Asks ipinfo.io about the server's address; works with ginrose-rosemary",
    );
    let shared = config.clone();
    region.add(&switch_row(
        "Show the server's region",
        "",
        c.region_badge,
        move |on| {
            shared.borrow_mut().region_badge = on;
            save(&shared);
        },
    ));
    let shared = config.clone();
    region.add(&combo_row(
        "Position",
        "",
        &crate::region::POSITIONS.map(|(_, label)| label),
        crate::region::position_index(&c.region_position),
        move |index| {
            shared.borrow_mut().region_position = crate::region::position_name(index).to_string();
            save(&shared);
        },
    ));
    region
}

/// Whether Ginrose opens the Play buttons on roblox.com (Studio: the Edit
/// buttons and Studio's browser login). Inside the Flatpak that is the host's
/// to set, so the row only says how.
pub fn links_group(toasts: &adw::ToastOverlay) -> adw::PreferencesGroup {
    let links = group("Browser", "");
    let (title, subtitle) = match flavor::is_studio() {
        true => (
            "Open Studio links with Ginrose Studio",
            "The Edit buttons on roblox.com, and Studio's browser login",
        ),
        false => (
            "Open Roblox links with Ginrose",
            "The Play buttons on roblox.com",
        ),
    };
    if crate::paths::in_flatpak() {
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(format!(
                "Run on the host: {}",
                desktop::host_default_command()
            ))
            .subtitle_selectable(true)
            .build();
        links.add(&row);
        return links;
    }
    let row = adw::SwitchRow::builder()
        .title(title)
        .subtitle(subtitle)
        .active(desktop::is_default())
        .build();
    let toasts = toasts.clone();
    row.connect_active_notify(move |row| {
        let on = row.is_active();
        if on == desktop::is_default() {
            return;
        }
        let result = match on {
            true => desktop::install(true),
            false => desktop::release_links(),
        };
        if let Err(e) = result {
            toasts.add_toast(adw::Toast::new(&e));
            row.set_active(!on);
        }
    });
    links.add(&row);
    links
}

pub fn page(config: &Shared, toasts: &adw::ToastOverlay) -> gtk::Widget {
    let page = adw::PreferencesPage::new();
    page.add(&discord_group(config, toasts));
    page.add(&region_group(config));
    page.add(&links_group(toasts));
    page.upcast()
}
