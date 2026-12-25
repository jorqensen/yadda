use gpui::{
    AnyElement, App, Context, Entity, Focusable, FontWeight, HighlightStyle, KeyBinding,
    ScrollHandle, SharedString, StyledText, Subscription, Window, actions, div, prelude::*,
};
use gpui_component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use snippets_core::{Field, Match, Snippet, Values, parse, search, with_options};
use std::rc::Rc;

use super::chips;
use super::form;
use super::icons::AppIcon;
use super::text_input::TextInput;
use super::{Popup, em};
use crate::engine::Command;
use crate::settings::{Settings, ThemePref};
use crate::state::{self, AppState};
use crate::store::{Store, Version};

actions!(spotlight, [Dismiss, Confirm, SelectPrev, SelectNext]);

const CONTEXT: &str = "Spotlight";
/// Heights at the default text size.
const SEARCH_H: f32 = 44.;
const ROW_H: f32 = 32.;
const FOOTER_H: f32 = 30.;
const SEARCH_HINT: &str = "Search snippets…";
const LANGUAGE_HINT: &str = "Which language?";

/// Logical size of the window: as tall as the number of results it lists.
pub fn window_size(settings: &Settings) -> (f32, f32) {
    let scale = settings.text_size.px() / 16.;
    let rows = settings.search_results() as f32;
    // The list's padding, a pixel between the rows, the window's border and some room.
    let list = rows * ROW_H + (rows - 1.) + 8. + 5.;
    (560. * scale, ((SEARCH_H + list + FOOTER_H) * scale).ceil())
}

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

/// The step after picking a snippet that's written in several languages.
struct Picking {
    /// The picked snippet.
    index: usize,
    /// Its versions that match what's typed.
    options: Vec<usize>,
    /// The search to go back to, and the row that was selected.
    query: String,
    selected: usize,
}

