//! The overview's folders and sheets of paper, drawn as shapes, and how they move when the
//! mouse is over them.

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ElementId, Entity, Hsla, Path, PathBuilder, Pixels, Point, Window, black, point,
    px, size,
};
use gpui_component::Theme;

/// How long a folder takes to react to the mouse.
pub const FOLDER_TIME: Duration = Duration::from_millis(260);
/// The same for the page on a snippet's tile.
pub const PAGE_TIME: Duration = Duration::from_millis(180);
/// The size of that page, and how far it turns, in degrees.
pub const PAGE_W: f32 = 26.;
pub const PAGE_H: f32 = 34.;
const PAGE_TURN: f32 = -5.;
/// The top of a folder's back, which its sheets stick out over.
const BACK_TOP: f32 = 36.;
/// The top of a folder's pocket, from the bottom of the folder.
const POCKET_H: f32 = 78.;

/// How far something has reacted to the mouse: 0 at rest, 1 fully. Turning around halfway
/// continues from where it is.
pub struct Hover {
    over: bool,
    /// How far it was when `over` last changed.
    from: f32,
    since: Instant,
    /// How long reacting takes.
    time: Duration,
}

impl Hover {
    fn new(time: Duration) -> Self {
        Self {
            time,
            over: false,
            from: 0.,
            since: Instant::now(),
        }
    }

    fn target(&self) -> f32 {
        if self.over { 1. } else { 0. }
    }

    fn set(&mut self, over: bool, now: Instant) {
        if self.over != over {
            self.from = self.position(now);
            self.since = now;
            self.over = over;
        }
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.from != self.target() && now.duration_since(self.since) < self.time
    }

    fn position(&self, now: Instant) -> f32 {
        let elapsed = now.duration_since(self.since).as_secs_f32() / self.time.as_secs_f32();
        // Fast at first, then slowing down.
        let eased = 1. - (1. - elapsed.min(1.)).powi(3);
        self.from + (self.target() - self.from) * eased
    }
}

/// How far the element `id`, which takes `time` to react, has reacted by now, and what to
/// pass its hover changes to.
/// Draws the next frame while it's moving. Without animations (a Windows setting) it's
/// either 0 or 1.
pub fn hover(
    id: ElementId,
    time: Duration,
    window: &mut Window,
    cx: &mut App,
) -> (f32, impl Fn(&bool, &mut Window, &mut App) + 'static + use<>) {
    let state: Entity<Hover> = window.use_keyed_state(id, cx, |_, _| Hover::new(time));
    let now = Instant::now();
    let position = if cx.reduce_motion() {
        state.read(cx).target()
    } else {
        if state.read(cx).is_moving(now) {
            window.request_animation_frame();
        }
        state.read(cx).position(now)
    };
    let on_hover = move |over: &bool, _: &mut Window, cx: &mut App| {
        state.update(cx, |state, cx| {
            state.set(*over, Instant::now());
            cx.notify();
        })
    };
    (position, on_hover)
}

/// Between `rest` and `reacted`.
pub fn mix(rest: f32, reacted: f32, position: f32) -> f32 {
    rest + (reacted - rest) * position
}

/// The tones of folders and paper, mixed from the theme. Told apart by tone, not outlines.
#[derive(Clone, Copy)]
pub struct Tones {
    /// Inside of a folder.
    back: Hsla,
    pocket: Hsla,
    pocket_edge: Hsla,
    /// Of the pocket, on the sheets.
    shadow: Hsla,
    /// A sheet of paper, the underside of its folded corner, and the writing on it.
    paper: Hsla,
    paper_edge: Hsla,
    fold: Hsla,
    ink: Hsla,
    field: Hsla,
    /// What a snippet's page lies on, at rest and with the mouse over it.
    tile: Hsla,
    tile_lit: Hsla,
}

impl Tones {
    pub fn new(theme: &Theme) -> Self {
        let tone = |light, dark| tone(theme, light, dark);
        let is_dark = theme.mode.is_dark();
        Self {
            back: tone(0.15, 0.07),
            pocket: tone(0.08, 0.11),
            pocket_edge: tone(0.02, 0.19),
            shadow: if is_dark {
                black().opacity(0.1)
            } else {
                theme.muted_foreground.opacity(0.16)
            },
            // On light backgrounds, paper is the lightest thing there is.
            paper: if is_dark {
                tone(0., 0.16)
            } else {
                theme.popover
            },
            paper_edge: tone(0.14, 0.08),
            fold: tone(0.14, 0.3),
            ink: tone(0.28, 0.42),
            field: theme.blue,
            tile: tone(0.035, 0.045),
            tile_lit: tone(0.065, 0.075),
        }
    }

    pub fn tile(&self, position: f32) -> Hsla {
        self.tile.blend(self.tile_lit.opacity(position))
    }
}

/// The background, `light` or `dark` (by the theme's mode) of the way to the text in
/// brightness, in the theme's own tint. Only mixing the two would come out gray, as text has
/// next to no color.
pub fn tone(theme: &Theme, light: f32, dark: f32) -> Hsla {
    let amount = if theme.mode.is_dark() { dark } else { light };
    Hsla {
        h: theme.accent.h,
        s: theme.accent.s,
        ..theme.background.blend(theme.foreground.opacity(amount))
    }
}

