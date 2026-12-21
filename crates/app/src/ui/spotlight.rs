use gpui::{
    App, Context, Entity, Focusable, FontWeight, HighlightStyle, KeyBinding, SharedString,
    StyledText, Subscription, Window, actions, div, prelude::*, px,
};
use gpui_component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use snippets_core::{Match, Snippet, Values, parse, search};
use std::rc::Rc;

use super::Popup;
use super::chips;
use super::form;
use super::icons::AppIcon;
use super::text_input::TextInput;
use crate::engine::Command;
use crate::settings::ThemePref;
use crate::state::{self, AppState};
use crate::store::{Store, Version};

actions!(
    spotlight,
    [Dismiss, Confirm, SelectPrev, SelectNext, NextLanguage]
);

const CONTEXT: &str = "Spotlight";
const MAX_RESULTS: usize = 6;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
        KeyBinding::new("enter", Confirm, Some(CONTEXT)),
        KeyBinding::new("up", SelectPrev, Some(CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(CONTEXT)),
        KeyBinding::new("ctrl-p", SelectPrev, Some(CONTEXT)),
        KeyBinding::new("ctrl-n", SelectNext, Some(CONTEXT)),
        KeyBinding::new("tab", NextLanguage, Some(CONTEXT)),
    ]);
}

pub struct Spotlight {
    popup: Rc<Popup>,
    store: Entity<Store>,
    snippets: Vec<Snippet>,
    /// Each snippet's language versions, by the same index as `snippets`.
    versions: Vec<Vec<Version>>,
    /// The version to insert, by snippet index: the preferred language unless Tab changed it.
    chosen: Vec<usize>,
    input: Entity<TextInput>,
    query: String,
    results: Vec<Match>,
    selected: usize,
    _subscriptions: Vec<Subscription>,
}

