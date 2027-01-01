//! The placeholder form: one control per field, shown where the search was or next to
//! the caret. Checkboxes have a column of their own beside the other fields, so they stay
//! where they are when ticking one makes a field come or go.
//!
//! The window is created hidden at startup and reused. Unlike the spotlight it stays open
//! when it loses focus, so the user can copy values from other apps; the hotkey, a click,
//! Alt+Tab or the taskbar bring it back. It closes only on insert or cancel.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, KeyBinding, SharedString,
    Subscription, Window, WindowControlArea, actions, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::{ActiveTheme, Icon, IconName, Selectable, Sizable, h_flex, v_flex};
use yadda_core::{
    Context as RenderContext, Date, DateFormat, DateTime, Field, FieldKind, Rendered, Template,
    Value, Values,
};
use yadda_win::{CaretLookup, CaretPos, Rect, Spot, Target};

use super::{Popup, em};
use crate::engine::Command;
use crate::settings::FormPosition;
use crate::state::AppState;

actions!(
    form,
    [
        Submit,
        Cancel,
        NextField,
        PrevField,
        ChoicePrev,
        ChoiceNext,
        ChoiceToggle,
        DateNext,
        DatePrev,
        WeekNext,
        WeekPrev,
        MonthNext,
        MonthPrev,
        ToggleCalendar,
        CloseCalendar
    ]
);

const CONTEXT: &str = "Form";

pub fn bind_keys(cx: &mut App) {
    // Bound after gpui-component's own keys: at the same depth, later bindings win, so these
    // take Tab, Enter and Escape from the inputs inside the form.
    cx.bind_keys([
        KeyBinding::new("tab", NextField, Some(CONTEXT)),
        KeyBinding::new("shift-tab", PrevField, Some(CONTEXT)),
        KeyBinding::new("tab", NextField, Some("Form > Input")),
        KeyBinding::new("shift-tab", PrevField, Some("Form > Input")),
        KeyBinding::new("enter", Submit, Some(CONTEXT)),
        KeyBinding::new("ctrl-enter", Submit, Some(CONTEXT)),
        KeyBinding::new("ctrl-enter", Submit, Some("Form > Input")),
        // Single-line fields only; Enter adds a line in a multiline field.
        KeyBinding::new("enter", Submit, Some("FormLine > Input")),
        KeyBinding::new("shift-enter", Submit, Some(CONTEXT)),
        KeyBinding::new("shift-enter", Submit, Some("FormLine > Input")),
        KeyBinding::new("escape", Cancel, Some(CONTEXT)),
        KeyBinding::new("escape", Cancel, Some("Form > Input")),
        KeyBinding::new("left", ChoicePrev, Some("FormChoice")),
        KeyBinding::new("up", ChoicePrev, Some("FormChoice")),
        KeyBinding::new("right", ChoiceNext, Some("FormChoice")),
        KeyBinding::new("down", ChoiceNext, Some("FormChoice")),
        KeyBinding::new("space", ChoiceToggle, Some("FormChoice")),
        KeyBinding::new("up", DateNext, Some("FormDate > Input")),
        KeyBinding::new("down", DatePrev, Some("FormDate > Input")),
        KeyBinding::new("alt-down", ToggleCalendar, Some("FormDate > Input")),
        // While its calendar is open, the keys move in that.
        KeyBinding::new("left", DatePrev, Some("FormCalendar > Input")),
        KeyBinding::new("right", DateNext, Some("FormCalendar > Input")),
        KeyBinding::new("up", WeekPrev, Some("FormCalendar > Input")),
        KeyBinding::new("down", WeekNext, Some("FormCalendar > Input")),
        KeyBinding::new("pageup", MonthPrev, Some("FormCalendar > Input")),
        KeyBinding::new("pagedown", MonthNext, Some("FormCalendar > Input")),
        KeyBinding::new("enter", CloseCalendar, Some("FormCalendar > Input")),
        KeyBinding::new("escape", CloseCalendar, Some("FormCalendar > Input")),
    ]);
}

/// Logical width of the form window, without the column for checkboxes.
pub const WIDTH: f32 = 440.;
/// Width of the column for checkboxes.
const SIDE_W: f32 = 220.;
/// Without other fields, more checkboxes than this go in two columns.
const MAX_ROWS: usize = 6;
const MAX_HEIGHT: f32 = 640.;
const HEADER_H: f32 = 40.;
const FOOTER_H: f32 = 44.;
const BODY_PAD: f32 = 14.;
const FIELD_GAP: f32 = 12.;
const LABEL_H: f32 = 20.;
const LINE_H: f32 = 30.;
const MULTILINE_H: f32 = 84.;
const CHIP_H: f32 = 26.;
const CHIP_GAP: f32 = 6.;
const TOGGLE_H: f32 = 28.;
/// The calendar's days, the row above them, and its size. There's always room for six weeks,
/// so it stays the same in every month.
const DAY_W: f32 = 36.;
const DAY_H: f32 = 28.;
const WEEKDAY_H: f32 = 22.;
const CALENDAR_PAD: f32 = 8.;
const CALENDAR_H: f32 = LINE_H + WEEKDAY_H + 6. * DAY_H + 2. * CALENDAR_PAD + 2.;
/// Height of a line of a checkbox's label, and of a problem.
const SMALL_LINE_H: f32 = 18.;
/// Formula problems listed under the fields.
const MAX_ERRORS: usize = 3;

/// What the spotlight hands over when a snippet needs a form.
pub struct Request {
    pub name: String,
    /// The language picked, for a snippet with translations.
    pub language: Option<String>,
    pub body: String,
    /// `body`, parsed.
    pub template: Template,
    pub target: Target,
    pub caret: CaretLookup,
    /// Where the spotlight is on the screen.
    pub spotlight: Option<Rect>,
}

