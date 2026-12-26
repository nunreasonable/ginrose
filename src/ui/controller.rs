//! The launcher from a game controller. It is read only while the launcher's
//! window is the active one: what is pressed in Roblox must not get here.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::glib;

use crate::gamepad::{self, Action, Gamepads};

/// Between two reads, with a controller and while waiting for one.
const READ: Duration = Duration::from_millis(16);
const LOOK: Duration = Duration::from_millis(1000);

/// Before a held direction repeats, and between two repeats.
const HOLD: Duration = Duration::from_millis(400);
const REPEAT: Duration = Duration::from_millis(110);

/// Which of the held actions happen now: each once as it is pressed, and the
/// directions again while they are held.
struct Presses {
    held: Vec<(Action, Instant)>,
}

impl Presses {
    /// What is held already when the window becomes active was not meant for
    /// it, so it counts only once let go.
    fn new(held: Vec<Action>, now: Instant) -> Presses {
        let never = now + Duration::from_secs(3600);
        Presses {
            held: held.into_iter().map(|action| (action, never)).collect(),
        }
    }

    fn step(&mut self, held: &[Action], now: Instant) -> Vec<Action> {
        self.held.retain(|(action, _)| held.contains(action));
        let mut happen = Vec::new();
        for &action in held {
            match self.held.iter_mut().find(|(a, _)| *a == action) {
                None => {
                    self.held.push((action, now + HOLD));
                    happen.push(action);
                }
                Some((_, next)) if repeats(action) && now >= *next => {
                    *next = now + REPEAT;
                    happen.push(action);
                }
                Some(_) => {}
            }
        }
        happen
    }
}

fn repeats(action: Action) -> bool {
    use Action::*;
    matches!(action, Up | Down | Left | Right)
}

struct Reading {
    gamepads: Gamepads,
    presses: Presses,
}

/// Read the controllers while `window` is active: `row` names them, and
/// `act` gets what is pressed on them.
pub fn follow(
    window: &impl IsA<gtk::Window>,
    row: &adw::ActionRow,
    act: impl Fn(Action) + 'static,
) {
    let act: Rc<dyn Fn(Action)> = Rc::new(act);
    let row = row.clone();
    // Letting go of this closes the controllers and ends the reads.
    let current: RefCell<Option<Rc<RefCell<Reading>>>> = RefCell::default();
    let update = move |window: &gtk::Window| {
        if !window.is_active() {
            current.take();
            return;
        }
        if current.borrow().is_some() {
            return;
        }
        let gamepads = Gamepads::new();
        name(&row, gamepads.as_ref());
        let Some(gamepads) = gamepads else { return };
        let presses = Presses::new(gamepads.held(), Instant::now());
        let reading = Rc::new(RefCell::new(Reading { gamepads, presses }));
        read(&reading, row.clone(), act.clone());
        current.replace(Some(reading));
    };
    update(window.upcast_ref());
    window.upcast_ref().connect_is_active_notify(update);
}

fn name(row: &adw::ActionRow, gamepads: Option<&Gamepads>) {
    let names = gamepads.map(Gamepads::names).unwrap_or_default();
    let text = gamepad::describe(&names, &gamepad::unreadable());
    row.set_subtitle(&glib::markup_escape_text(&text));
}

fn read(reading: &Rc<RefCell<Reading>>, row: adw::ActionRow, act: Rc<dyn Fn(Action)>) {
    let wait = match reading.borrow().gamepads.is_empty() {
        true => LOOK,
        false => READ,
    };
    let reading = Rc::downgrade(reading);
    glib::timeout_add_local_once(wait, move || {
        let Some(reading) = reading.upgrade() else {
            return;
        };
        let happen = {
            let Reading { gamepads, presses } = &mut *reading.borrow_mut();
            if gamepads.refresh() || gamepads.is_empty() {
                name(&row, Some(gamepads));
            }
            presses.step(&gamepads.held(), Instant::now())
        };
        happen.into_iter().for_each(&*act);
        read(&reading, row, act);
    });
}

/// Do what a press asks for in `window`, whose tabs are `stack`. `play` is
/// for the Start button.
pub fn act(window: &gtk::Window, stack: &adw::ViewStack, play: &dyn Fn(), action: Action) {
    // The focus ring is hidden until the keyboard is used, and this is the
    // same kind of use.
    window.set_focus_visible(true);
    match action {
        Action::Up => step(window, gtk::DirectionType::Up),
        Action::Down => step(window, gtk::DirectionType::Down),
        Action::Left if change(window, -1.0) => {}
        Action::Right if change(window, 1.0) => {}
        Action::Left => step(window, gtk::DirectionType::Left),
        Action::Right => step(window, gtk::DirectionType::Right),
        Action::Press => press(window),
        Action::Back => back(window),
        Action::PreviousTab => tab(window, stack, -1),
        Action::NextTab => tab(window, stack, 1),
        Action::Play if is_covered(window) => {}
        Action::Play => {
            stack.set_visible_child_name("play");
            play();
        }
    }
}