pub struct Spotlight {
    popup: Rc<Popup>,
    store: Entity<Store>,
    snippets: Vec<Snippet>,
    /// The languages each snippet can be inserted in, by the same index as `snippets`.
    versions: Vec<Vec<Version>>,
    /// The language to preselect: the last one picked.
    preferred: Option<String>,
    /// Set while the list shows a snippet's languages instead of the search results.
    picking: Option<Picking>,
    input: Entity<TextInput>,
    query: String,
    results: Vec<Match>,
    selected: usize,
    max_results: usize,
    /// Whether rows show the start of the snippet's text.
    shows_text: bool,
    /// Keeps the selected row in view when there are more languages than fit.
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl Spotlight {
    pub fn new(
        popup: Rc<Popup>,
        store: Entity<Store>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextInput::new(SEARCH_HINT, cx));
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
                this.popup.set_search_layout(this.store.read(cx).settings());
                // The picked snippet may be gone or have moved.
                if this.picking.is_some() {
                    this.show_search(String::new(), cx);
                }
                cx.notify();
            }),
            // The spotlight window lives as long as the app, so it follows the system theme.
            cx.observe_window_appearance(window, |this, _, cx| {
                if this.store.read(cx).settings().theme == ThemePref::System {
                    state::apply_appearance(cx);
                }
            }),
        ];
        let mut this = Self {
            popup,
            store,
            snippets: Vec::new(),
            versions: Vec::new(),
            preferred: None,
            picking: None,
            input,
            query: String::new(),
            results: Vec::new(),
            selected: 0,
            max_results: 0,
            shows_text: true,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        this.load_snippets(cx);
        this.popup.set_search_layout(this.store.read(cx).settings());
        this
    }

    fn load_snippets(&mut self, cx: &App) {
        let store = self.store.read(cx);
        let settings = store.settings();
        self.preferred = settings.preferred_language.clone();
        self.max_results = settings.search_results();
        self.shows_text = settings.search_shows_text;
        self.versions = store.snippets().iter().map(|s| s.insertable()).collect();
        self.snippets = store
            .snippets()
            .iter()
            .zip(&self.versions)
            .map(|(s, versions)| Snippet {
                name: s.name.clone(),
                bodies: versions.iter().map(|v| v.body.clone()).collect(),
            })
            .collect();
        self.refresh();
    }

    /// Starts over at the search. `query` is what it's searching for.
    fn show_search(&mut self, query: String, cx: &mut Context<Self>) {
        self.picking = None;
        self.input
            .update(cx, |input, cx| input.reset(query.clone(), SEARCH_HINT, cx));
        self.query = query;
        self.refresh();
        cx.notify();
    }

    /// Lists the languages of snippet `index`, with the last one picked selected.
    fn show_languages(&mut self, index: usize, cx: &mut Context<Self>) {
        self.picking = Some(Picking {
            index,
            options: Vec::new(),
            query: std::mem::take(&mut self.query),
            selected: self.selected,
        });
        self.input
            .update(cx, |input, cx| input.reset("", LANGUAGE_HINT, cx));
        self.refresh();
        cx.notify();
    }

    /// The version of snippet `index` in the preferred language, or its first.
    fn preferred_version(&self, index: usize) -> usize {
        let Some(preferred) = &self.preferred else {
            return 0;
        };
        self.versions
            .get(index)
            .and_then(|v| v.iter().position(|v| v.is_in(preferred)))
            .unwrap_or(0)
    }

    /// Lists what matches the query: snippets, or the picked snippet's languages.
    fn refresh(&mut self) {
        self.selected = 0;
        let Some(index) = self.picking.as_ref().map(|p| p.index) else {
            self.results = search(&self.query, &self.snippets);
            self.results.truncate(self.max_results);
            return;
        };
        let typed = self.query.trim().to_lowercase();
        let options: Vec<usize> = self
            .versions
            .get(index)
            .into_iter()
            .flatten()
            .enumerate()
            .filter(|(_, v)| v.label().to_lowercase().contains(&typed))
            .map(|(i, _)| i)
            .collect();
        let preferred = self.preferred_version(index);
        self.selected = options.iter().position(|&i| i == preferred).unwrap_or(0);
        if let Some(picking) = &mut self.picking {
            picking.options = options;
        }
        self.scroll.scroll_to_item(self.selected);
    }

    /// How many rows the list has.
    fn row_count(&self) -> usize {
        self.picking
            .as_ref()
            .map_or(self.results.len(), |p| p.options.len())
    }

    fn on_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            // Every show starts fresh.
            self.load_snippets(cx);
            self.show_search(String::new(), cx);
            let focus = self.input.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
            cx.notify();
        } else {
            // Clicked elsewhere: hide without taking focus back.
            self.popup.hide(false);
            self.show_search(String::new(), cx);
        }
    }

    /// Esc: back from the languages to the search, then closes.
    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        match self.picking.take() {
            Some(picking) => {
                self.show_search(picking.query, cx);
                self.selected = picking.selected.min(self.results.len().saturating_sub(1));
            }
            None => self.popup.hide(true),
        }
    }

    fn confirm(&mut self, _: &Confirm, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(picking) = &self.picking {
            if let Some(&version) = picking.options.get(self.selected) {
                self.insert(picking.index, version, cx);
            }
            return;
        }
        let Some(index) = self.results.get(self.selected).map(|m| m.index) else {
            return;
        };
        if self.versions.get(index).is_some_and(|v| v.len() > 1) {
            self.show_languages(index, cx);
        } else {
            self.insert(index, 0, cx);
        }
    }

    /// Inserts version `version` of snippet `index`, through the form if it has fields.
    fn insert(&mut self, index: usize, version: usize, cx: &mut Context<Self>) {
        let (Some(snippet), Some(versions)) = (self.snippets.get(index), self.versions.get(index))
        else {
            return;
        };
        let Some(Version {
            language,
            body,
            options,
        }) = versions.get(version).cloned()
        else {
            return;
        };
        let body = with_options(&options, &body);
        let name = snippet.name.clone();
        // Only a real choice counts; a snippet in one language doesn't change the preference.
        let language = language.filter(|_| versions.len() > 1);
        if let Some(language) = language.clone() {
            self.store.update(cx, |s, cx| {
                s.update_settings(|s| s.preferred_language = Some(language), cx)
            });
        }
        let Some(target) = self.popup.target() else {
            self.popup.hide(false);
            log::warn!("no target window to insert into");
            return;
        };
        // A snippet that doesn't parse goes to the engine anyway, which logs why.
        if let Ok(template) = parse(&body)
            && template.needs_form()
        {
            let request = form::Request {
                name,
                language,
                body,
                template,
                target,
                caret: self.popup.caret(),
                spotlight: self.popup.rect(),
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
        self.scroll.scroll_to_item(self.selected);
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        self.selected = (self.selected + 1).min(self.row_count().saturating_sub(1));
        self.scroll.scroll_to_item(self.selected);
        cx.notify();
    }

    /// A click on row `i`: the same as Enter on it.
    fn click_row(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = i;
        self.confirm(&Confirm, window, cx);
    }

    /// A search result.
    fn snippet_row(&self, i: usize, m: &Match, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let snippet = &self.snippets[m.index];
        let versions = self.versions.get(m.index).map_or(&[][..], Vec::as_slice);
        let (options, body) = versions
            .get(self.preferred_version(m.index))
            .map_or((&[][..], ""), |v| (v.options.as_slice(), v.body.as_str()));
        // On the filled row, the color would disappear.
        let filled = i == self.selected && state::current_palette(cx).1.fills_selection();
        let highlight = HighlightStyle {
            color: (!filled).then_some(theme.list_highlight_foreground),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        let name = StyledText::new(SharedString::from(snippet.name.clone()))
            .with_highlights(m.highlights.iter().map(move |r| (r.clone(), highlight)));
        let icon = if body.contains("{{") {
            AppIcon::Braces
        } else {
            AppIcon::FileText
        };
        let languages = (versions.len() > 1).then_some(versions.len());
        self.row(i, icon, name, (options, body), languages, cx)
    }

    /// A language of the picked snippet, with the start of its text.
    fn language_row(&self, i: usize, version: &Version, cx: &mut Context<Self>) -> AnyElement {
        let name = StyledText::new(SharedString::from(version.label().to_owned()));
        self.row(
            i,
            AppIcon::Globe,
            name,
            (&version.options, &version.body),
            None,
            cx,
        )
    }

    fn row(
        &self,
        i: usize,
        icon: AppIcon,
        name: StyledText,
        (options, body): (&[Field], &str),
        languages: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let selected = i == self.selected;
        // Fields read as their labels, set apart, instead of `{{…}}`.
        let (line, labels) = chips::summary_line(options, body);
        let label_style = HighlightStyle {
            font_weight: Some(FontWeight::MEDIUM),
            ..Default::default()
        };
        let first_line = StyledText::new(SharedString::from(line))
            .with_highlights(labels.into_iter().map(move |r| (r, label_style)));
        let filled = state::current_palette(cx).1.fills_selection();
        let (bg, fg, muted) = if selected && filled {
            let fg = theme.primary_foreground;
            (theme.primary, fg, fg.opacity(0.75))
        } else if selected {
            let fg = theme.accent_foreground;
            (theme.accent, fg, fg.opacity(0.65))
        } else {
            let hover = theme.accent.opacity(0.5);
            (hover, theme.popover_foreground, theme.muted_foreground)
        };
        h_flex()
            .id(("row", i))
            .h(em(ROW_H))
            .px_2()
            .gap_2()
            .rounded_lg()
            .text_sm()
            .text_color(fg)
            .cursor_pointer()
            .when(selected, |d| d.bg(bg))
            .when(!selected, |d| d.hover(|d| d.bg(bg)))
            .child(Icon::new(icon).small().text_color(muted))
            .child(
                div()
                    .truncate()
                    .map(|d| {
                        if self.shows_text {
                            d.flex_none().max_w(em(240.))
                        } else {
                            d.flex_1().min_w_0()
                        }
                    })
                    .child(name),
            )
            .when(self.shows_text, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(muted)
                        .child(first_line),
                )
            })
            // Written in several languages: picking it asks which one.
            .when_some(languages, |d, count| {
                d.child(
                    h_flex()
                        .flex_none()
                        .gap_1()
                        .text_xs()
                        .text_color(muted)
                        .child(Icon::new(AppIcon::Globe).xsmall().text_color(muted))
                        .child(count.to_string()),
                )
            })
            .on_click(cx.listener(move |this, _, window, cx| this.click_row(i, window, cx)))
            .into_any_element()
    }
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The other windows have a `Root`, which does this.
        window.set_rem_size(cx.theme().font_size);
        self.popup.log_first_render();
        // The snippet whose languages are listed, if any.
        let picked = self.picking.as_ref().and_then(|p| {
            let name = self.snippets.get(p.index)?.name.clone();
            Some((SharedString::from(name), p))
        });
        let (rows, empty): (Vec<AnyElement>, _) = match &picked {
            Some((_, picking)) => (
                picking
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &v)| {
                        let version = self.versions.get(picking.index)?.get(v)?;
                        Some(self.language_row(i, version, cx))
                    })
                    .collect(),
                "No matching languages",
            ),
            None => (
                self.results
                    .iter()
                    .enumerate()
                    .map(|(i, m)| self.snippet_row(i, m, cx))
                    .collect(),
                "No matching snippets",
            ),
        };
        let picked = picked.map(|(name, _)| name);
        let back = if picked.is_some() { "Back" } else { "Close" };
        let theme = cx.theme();
        v_flex()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::select_next))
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
                    .h(em(SEARCH_H))
                    .px_3p5()
                    .gap_2p5()
                    .flex_none()
                    .border_b_1()
                    .border_color(theme.border.opacity(0.6))
                    .child(
                        Icon::new(AppIcon::Search)
                            .size(em(16.))
                            .text_color(theme.muted_foreground),
                    )
                    .when_some(picked, |d, name| {
                        d.child(
                            div()
                                .flex_none()
                                .max_w(em(260.))
                                .truncate()
                                .px_2()
                                .py_0p5()
                                .rounded_md()
                                .bg(theme.muted)
                                .text_sm()
                                .child(name),
                        )
                    })
                    // A line box as tall as the text, so it centers against the icon.
                    .child(
                        div()
                            .flex_1()
                            .text_size(em(16.))
                            .line_height(em(20.))
                            .child(self.input.clone()),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .id("list")
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p_1()
                    .gap_px()
                    .when(rows.is_empty(), |d| {
                        d.child(
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(empty),
                        )
                    })
                    .children(rows),
            )
            .child(
                h_flex()
                    .h(em(FOOTER_H))
                    .px_3p5()
                    .flex_none()
                    .gap_3()
                    .justify_end()
                    .border_t_1()
                    .border_color(theme.border.opacity(0.6))
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(hint("↵", "Insert", cx))
                    .child(hint("Esc", back, cx)),
            )
    }
}