enum Control {
    Text(Entity<InputState>),
    Multiline(Entity<TextareaState>),
    Date(Entity<InputState>),
    Select {
        focus: FocusHandle,
        chosen: Option<usize>,
    },
    Multi {
        focus: FocusHandle,
        cursor: usize,
        chosen: Vec<bool>,
    },
    Toggle {
        focus: FocusHandle,
        on: bool,
    },
}

struct FieldUi {
    field: Field,
    control: Control,
}

impl FieldUi {
    fn is_toggle(&self) -> bool {
        matches!(self.control, Control::Toggle { .. })
    }
}

struct Open {
    name: SharedString,
    language: Option<SharedString>,
    body: String,
    /// `body`, parsed.
    template: Template,
    target: Target,
    fields: Vec<FieldUi>,
    /// The date field whose calendar is open, and the first day of the month it shows.
    calendar: Option<(usize, Date)>,
    /// Logical window height for the fields shown now; the window follows it.
    height: f32,
}

impl Open {
    /// The numbers of the fields, or of the checkboxes, that are `shown`.
    fn numbers(&self, toggles: bool, shown: &[bool]) -> Vec<usize> {
        let fields = self.fields.iter().zip(shown).enumerate();
        fields
            .filter(|(_, (f, shown))| **shown && f.is_toggle() == toggles)
            .map(|(i, _)| i)
            .collect()
    }

    /// Whether the checkboxes go beside other fields, shown now or not.
    fn has_side(&self) -> bool {
        self.fields.iter().any(FieldUi::is_toggle) && !self.fields.iter().all(FieldUi::is_toggle)
    }

    /// Logical width of the window.
    fn width(&self) -> f32 {
        WIDTH + if self.has_side() { SIDE_W } else { 0. }
    }
}

pub struct Form {
    popup: Rc<Popup>,
    open: Option<Open>,
    /// The form itself. Focused when no field is, since keys only reach what's focused.
    focus: FocusHandle,
    /// The target window was closed; Submit copies the text instead.
    target_gone: bool,
    /// The date field that holds an invalid date, after a refused submit.
    invalid: Option<usize>,
    /// Counts opens, so a late caret lookup doesn't show a form that was replaced.
    generation: u64,
    _subscriptions: Vec<Subscription>,
    _field_subscriptions: Vec<Subscription>,
}