fn focused(window: &gtk::Window) -> Option<gtk::Widget> {
    gtk::prelude::GtkWindowExt::focus(window)
}

/// The open list the focus is in.
fn open_list(window: &gtk::Window) -> Option<gtk::Popover> {
    focused(window)?
        .ancestor(gtk::Popover::static_type())
        .and_downcast()
}

fn dialog(window: &gtk::Window) -> Option<adw::Dialog> {
    window
        .downcast_ref::<adw::ApplicationWindow>()?
        .visible_dialog()
}

/// Whether a list or a dialog is over the tabs.
fn is_covered(window: &gtk::Window) -> bool {
    open_list(window).is_some() || dialog(window).is_some()
}

fn step(window: &gtk::Window, direction: gtk::DirectionType) {
    use gtk::DirectionType::{Down, TabBackward, TabForward, Up};
    let on_toggle = || focused(window).is_some_and(|w| w.is::<gtk::ToggleButton>());
    if let Some(list) = open_list(window) {
        list.child_focus(direction);
        return;
    }
    // GTK's own up and down go around a group of toggles and never leave it.
    match direction {
        Up if on_toggle() => {
            window.child_focus(TabBackward);
        }
        Down if on_toggle() => while window.child_focus(TabForward) && on_toggle() {},
        _ => {
            window.child_focus(direction);
        }
    }
}

/// Change the number that has the focus. False when none has.
fn change(window: &gtk::Window, steps: f64) -> bool {
    let Some(focused) = focused(window) else {
        return false;
    };
    let within = |kind| match focused.type_().is_a(kind) {
        true => Some(focused.clone()),
        false => focused.ancestor(kind),
    };
    let adjustment = within(adw::SpinRow::static_type())
        .and_downcast::<adw::SpinRow>()
        .map(|row| row.adjustment())
        .or_else(|| {
            within(gtk::Scale::static_type())
                .and_downcast::<gtk::Scale>()
                .map(|scale| scale.adjustment())
        });
    let Some(adjustment) = adjustment else {
        return false;
    };
    adjustment.set_value(adjustment.value() + steps * adjustment.step_increment());
    true
}

fn press(window: &gtk::Window) {
    let Some(focused) = focused(window) else {
        return step(window, gtk::DirectionType::TabForward);
    };
    let row = focused.downcast_ref::<gtk::ListBoxRow>();
    match row.is_some_and(|row| !row.is_activatable()) {
        // A row that does nothing itself has its button inside.
        true => {
            focused.child_focus(gtk::DirectionType::TabForward);
        }
        false => {
            focused.activate();
        }
    }
}

fn back(window: &gtk::Window) {
    if let Some(list) = open_list(window) {
        list.popdown();
    } else if let Some(dialog) = dialog(window) {
        dialog.close();
    }
}

fn tab(window: &gtk::Window, stack: &adw::ViewStack, by: i32) {
    if is_covered(window) {
        return;
    }
    let pages = stack.pages();
    let selected = pages.selection().minimum() as i32;
    let next = (selected + by).clamp(0, pages.n_items() as i32 - 1);
    if next == selected {
        return;
    }
    pages.select_item(next as u32, true);
    // GTK has moved the focus into the new page already; begin at its top.
    gtk::prelude::GtkWindowExt::set_focus(window, None::<&gtk::Widget>);
    if let Some(page) = stack.visible_child() {
        page.child_focus(gtk::DirectionType::TabForward);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_happens_once_and_a_held_direction_repeats() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut presses = Presses::new(Vec::new(), start);
        let held = [Action::Down, Action::Press];
        assert_eq!(presses.step(&held, at(0)), held);
        assert_eq!(presses.step(&held, at(16)), []);
        assert_eq!(presses.step(&held, at(400)), [Action::Down]);
        assert_eq!(presses.step(&held, at(416)), []);
        assert_eq!(presses.step(&held, at(520)), [Action::Down]);
        assert_eq!(presses.step(&[], at(530)), []);
        assert_eq!(presses.step(&[Action::Press], at(540)), [Action::Press]);
    }

    #[test]
    fn what_was_held_before_the_window_was_active_waits_for_a_release() {
        let start = Instant::now();
        let mut presses = Presses::new(vec![Action::Press], start);
        let later = start + Duration::from_secs(5);
        assert_eq!(presses.step(&[Action::Press], later), []);
        assert_eq!(presses.step(&[], later), []);
        assert_eq!(presses.step(&[Action::Press], later), [Action::Press]);
    }
}
