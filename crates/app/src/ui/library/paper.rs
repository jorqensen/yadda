//! The overview's folders and sheets of paper, drawn as shapes, and how they move when the
//! mouse is over them.

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ElementId, Entity, Hsla, Path, PathBuilder, Pixels, Point, Window, black, point,
    px,
};
use gpui_component::Theme;

/// How long a folder takes to react to the mouse.
pub const FOLDER_TIME: Duration = Duration::from_millis(260);
/// The same for a sheet, which barely moves.
pub const SHEET_TIME: Duration = Duration::from_millis(180);
/// How far a sheet turns, in degrees.
const SHEET_TURN: f32 = 0.6;
/// The top of a folder's back, which its sheets stick out over, and how far the tab goes up
/// from there.
const BACK_TOP: f32 = 36.;
const TAB_H: f32 = 14.;
/// The part of a folder's width that the tab takes, on the right.
pub const TAB_W: f32 = 62.;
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
    /// A sheet in a folder.
    slip: Hsla,
    slip_edge: Hsla,
    /// A sheet on its own, at rest and with the mouse over it.
    sheet: Hsla,
    sheet_lit: Hsla,
    /// The underside of its folded corner.
    fold: Hsla,
}

impl Tones {
    pub fn new(theme: &Theme) -> Self {
        let tone = |light, dark| {
            let amount = if theme.mode.is_dark() { dark } else { light };
            theme.background.blend(theme.foreground.opacity(amount))
        };
        Self {
            back: tone(0.15, 0.07),
            pocket: tone(0.08, 0.11),
            pocket_edge: tone(0.02, 0.19),
            slip: tone(0., 0.16),
            slip_edge: tone(0.14, 0.08),
            sheet: tone(0.04, 0.06),
            sheet_lit: tone(0.065, 0.095),
            fold: tone(0.13, 0.17),
        }
    }
}

/// The back of a folder, with a tab on the right.
pub fn paint_folder_back(bounds: Bounds<Pixels>, tones: &Tones, window: &mut Window) {
    let (w, h) = (bounds.size.width, bounds.size.height);
    let at = |x: Pixels, y: Pixels| bounds.origin + point(x, y);
    let (r, top, tab_top) = (px(10.), px(BACK_TOP), px(BACK_TOP - TAB_H));
    let tab_start = w - px(TAB_W);
    let mut path = PathBuilder::fill();
    path.move_to(at(px(0.), top + r));
    round_to(&mut path, r, at(r, top));
    path.line_to(at(tab_start, top));
    // Up to the tab in an S.
    path.cubic_bezier_to(
        at(tab_start + px(26.), tab_top),
        at(tab_start + px(13.), top),
        at(tab_start + px(13.), tab_top),
    );
    path.line_to(at(w - r, tab_top));
    round_to(&mut path, r, at(w, tab_top + r));
    path.line_to(at(w, h - r));
    round_to(&mut path, r, at(w - r, h));
    path.line_to(at(r, h));
    round_to(&mut path, r, at(px(0.), h - r));
    path.close();
    fill(path, tones.back, window);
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
    fill(pocket(px(3.)), black().opacity(0.10), window);
    fill(pocket(px(1.)), tones.pocket_edge, window);
    fill(pocket(px(0.)), tones.pocket, window);
}

/// A sheet in a folder, turned by `degrees` around the start of its name, so that the name,
/// which can't be turned, stays on it.
pub fn paint_slip(bounds: Bounds<Pixels>, degrees: f32, tones: &Tones, window: &mut Window) {
    let (w, h, r) = (bounds.size.width, bounds.size.height, px(6.));
    let (sin, cos) = degrees.to_radians().sin_cos();
    let pivot = point(px(50.), px(16.));
    let at = |x: Pixels, y: Pixels| {
        let (x, y) = (x - pivot.x, y - pivot.y);
        bounds.origin + pivot + point(x * cos - y * sin, x * sin + y * cos)
    };
    let slip = |mut path: PathBuilder| {
        path.move_to(at(px(0.), r));
        round_to(&mut path, r, at(r, px(0.)));
        path.line_to(at(w - r, px(0.)));
        round_to(&mut path, r, at(w, r));
        path.line_to(at(w, h));
        path.line_to(at(px(0.), h));
        path.close();
        path
    };
    fill(slip(PathBuilder::fill()), tones.slip, window);
    fill(slip(PathBuilder::stroke(px(1.))), tones.slip_edge, window);
}

/// A sheet on its own, with its top right corner folded, which curls up with `position`.
/// It also lights up and turns a little around its middle, clockwise or not. What's on it
/// stays put: text can't be turned, and only moves by whole pixels.
pub fn paint_sheet(
    bounds: Bounds<Pixels>,
    position: f32,
    clockwise: bool,
    tones: &Tones,
    window: &mut Window,
) {
    let (w, h, r) = (bounds.size.width, bounds.size.height, px(8.));
    let fold = px(mix(11., 16., position));
    let turn = if clockwise { SHEET_TURN } else { -SHEET_TURN };
    let (sin, cos) = (turn * position).to_radians().sin_cos();
    let at = |x: Pixels, y: Pixels| {
        let (x, y) = (x - w * 0.5, y - h * 0.5);
        bounds.center() + point(x * cos - y * sin, x * sin + y * cos)
    };
    let sheet = {
        let mut path = PathBuilder::fill();
        path.move_to(at(px(0.), r));
        round_to(&mut path, r, at(r, px(0.)));
        path.line_to(at(w - fold, px(0.)));
        path.line_to(at(w, fold));
        path.line_to(at(w, h - r));
        round_to(&mut path, r, at(w - r, h));
        path.line_to(at(r, h));
        round_to(&mut path, r, at(px(0.), h - r));
        path.close();
        path
    };
    let lit = tones.sheet_lit.opacity(position);
    fill(sheet, tones.sheet.blend(lit), window);

    let r = px(3.);
    let mut corner = PathBuilder::fill();
    corner.move_to(at(w - fold, px(0.)));
    corner.line_to(at(w, fold));
    corner.line_to(at(w - fold + r, fold));
    round_to(&mut corner, r, at(w - fold, fold - r));
    corner.close();
    fill(corner, tones.fold, window);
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