impl Form {
    pub fn new(popup: Rc<Popup>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Alt+F4 or the taskbar's Close: cancel and keep the window for next time.
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            if let Some(this) = this.upgrade() {
                this.update(cx, |form, cx| form.close(true, cx));
            }
            false
        });
        Self {
            popup,
            open: None,
            focus: cx.focus_handle(),
            target_gone: false,
            invalid: None,
            generation: 0,
            _subscriptions: vec![cx.observe_window_activation(window, Self::on_activation)],
            _field_subscriptions: Vec::new(),
        }
    }

    /// Fills the form for `request` and shows it where the settings say.
    pub fn open(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        let (fields, subscriptions) = build_fields(&request.template, window, cx);
        let mut open = Open {
            name: request.name.into(),
            language: request.language.map(Into::into),
            body: request.body,
            template: request.template,
            target: request.target,
            fields,
            calendar: None,
            height: 0.,
        };
        let shown = visible(&open, cx);
        open.height = height(&open, &shown, cx);
        let size = (open.width() * scale(cx), open.height);
        self.open = Some(open);
        self._field_subscriptions = subscriptions;
        self.target_gone = false;
        self.invalid = None;
        self.step_focus_from(None, 1, window, cx);
        cx.notify();
        self.generation += 1;
        let settings = cx.global::<AppState>().store.read(cx).settings();
        let topmost = settings.form_always_on_top;
        if settings.form_position == FormPosition::Center
            && let Some(rect) = request.spotlight
        {
            self.popup
                .show_form(request.target, Spot::Over(rect), size, topmost, cx);
            return;
        }
        // Without a caret (not even the mouse position) it goes top-left.
        let near = |caret: Option<CaretPos>| Spot::Near(caret.map(|c| c.rect).unwrap_or_default());
        let lookup = request.caret;
        if !lookup.needs_automation() {
            self.popup
                .show_form(request.target, near(lookup.quick()), size, topmost, cx);
            return;
        }
        // UI Automation can be slow; show the form once it answers.
        let generation = self.generation;
        let caret = cx.background_spawn(async move { lookup.resolve() });
        cx.spawn(async move |this, cx| {
            let caret = caret.await;
            this.update(cx, |form, cx| {
                if form.generation == generation && form.open.is_some() {
                    form.popup
                        .show_form(request.target, near(caret), size, topmost, cx);
                }
            })
        })
        .detach();
    }

    fn on_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Losing focus is fine: the user may be copying something for a field.
        if !window.is_window_active() {
            return;
        }
        if let Some(open) = &self.open
            && !open.target.is_alive()
        {
            self.target_gone = true;
            cx.notify();
        }
        if self.focused(window, cx).is_none() {
            self.step_focus_from(None, 1, window, cx);
        }
    }

    /// Hides the form and drops its fields.
    fn close(&mut self, restore_focus: bool, cx: &mut Context<Self>) {
        self.popup.hide(restore_focus, cx);
        self.open = None;
        self._field_subscriptions.clear();
        cx.notify();
    }

    fn cancel(&mut self, _: &Cancel, _: &mut Window, cx: &mut Context<Self>) {
        let alive = self.open.as_ref().is_some_and(|o| o.target.is_alive());
        self.close(alive, cx);
    }

    fn submit(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.open else {
            return;
        };
        if let Some(i) = invalid_date(open, cx) {
            self.invalid = Some(i);
            self.focus_field(i, window, cx);
            cx.notify();
            return;
        }
        let values = values(open, cx);
        if !open.target.is_alive() {
            // Nowhere to insert: copy instead, so the typed values aren't lost.
            let text = render(&open.template, &values).text;
            match yadda_win::clipboard::set_text(&text.replace('\n', "\r\n")) {
                Ok(()) => log::info!("target window closed; copied the snippet instead"),
                Err(e) => log::error!("couldn't copy the snippet: {e}"),
            }
            self.close(false, cx);
            return;
        }
        let state = cx.global::<AppState>();
        let command = Command::Insert {
            target: open.target,
            body: open.body.clone(),
            values,
            options: state.store.read(cx).settings().insert_options(),
        };
        let engine = state.engine.clone();
        // The engine focuses the target itself, after the form is gone.
        self.popup.hide_then(false, cx, move || {
            if engine.send(command).is_err() {
                log::error!("engine thread is gone");
            }
        });
        self.close(false, cx);
    }

    fn focused(&self, window: &Window, cx: &App) -> Option<usize> {
        let open = self.open.as_ref()?;
        open.fields
            .iter()
            .position(|f| focus_handle(&f.control, cx).contains_focused(window, cx))
    }

    fn focus_field(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.open.as_ref().and_then(|o| o.fields.get(index)) else {
            return;
        };
        match &field.control {
            Control::Text(state) | Control::Date(state) => state.update(cx, |s, cx| {
                s.focus(window, cx);
                s.select_all(window, cx);
            }),
            Control::Multiline(state) => state.update(cx, |s, cx| s.focus(window, cx)),
            Control::Select { focus, .. }
            | Control::Multi { focus, .. }
            | Control::Toggle { focus, .. } => focus.focus(window, cx),
        }
    }

    fn step_focus(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.focused(window, cx);
        self.step_focus_from(current, delta, window, cx);
    }

    /// Focuses the next shown field after `current` (or the first, from `None`), wrapping
    /// around. Fields hidden by a condition are skipped.
    fn step_focus_from(
        &mut self,
        current: Option<usize>,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = &self.open else {
            return;
        };
        let shown = visible(open, cx);
        // As they're read: the fields, then the checkboxes beside them.
        let mut order = open.numbers(false, &shown);
        order.extend(open.numbers(true, &shown));
        let len = order.len() as isize;
        let start = current
            .and_then(|c| order.iter().position(|i| *i == c))
            .map_or(if delta > 0 { -1 } else { 0 }, |at| at as isize);
        let next = order
            .get((start + delta).rem_euclid(len.max(1)) as usize)
            .copied();
        if let Some(next) = next {
            self.focus_field(next, window, cx);
        } else {
            self.focus.focus(window, cx);
        }
    }

    fn next_field(&mut self, _: &NextField, window: &mut Window, cx: &mut Context<Self>) {
        self.step_focus(1, window, cx);
    }

    fn prev_field(&mut self, _: &PrevField, window: &mut Window, cx: &mut Context<Self>) {
        self.step_focus(-1, window, cx);
    }

    /// The focused choice field and its option count.
    fn focused_choice(&mut self, window: &Window, cx: &App) -> Option<(&mut FieldUi, usize)> {
        let index = self.focused(window, cx)?;
        let field = self.open.as_mut()?.fields.get_mut(index)?;
        let count = match &field.field.kind {
            FieldKind::Select { options, .. } | FieldKind::Multi { options, .. } => options.len(),
            _ => return None,
        };
        (count > 0).then_some((field, count))
    }

    fn move_choice(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        // Between checkboxes, the arrows go from one to the next.
        if let Some(current) = self.focused(window, cx)
            && let Some(open) = &self.open
        {
            let toggles = open.numbers(true, &visible(open, cx));
            if let Some(at) = toggles.iter().position(|i| *i == current) {
                let next = (at as isize + delta).rem_euclid(toggles.len() as isize) as usize;
                self.focus_field(toggles[next], window, cx);
                cx.notify();
                return;
            }
        }
        let Some((field, count)) = self.focused_choice(window, cx) else {
            return;
        };
        let step = |i: usize| (i as isize + delta).rem_euclid(count as isize) as usize;
        match &mut field.control {
            // A select changes with the arrows, like a radio group.
            Control::Select { chosen, .. } => {
                *chosen = Some(chosen.map_or(if delta > 0 { 0 } else { count - 1 }, step));
            }
            Control::Multi { cursor, .. } => *cursor = step(*cursor),
            _ => return,
        }
        cx.notify();
    }

    fn choice_prev(&mut self, _: &ChoicePrev, window: &mut Window, cx: &mut Context<Self>) {
        self.move_choice(-1, window, cx);
    }

    fn choice_next(&mut self, _: &ChoiceNext, window: &mut Window, cx: &mut Context<Self>) {
        self.move_choice(1, window, cx);
    }

    fn choice_toggle(&mut self, _: &ChoiceToggle, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.focused(window, cx)
            && let Some(Control::Toggle { on, .. }) = self
                .open
                .as_mut()
                .and_then(|o| o.fields.get_mut(index))
                .map(|f| &mut f.control)
        {
            *on = !*on;
            cx.notify();
            return;
        }
        let Some((field, _)) = self.focused_choice(window, cx) else {
            return;
        };
        if let Control::Multi { cursor, chosen, .. } = &mut field.control
            && let Some(c) = chosen.get_mut(*cursor)
        {
            *c = !*c;
            cx.notify();
        }
    }

    /// A click on option `option` of field `index`.
    fn click_choice(
        &mut self,
        index: usize,
        option: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.open.as_mut().and_then(|o| o.fields.get_mut(index)) else {
            return;
        };
        match &mut field.control {
            Control::Select { chosen, .. } => *chosen = Some(option),
            Control::Toggle { on, .. } => *on = !*on,
            Control::Multi { cursor, chosen, .. } => {
                *cursor = option;
                if let Some(c) = chosen.get_mut(option) {
                    *c = !*c;
                }
            }
            _ => return,
        }
        self.focus_field(index, window, cx);
        cx.notify();
    }

    /// The date in field `index`, or today if there's none.
    fn date_in(&self, index: usize, cx: &App) -> Option<Date> {
        let field = self.open.as_ref()?.fields.get(index)?;
        let Control::Date(state) = &field.control else {
            return None;
        };
        Date::parse_iso(&state.read(cx).value()).or_else(today)
    }

    fn set_date(&mut self, index: usize, date: Date, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.open else {
            return;
        };
        let Some(Control::Date(state)) = open.fields.get(index).map(|f| &f.control) else {
            return;
        };
        state.update(cx, |s, cx| s.set_value(date.to_string(), window, cx));
        if let Some((field, month)) = &mut open.calendar
            && *field == index
        {
            *month = month_of(date);
        }
        if self.invalid == Some(index) {
            self.invalid = None;
        }
        cx.notify();
    }

    /// Changes the focused date as `step` says.
    fn step_date(
        &mut self,
        step: impl Fn(Date) -> Option<Date>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.focused(window, cx)
            && let Some(date) = self.date_in(index, cx).and_then(step)
        {
            self.set_date(index, date, window, cx);
        }
    }

    fn date_next(&mut self, _: &DateNext, window: &mut Window, cx: &mut Context<Self>) {
        self.step_date(|d| d.add_days(1), window, cx);
    }

    fn date_prev(&mut self, _: &DatePrev, window: &mut Window, cx: &mut Context<Self>) {
        self.step_date(|d| d.add_days(-1), window, cx);
    }

    fn week_next(&mut self, _: &WeekNext, window: &mut Window, cx: &mut Context<Self>) {
        self.step_date(|d| d.add_days(7), window, cx);
    }

    fn week_prev(&mut self, _: &WeekPrev, window: &mut Window, cx: &mut Context<Self>) {
        self.step_date(|d| d.add_days(-7), window, cx);
    }

    fn month_next(&mut self, _: &MonthNext, window: &mut Window, cx: &mut Context<Self>) {
        self.step_date(|d| add_months(d, 1), window, cx);
    }

    fn month_prev(&mut self, _: &MonthPrev, window: &mut Window, cx: &mut Context<Self>) {
        self.step_date(|d| add_months(d, -1), window, cx);
    }

    fn toggle_calendar(&mut self, _: &ToggleCalendar, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.focused(window, cx) {
            self.flip_calendar(index, window, cx);
        }
    }

    /// Opens or closes the calendar of field `index`. Only one is open at a time.
    fn flip_calendar(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let date = self.date_in(index, cx);
        if let Some(open) = &mut self.open {
            let is_open = open.calendar.is_some_and(|(field, _)| field == index);
            open.calendar = date.filter(|_| !is_open).map(|d| (index, month_of(d)));
        }
        self.focus_field(index, window, cx);
        cx.notify();
    }

    fn close_calendar(&mut self, _: &CloseCalendar, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.open {
            open.calendar = None;
            cx.notify();
        }
    }

    /// The calendar of the date field `index`, showing the month that starts at `month`. A
    /// click on a day picks it.
    fn calendar(
        &self,
        index: usize,
        month: Date,
        picked: Option<Date>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let today = today();
        let turn = |id: &'static str, icon: IconName, tip: &'static str, by: i32| {
            Button::new((id, index))
                .ghost()
                .small()
                .icon(icon)
                .tooltip(tip)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some((_, month)) = this.open.as_mut().and_then(|o| o.calendar.as_mut())
                        && let Some(next) = add_months(*month, by)
                    {
                        *month = next;
                    }
                    this.focus_field(index, window, cx);
                    cx.notify();
                }))
        };
        let header = h_flex()
            .h(em(LINE_H))
            .child(turn("month-prev", IconName::ChevronLeft, "Earlier", -1))
            .child(
                div()
                    .flex_1()
                    .text_center()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(month_name(month)),
            )
            .child(turn("month-next", IconName::ChevronRight, "Later", 1));
        let weekdays = h_flex().children(WEEKDAYS.map(|name| {
            h_flex()
                .w(em(DAY_W))
                .h(em(WEEKDAY_H))
                .justify_center()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(name)
        }));
        let first = month.add_days(-((month.weekday() % 7) as i64));
        let day = |n: usize| {
            let cell = div().w(em(DAY_W)).h(em(DAY_H));
            let Some(date) = first.and_then(|d| d.add_days(n as i64)) else {
                return cell.into_any_element();
            };
            let is_picked = picked == Some(date);
            cell.id(("day", n))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .border_1()
                .border_color(theme.transparent)
                .text_sm()
                .cursor_pointer()
                .when(date.month() != month.month(), |d| {
                    d.text_color(theme.muted_foreground.opacity(0.6))
                })
                .when(today == Some(date), |d| d.border_color(theme.input))
                .map(|d| {
                    if is_picked {
                        d.bg(theme.primary).text_color(theme.primary_foreground)
                    } else {
                        d.hover(|d| d.bg(theme.accent))
                    }
                })
                .child(date.day().to_string())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_date(index, date, window, cx);
                    if let Some(open) = &mut this.open {
                        open.calendar = None;
                    }
                    this.focus_field(index, window, cx);
                }))
                .into_any_element()
        };
        v_flex()
            .w(em(7. * DAY_W + 2. * CALENDAR_PAD + 2.))
            .h(em(CALENDAR_H))
            .p(em(CALENDAR_PAD))
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .child(header)
            .child(weekdays)
            .children((0..6).map(|week| h_flex().children((week * 7..week * 7 + 7).map(day))))
            .into_any_element()
    }

    fn field(
        &self,
        index: usize,
        ui: &FieldUi,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Control::Toggle { focus, on } = &ui.control {
            return self.toggle(index, ui.field.label(), focus, *on, window, cx);
        }
        let theme = cx.theme();
        let label = div()
            .h(em(LABEL_H))
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(SharedString::from(ui.field.label().to_owned()));
        let control = match &ui.control {
            Control::Text(state) => div()
                .key_context("FormLine")
                .child(Input::new(state).small())
                .into_any_element(),
            Control::Multiline(state) => div()
                .child(Textarea::new(state).h(em(MULTILINE_H)))
                .into_any_element(),
            Control::Date(state) => {
                let value = state.read(cx).value();
                let parsed = Date::parse_iso(&value);
                let hint = match parsed {
                    Some(d) => weekday(d).into(),
                    None if value.trim().is_empty() => SharedString::from("Today"),
                    None => SharedString::from("Use YYYY-MM-DD"),
                };
                let invalid = self.invalid == Some(index) && parsed.is_none();
                let calendar = self.open.as_ref().and_then(|o| o.calendar);
                let month = calendar.and_then(|(field, month)| (field == index).then_some(month));
                let icon = Button::new(("calendar", index))
                    .ghost()
                    .xsmall()
                    .icon(super::icons::AppIcon::Calendar)
                    .selected(month.is_some())
                    .tooltip("Pick a date (Alt+\u{2193})")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.flip_calendar(index, window, cx)
                    }));
                let input = div()
                    .key_context(if month.is_some() {
                        "FormLine FormDate FormCalendar"
                    } else {
                        "FormLine FormDate"
                    })
                    .when(invalid, |d| {
                        d.rounded_md().border_1().border_color(theme.danger)
                    })
                    .child(
                        Input::new(state).small().suffix(
                            h_flex()
                                .gap_1p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(if invalid {
                                            theme.danger
                                        } else {
                                            theme.muted_foreground
                                        })
                                        .child(hint),
                                )
                                .child(icon),
                        ),
                    );
                v_flex()
                    .gap_1()
                    .child(input)
                    .children(month.map(|month| self.calendar(index, month, parsed, cx)))
                    .into_any_element()
            }
            Control::Select { focus, chosen } => {
                let options = options(&ui.field);
                let focused = focus.is_focused(window);
                self.chips(
                    index,
                    focus,
                    focused,
                    options,
                    |i| *chosen == Some(i),
                    None,
                    cx,
                )
            }
            Control::Toggle { .. } => div().into_any_element(),
            Control::Multi {
                focus,
                cursor,
                chosen,
            } => {
                let options = options(&ui.field);
                let focused = focus.is_focused(window);
                let cursor = focused.then_some(*cursor);
                self.chips(
                    index,
                    focus,
                    focused,
                    options,
                    |i| chosen.get(i).copied().unwrap_or(false),
                    cursor,
                    cx,
                )
            }
        };
        v_flex()
            .gap_1()
            .child(label)
            .child(control)
            .into_any_element()
    }

    /// A checkbox with its label beside it. Space or a click flips it.
    fn toggle(
        &self,
        index: usize,
        label: &str,
        focus: &FocusHandle,
        on: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let focused = focus.is_focused(window);
        h_flex()
            .id(("toggle", index))
            .key_context("FormChoice")
            .track_focus(focus)
            .min_h(em(TOGGLE_H))
            .px_1()
            .py(em((TOGGLE_H - SMALL_LINE_H) / 2. - 1.))
            .gap_2()
            .items_start()
            .rounded_md()
            .border_1()
            .border_color(if focused {
                theme.ring
            } else {
                theme.transparent
            })
            .cursor_pointer()
            .child(
                div()
                    .size(em(16.))
                    .mt(em(1.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .border_1()
                    .map(|d| {
                        if on {
                            d.bg(theme.primary)
                                .border_color(theme.primary)
                                .text_color(theme.primary_foreground)
                                .child(Icon::new(IconName::Check).xsmall())
                        } else {
                            d.bg(theme.background).border_color(theme.input)
                        }
                    }),
            )
            .child(
                div()
                    .min_w_0()
                    .text_sm()
                    .line_height(em(SMALL_LINE_H))
                    .child(SharedString::from(label.to_owned())),
            )
            .on_click(
                cx.listener(move |this, _, window, cx| this.click_choice(index, 0, window, cx)),
            )
            .into_any_element()
    }

    /// A row of option chips for a select (one chosen) or multi (several, with a cursor
    /// for the keyboard).
    #[allow(clippy::too_many_arguments)]
    fn chips(
        &self,
        index: usize,
        focus: &FocusHandle,
        focused: bool,
        options: &[String],
        is_chosen: impl Fn(usize) -> bool,
        cursor: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let multi = matches!(
            self.open
                .as_ref()
                .and_then(|o| o.fields.get(index))
                .map(|f| &f.control),
            Some(Control::Multi { .. })
        );
        let theme = cx.theme().clone();
        h_flex()
            .id(("choices", index))
            .key_context("FormChoice")
            .track_focus(focus)
            .flex_wrap()
            .gap(em(CHIP_GAP))
            .p_0p5()
            .rounded_md()
            .border_1()
            .border_color(if focused {
                theme.ring
            } else {
                theme.transparent
            })
            .children(options.iter().enumerate().map(|(i, option)| {
                let chosen = is_chosen(i);
                h_flex()
                    .id(("choice", index * 1000 + i))
                    .h(em(CHIP_H))
                    .px_2p5()
                    .gap_1()
                    .rounded_md()
                    .border_1()
                    .text_sm()
                    .cursor_pointer()
                    .map(|d| {
                        if chosen {
                            d.bg(theme.primary)
                                .border_color(theme.primary)
                                .text_color(theme.primary_foreground)
                        } else {
                            d.bg(theme.background)
                                .border_color(theme.input)
                                .hover(|d| d.bg(theme.accent))
                        }
                    })
                    .when(cursor == Some(i), |d| d.border_color(theme.ring))
                    .when(multi && chosen, |d| {
                        d.child(Icon::new(IconName::Check).xsmall())
                    })
                    .child(SharedString::from(option.clone()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.click_choice(index, i, window, cx)
                    }))
            }))
            .into_any_element()
    }
}