impl Spotlight {
    pub fn new(
        popup: Rc<Popup>,
        store: Entity<Store>,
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
            cx.observe(&store, |this, _, cx| {
                this.load_snippets(cx);
                cx.notify();
            }),
            // The spotlight window lives as long as the app, so it follows the system theme.
            cx.observe_window_appearance(window, |this, _, cx| {
                if this.store.read(cx).settings().theme == ThemePref::System {
                    state::apply_theme(cx);
                }
            }),
        ];
        let mut this = Self {
            popup,
            store,
            snippets: Vec::new(),
            versions: Vec::new(),
            chosen: Vec::new(),
            input,
            query: String::new(),
            results: Vec::new(),
            selected: 0,
            _subscriptions: subscriptions,
        };
        this.load_snippets(cx);
        this
    }

    fn load_snippets(&mut self, cx: &App) {
        let store = self.store.read(cx);
        let preferred = store.settings().preferred_language.as_deref();
        let records = store.snippets();
        self.snippets = records
            .iter()
            .map(|s| Snippet {
                name: s.name.clone(),
                body: s.body.clone(),
            })
            .collect();
        self.versions = records.iter().map(|s| s.versions()).collect();
        self.chosen = records
            .iter()
            .map(|s| s.preferred_version(preferred))
            .collect();
        self.refresh();
    }

    /// The selected snippet's index and the version chosen for it.
    fn selected_version(&self) -> Option<(usize, &Version)> {
        let index = self.results.get(self.selected)?.index;
        let chosen = self.chosen.get(index).copied().unwrap_or(0);
        Some((index, self.versions.get(index)?.get(chosen)?))
    }

    /// Tab: the selected snippet's next language.
    fn next_language(&mut self, _: &NextLanguage, _: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.results.get(self.selected).map(|m| m.index) else {
            return;
        };
        let count = self.versions.get(index).map_or(0, Vec::len);
        if let Some(chosen) = self.chosen.get_mut(index)
            && count > 1
        {
            *chosen = (*chosen + 1) % count;
            cx.notify();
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
            self.load_snippets(cx);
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

    fn confirm(&mut self, _: &Confirm, _: &mut Window, cx: &mut Context<Self>) {
        let Some((index, version)) = self.selected_version() else {
            return;
        };
        let Some(snippet) = self.snippets.get(index) else {
            return;
        };
        let versions = self.versions.get(index).cloned().unwrap_or_default();
        let active = self.chosen.get(index).copied().unwrap_or(0);
        let body = version.body.clone();
        // Picking a language makes it the preferred one from now on.
        if versions.len() > 1 {
            let language = version.language.clone();
            self.store.update(cx, |s, cx| {
                s.update_settings(|s| s.preferred_language = language, cx)
            });
        }
        let Some(target) = self.popup.target() else {
            self.popup.hide(false);
            log::warn!("no target window to insert into");
            return;
        };
        // A snippet that doesn't parse goes to the engine anyway, which logs why.
        if let Ok(template) = parse(&body)
            && (template.needs_form() || versions.len() > 1)
        {
            let request = form::Request {
                name: snippet.name.clone(),
                versions,
                active,
                template,
                target,
                caret: self.popup.caret(),
            };
            // Show the form before hiding the spotlight, so focus never passes through
            // another window.
            state::open_form(request, cx);
            self.popup.hide(false);
            return;
        }
        self.popup.hide(false);
        let command = Command::Insert {
            target,
            body,
            values: Values::new(),
            options: self.store.read(cx).settings().insert_options(),
        };
        if cx.global::<AppState>().engine.send(command).is_err() {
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

    fn row(&self, i: usize, m: &Match, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let snippet = &self.snippets[m.index];
        let versions = self.versions.get(m.index).map_or(&[][..], Vec::as_slice);
        let chosen = self.chosen.get(m.index).copied().unwrap_or(0);
        let body = versions
            .get(chosen)
            .map_or(snippet.body.as_str(), |v| v.body.as_str());
        let selected = i == self.selected;
        let highlight = HighlightStyle {
            color: Some(theme.blue),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        let name = StyledText::new(SharedString::from(snippet.name.clone()))
            .with_highlights(m.highlights.iter().map(move |r| (r.clone(), highlight)));
        // Fields read as their labels, set apart, instead of `{{…}}`.
        let (line, labels) = chips::summary_line(body);
        let label_style = HighlightStyle {
            font_weight: Some(FontWeight::MEDIUM),
            ..Default::default()
        };
        let first_line = StyledText::new(SharedString::from(line))
            .with_highlights(labels.into_iter().map(move |r| (r, label_style)));
        let icon = if body.contains("{{") {
            AppIcon::Braces
        } else {
            AppIcon::FileText
        };
        let (fg, muted) = if selected {
            (
                theme.accent_foreground,
                theme.accent_foreground.opacity(0.65),
            )
        } else {
            (theme.popover_foreground, theme.muted_foreground)
        };
        h_flex()
            .h(px(32.))
            .px_2()
            .gap_2()
            .rounded_lg()
            .text_sm()
            .text_color(fg)
            .when(selected, |d| d.bg(theme.accent))
            .child(Icon::new(icon).small().text_color(muted))
            .child(div().flex_none().max_w(px(240.)).truncate().child(name))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(first_line),
            )
            .when(versions.len() > 1, |d| {
                d.child(
                    h_flex()
                        .flex_none()
                        .gap_0p5()
                        .children(versions.iter().enumerate().map(|(j, v)| {
                            let on = j == chosen;
                            div()
                                .px_1()
                                .rounded_sm()
                                .text_xs()
                                .when(on, |d| {
                                    d.bg(theme.blue.opacity(0.15)).text_color(theme.blue)
                                })
                                .when(!on, |d| d.text_color(muted))
                                .child(short_language(v))
                        })),
                )
            })
    }
}

/// A language's short form for a badge, e.g. `EN` for English.
fn short_language(version: &Version) -> String {
    version
        .label()
        .chars()
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// A key hint for the footer, e.g. `↵` `Insert`.
fn hint(key: &'static str, label: &'static str, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    h_flex()
        .gap_1p5()
        .child(
            div()
                .px_1p5()
                .rounded_sm()
                .bg(theme.muted)
                .text_color(theme.foreground.opacity(0.8))
                .child(key),
        )
        .child(label)
}

impl Render for Spotlight {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.popup.log_first_render();
        let theme = cx.theme();
        v_flex()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::next_language))
            .size_full()
            .font_family(theme.font_family.clone())
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .rounded_xl()
            .overflow_hidden()
            .text_color(theme.popover_foreground)
            .child(
                h_flex()
                    .h(px(44.))
                    .px_3p5()
                    .gap_2p5()
                    .flex_none()
                    .border_b_1()
                    .border_color(theme.border.opacity(0.6))
                    .child(
                        Icon::new(AppIcon::Search)
                            .size(px(16.))
                            .text_color(theme.muted_foreground),
                    )
                    // A line box as tall as the text, so it centers against the icon.
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(16.))
                            .line_height(px(20.))
                            .child(self.input.clone()),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .p_1()
                    .gap_px()
                    .when(self.results.is_empty(), |d| {
                        d.child(
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child("No matching snippets"),
                        )
                    })
                    .children(
                        self.results
                            .iter()
                            .enumerate()
                            .map(|(i, m)| self.row(i, m, cx)),
                    ),
            )
            .child(
                h_flex()
                    .h(px(30.))
                    .px_3p5()
                    .flex_none()
                    .gap_3()
                    .justify_end()
                    .border_t_1()
                    .border_color(theme.border.opacity(0.6))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .when(
                        self.selected_version().is_some_and(|(i, _)| {
                            self.versions.get(i).is_some_and(|v| v.len() > 1)
                        }),
                        |d| d.child(hint("Tab", "Language", cx)),
                    )
                    .child(hint("↵", "Insert", cx))
                    .child(hint("Esc", "Close", cx)),
            )
    }
}
