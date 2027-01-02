//! The plants, drawn from lines and not from pictures, so they are sharp at
//! any size and take any color. `assets/plants` has, for each, what is behind
//! Play, its card on the Appearance page and the ring around an open
//! section's icon.
//!
//! A drawing is its width and height (u16, little endian, as every number
//! here), then steps: a byte for what to do, and its values.
//! - 1: a layer, over those before. Opacity (u8).
//! - 2: a shape. Fill and line as [`Palette`] places or 0 for none, the
//!   line's width (u16, in 256ths), opacity (u8).
//! - 3, 4, 5, 6: move, line, curve and close. Points (i16, in 32nds).

use gtk::cairo::{self, Context};

use crate::flavor;
use crate::themes::{Color, Plant, Side};

/// The colors a drawing names by their place, from 1.
pub struct Palette([Color; 8]);

impl Palette {
    pub fn new(side: &Side) -> Palette {
        let (snow, drift) = match side.is_dark() {
            true => (Color([252, 250, 255]), Color([163, 160, 167])),
            false => (Color([188, 194, 208]), Color([202, 206, 217])),
        };
        Palette([
            side.ground,
            side.accent_text(),
            side.stem,
            side.petals(),
            snow,
            drift,
            side.on_accent(),
            side.accent,
        ])
    }
}

/// What is behind Play. The roses have snow on them in December.
pub fn wall(plant: Plant, snow: bool) -> &'static [u8] {
    match plant {
        Plant::Rose if flavor::is_studio() => include_bytes!("../../assets/plants/rose-studio.art"),
        Plant::Rose if snow => include_bytes!("../../assets/plants/rose-snow.art"),
        Plant::Rose => include_bytes!("../../assets/plants/rose.art"),
        Plant::Juniper => include_bytes!("../../assets/plants/juniper.art"),
        Plant::Lemon => include_bytes!("../../assets/plants/lemon.art"),
        Plant::Hibiscus => include_bytes!("../../assets/plants/hibiscus.art"),
        Plant::Sloe => include_bytes!("../../assets/plants/sloe.art"),
    }
}

/// The launcher in small, with the plant.
pub fn card(plant: Plant) -> &'static [u8] {
    match plant {
        Plant::Rose => include_bytes!("../../assets/plants/rose-card.art"),
        Plant::Juniper => include_bytes!("../../assets/plants/juniper-card.art"),
        Plant::Lemon => include_bytes!("../../assets/plants/lemon-card.art"),
        Plant::Hibiscus => include_bytes!("../../assets/plants/hibiscus-card.art"),
        Plant::Sloe => include_bytes!("../../assets/plants/sloe-card.art"),
    }
}

/// The flower, or what the plant has for one, open around an icon.
pub fn ring(plant: Plant) -> &'static [u8] {
    match plant {
        Plant::Rose => include_bytes!("../../assets/plants/rose-ring.art"),
        Plant::Juniper => include_bytes!("../../assets/plants/juniper-ring.art"),
        Plant::Lemon => include_bytes!("../../assets/plants/lemon-ring.art"),
        Plant::Hibiscus => include_bytes!("../../assets/plants/hibiscus-ring.art"),
        Plant::Sloe => include_bytes!("../../assets/plants/sloe-ring.art"),
    }
}

/// What grows along the stem, in turns and on both its sides: SVG paths from
/// the stem's middle, for the right side.
pub fn leaves(plant: Plant) -> &'static [&'static str] {
    const ROSE: &str = "M2 0q3 -9 14 -9q-2 9 -14 9l9 -6";
    const THORN: &str = "M0 0l12 -6";
    match plant {
        Plant::Rose => &["M2 -3l5 -2l-4 5", ROSE, ROSE],
        Plant::Juniper => &[
            "M-1.5 0l-9 -5M1.5 0l9 -5M-1.5 -4.6l-9 -5M1.5 -4.6l9 -5M-1.5 -9.2l-9 -5M1.5 -9.2l9 -5",
        ],
        Plant::Lemon => &["M2 3c2 -11 10 -15 20 -15c1 9 -8 17 -20 15l15 -11", ""],
        Plant::Hibiscus => &[
            "M2 2l3 -8l4 1l3 -5l4 2l3 -1l-2 6l1 4l-5 2l-3 3l-4 -2z",
            "M2 0q4 -2 6 -6a3 3.8 0 1 1 0.1 -0.1",
        ],
        Plant::Sloe => &[
            THORN,
            THORN,
            "M13.2 0a2.1 2.1 0 1 1 -4.2 0a2.1 2.1 0 1 1 4.2 0\
             M11.1 2.9a2.1 2.1 0 1 1 -4.2 0a2.1 2.1 0 1 1 4.2 0\
             M7.6 1.8a2.1 2.1 0 1 1 -4.2 0a2.1 2.1 0 1 1 4.2 0\
             M7.6 -1.8a2.1 2.1 0 1 1 -4.2 0a2.1 2.1 0 1 1 4.2 0\
             M11.1 -2.9a2.1 2.1 0 1 1 -4.2 0a2.1 2.1 0 1 1 4.2 0",
            THORN,
        ],
    }
}