/// One control per field, starting from its default.
fn build_fields(
    template: &Template,
    window: &mut Window,
    cx: &mut Context<Form>,
) -> (Vec<FieldUi>, Vec<Subscription>) {
    let today = today();
    let mut subscriptions = Vec::new();
    let fields = template
        .fields()
        .iter()
        .enumerate()
        .map(|(index, field)| {
            let control = match &field.kind {
                FieldKind::Text { default } => {
                    let value = default.clone().unwrap_or_default();
                    let state = cx.new(|cx| InputState::new(window, cx).default_value(value));
                    subscriptions.push(observe_input(&state, cx));
                    Control::Text(state)
                }
                FieldKind::Multiline { default } => {
                    let value = default.clone().unwrap_or_default();
                    let state = cx.new(|cx| TextareaState::new(window, cx).default_value(value));
                    subscriptions.push(observe_input(&state, cx));
                    Control::Multiline(state)
                }
                FieldKind::Date { .. } => {
                    let value = today.map(|d| d.to_string()).unwrap_or_default();
                    let state = cx.new(|cx| {
                        InputState::new(window, cx)
                            .placeholder("YYYY-MM-DD")
                            .default_value(value)
                    });
                    subscriptions.push(cx.subscribe(
                        &state,
                        move |this: &mut Form, state, event: &InputEvent, cx| {
                            if !matches!(event, InputEvent::Change) {
                                return;
                            }
                            // The calendar follows what's typed.
                            if let Some(date) = Date::parse_iso(&state.read(cx).value())
                                && let Some(open) = &mut this.open
                                && let Some((field, month)) = &mut open.calendar
                                && *field == index
                            {
                                *month = month_of(date);
                            }
                            cx.notify();
                        },
                    ));
                    Control::Date(state)
                }
                FieldKind::Select { default, .. } => Control::Select {
                    focus: cx.focus_handle(),
                    chosen: *default,
                },
                FieldKind::Multi {
                    options, default, ..
                } => Control::Multi {
                    focus: cx.focus_handle(),
                    cursor: 0,
                    chosen: (0..options.len()).map(|i| default.contains(&i)).collect(),
                },
                FieldKind::Toggle { default } => Control::Toggle {
                    focus: cx.focus_handle(),
                    on: *default,
                },
            };
            FieldUi {
                field: field.clone(),
                control,
            }
        })
        .collect();
    (fields, subscriptions)
}

