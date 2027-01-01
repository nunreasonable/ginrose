//! A section's page of settings: its groups under a title, with a scroll that
//! moves to one of them, and a line drawn around the row a search opens.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use super::theme;

const SCROLL_MS: u32 = 320;
/// The line is drawn, stays, and fades.
const TRACE_MS: u32 = 2800;
/// A group counts as the one on screen from this far under the top.
const NEAR_TOP: f64 = 110.0;
/// libadwaita's corners for a list of rows.
const CORNER: f64 = 12.0;
/// As wide as libadwaita's focus ring, which the line is drawn over.
const LINE: f64 = 2.0;

pub struct Page {
    pub widget: gtk::Overlay,
    pub groups: Vec<adw::PreferencesGroup>,
    scroller: gtk::ScrolledWindow,
    column: gtk::Box,
    /// The group just asked for, until the user scrolls: one near the end
    /// cannot get to the top.
    asked: Cell<Option<usize>>,
    scroll: adw::TimedAnimation,
    traced: RefCell<Option<gtk::Widget>>,
    trace: OnceCell<adw::TimedAnimation>,
}

impl Page {
    pub fn new(title: &str, lead: &str, groups: Vec<adw::PreferencesGroup>) -> Rc<Page> {
        let heading = gtk::Label::new(Some(title));
        heading.set_xalign(0.0);
        heading.add_css_class("title-1");
        let text = gtk::Label::new(Some(lead));
        text.set_xalign(0.0);
        text.set_wrap(true);
        text.add_css_class("dim-label");
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_margin_top(14);
        column.set_margin_start(24);
        column.set_margin_end(24);
        column.append(&heading);
        column.append(&text);
        for group in &groups {
            group.set_margin_top(26);
            column.append(group);
        }
        column.append(&theme::footer(false));
        let clamp = adw::Clamp::builder()
            .maximum_size(700)
            .child(&column)
            .build();
        let scroller = gtk::ScrolledWindow::builder()
            .child(&clamp)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let line = gtk::DrawingArea::new();
        line.set_can_target(false);
        let widget = gtk::Overlay::new();
        widget.set_child(Some(&scroller));
        widget.add_overlay(&line);
        let target = adw::PropertyAnimationTarget::new(&scroller.vadjustment(), "value");
        let scroll = adw::TimedAnimation::new(&scroller, 0.0, 0.0, SCROLL_MS, target);
        let page = Rc::new(Page {
            widget,
            groups,
            scroller,
            column,
            asked: Cell::new(None),
            scroll,
            traced: RefCell::default(),
            trace: OnceCell::new(),
        });
        let target = {
            let line = line.downgrade();
            adw::CallbackAnimationTarget::new(move |_| {
                if let Some(line) = line.upgrade() {
                    line.queue_draw();
                }
            })
        };
        let trace = adw::TimedAnimation::new(&line, 0.0, 1.0, TRACE_MS, target);
        trace.set_easing(adw::Easing::Linear);
        let _ = page.trace.set(trace);
        let of = Rc::downgrade(&page);
        line.set_draw_func(move |line, cr, _, _| {
            if let Some(page) = of.upgrade() {
                page.draw_trace(line, cr);
            }
        });
        page
    }

    /// Call `shown` with the group on screen each time the page scrolls.
    pub fn connect_scrolled(self: &Rc<Self>, shown: impl Fn(usize) + 'static) {
        let page = Rc::downgrade(self);
        self.scroller.vadjustment().connect_value_changed(move |_| {
            let Some(page) = page.upgrade() else { return };
            if page.scroll.state() != adw::AnimationState::Playing {
                page.asked.set(None);
            }
            shown(page.shown());
        });
    }

    /// The group on screen: the last one whose top has reached the page's.
    fn shown(&self) -> usize {
        if let Some(asked) = self.asked.get() {
            return asked;
        }
        let at = self.scroller.vadjustment();
        if at.value() > 0.0 && at.value() + at.page_size() >= at.upper() - 1.0 {
            return self.groups.len().saturating_sub(1);
        }
        self.groups
            .iter()
            .rposition(|group| {
                self.top_of(group)
                    .is_some_and(|y| y - at.value() < NEAR_TOP)
            })
            .unwrap_or(0)
    }

    fn top_of(&self, widget: &impl IsA<gtk::Widget>) -> Option<f64> {
        Some(f64::from(widget.compute_bounds(&self.column)?.y()))
    }