/// How far the stem is from the middle of its column, `y` down the window.
/// Sloe's branch turns at each bud; the others wave.
pub fn sway(plant: Plant, y: f64) -> f64 {
    match plant {
        Plant::Sloe => {
            let turn = (y / 38.0).rem_euclid(2.0);
            turn.min(2.0 - turn) * 7.0 - 3.5
        }
        _ => 3.2 * (y / 41.0).sin() + 1.2 * (y / 17.0).sin(),
    }
}

struct Steps<'a>(&'a [u8]);

impl Steps<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }

    fn word(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes([self.byte()?, self.byte()?]))
    }

    fn opacity(&mut self) -> Option<f64> {
        Some(f64::from(self.byte()?) / 255.0)
    }

    fn at(&mut self) -> Option<f64> {
        Some(f64::from(self.word()? as i16) / 32.0)
    }
}

/// A shape's fill, its line, and how wide and opaque they are.
struct Shape(u8, u8, f64, f64);

impl Shape {
    fn draw(self, cr: &Context, colors: &Palette) -> Result<(), cairo::Error> {
        let Shape(fill, line, width, opacity) = self;
        let set = |place: u8| {
            let [red, green, blue] = colors.0[usize::from(place) - 1]
                .0
                .map(|channel| f64::from(channel) / 255.0);
            cr.set_source_rgba(red, green, blue, opacity);
        };
        if fill > 0 {
            set(fill);
            cr.fill_preserve()?;
        }
        if line > 0 {
            set(line);
            cr.set_line_width(width);
            cr.stroke_preserve()?;
        }
        cr.new_path();
        Ok(())
    }
}

/// The size a drawing is made for.
pub fn size(art: &[u8]) -> (f64, f64) {
    let mut steps = Steps(art);
    let mut side = || f64::from(steps.word().unwrap_or(1));
    (side(), side())
}

/// Draw `art` at its own size.
pub fn draw(cr: &Context, art: &[u8], colors: &Palette) -> Result<(), cairo::Error> {
    cr.set_line_join(cairo::LineJoin::Round);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.new_path();
    let mut steps = Steps(art.get(4..).unwrap_or_default());
    let (mut shape, mut layer): (Option<Shape>, Option<f64>) = (None, None);
    loop {
        let step = steps.byte();
        // A shape is drawn once its path is whole, and a layer after its shapes.
        if !matches!(step, Some(3..=6))
            && let Some(shape) = shape.take()
        {
            shape.draw(cr, colors)?;
        }
        if !matches!(step, Some(2..=6))
            && let Some(opacity) = layer.take()
        {
            cr.pop_group_to_source()?;
            cr.paint_with_alpha(opacity)?;
        }
        let drawn = (|| {
            match step? {
                1 => {
                    layer = Some(steps.opacity()?);
                    cr.push_group();
                }
                2 => {
                    let (fill, line) = (steps.byte()?, steps.byte()?);
                    let width = f64::from(steps.word()?) / 256.0;
                    shape = Some(Shape(fill, line, width, steps.opacity()?));
                }
                3 => cr.move_to(steps.at()?, steps.at()?),
                4 => cr.line_to(steps.at()?, steps.at()?),
                5 => {
                    let mut at = || steps.at();
                    cr.curve_to(at()?, at()?, at()?, at()?, at()?, at()?);
                }
                _ => cr.close_path(),
            }
            Some(())
        })();
        if drawn.is_none() {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drawing_draws_something() {
        for plant in Plant::ALL {
            let colors = Palette::new(&plant.theme().dark);
            for art in [
                wall(plant, false),
                wall(plant, true),
                card(plant),
                ring(plant),
            ] {
                let (width, height) = size(art);
                let (width, height) = (width as i32, height as i32);
                let mut surface =
                    cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).unwrap();
                let cr = Context::new(&surface).unwrap();
                draw(&cr, art, &colors).unwrap();
                assert_eq!(cr.status(), Ok(()));
                drop(cr);
                assert!(surface.data().unwrap().iter().any(|byte| *byte > 0));
            }
        }
    }
}