fn observe_input<S: gpui::EventEmitter<InputEvent>>(
    state: &Entity<S>,
    cx: &mut Context<Form>,
) -> Subscription {
    cx.subscribe(state, |_, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    })
}

fn focus_handle(control: &Control, cx: &App) -> FocusHandle {
    match control {
        Control::Text(state) | Control::Date(state) => state.read(cx).focus_handle(cx),
        Control::Multiline(state) => state.read(cx).focus_handle(cx),
        Control::Select { focus, .. }
        | Control::Multi { focus, .. }
        | Control::Toggle { focus, .. } => focus.clone(),
    }
}

fn options(field: &Field) -> &[String] {
    match &field.kind {
        FieldKind::Select { options, .. } | FieldKind::Multi { options, .. } => options,
        _ => &[],
    }
}

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Short weekday name, e.g. `Mon`.
fn weekday(date: Date) -> &'static str {
    WEEKDAYS[date.weekday() % 7]
}

fn today() -> Option<Date> {
    yadda_win::local_now().map(|now| now.date())
}

/// The first day of the month of `date`.
fn month_of(date: Date) -> Date {
    Date::new(date.year(), date.month(), 1).unwrap_or(date)
}

/// The same day in another month, or that month's last day if it's shorter.
fn add_months(date: Date, months: i32) -> Option<Date> {
    let month = date.year() * 12 + i32::from(date.month()) - 1 + months;
    let (year, month) = (month.div_euclid(12), month.rem_euclid(12) as u8 + 1);
    let last = date.day();
    let mut days = (last.min(28)..=last).rev();
    days.find_map(|day| Date::new(year, month, day))
}

