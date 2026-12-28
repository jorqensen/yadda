//! The placeholder form: one control per field, shown where the search was or next to
//! the caret.
//!
//! The window is created hidden at startup and reused. Unlike the spotlight it stays open
//! when it loses focus, so the user can copy values from other apps; the hotkey, a click,
//! Alt+Tab or the taskbar bring it back. It closes only on insert or cancel.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, KeyBinding, SharedString,
    Subscription, Window, WindowControlArea, actions, div, prelude::*, px, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, h_flex, v_flex};
use yadda_core::{
    Context as RenderContext, Date, Field, FieldKind, Rendered, Template, Value, Values,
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
        DatePrev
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
    ]);
}

/// Logical width of the form window.
pub const WIDTH: f32 = 440.;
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
const PREVIEW_LINES: usize = 4;
const PREVIEW_LINE_H: f32 = 18.;
const TOGGLE_H: f32 = 28.;
/// Formula problems listed under the preview.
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

struct Open {
    name: SharedString,
    language: Option<SharedString>,
    body: String,
    /// `body`, parsed.
    template: Template,
    target: Target,
    fields: Vec<FieldUi>,
    /// Logical window height for the fields shown now; the window follows it.
    height: f32,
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
            height: 0.,
        };
        let shown = visible(&open, cx);
        open.height = height(&open, &shown, cx);
        let size = (WIDTH * scale(cx), open.height);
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
            let text = render(&open.template, &values, None).text;
            match yadda_win::clipboard::set_text(&text.replace('\n', "\r\n")) {
                Ok(_) => log::info!("target window closed; copied the snippet instead"),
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
        let len = shown.len() as isize;
        let start = current.map_or(if delta > 0 { -1 } else { 0 }, |c| c as isize);
        let next = (1..=len)
            .map(|step| (start + delta * step).rem_euclid(len.max(1)) as usize)
            .find(|&i| shown.get(i).copied().unwrap_or(false));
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

    fn move_choice(&mut self, delta: isize, window: &Window, cx: &mut Context<Self>) {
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

    fn step_date(&mut self, days: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.focused(window, cx) else {
            return;
        };
        let Some(Control::Date(state)) = self
            .open
            .as_ref()
            .and_then(|o| o.fields.get(index))
            .map(|f| &f.control)
        else {
            return;
        };
        let current = Date::parse_iso(&state.read(cx).value())
            .or_else(|| yadda_win::local_now().map(|now| now.date()));
        if let Some(date) = current.and_then(|d| d.add_days(days)) {
            state.update(cx, |s, cx| s.set_value(date.to_string(), window, cx));
            if self.invalid == Some(index) {
                self.invalid = None;
            }
            cx.notify();
        }
    }

    fn date_next(&mut self, _: &DateNext, window: &mut Window, cx: &mut Context<Self>) {
        self.step_date(1, window, cx);
    }

    fn date_prev(&mut self, _: &DatePrev, window: &mut Window, cx: &mut Context<Self>) {
        self.step_date(-1, window, cx);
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
                div()
                    .key_context("FormLine FormDate")
                    .when(invalid, |d| {
                        d.rounded_md().border_1().border_color(theme.danger)
                    })
                    .child(
                        Input::new(state).small().suffix(
                            div()
                                .text_xs()
                                .text_color(if invalid {
                                    theme.danger
                                } else {
                                    theme.muted_foreground
                                })
                                .child(hint),
                        ),
                    )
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
            .h(em(TOGGLE_H))
            .px_1()
            .gap_2()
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
            .child(div().text_sm().child(SharedString::from(label.to_owned())))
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
    let today = yadda_win::local_now().map(|now| now.date());
    let mut subscriptions = Vec::new();
    let fields = template
        .fields()
        .iter()
        .map(|field| {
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
                    subscriptions.push(observe_input(&state, cx));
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

/// Short weekday name, e.g. `Mon`.
fn weekday(date: Date) -> &'static str {
    const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    NAMES[date.weekday() % 7]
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

/// Renders for the preview (`clipboard` is a stand-in) or for copying (`None`: the real
/// clipboard isn't read on the UI thread, so `{{@clipboard}}` stays empty).
fn render(template: &Template, values: &Values, clipboard: Option<&str>) -> Rendered {
    match context(clipboard) {
        Some(ctx) => template.render(values, &ctx),
        None => Rendered {
            text: String::new(),
            cursor: None,
            errors: Vec::new(),
        },
    }
}

fn context(clipboard: Option<&str>) -> Option<RenderContext> {
    Some(RenderContext {
        now: yadda_win::local_now()?,
        clipboard: clipboard.map(str::to_owned),
    })
}

/// Which fields to show for the values entered so far: a field inside a condition that's
/// false is hidden.
fn visible(open: &Open, cx: &App) -> Vec<bool> {
    match context(None) {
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
    let fields: Vec<&FieldUi> = open
        .fields
        .iter()
        .zip(shown)
        .filter_map(|(f, &shown)| shown.then_some(f))
        .collect();
    let controls: f32 = fields
        .iter()
        .map(|f| match &f.control {
            Control::Toggle { .. } => TOGGLE_H,
            Control::Text(_) | Control::Date(_) => LABEL_H + 4. + LINE_H,
            Control::Multiline(_) => LABEL_H + 4. + MULTILINE_H,
            Control::Select { .. } | Control::Multi { .. } => {
                let rows = chip_rows(options(&f.field), inner) as f32;
                LABEL_H + 4. + rows * CHIP_H + (rows - 1.) * CHIP_GAP + 4.
            }
        })
        .sum::<f32>()
        + FIELD_GAP * fields.len().saturating_sub(1) as f32;
    let preview = render(&open.template, &values(open, cx), Some("‹clipboard›"));
    let lines = preview.text.lines().count().clamp(1, PREVIEW_LINES) as f32;
    let errors = preview.errors.len().min(MAX_ERRORS) as f32 * PREVIEW_LINE_H;
    let preview_h = LABEL_H + 4. + lines * PREVIEW_LINE_H + 16. + errors;
    let total = HEADER_H + 2. * BODY_PAD + controls + FIELD_GAP + preview_h + FOOTER_H;
    (total.min(MAX_HEIGHT) * scale(cx)).ceil()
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
        let preview = render(&open.template, &values(open, cx), Some("‹clipboard›"));
        let errors = preview.errors;
        let preview = preview.text;
        let title = open.name.clone();
        let language = open.language.clone();
        let shown = visible(open, cx);
        // Fields come and go with conditions; the window follows their height.
        let wanted = height(open, &shown, cx);
        if (wanted - open.height).abs() > 0.5 {
            if let Some(open) = &mut self.open {
                open.height = wanted;
            }
            window.resize(gpui::size(px(WIDTH * scale(cx)), px(wanted)));
        }
        let fields: Vec<AnyElement> = shown
            .iter()
            .enumerate()
            .filter(|(_, shown)| **shown)
            .filter_map(|(i, _)| {
                let open = self.open.as_ref()?;
                let ui = open.fields.get(i)?;
                Some(self.field(i, ui, window, cx))
            })
            .collect();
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
                v_flex()
                    .id("fields")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(em(BODY_PAD))
                    .gap(em(FIELD_GAP))
                    .children(fields)
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .h(em(LABEL_H))
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.muted_foreground)
                                    .child("Preview"),
                            )
                            .child(
                                div()
                                    .id("preview")
                                    .max_h(em(PREVIEW_LINES as f32 * PREVIEW_LINE_H + 16.))
                                    .overflow_y_scroll()
                                    .px_2p5()
                                    .py_2()
                                    .rounded_md()
                                    .bg(theme.muted.opacity(0.5))
                                    .text_sm()
                                    .line_height(rems(1.125))
                                    .text_color(theme.foreground.opacity(0.8))
                                    .child(preview),
                            )
                            .children(errors.into_iter().take(MAX_ERRORS).map(|e| {
                                h_flex()
                                    .h(em(PREVIEW_LINE_H))
                                    .gap_1p5()
                                    .text_xs()
                                    .text_color(theme.danger)
                                    .child(Icon::new(IconName::TriangleAlert).xsmall())
                                    .child(div().truncate().child(e))
                            })),
                    ),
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