/// The back of a folder, lower than the sheets in it.
pub fn paint_folder_back(bounds: Bounds<Pixels>, tones: &Tones, window: &mut Window) {
    let top = px(BACK_TOP);
    let back = Bounds::new(
        bounds.origin + point(px(0.), top),
        size(bounds.size.width, bounds.size.height - top),
    );
    window.paint_quad(gpui::fill(back, tones.back).corner_radii(px(10.)));
}

/// The front of a folder: a pocket with a dip in its edge. It leans open with `position`.
pub fn paint_pocket(bounds: Bounds<Pixels>, position: f32, tones: &Tones, window: &mut Window) {
    let (w, h) = (bounds.size.width, bounds.size.height);
    let r = px(10.);
    let top = h - px(POCKET_H);
    let (left, right) = (top + px(2.) * position, top + px(9.) * position);
    let pocket = |raise: Pixels| {
        let at = |x: Pixels, y: Pixels| bounds.origin + point(x, y);
        let (left, right) = (left - raise, right - raise);
        // Along the leaning edge.
        let edge = |part: f32| left + (right - left) * part;
        let dip = px(11.);
        let mut path = PathBuilder::fill();
        path.move_to(at(px(0.), left + r));
        round_to(&mut path, r, at(r, left));
        path.line_to(at(w * 0.28, edge(0.28)));
        path.cubic_bezier_to(
            at(w * 0.5, edge(0.5) + dip),
            at(w * 0.37, edge(0.37)),
            at(w * 0.4, edge(0.4) + dip),
        );
        path.cubic_bezier_to(
            at(w * 0.72, edge(0.72)),
            at(w * 0.6, edge(0.6) + dip),
            at(w * 0.63, edge(0.63)),
        );
        path.line_to(at(w - r, right));
        round_to(&mut path, r, at(w, right + r));
        path.line_to(at(w, h - r));
        round_to(&mut path, r, at(w - r, h));
        path.line_to(at(r, h));
        round_to(&mut path, r, at(px(0.), h - r));
        path.close();
        path
    };
    // Its shadow on the sheets, then a thin lit edge.
    fill(pocket(px(3.)), tones.shadow, window);
    fill(pocket(px(1.)), tones.pocket_edge, window);
    fill(pocket(px(0.)), tones.pocket, window);
}

/// A sheet in a folder, turned by `degrees` around the start of its name, so that the name,
/// which can't be turned, stays on it. Its corner curls up as the folder opens.
pub fn paint_slip(
    bounds: Bounds<Pixels>,
    degrees: f32,
    open: f32,
    tones: &Tones,
    window: &mut Window,
) {
    let pivot = point(px(50.), px(20.));
    let sheet = Sheet::new(bounds, pivot, degrees, 6., mix(10., 14., open));
    sheet.paint(tones, window);
}

/// The page that stands for a snippet, with a few lines of writing. In a snippet with
/// `fields`, one of them starts with a field. It turns and its corner curls with `position`.
pub fn paint_page(
    bounds: Bounds<Pixels>,
    position: f32,
    fields: bool,
    tones: &Tones,
    window: &mut Window,
) {
    let middle = point(bounds.size.width * 0.5, bounds.size.height * 0.5);
    let fold = mix(7., 10., position);
    let sheet = Sheet::new(bounds, middle, PAGE_TURN * position, 3., fold);
    sheet.paint(tones, window);
    sheet.write(5., 14., 16., tones.ink, window);
    sheet.write(5., 19., 16., tones.ink, window);
    sheet.write(5., 24., 10., tones.ink, window);
    if fields {
        sheet.write(5., 19., 9., tones.field, window);
    }
}

/// What the header shows of where we are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emblem {
    /// The top level: a few loose pages.
    Pages,
    /// Search results: the same pages, with something found on the front one.
    Found,
    /// A folder with this many snippets in it.
    Folder(usize),
}

pub const EMBLEM_W: f32 = 48.;
pub const EMBLEM_H: f32 = 44.;