/// E.g. `January 2027`.
fn month_name(month: Date) -> String {
    DateFormat::parse("%B %Y")
        .map(|format| format.format(DateTime::midnight(month)))
        .unwrap_or_default()
}

/// The first shown date field that holds text but no valid date.
fn invalid_date(open: &Open, cx: &App) -> Option<usize> {
    let shown = visible(open, cx);
    open.fields
        .iter()
        .enumerate()
        .position(|(i, f)| match &f.control {
            _ if !shown.get(i).copied().unwrap_or(true) => false,
            Control::Date(state) => {
                let value = state.read(cx).value();
                !value.trim().is_empty() && Date::parse_iso(&value).is_none()
            }
            _ => false,
        })
}

fn values(open: &Open, cx: &App) -> Values {
    open.fields
        .iter()
        .filter_map(|f| {
            let value = match &f.control {
                Control::Text(state) => Value::Text(state.read(cx).value().to_string()),
                Control::Multiline(state) => Value::Text(state.read(cx).value().to_string()),
                // Empty or invalid: leave it out, so the template uses today.
                Control::Date(state) => Value::Date(Date::parse_iso(&state.read(cx).value())?),
                Control::Select { chosen, .. } => Value::Choice((*chosen)?),
                Control::Toggle { on, .. } => Value::Toggle(*on),
                Control::Multi { chosen, .. } => Value::Choices(
                    chosen
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &c)| c.then_some(i))
                        .collect(),
                ),
            };
            Some((f.field.name.clone(), value))
        })
        .collect()
}