    /// Back to the top, at once.
    pub fn reset(&self) {
        self.scroll.pause();
        self.asked.set(None);
        self.scroller.vadjustment().set_value(0.0);
    }

    fn scroll_to(&self, y: f64) {
        let at = self.scroller.vadjustment();
        self.scroll.set_value_from(at.value());
        self.scroll
            .set_value_to(y.clamp(0.0, (at.upper() - at.page_size()).max(0.0)));
        self.scroll.reset();
        self.scroll.play();
    }

    pub fn show_group(&self, index: usize) {
        let Some(y) = self.groups.get(index).and_then(|g| self.top_of(g)) else {
            return;
        };
        self.asked.set(Some(index));
        self.scroll_to(y);
    }

    /// Scroll to `row`, which is in the group at `group`, draw a line around
    /// it and give it the focus. A page not shown before gets its size first.
    pub fn find(self: &Rc<Self>, group: usize, row: &impl IsA<gtk::Widget>) {
        let page = Rc::downgrade(self);
        let row = row.clone().upcast::<gtk::Widget>();
        self.asked.set(Some(group));
        self.widget.add_tick_callback(move |_, _| {
            let Some(page) = page.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let Some(y) = page.top_of(&row).filter(|_| row.height() > 0) else {
                return glib::ControlFlow::Continue;
            };
            page.show_row(&row, y);
            glib::ControlFlow::Break
        });
    }

    fn show_row(&self, row: &gtk::Widget, y: f64) {
        // Taking the focus would jump there; the scroll below moves there.
        let viewport = self.scroller.child().and_downcast::<gtk::Viewport>();
        let follow = |on| {
            if let Some(viewport) = &viewport {
                viewport.set_scroll_to_focus(on);
            }
        };
        follow(false);
        row.grab_focus();
        follow(true);
        let room = self.scroller.vadjustment().page_size() - f64::from(row.height());
        self.scroll_to(y - room / 2.0);
        self.traced.replace(Some(row.clone()));
        if let Some(trace) = self.trace.get() {
            trace.reset();
            trace.play();
        }
    }

    fn draw_trace(&self, line: &gtk::DrawingArea, cr: &gtk::cairo::Context) {
        let Some(trace) = self.trace.get() else {
            return;
        };
        let traced = self.traced.borrow();
        let Some(bounds) = traced.as_ref().and_then(|row| row.compute_bounds(line)) else {
            return;
        };
        if trace.state() != adw::AnimationState::Playing {
            return;
        }
        let at = trace.value();
        let drawn = (at / 0.3).min(1.0);
        let left = ((1.0 - at) / 0.2).min(1.0);
        let (x, y) = (
            f64::from(bounds.x()) + LINE / 2.0,
            f64::from(bounds.y()) + LINE / 2.0,
        );
        let (w, h) = (
            f64::from(bounds.width()) - LINE,
            f64::from(bounds.height()) - LINE,
        );
        let (top, bottom) = traced.as_ref().map_or((0.0, 0.0), corners);
        let quarter = std::f64::consts::FRAC_PI_2;
        for (i, (x, y, radius)) in [
            (x + top, y + top, top),
            (x + w - top, y + top, top),
            (x + w - bottom, y + h - bottom, bottom),
            (x + bottom, y + h - bottom, bottom),
        ]
        .into_iter()
        .enumerate()
        {
            let start = quarter * (i as f64 + 2.0);
            cr.arc(x, y, radius, start, start + quarter);
        }
        cr.close_path();
        let around = 2.0 * (w + h);
        cr.set_dash(&[around * drawn, around], 0.0);
        cr.set_line_width(LINE);
        cr.set_source_color(&theme::rail_colors().bright.with_alpha(left as f32));
        let _ = cr.stroke();
    }
}

/// The radius of the line's corners at the top of `row` and at its bottom:
/// only the ends of a list are round.
fn corners(row: &gtk::Widget) -> (f64, f64) {
    // The outer list: a row that opens has one of its own.
    let list = std::iter::successors(row.parent(), |widget| widget.parent())
        .filter(|widget| widget.is::<gtk::ListBox>())
        .last();
    let Some((list, bounds)) = list.and_then(|list| {
        let bounds = row.compute_bounds(&list)?;
        Some((list, bounds))
    }) else {
        return (0.0, 0.0);
    };
    let round = |at_end: bool| if at_end { CORNER - LINE / 2.0 } else { 0.0 };
    (
        round(bounds.y() < 1.0),
        round(bounds.y() + bounds.height() > list.height() as f32 - 1.0),
    )
}
