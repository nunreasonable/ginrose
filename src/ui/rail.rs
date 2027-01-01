//! The bar at the left: a stem that grows to the open section, with a rose
//! around its icon. Wide, it also names the sections and the open one's
//! groups.

use std::cell::{Cell, OnceCell};
use std::f64::consts::TAU;
use std::rc::Rc;

use adw::prelude::*;
use gtk::cairo::{self, Context};
use gtk::{gdk, gsk};

use super::theme;

/// The column the stem and the icons are in.
const COLUMN: i32 = 68;
const ROW: i32 = 56;
/// What a section's button leaves free at its sides, and above and below it.
const INSET: (i32, i32) = (8, 3);
/// The side of the square the icons are drawn on.
const ICON: f64 = 20.0;
/// How far the stem stays from the middle of an icon.
const GAP: f64 = 16.0;
/// Where a branch to a group's name ends.
const BRANCH: f64 = 58.0;
const GROW_MS: u32 = 520;
const OPEN_MS: u32 = 280;

pub struct Entry {
    pub name: &'static str,
    /// An SVG path on a square of [`ICON`], drawn as a line.
    pub icon: &'static str,
    pub groups: Vec<String>,
}

struct Node {
    button: gtk::Button,
    name: gtk::Label,
    name_shown: gtk::Revealer,
    groups: Vec<gtk::Button>,
    groups_shown: gtk::Revealer,
    /// Around `groups_shown`, which keeps its width when it has no height.
    groups_wide: gtk::Revealer,
    icon: gsk::Path,
}

pub struct Rail {
    pub widget: gtk::ScrolledWindow,
    nodes: Vec<Node>,
    drawing: gtk::DrawingArea,
    wide: Cell<bool>,
    open: Cell<usize>,
    /// The section open before, whose rose closes.
    before: Cell<usize>,
    /// The group of the open section that is on screen.
    group: Cell<usize>,
    /// The section a search result is in.
    hint: Cell<Option<usize>>,
    /// Where the bright stem ended, and ends now.
    from: Cell<f64>,
    grown: Cell<f64>,
    growth: OnceCell<adw::TimedAnimation>,
}

fn revealer(child: &impl IsA<gtk::Widget>, kind: gtk::RevealerTransitionType) -> gtk::Revealer {
    gtk::Revealer::builder()
        .child(child)
        .transition_type(kind)
        .transition_duration(OPEN_MS)
        .build()
}

fn node(entry: &Entry) -> Node {
    let name = gtk::Label::new(Some(entry.name));
    name.set_xalign(0.0);
    name.set_width_request(160);
    name.set_margin_start(INSET.0);
    let name_shown = revealer(&name, gtk::RevealerTransitionType::SlideRight);
    let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    space.set_size_request(COLUMN - 2 * INSET.0, ROW - 2 * INSET.1);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    content.append(&space);
    content.append(&name_shown);
    let button = gtk::Button::builder().child(&content).build();
    button.add_css_class("flat");
    button.set_margin_start(INSET.0);
    button.set_margin_end(INSET.0);
    button.set_margin_top(INSET.1);
    button.set_margin_bottom(INSET.1);
    button.update_property(&[gtk::accessible::Property::Label(entry.name)]);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.set_margin_start(BRANCH as i32 + 2);
    column.set_margin_bottom(6);
    let groups: Vec<gtk::Button> = entry
        .groups
        .iter()
        .map(|title| {
            let label = gtk::Label::new(Some(title));
            label.set_xalign(0.0);
            let button = gtk::Button::builder().child(&label).build();
            button.set_css_classes(&["flat", "group"]);
            column.append(&button);
            button
        })
        .collect();
    // This one shows the first group first; SlideDown starts at the last.
    let groups_shown = revealer(&column, gtk::RevealerTransitionType::SlideUp);
    let groups_wide = revealer(&groups_shown, gtk::RevealerTransitionType::SlideRight);
    Node {
        button,
        name,
        name_shown,
        groups,
        groups_shown,
        groups_wide,
        icon: gsk::Path::parse(entry.icon).expect("the icons are SVG paths"),
    }
}