/// The text for copying, and the problems for the form. The clipboard isn't read on the UI
/// thread, so `{{@clipboard}}` stays empty.
fn render(template: &Template, values: &Values) -> Rendered {
    match context() {
        Some(ctx) => template.render(values, &ctx),
        None => Rendered {
            text: String::new(),
            cursor: None,
            errors: Vec::new(),
        },
    }
}

fn context() -> Option<RenderContext> {
    Some(RenderContext {
        now: yadda_win::local_now()?,
        clipboard: None,
    })
}

/// Which fields to show for the values entered so far: a field inside a condition that's
/// false is hidden.
fn visible(open: &Open, cx: &App) -> Vec<bool> {
    match context() {
        Some(ctx) => open.template.visible_fields(&values(open, cx), &ctx),
        None => vec![true; open.fields.len()],
    }
}

/// How much larger than the sizes above everything is, with the text size setting.
fn scale(cx: &App) -> f32 {
    cx.theme().font_size / px(16.)
}

/// Logical window height for these fields: everything fits without scrolling, up to
/// [`MAX_HEIGHT`].
fn height(open: &Open, shown: &[bool], cx: &App) -> f32 {
    let inner = WIDTH - 2. * BODY_PAD;
    let fields = open.numbers(false, shown);
    let controls: f32 = fields
        .iter()
        .map(|i| {
            (
                &open.fields[*i],
                open.calendar.is_some_and(|(c, _)| c == *i),
            )
        })
        .map(|(f, has_calendar)| match &f.control {
            Control::Toggle { .. } => TOGGLE_H,
            Control::Date(_) if has_calendar => LABEL_H + 4. + LINE_H + 4. + CALENDAR_H,
            Control::Text(_) | Control::Date(_) => LABEL_H + 4. + LINE_H,
            Control::Multiline(_) => LABEL_H + 4. + MULTILINE_H,
            Control::Select { .. } | Control::Multi { .. } => {
                let rows = chip_rows(options(&f.field), inner) as f32;
                LABEL_H + 4. + rows * CHIP_H + (rows - 1.) * CHIP_GAP + 4.
            }
        })
        .sum::<f32>()
        + FIELD_GAP * fields.len().saturating_sub(1) as f32;
    let toggles = open.numbers(true, shown);
    let column = |numbers: &[usize], width: f32| -> f32 {
        let labels = numbers.iter().map(|i| open.fields[*i].field.label());
        labels.map(|label| toggle_height(label, width)).sum()
    };
    let content = if open.has_side() {
        let empty = if fields.is_empty() { LINE_H } else { controls };
        empty.max(column(&toggles, SIDE_W - 2. * BODY_PAD))
    } else if fields.is_empty() {
        let (left, right) = split(&toggles);
        let width = if right.is_empty() { inner } else { inner / 2. };
        column(left, width).max(column(right, width))
    } else {
        controls
    };
    let errors = render(&open.template, &values(open, cx)).errors.len();
    let errors = match errors.min(MAX_ERRORS) {
        0 => 0.,
        n => FIELD_GAP + n as f32 * SMALL_LINE_H,
    };
    let total = HEADER_H + 2. * BODY_PAD + content + errors + FOOTER_H;
    let max = match open.calendar {
        Some(_) => MAX_HEIGHT + CALENDAR_H,
        None => MAX_HEIGHT,
    };
    (total.min(max) * scale(cx)).ceil()
}

/// Checkboxes without other fields, in the columns they go in.
fn split(toggles: &[usize]) -> (&[usize], &[usize]) {
    if toggles.len() > MAX_ROWS {
        toggles.split_at(toggles.len().div_ceil(2))
    } else {
        (toggles, &[])
    }
}

/// Height of a checkbox in a column of `width`, estimating how its label wraps.
fn toggle_height(label: &str, width: f32) -> f32 {
    let line = ((width - 34.) / 7.5).max(1.);
    let (mut more, mut x) = (0., 0.);
    for word in label.split_whitespace() {
        let w = word.chars().count() as f32;
        if x > 0. && x + 1. + w > line {
            more += 1.;
            x = 0.;
        }
        // A word that's longer than a line is broken.
        more += (w / line).ceil().max(1.) - 1.;
        x += if x > 0. { w + 1. } else { w };
    }
    TOGGLE_H + more * SMALL_LINE_H
}

/// Rows the chips wrap into, estimating text width from the character count.
fn chip_rows(options: &[String], width: f32) -> usize {
    let mut rows = 1;
    let mut x = 0.;
    for option in options {
        let w = option.chars().count() as f32 * 7.5 + 20. + 16.;
        if x > 0. && x + w > width {
            rows += 1;
            x = 0.;
        }
        x += w + CHIP_GAP;
    }
    rows
}