/// Draws `emblem` like the folders and pages below it, only smaller. `bounds` is
/// [`EMBLEM_W`] by [`EMBLEM_H`].
pub fn paint_emblem(bounds: Bounds<Pixels>, emblem: Emblem, tones: &Tones, window: &mut Window) {
    let part = |x: f32, y: f32, w: f32, h: f32| {
        Bounds::new(bounds.origin + point(px(x), px(y)), size(px(w), px(h)))
    };
    let sheet = |x: f32, y: f32, w: f32, h: f32, degrees: f32| {
        let middle = point(px(w * 0.5), px(h * 0.5));
        Sheet::new(part(x, y, w, h), middle, degrees, 3., 6.)
    };
    match emblem {
        Emblem::Pages | Emblem::Found => {
            sheet(4., 8., 24., 32., -10.).paint(tones, window);
            sheet(20., 8., 24., 32., 10.).paint(tones, window);
            let front = sheet(12., 6., 24., 32., 0.);
            front.paint(tones, window);
            front.write(5., 13., 14., tones.ink, window);
            front.write(5., 18., 14., tones.ink, window);
            front.write(5., 23., 9., tones.ink, window);
            if emblem == Emblem::Found {
                front.write(5., 18., 9., tones.field, window);
            }
        }
        Emblem::Folder(count) => {
            let back = part(0., 10., EMBLEM_W, EMBLEM_H - 10.);
            window.paint_quad(gpui::fill(back, tones.back).corner_radii(px(6.)));
            // From the back to the front one; each lies its own way.
            let shown = count.min(3);
            for i in (0..shown).rev() {
                let degrees = [-1.5, 4., -5.][i];
                let behind = (shown - 1 - i) as f32;
                sheet(6., 3. + 4. * behind, 36., 30., degrees).paint(tones, window);
            }
            let pocket = |raise: f32| part(0., 23. - raise, EMBLEM_W, EMBLEM_H - 23. + raise);
            for (raise, tone) in [(1., tones.pocket_edge), (0., tones.pocket)] {
                window.paint_quad(gpui::fill(pocket(raise), tone).corner_radii(px(6.)));
            }
        }
    }
}

/// A turned sheet of paper with its top right corner folded.
struct Sheet {
    bounds: Bounds<Pixels>,
    /// What it's turned around, from its top left.
    pivot: Point<Pixels>,
    sin: f32,
    cos: f32,
    radius: Pixels,
    fold: Pixels,
}

impl Sheet {
    fn new(
        bounds: Bounds<Pixels>,
        pivot: Point<Pixels>,
        degrees: f32,
        radius: f32,
        fold: f32,
    ) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self {
            bounds,
            pivot,
            sin,
            cos,
            radius: px(radius),
            fold: px(fold),
        }
    }

    /// Where a point on the sheet is in the window.
    fn at(&self, x: Pixels, y: Pixels) -> Point<Pixels> {
        let (x, y) = (x - self.pivot.x, y - self.pivot.y);
        self.bounds.origin
            + self.pivot
            + point(x * self.cos - y * self.sin, x * self.sin + y * self.cos)
    }

    fn outline(&self, mut path: PathBuilder) -> PathBuilder {
        let (w, h) = (self.bounds.size.width, self.bounds.size.height);
        let (r, zero) = (self.radius, px(0.));
        path.move_to(self.at(zero, r));
        round_to(&mut path, r, self.at(r, zero));
        path.line_to(self.at(w - self.fold, zero));
        path.line_to(self.at(w, self.fold));
        path.line_to(self.at(w, h - r));
        round_to(&mut path, r, self.at(w - r, h));
        path.line_to(self.at(r, h));
        round_to(&mut path, r, self.at(zero, h - r));
        path.close();
        path
    }

    fn paint(&self, tones: &Tones, window: &mut Window) {
        fill(self.outline(PathBuilder::fill()), tones.paper, window);
        let edge = self.outline(PathBuilder::stroke(px(1.)));
        fill(edge, tones.paper_edge, window);

        let (w, fold, r) = (self.bounds.size.width, self.fold, px(2.));
        let mut corner = PathBuilder::fill();
        corner.move_to(self.at(w - fold, px(0.)));
        corner.line_to(self.at(w, fold));
        corner.line_to(self.at(w - fold + r, fold));
        round_to(&mut corner, r, self.at(w - fold, fold - r));
        corner.close();
        fill(corner, tones.fold, window);
    }

    /// A line of writing, `length` long.
    fn write(&self, x: f32, y: f32, length: f32, color: Hsla, window: &mut Window) {
        let (left, right, top, bottom) = (px(x), px(x + length), px(y), px(y + 2.));
        let mut line = PathBuilder::fill();
        line.move_to(self.at(left, top));
        line.line_to(self.at(right, top));
        line.line_to(self.at(right, bottom));
        line.line_to(self.at(left, bottom));
        line.close();
        fill(line, color, window);
    }
}

/// A quarter circle to `to`, clockwise.
fn round_to(path: &mut PathBuilder, r: Pixels, to: Point<Pixels>) {
    path.arc_to(point(r, r), px(0.), false, true, to);
}

fn fill(path: PathBuilder, color: Hsla, window: &mut Window) {
    let path: Result<Path, _> = path.build();
    match path {
        Ok(path) => window.paint_path(path, color),
        Err(e) => log::warn!("couldn't draw a shape: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_turns_around_where_it_is() {
        let start = Instant::now();
        let mut hover = Hover::new(FOLDER_TIME);
        assert!(!hover.is_moving(start));
        hover.set(true, start);
        let half = start + FOLDER_TIME / 2;
        let reached = hover.position(half);
        assert!(reached > 0. && reached < 1.);
        hover.set(false, half);
        assert!((hover.position(half) - reached).abs() < 1e-6);
        assert_eq!(hover.position(half + FOLDER_TIME), 0.);
        assert!(!hover.is_moving(half + FOLDER_TIME));
    }
}