impl Rail {
    /// `on_section` and `on_group` get the index of what is clicked, a group
    /// always being the open section's.
    pub fn new(
        entries: &[Entry],
        wide: bool,
        on_section: impl Fn(usize) + 'static,
        on_group: impl Fn(usize) + 'static,
    ) -> Rc<Rail> {
        let nodes: Vec<Node> = entries.iter().map(node).collect();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_margin_bottom(24);
        let (on_section, on_group) = (Rc::new(on_section), Rc::new(on_group));
        for (i, node) in nodes.iter().enumerate() {
            column.append(&node.button);
            column.append(&node.groups_wide);
            let on_section = on_section.clone();
            node.button.connect_clicked(move |_| on_section(i));
            for (i, group) in node.groups.iter().enumerate() {
                let on_group = on_group.clone();
                group.connect_clicked(move |_| on_group(i));
            }
        }
        let drawing = gtk::DrawingArea::new();
        drawing.set_can_target(false);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&column));
        overlay.add_overlay(&drawing);
        let widget = gtk::ScrolledWindow::builder()
            .child(&overlay)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .build();
        widget.add_css_class("ginrose-rail");

        let rail = Rc::new(Rail {
            widget,
            nodes,
            drawing,
            wide: Cell::new(wide),
            open: Cell::new(0),
            before: Cell::new(0),
            group: Cell::new(0),
            hint: Cell::new(None),
            from: Cell::new(0.0),
            grown: Cell::new(0.0),
            growth: OnceCell::new(),
        });
        let drawing = rail.drawing.downgrade();
        let target = adw::CallbackAnimationTarget::new(move |_| {
            if let Some(drawing) = drawing.upgrade() {
                drawing.queue_draw();
            }
        });
        let growth = adw::TimedAnimation::new(&rail.drawing, 0.0, 1.0, GROW_MS, target);
        growth.set_easing(adw::Easing::EaseOutQuart);
        let _ = rail.growth.set(growth);
        {
            let rail = Rc::downgrade(&rail);
            let of = rail.clone();
            if let Some(rail) = rail.upgrade() {
                rail.drawing.set_draw_func(move |_, cr, _, height| {
                    if let Some(rail) = of.upgrade() {
                        rail.draw(cr, f64::from(height));
                    }
                });
            }
        }
        rail.show_names();
        rail.set_open(0);
        rail
    }

    pub fn is_wide(&self) -> bool {
        self.wide.get()
    }

    pub fn set_wide(&self, wide: bool) {
        self.wide.set(wide);
        self.show_names();
        self.grow();
    }

    /// Open the section at `index`, at its first group.
    pub fn set_open(&self, index: usize) {
        self.before.set(self.open.replace(index));
        self.show_names();
        self.set_group(0);
        self.grow();
    }

    pub fn set_group(&self, index: usize) {
        self.group.set(index);
        for (i, group) in self.nodes[self.open.get()].groups.iter().enumerate() {
            match i == index {
                true => group.add_css_class("current"),
                false => group.remove_css_class("current"),
            }
        }
        self.drawing.queue_draw();
    }

    pub fn set_hint(&self, section: Option<usize>) {
        self.hint.set(section);
        self.drawing.queue_draw();
    }

    fn show_names(&self) {
        let wide = self.wide.get();
        for (i, node) in self.nodes.iter().enumerate() {
            let open = i == self.open.get();
            node.name_shown.set_reveal_child(wide);
            node.groups_wide.set_reveal_child(wide);
            node.groups_shown
                .set_reveal_child(wide && open && !node.groups.is_empty());
            let name = node.name.text();
            node.button
                .set_tooltip_text((!wide).then_some(name.as_str()));
            match open {
                true => node.name.add_css_class("heading"),
                false => node.name.remove_css_class("heading"),
            }
        }
    }

    fn grow(&self) {
        self.from.set(self.grown.get());
        if let Some(growth) = self.growth.get() {
            growth.reset();
            growth.play();
        }
    }

    /// The middle of `button`, down the drawing.
    fn middle(&self, button: &gtk::Button) -> Option<f64> {
        let bounds = button.compute_bounds(&self.drawing)?;
        Some(f64::from(bounds.y() + bounds.height() / 2.0))
    }

    fn draw(&self, cr: &Context, height: f64) {
        let colors = theme::rail_colors();
        let ink = self.drawing.color();
        let middles: Vec<f64> = self
            .nodes
            .iter()
            .filter_map(|node| self.middle(&node.button))
            .collect();
        let open = self.open.get();
        let Some(&goal) = middles.get(open) else {
            return;
        };
        // The names under the open section move while they appear, so the goal
        // is read again for each frame.
        let progress = self.growth.get().map_or(1.0, |growth| growth.value());
        let grown = self.from.get() + (goal - self.from.get()) * progress;
        self.grown.set(grown);

        cr.set_line_join(cairo::LineJoin::Round);
        cr.set_line_cap(cairo::LineCap::Round);
        for (color, from, to) in [(&colors.stem, grown, height), (&colors.bright, 0.0, grown)] {
            let _ = cr.save();
            cr.rectangle(0.0, from, f64::from(COLUMN), (to - from).max(0.0));
            cr.clip();
            cr.set_source_color(color);
            stem(cr, height, &middles);
            let _ = cr.restore();
        }
        if self.wide.get() {
            self.draw_branches(cr, &colors);
        }
        for (i, (node, &y)) in self.nodes.iter().zip(&middles).enumerate() {
            let hinted = self.hint.get() == Some(i);
            let bloom = match i {
                _ if i == open => progress,
                _ if hinted => 0.6,
                _ if i == self.before.get() => 1.0 - progress,
                _ => 0.0,
            };
            if bloom > 0.0 {
                rose(cr, y, bloom, &colors);
            }
            let color = match (i == open, hinted) {
                (true, _) => ink,
                (_, true) => colors.bright,
                _ => gdk::RGBA::new(ink.red(), ink.green(), ink.blue(), 0.65),
            };
            cr.set_source_color(&color);
            cr.set_line_width(1.7);
            let _ = cr.save();
            cr.translate((f64::from(COLUMN) - ICON) / 2.0, y - ICON / 2.0);
            cr.new_path();
            node.icon.to_cairo(cr);
            let _ = cr.stroke();
            let _ = cr.restore();
        }
    }

    /// From the stem to the name of each group of the open section.
    fn draw_branches(&self, cr: &Context, colors: &theme::RailColors) {
        let node = &self.nodes[self.open.get()];
        let Some(shown) = node.groups_shown.compute_bounds(&self.drawing) else {
            return;
        };
        let end = f64::from(shown.y() + shown.height());
        cr.set_line_width(1.4);
        for (i, group) in node.groups.iter().enumerate() {
            // The names appear from the first to the last.
            let Some(y) = self.middle(group).filter(|y| *y < end) else {
                continue;
            };
            cr.set_source_color(match i == self.group.get() {
                true => &colors.bright,
                false => &colors.stem,
            });
            cr.move_to(stem_x(y - 10.0), y - 10.0);
            curve(cr, (stem_x(y) + 3.0, y), (BRANCH, y));
            let _ = cr.stroke();
        }
    }
}