impl Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let Some(open) = &self.open else {
            return div().size_full().bg(theme.popover).into_any_element();
        };
        let errors = render(&open.template, &values(open, cx)).errors;
        let title = open.name.clone();
        let language = open.language.clone();
        let shown = visible(open, cx);
        // Fields come and go with conditions; the window follows their height.
        let wanted = height(open, &shown, cx);
        let (width, has_side) = (open.width(), open.has_side());
        let (fields, toggles) = (open.numbers(false, &shown), open.numbers(true, &shown));
        if (wanted - open.height).abs() > 0.5 {
            if let Some(open) = &mut self.open {
                open.height = wanted;
            }
            self.popup.resize_form((width * scale(cx), wanted), cx);
        }
        let mut controls = |numbers: &[usize]| -> Vec<AnyElement> {
            let open = self.open.as_ref();
            let fields = numbers.iter().filter_map(|&i| {
                let ui = open?.fields.get(i)?;
                Some(self.field(i, ui, window, cx))
            });
            fields.collect()
        };
        let problems = (!errors.is_empty()).then(|| {
            v_flex().children(errors.into_iter().take(MAX_ERRORS).map(|e| {
                h_flex()
                    .h(em(SMALL_LINE_H))
                    .gap_1p5()
                    .text_xs()
                    .text_color(theme.danger)
                    .child(Icon::new(IconName::TriangleAlert).xsmall())
                    .child(div().truncate().child(e))
            }))
        });
        let main = v_flex()
            .id("fields")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .p(em(BODY_PAD))
            .gap(em(FIELD_GAP));
        let main = if !fields.is_empty() {
            main.children(controls(&fields))
        } else if has_side {
            // Ticking something can still make one appear.
            main.child(
                h_flex()
                    .h(em(LINE_H))
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Nothing to fill in"),
            )
        } else {
            let (left, right) = split(&toggles);
            let column = |toggles| v_flex().flex_1().min_w_0().children(toggles);
            main.child(
                h_flex()
                    .items_start()
                    .child(column(controls(left)))
                    .when(!right.is_empty(), |d| d.child(column(controls(right)))),
            )
        };
        let side = has_side.then(|| {
            v_flex()
                .id("checkboxes")
                .w(em(SIDE_W))
                .flex_none()
                .h_full()
                .overflow_y_scroll()
                .p(em(BODY_PAD))
                .border_l_1()
                .border_color(theme.border.opacity(0.6))
                .children(controls(&toggles))
        });
        let footer = if self.target_gone {
            h_flex()
                .gap_1p5()
                .text_color(theme.warning)
                .child(Icon::new(IconName::TriangleAlert).xsmall())
                .child("The window you came from was closed.")
                .into_any_element()
        } else {
            h_flex()
                .gap_3()
                .child(hint("Tab", "Next", &theme))
                .child(hint("Esc", "Cancel", &theme))
                .into_any_element()
        };
        v_flex()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::next_field))
            .on_action(cx.listener(Self::prev_field))
            .on_action(cx.listener(Self::choice_prev))
            .on_action(cx.listener(Self::choice_next))
            .on_action(cx.listener(Self::choice_toggle))
            .on_action(cx.listener(Self::date_next))
            .on_action(cx.listener(Self::date_prev))
            .on_action(cx.listener(Self::week_next))
            .on_action(cx.listener(Self::week_prev))
            .on_action(cx.listener(Self::month_next))
            .on_action(cx.listener(Self::month_prev))
            .on_action(cx.listener(Self::toggle_calendar))
            .on_action(cx.listener(Self::close_calendar))
            .size_full()
            .font_family(theme.font_family.clone())
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .child(
                // Our own title bar: drag to move the form out of the way.
                h_flex()
                    .h(em(HEADER_H))
                    .flex_none()
                    .pl_3p5()
                    .pr_1p5()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border.opacity(0.6))
                    .child(
                        h_flex()
                            .id("drag")
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .gap_2()
                            .window_control_area(WindowControlArea::Drag)
                            .child(
                                Icon::new(super::icons::AppIcon::Braces)
                                    .small()
                                    .text_color(theme.muted_foreground),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(title),
                            )
                            .when_some(language, |d, language| {
                                d.child(
                                    div()
                                        .flex_none()
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child(language),
                                )
                            }),
                    )
                    .child(
                        div()
                            .id("close")
                            .size(em(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .text_color(theme.muted_foreground)
                            .hover(|d| d.bg(theme.accent))
                            .child(Icon::new(IconName::Close).small())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.cancel(&Cancel, window, cx)),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(main.children(problems))
                    .children(side),
            )
            .child(
                h_flex()
                    .h(em(FOOTER_H))
                    .flex_none()
                    .pl_3p5()
                    .pr_2()
                    .gap_3()
                    .justify_between()
                    .border_t_1()
                    .border_color(theme.border.opacity(0.6))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(footer)
                    .child(
                        h_flex()
                            .flex_none()
                            .gap_2()
                            .child(key("Ctrl ↵", &theme))
                            .child(
                                Button::new("insert")
                                    .primary()
                                    .small()
                                    .label(if self.target_gone { "Copy" } else { "Insert" })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit(&Submit, window, cx)
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}

/// A key hint for the footer, e.g. `Esc` `Cancel`.
fn hint(
    name: &'static str,
    label: &'static str,
    theme: &gpui_component::Theme,
) -> impl IntoElement {
    h_flex().gap_1p5().child(key(name, theme)).child(label)
}

fn key(name: &'static str, theme: &gpui_component::Theme) -> impl IntoElement {
    div()
        .px_1p5()
        .rounded_sm()
        .bg(theme.muted)
        .text_color(theme.foreground.opacity(0.8))
        .child(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_labels_make_a_checkbox_higher() {
        let lines = |label| (toggle_height(label, 192.) - TOGGLE_H) / SMALL_LINE_H + 1.;
        assert_eq!(lines("Paid"), 1.);
        assert_eq!(lines(""), 1.);
        assert_eq!(lines("Include return instructions for the customer"), 3.);
        assert_eq!(lines("Donaudampfschifffahrtsgesellschaft"), 2.);
    }

    #[test]
    fn months_keep_the_day_if_they_have_it() {
        let add = |date: &str, months| {
            let date = Date::parse_iso(date).unwrap();
            add_months(date, months).unwrap().to_string()
        };
        assert_eq!(add("2026-12-28", 1), "2027-01-28");
        assert_eq!(add("2027-01-05", -1), "2026-12-05");
        assert_eq!(add("2027-01-31", 1), "2027-02-28");
        assert_eq!(add("2028-01-31", 1), "2028-02-29");
        assert_eq!(
            month_name(Date::parse_iso("2027-01-01").unwrap()),
            "January 2027"
        );
    }

    #[test]
    fn many_checkboxes_go_in_two_columns() {
        assert_eq!(split(&[1, 2, 3]), (&[1, 2, 3][..], &[][..]));
        let all: Vec<usize> = (0..9).collect();
        assert_eq!(split(&all), (&all[..5], &all[5..]));
    }
}
