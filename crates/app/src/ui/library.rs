//! The library: the snippet tree in a sidebar, and the editor or settings in a card.

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FontWeight, ScrollHandle, SharedString,
    Subscription, Window, div, prelude::*, px, rems,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, h_flex, v_flex};
use snippets_core::{Context as RenderContext, Values, parse};

use super::icons::AppIcon;
use super::settings_view::SettingsView;
use crate::state::AppState;
use crate::store::{SnippetRecord, Store};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Snippets,
    Settings,
}

pub struct Library {
    store: Entity<Store>,
    page: Page,
    settings: Entity<SettingsView>,
    tree_scroll: ScrollHandle,
    selected: Option<u64>,
    filter: Entity<InputState>,
    name: Entity<InputState>,
    body: Entity<TextareaState>,
    _subscriptions: Vec<Subscription>,
}

impl Library {
    pub fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = cx.global::<AppState>().store.clone();
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Search snippets"));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Untitled"));
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Write your snippet. Use {{name}} for a field, {{@date}} for today.")
        });
        let subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe(&name, |this, input, event: &InputEvent, cx| {
                if let (InputEvent::Change, Some(id)) = (event, this.selected) {
                    let value = input.read(cx).value().to_string();
                    this.store.update(cx, |s, cx| s.set_name(id, value, cx));
                }
            }),
            cx.subscribe(&body, |this, input, event: &InputEvent, cx| {
                if let (InputEvent::Change, Some(id)) = (event, this.selected) {
                    let value = input.read(cx).value().to_string();
                    this.store.update(cx, |s, cx| s.set_body(id, value, cx));
                }
            }),
        ];
        let settings = cx.new(|cx| SettingsView::new(window, cx));
        let mut library = Self {
            store,
            page,
            settings,
            tree_scroll: ScrollHandle::new(),
            selected: None,
            filter,
            name,
            body,
            _subscriptions: subscriptions,
        };
        let first = library.store.read(cx).snippets().first().map(|s| s.id);
        library.select(first, window, cx);
        library
    }

    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.open_page(page, cx);
    }

    fn select(&mut self, id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = id;
        let record = id.and_then(|id| self.store.read(cx).get(id).cloned());
        let (name, body) = record.map_or_else(Default::default, |r| (r.name, r.body));
        // set_value doesn't emit Change, so this doesn't write back to the store.
        self.name.update(cx, |s, cx| s.set_value(name, window, cx));
        self.body.update(cx, |s, cx| s.set_value(body, window, cx));
        cx.notify();
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self
            .store
            .update(cx, |s, cx| s.add("New snippet".into(), String::new(), cx));
        self.page = Page::Snippets;
        self.filter.update(cx, |s, cx| s.set_value("", window, cx));
        self.select(Some(id), window, cx);
        self.scroll_to(id, cx);
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(record) = self
            .selected
            .and_then(|id| self.store.read(cx).get(id).cloned())
        else {
            return;
        };
        let id = self.store.update(cx, |s, cx| {
            s.add(format!("{} (copy)", record.name), record.body, cx)
        });
        self.select(Some(id), window, cx);
        self.scroll_to(id, cx);
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected else {
            return;
        };
        // Select the neighbour that takes its place in the list.
        let snippets = self.store.read(cx).snippets();
        let pos = snippets.iter().position(|s| s.id == id);
        let next = pos.and_then(|p| {
            snippets
                .get(p + 1)
                .or_else(|| p.checked_sub(1).and_then(|p| snippets.get(p)))
                .map(|s| s.id)
        });
        self.store.update(cx, |s, cx| s.remove(id, cx));
        self.select(next, window, cx);
    }

    /// Scrolls the tree so the snippet is visible. Child 0 is the section header.
    fn scroll_to(&self, id: u64, cx: &App) {
        if let Some(ix) = self.visible(cx).iter().position(|s| s.id == id) {
            self.tree_scroll.scroll_to_item(ix + 1);
        }
    }

    fn visible(&self, cx: &App) -> Vec<SnippetRecord> {
        let filter = self.filter.read(cx).value().to_lowercase();
        self.store
            .read(cx)
            .snippets()
            .iter()
            .filter(|s| {
                filter.is_empty()
                    || s.name.to_lowercase().contains(&filter)
                    || s.body.to_lowercase().contains(&filter)
            })
            .cloned()
            .collect()
    }

    fn open_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            cx.notify();
        }
    }

    /// The snippet tree. One section for now; folders become more (collapsible) sections.
    fn tree(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let visible = self.visible(cx);
        let total = self.store.read(cx).snippets().len();
        let theme = cx.theme();
        let filtering = !self.filter.read(cx).value().is_empty();
        let on_editor = self.page == Page::Snippets;

        let header = h_flex()
            .px_2()
            .pt_1()
            .pb_1p5()
            .justify_between()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(if filtering { "Results" } else { "All snippets" })
            .child(if filtering {
                format!("{} of {total}", visible.len())
            } else {
                total.to_string()
            });

        let empty = visible.is_empty().then(|| {
            div()
                .px_2()
                .py_4()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(if total == 0 {
                    "No snippets yet"
                } else {
                    "Nothing matches your search"
                })
        });

        let rows = visible.into_iter().map(|s| {
            let selected = on_editor && self.selected == Some(s.id);
            let id = s.id;
            let name = if s.name.trim().is_empty() {
                SharedString::from("Untitled")
            } else {
                SharedString::from(s.name)
            };
            // Snippets with fields get a different icon, so they're easy to spot.
            let icon = if s.body.contains("{{") {
                AppIcon::Braces
            } else {
                AppIcon::FileText
            };
            let (fg, icon_fg) = if selected {
                (
                    theme.sidebar_accent_foreground,
                    theme.sidebar_accent_foreground,
                )
            } else {
                (theme.sidebar_foreground, theme.muted_foreground)
            };
            h_flex()
                .id(ElementId::Integer(id))
                .h(px(32.))
                .px_2()
                .gap_2p5()
                .rounded_md()
                .cursor_pointer()
                .text_sm()
                .text_color(fg)
                .when(selected, |d| d.bg(theme.sidebar_accent))
                .when(!selected, |d| {
                    d.hover(|st| st.bg(theme.sidebar_accent.opacity(0.5)))
                })
                .child(Icon::new(icon).small().text_color(icon_fg))
                .child(div().flex_1().min_w_0().truncate().child(name))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_page(Page::Snippets, cx);
                    this.select(Some(id), window, cx);
                }))
        });

        div()
            .id("snippet-tree")
            .track_scroll(&self.tree_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_3()
            .flex()
            .flex_col()
            .gap_px()
            .child(header)
            .children(empty)
            .children(rows)
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tree = self.tree(cx);
        let theme = cx.theme();
        let on_settings = self.page == Page::Settings;
        let settings_fg = if on_settings {
            theme.sidebar_accent_foreground
        } else {
            theme.sidebar_foreground
        };
        v_flex()
            .w(px(264.))
            .h_full()
            .flex_none()
            .child(
                h_flex()
                    .px_3()
                    .pt_1()
                    .pb_3()
                    .gap_1p5()
                    .child(
                        div().flex_1().child(
                            Input::new(&self.filter).cleanable(true).prefix(
                                Icon::new(AppIcon::Search)
                                    .small()
                                    .text_color(theme.muted_foreground),
                            ),
                        ),
                    )
                    .child(
                        Button::new("new")
                            .icon(AppIcon::Plus)
                            .ghost()
                            .tooltip("New snippet")
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    ),
            )
            .child(tree)
            .child(
                div().p_3().child(
                    h_flex()
                        .id("nav-settings")
                        .h(px(34.))
                        .px_2()
                        .gap_2p5()
                        .rounded_md()
                        .cursor_pointer()
                        .text_sm()
                        .text_color(settings_fg)
                        .when(on_settings, |d| d.bg(theme.sidebar_accent))
                        .when(!on_settings, |d| {
                            d.hover(|st| st.bg(theme.sidebar_accent.opacity(0.5)))
                        })
                        .child(Icon::new(AppIcon::Settings).small().text_color(settings_fg))
                        .child("Settings")
                        .on_click(cx.listener(|this, _, _, cx| this.open_page(Page::Settings, cx))),
                ),
            )
    }

    /// Parse status and a preview with default values (no form yet, no clipboard).
    fn preview(&self, cx: &mut Context<Self>) -> (String, bool, Option<String>) {
        let body = self.body.read(cx).value().to_string();
        match parse(&body) {
            Ok(template) => {
                let summary = match template.fields().len() {
                    0 => "Plain text".to_owned(),
                    1 => "1 field".to_owned(),
                    n => format!("{n} fields"),
                };
                let preview = snippets_win::local_now().map(|now| {
                    let ctx = RenderContext {
                        now,
                        clipboard: Some("‹clipboard›".into()),
                    };
                    template.render(&Values::new(), &ctx).text
                });
                (summary, false, preview.filter(|p| !p.is_empty()))
            }
            Err(e) => {
                let (line, col) = e.line_col(&body);
                (format!("Line {line}, column {col}: {}", e.kind), true, None)
            }
        }
    }

    fn editor(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.selected.is_none() {
            let theme = cx.theme();
            let hotkey = self.store.read(cx).settings().hotkey().to_string();
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_4()
                .child(
                    Icon::new(AppIcon::TextCursorInput)
                        .large()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    v_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .child("No snippet selected"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(format!("Press {hotkey} anywhere to search and insert.")),
                        ),
                )
                .child(
                    Button::new("new-empty")
                        .icon(AppIcon::Plus)
                        .label("New snippet")
                        .outline()
                        .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                )
                .into_any_element();
        }

        let (summary, error, preview) = self.preview(cx);
        let theme = cx.theme();
        let status_color = if error {
            theme.danger
        } else {
            theme.muted_foreground
        };
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .px_6()
                    .pt_6()
                    .gap_2()
                    .items_start()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(Input::new(&self.name).appearance(false).large()),
                            )
                            .child(
                                h_flex()
                                    .px_3()
                                    .gap_1p5()
                                    .text_xs()
                                    .text_color(status_color)
                                    .when(error, |d| {
                                        d.child(
                                            Icon::new(IconName::CircleAlert)
                                                .xsmall()
                                                .text_color(status_color),
                                        )
                                    })
                                    .child(summary),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                Button::new("duplicate")
                                    .icon(AppIcon::Copy)
                                    .ghost()
                                    .tooltip("Duplicate")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.duplicate(window, cx)
                                    })),
                            )
                            .child(
                                Button::new("delete")
                                    .icon(AppIcon::Trash)
                                    .ghost()
                                    .tooltip("Delete")
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.delete(window, cx)),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px_6()
                    .pt_4()
                    .pb_4()
                    .child(Textarea::new(&self.body).appearance(false).h_full()),
            )
            .when_some(preview, |d, text| {
                d.child(
                    v_flex()
                        .px_9()
                        .pt_5()
                        .pb_7()
                        .gap_2p5()
                        .border_t_1()
                        .border_color(theme.border.opacity(0.5))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.muted_foreground)
                                .child("Preview"),
                        )
                        .child(
                            div()
                                .id("preview")
                                .max_h(px(132.))
                                .overflow_y_scroll()
                                .text_sm()
                                .line_height(rems(1.5))
                                .text_color(theme.foreground.opacity(0.8))
                                .child(text),
                        ),
                )
            })
            .into_any_element()
    }
}

impl Render for Library {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar = self.sidebar(cx);
        let content = match self.page {
            Page::Snippets => self.editor(cx),
            Page::Settings => self.settings.clone().into_any_element(),
        };
        let theme = cx.theme();
        h_flex()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.foreground)
            .child(sidebar)
            .child(
                div().flex_1().h_full().min_w_0().pr_3().pb_3().child(
                    div()
                        .size_full()
                        .rounded_xl()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border.opacity(0.5))
                        .shadow_xs()
                        .overflow_hidden()
                        .child(content),
                ),
            )
    }
}