fn stem_x(y: f64) -> f64 {
    f64::from(COLUMN) / 2.0 + 3.2 * (y / 41.0).sin() + 1.2 * (y / 17.0).sin()
}

/// A quadratic curve, which cairo has no call for.
fn curve(cr: &Context, control: (f64, f64), to: (f64, f64)) {
    let from = cr.current_point().unwrap_or(control);
    let toward = |end: f64, control: f64| end + (control - end) * 2.0 / 3.0;
    cr.curve_to(
        toward(from.0, control.0),
        toward(from.1, control.1),
        toward(to.0, control.0),
        toward(to.1, control.1),
        to.0,
        to.1,
    );
}

/// The stem's two edges with its leaves and thorns, open around each icon.
fn stem(cr: &Context, height: f64, icons: &[f64]) {
    let near = |y: f64, by: f64| icons.iter().any(|icon| (icon - y).abs() < by);
    cr.set_line_width(1.2);
    for edge in [-1.7, 1.7] {
        let mut drawing = false;
        let mut y = 0.0;
        while y <= height {
            match (near(y, GAP), drawing) {
                (true, _) => drawing = false,
                (false, true) => cr.line_to(stem_x(y) + edge, y),
                (false, false) => {
                    cr.move_to(stem_x(y) + edge, y);
                    drawing = true;
                }
            }
            y += 2.0;
        }
    }
    let _ = cr.stroke();
    let mut y = 6.0;
    let mut i = 0;
    while y < height - 20.0 {
        if !near(y, GAP + 6.0) {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let x = stem_x(y) + side * 2.0;
            if i % 3 == 0 {
                cr.move_to(x, y - 3.0);
                cr.line_to(x + side * 5.0, y - 5.0);
                cr.line_to(x + side, y);
            } else {
                let tip = (x + side * 14.0, y - 9.0);
                cr.move_to(x, y);
                curve(cr, (x + side * 3.0, y - 9.0), tip);
                curve(cr, (x + side * 12.0, y), (x, y));
                cr.line_to(x + side * 9.0, y - 6.0);
            }
        }
        y += 14.0;
        i += 1;
    }
    let _ = cr.stroke();
}

