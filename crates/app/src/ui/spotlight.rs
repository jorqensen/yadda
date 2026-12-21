use std::rc::Rc;
use std::sync::mpsc::Sender;

use gpui::{
    App, Context, Entity, FontWeight, HighlightStyle, KeyBinding, SharedString, StyledText,
    Subscription, Window, actions, div, prelude::*, px,
};
use snippets_core::{Match, Snippet, search};

use gpui::Focusable;

use super::text_input::TextInput;
use super::{Popup, theme};
use crate::engine::Command;

actions!(spotlight, [Dismiss, Confirm, SelectPrev, SelectNext]);

const CONTEXT: &str = "Spotlight";
const MAX_RESULTS: usize = 7;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
        KeyBinding::new("enter", Confirm, Some(CONTEXT)),
        KeyBinding::new("up", SelectPrev, Some(CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(CONTEXT)),
        KeyBinding::new("ctrl-p", SelectPrev, Some(CONTEXT)),
        KeyBinding::new("ctrl-n", SelectNext, Some(CONTEXT)),
    ]);
}

pub struct Spotlight {
    popup: Rc<Popup>,
    snippets: Vec<Snippet>,
    engine: Sender<Command>,
    input: Entity<TextInput>,
    query: String,
    results: Vec<Match>,
    selected: usize,
    _subscriptions: Vec<Subscription>,
}

impl Spotlight {
    pub fn new(
        popup: Rc<Popup>,
        snippets: Vec<Snippet>,
        engine: Sender<Command>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextInput::new("Search snippets…", cx));
        let subscriptions = vec![
            cx.observe(&input, |this, input, cx| {
                let query = input.read(cx).text().to_owned();
                if query != this.query {
                    this.query = query;
                    this.refresh();
                    cx.notify();
                }
            }),
            cx.observe_window_activation(window, Self::on_activation),
        ];
        let results = search("", &snippets);
        Self {
            popup,
            snippets,
            engine,
            input,
            query: String::new(),
            results,
            selected: 0,
            _subscriptions: subscriptions,
        }
    }

    fn refresh(&mut self) {
        self.results = search(&self.query, &self.snippets);
        self.results.truncate(MAX_RESULTS);
        self.selected = 0;
    }

    fn on_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            // Every show starts fresh.
            self.input.update(cx, |input, cx| input.clear(cx));
            self.query.clear();
            self.refresh();
            let focus = self.input.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
            cx.notify();
        } else {
            // Clicked elsewhere: hide without taking focus back.
            self.popup.hide(false);
        }
    }

    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, _: &mut Context<Self>) {
        self.popup.hide(true);
    }

    fn confirm(&mut self, _: &Confirm, _: &mut Window, _: &mut Context<Self>) {
        let Some(m) = self.results.get(self.selected) else {
            return;
        };
        let Some(snippet) = self.snippets.get(m.index) else {
            return;
        };
        let target = self.popup.target();
        self.popup.hide(false);
        let Some(target) = target else {
            log::warn!("no target window to insert into");
            return;
        };
        let command = Command::Insert {
            target,
            body: snippet.body.clone(),
        };
        if self.engine.send(command).is_err() {
            log::error!("engine thread is gone");
        }
    }

    fn select_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        self.selected = self.selected.saturating_sub(1);
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        self.selected = (self.selected + 1).min(self.results.len().saturating_sub(1));
        cx.notify();
    }

    fn row(&self, i: usize, m: &Match) -> impl IntoElement + use<> {
        let snippet = &self.snippets[m.index];
        let highlight = HighlightStyle {
            color: Some(theme::accent().into()),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        let name = StyledText::new(SharedString::from(snippet.name.clone()))
            .with_highlights(m.highlights.iter().map(move |r| (r.clone(), highlight)));
        let first_line: String = snippet.body.lines().next().unwrap_or("").to_owned();
        div()
            .px_3()
            .py_2()
            .rounded_lg()
            .flex()
            .gap_4()
            .justify_between()
            .when(i == self.selected, |d| d.bg(theme::row_selected()))
            .child(div().flex_none().child(name))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(theme::text_muted())
                    .child(first_line),
            )
    }
}

impl Render for Spotlight {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.popup.log_first_render();
        let preview = self
            .results
            .get(self.selected)
            .and_then(|m| self.snippets.get(m.index))
            .map(|s| s.body.clone());
        div()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::select_next))
            .size_full()
            .flex()
            .flex_col()
            .font_family("Segoe UI")
            .bg(theme::background())
            .border_1()
            .border_color(theme::border())
            .rounded_xl()
            .overflow_hidden()
            .text_color(theme::text())
            .child(
                div()
                    .px_4()
                    .py_3()
                    .text_xl()
                    .border_b_1()
                    .border_color(theme::divider())
                    .child(self.input.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .p_2()
                    .gap_1()
                    .when(self.results.is_empty(), |d| {
                        d.child(
                            div()
                                .px_3()
                                .py_2()
                                .text_color(theme::text_muted())
                                .child("No matching snippets"),
                        )
                    })
                    .children(self.results.iter().enumerate().map(|(i, m)| self.row(i, m))),
            )
            .when_some(preview, |d, body| {
                d.child(
                    div()
                        .px_4()
                        .py_3()
                        .max_h(px(88.))
                        .overflow_hidden()
                        .border_t_1()
                        .border_color(theme::divider())
                        .text_sm()
                        .text_color(theme::text_muted())
                        .child(body),
                )
            })
    }
}