/// Two uneven rings of petals around the icon at `y`, `open` from 0 to 1.
fn rose(cr: &Context, y: f64, open: f64, colors: &theme::RailColors) {
    let _ = cr.save();
    cr.translate(f64::from(COLUMN) / 2.0, y);
    cr.scale(0.35 + 0.65 * open, 0.35 + 0.65 * open);
    cr.rotate((open - 1.0) * 1.2);
    cr.set_line_width(1.3);
    let line = colors.bright.with_alpha((open * 2.0).min(1.0) as f32);
    for (ring, (radius, petals, turn)) in [(24.5, 9, 0.1), (20.5, 8, 0.5)].into_iter().enumerate() {
        let tips: Vec<(f64, f64)> = (0..petals)
            .map(|i| {
                let angle = turn + f64::from(i) / f64::from(petals) * TAU;
                let radius = radius - f64::from((i * 7 + ring as i32 * 3) % 4) * 0.8;
                (angle.cos() * radius, angle.sin() * radius)
            })
            .collect();
        cr.new_path();
        cr.move_to(tips[0].0, tips[0].1);
        for (i, tip) in tips.iter().enumerate() {
            let next = tips[(i + 1) % tips.len()];
            let outside = ((tip.0 + next.0) * 0.55, (tip.1 + next.1) * 0.55);
            curve(cr, outside, next);
        }
        cr.close_path();
        cr.set_source_color(&colors.ground);
        let _ = cr.fill_preserve();
        cr.set_source_color(&line);
        if ring == 0 {
            for tip in tips.iter().skip(1).step_by(2) {
                cr.move_to(tip.0, tip.1);
                cr.line_to(tip.0 * 0.8, tip.1 * 0.8);
            }
        }
        let _ = cr.stroke();
    }
    let _ = cr.restore();
}

/// One of the sections' icons by itself, in the text's color.
pub fn icon(path: &'static str) -> gtk::DrawingArea {
    let path = gsk::Path::parse(path).expect("the icons are SVG paths");
    let area = gtk::DrawingArea::new();
    area.set_content_width(ICON as i32);
    area.set_content_height(ICON as i32);
    area.set_valign(gtk::Align::Center);
    area.set_draw_func(move |area, cr, _, _| {
        cr.set_source_color(&area.color());
        cr.set_line_width(1.7);
        cr.set_line_join(cairo::LineJoin::Round);
        cr.set_line_cap(cairo::LineCap::Round);
        path.to_cairo(cr);
        let _ = cr.stroke();
    });
    area
}
