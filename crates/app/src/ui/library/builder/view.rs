//! Draws the builder's inputs with what floats at them, and the side panel.

use gpui::{
    Anchor, AnyElement, App, Bounds, Context, FontWeight, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, Point, SharedString, Window, anchored, deferred, div, point, prelude::*,
    px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Enter, Escape, IndentInline, MoveDown, MoveUp, Textarea};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Disableable, Icon, IconName, Sizable, h_flex, v_flex};
use std::collections::HashMap;

use yadda_core::expr::{Rule, RuleOp};
use yadda_core::{Field, FieldKind, Tag, TagKind};

use super::{Library, Pane, Part, Target, TextView, condition_of, is_part};
use crate::ui::body_edit::{self, Parts};
use crate::ui::chips::{self, ChipKind, Family, Piece};
use crate::ui::em;
use crate::ui::icons::AppIcon;
use crate::ui::library::{PANEL_W, list_row, row_detail};
use crate::ui::tag_editor;

impl Library {
    /// An input with a part of the text, with what floats at it.
    pub(in crate::ui::library) fn text_input(
        &self,
        part: Part,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(state) = self.input(part) else {
            return div().into_any_element();
        };
        let library = cx.entity().downgrade();
        let hovering = library.clone();
        let (texts, open) = self.pill_contents(part, cx);
        let input = Textarea::new(&state)
            .token(move |token, window, cx| {
                let id: &str = token.token().id();
                let texts = texts.get(id).map(Vec::as_slice);
                let is_open = open.as_deref() == Some(id);
                chips::render_token(token, texts, is_open, window, cx)
            })
            .on_token_click(move |event, window, cx| {
                let range = event.range();
                let _ = library.update(cx, |lib, cx| {
                    if let Some(at) = lib.in_text(part, range, cx) {
                        lib.open_tag(at.start, false, window, cx);
                    }
                });
            })
            .on_token_hover(move |event, _, cx| {
                let at = event.is_hovered().then(|| (part, event.range().start));
                let _ = hovering.update(cx, |lib, cx| {
                    lib.hovered = at;
                    cx.notify();
                });
            });
        let is_body = part == Part::Body;
        // Only one input has what floats.
        let floats = self.writing == part;
        div()
            .w_full()
            .when(is_body, |d| d.h_full())
            .capture_any_mouse_down(cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                this.writing = part;
                if part == Part::Body {
                    this.end_undo_group(cx);
                }
                this.selecting = true;
                cx.notify();
            }))
            .capture_any_mouse_up(cx.listener(|this, _: &MouseUpEvent, _, cx| {
                this.selecting = false;
                cx.notify();
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    this.selecting = false;
                    cx.notify();
                }),
            )
            // The menu at a `/` gets its keys before the text does.
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if this.move_in_slash(false, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                if this.move_in_slash(true, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                if this.pick_in_slash(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if this.pick_in_slash(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                if this.slash.take().is_some() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(if is_body {
                input.appearance(false).h_full()
            } else {
                input
            })
            .when(floats, |d| {
                d.children(self.highlight_buttons(cx))
                    .children(self.slash_menu(cx))
            })
            .children(
                self.hovered
                    .filter(|(p, _)| *p == part)
                    .and_then(|(_, at)| self.tip(part, at, window, cx)),
            )
            .into_any_element()
    }

    /// By token: the pieces of the texts of each condition in `part`. And the token that the side
    /// panel is open for, or for something in it.
    fn pill_contents(
        &self,
        part: Part,
        cx: &App,
    ) -> (HashMap<String, Vec<Vec<Piece>>>, Option<String>) {
        let (text, all) = (self.text(cx), self.tags(cx));
        let fields = chips::fields(&self.options, &all);
        let mut texts = HashMap::new();
        let mut open = None;
        let shown = self.shown_at(cx).filter(|_| part == Part::Body);
        let Some(range) = self.range_of(part, &text, &all) else {
            return (texts, open);
        };
        for pill in body_edit::pack(&text, &all, range).1 {
            let tag = &all[pill.tag];
            let id = chips::token_id(&tag.kind, pill.tag);
            let parts = body_edit::block_of(&all, pill.tag)
                .filter(|b| b.open == pill.tag)
                .and_then(|b| Parts::of(&text, &all, &b));
            let range = parts.as_ref().map_or(&tag.range, |parts| &parts.range);
            if shown.is_some_and(|at| range.contains(&at)) {
                open = Some(id.clone());
            }
            if let Some(parts) = parts {
                texts.insert(id, chips::condition_pieces(&text, &all, &fields, &parts));
            }
        }
        (texts, open)
    }

    /// Where in the text what the side panel is open for starts.
    fn shown_at(&self, cx: &App) -> Option<usize> {
        let mut keys = (0..self.panes.len()).rev().filter_map(|n| self.key_of(n));
        keys.find_map(|key| self.find(&key, cx)).map(|r| r.start)
    }

    /// Where `at` of an input is on the screen, if it's visible.
    fn bounds_at(&self, part: Part, at: usize, cx: &App) -> Option<Bounds<Pixels>> {
        let state = self.input(part)?;
        let state = state.read(cx);
        let visible = state.input_bounds();
        let bounds = state.range_to_bounds(&(at..at))?;
        (bounds.bottom() > visible.top() && bounds.top() < visible.bottom()).then_some(bounds)
    }

    /// What pointing at a pill says: when each text is inserted, or how a value is changed.
    fn tip(
        &self,
        part: Part,
        at: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let bounds = self.bounds_at(part, at, cx)?;
        let start = self.in_text(part, at..at, cx)?.start;
        let (text, all) = (self.text(cx), self.tags(cx));
        let fields = chips::fields(&self.options, &all);
        let index = all.iter().position(|t| t.range.start == start)?;
        let parts = body_edit::block_of(&all, index)
            .filter(|b| b.open == index)
            .and_then(|b| Parts::of(&text, &all, &b));
        let range = parts.as_ref().map_or(&all[index].range, |p| &p.range);
        // The side panel says it already.
        if self.shown_at(cx).is_some_and(|at| range.contains(&at)) {
            return None;
        }
        let theme = cx.theme().clone();
        let lines: Vec<AnyElement> = match parts {
            Some(parts) => parts
                .marks
                .iter()
                .zip(&parts.spots)
                .filter_map(|(mark, spot)| {
                    let tag = all.iter().find(|t| t.range == *mark)?;
                    let pieces = chips::pieces(&text, &all, &fields, spot.clone(), 80);
                    let line = v_flex()
                        .gap_0p5()
                        .child(
                            div()
                                .text_color(Family::Logic.color(&theme))
                                .font_weight(FontWeight::MEDIUM)
                                .child(chips::label(&tag.kind, &fields)),
                        )
                        .child(if pieces.is_empty() {
                            div().text_color(theme.muted_foreground).child("Nothing")
                        } else {
                            let (width, height) = (px(340.), px(18.));
                            let line = chips::piece_line(&pieces, width, height, window, cx);
                            div().text_sm().child(line)
                        });
                    Some(line.into_any_element())
                })
                .collect(),
            None => vec![
                div()
                    .child(chips::describe_style(&all[index].kind)?)
                    .into_any_element(),
            ],
        };
        Some(float(
            bounds.bottom_left() + point(px(0.), px(4.)),
            Anchor::TopLeft,
            v_flex()
                .max_w(em(360.))
                .px_2p5()
                .py_1p5()
                .gap_1p5()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_md()
                .text_xs()
                .children(lines),
        ))
    }

    /// The menu at a typed `/`.
    fn slash_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let slash = self.slash.as_ref()?;
        let groups = self.slash_entries(cx);
        if groups.is_empty() {
            return None;
        }
        let bounds = self.bounds_at(self.writing, slash.start, cx)?;
        let theme = cx.theme().clone();
        let mut number = 0;
        let mut rows = Vec::new();
        for (title, entries) in groups {
            rows.push(
                div()
                    .px_2()
                    .pt_1p5()
                    .pb_0p5()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(title)
                    .into_any_element(),
            );
            for entry in entries {
                let is_picked = number == slash.picked;
                let pick = entry.pick.clone();
                rows.push(
                    h_flex()
                        .id(("slash", number))
                        .h(em(26.))
                        .flex_none()
                        .px_2()
                        .gap_2()
                        .rounded_md()
                        .cursor_pointer()
                        .text_sm()
                        .when(is_picked, |d| d.bg(theme.accent))
                        .on_mouse_move(cx.listener(move |this, _, _, cx| {
                            if let Some(slash) = &mut this.slash
                                && slash.picked != number
                            {
                                slash.picked = number;
                                cx.notify();
                            }
                        }))
                        // On the press, so the input keeps the focus.
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                                this.use_slash(pick.clone(), window, cx);
                            }),
                        )
                        .child(entry.kind.tinted_icon(&theme).small())
                        .child(entry.label)
                        .into_any_element(),
                );
                number += 1;
            }
        }
        // Above the line if there's more room there.
        let window_height = self.body.read(cx).input_bounds();
        let is_low = bounds.bottom() > window_height.center().y + px(60.);
        let (anchor, at) = if is_low {
            (Anchor::BottomLeft, bounds.origin - point(px(0.), px(4.)))
        } else {
            (
                Anchor::TopLeft,
                bounds.bottom_left() + point(px(0.), px(4.)),
            )
        };
        Some(float(
            at,
            anchor,
            v_flex()
                .id("slash-menu")
                .occlude()
                .w(em(230.))
                .max_h(em(400.))
                .overflow_y_scroll()
                .track_scroll(&slash.scroll)
                .p_1()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_md()
                .children(rows),
        ))
    }

    /// The buttons that float at the highlighted text.
    fn highlight_buttons(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.selecting {
            return None;
        }
        let range = self.highlighted(cx);
        if range.is_empty() {
            return None;
        }
        let all = self.tags(cx);
        let within = |t: &Tag| t.range.start < range.end && range.start < t.range.end;
        let can_depend = body_edit::can_depend(&all, &range);
        // A default can't have fields in it.
        let can_turn = !all.iter().any(within);
        if !can_depend && !can_turn {
            return None;
        }
        let input = self.input(self.writing)?;
        let input = input.read(cx);
        let selection = input.selected_range();
        let visible = input.input_bounds();
        let start = self.bounds_at(self.writing, selection.start, cx)?;
        // Above the text, or below it if there's no room.
        let is_body = self.writing == Part::Body;
        let (anchor, y) = if !is_body || start.top() - visible.top() > px(28.) {
            (Anchor::BottomLeft, start.top() - px(4.))
        } else {
            let end = input.range_to_bounds(&(selection.end..selection.end))?;
            (Anchor::TopLeft, end.bottom() + px(4.))
        };
        let mut offer = self.offer(self.writing, true, cx);
        // Most defaults are a single line.
        if self.text(cx)[range].contains('\n') {
            offer
                .disabled
                .extend([ChipKind::Text, ChipKind::Select, ChipKind::Multi]);
        }
        let library = cx.entity().downgrade();
        let turn = can_turn.then(|| {
            let library = library.clone();
            Button::new("turn-into")
                .ghost()
                .small()
                .label("Turn into")
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, cx| {
                    let library = library.clone();
                    tag_editor::add_menu(menu, &offer, cx, move |pick, window, cx| {
                        let _ = library.update(cx, |lib, cx| {
                            let range = lib.highlighted(cx);
                            lib.place(pick, range, true, window, cx)
                        });
                    })
                })
        });
        let fields = chips::fields(&self.options, &all);
        let depend = can_depend.then(|| {
            Button::new("only-if")
                .ghost()
                .small()
                .label("Only if")
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, cx| {
                    let library = library.clone();
                    tag_editor::depend_menu(menu, &fields, None, cx, move |depend, window, cx| {
                        let _ = library.update(cx, |lib, cx| {
                            let range = lib.highlighted(cx);
                            lib.make_conditional(depend, range, window, cx)
                        });
                    })
                })
        });
        let theme = cx.theme();
        Some(float(
            point(start.left(), y),
            anchor,
            h_flex()
                .occlude()
                .p_0p5()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_md()
                .children(turn)
                .children(depend),
        ))
    }

    /// What the side panel shows for the pane number `n`, which takes the place of the list.
    fn pane_view(&self, n: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let kind_of = |pane: &Pane| match pane {
            Pane::Settings(settings) => settings.editor.read(cx).kind(),
            Pane::Condition { .. } => ChipKind::If,
        };
        let kind = kind_of(&self.panes[n]);
        let below = n.checked_sub(1).map(|n| kind_of(&self.panes[n]).name());
        let (content, kept) = match &self.panes[n] {
            Pane::Settings(settings) => (settings.editor.clone().into_any_element(), Vec::new()),
            Pane::Condition { index, .. } => self.condition_view(n, *index, window, cx),
        };
        let header = panel_header(cx)
            .pl_2()
            .pr_3()
            .gap_2()
            .child(
                Button::new("pane-back")
                    .ghost()
                    .small()
                    .icon(IconName::ArrowLeft)
                    .tooltip("Back (Esc)")
                    .on_click(cx.listener(|this, _, window, cx| this.finish_pane(window, cx))),
            )
            .children(below.map(|name| {
                h_flex()
                    .flex_none()
                    .gap_1()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(name)
                    .child(Icon::new(IconName::ChevronRight).xsmall())
            }))
            .child(kind.tinted_icon(&theme).small())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(kind.name()),
            );
        v_flex()
            .size_full()
            .child(header)
            .child(
                div()
                    .id(("pane", n))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_5()
                    .py_4()
                    .child(content),
            )
            .child(pane_footer(kept, cx))
            .into_any_element()
    }

    /// A condition: when each text is inserted, and those texts. Also what can be kept when it's
    /// removed.
    fn condition_view(
        &self,
        n: usize,
        index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, Vec<(String, usize)>) {
        let none = || (div().into_any_element(), Vec::new());
        let Some(Pane::Condition { texts, asked, .. }) = self.panes.get(n) else {
            return none();
        };
        let (text, all) = (self.text(cx), self.tags(cx));
        let Some(parts) = body_edit::parts_of(&text, &all, index) else {
            return none();
        };
        let fields = chips::fields(&self.options, &all);
        let theme = cx.theme().clone();
        let asked_name = asked.as_ref().and_then(|s| match &s.target {
            Target::Option(name) => Some(name.clone()),
            _ => None,
        });
        let mut rows = Vec::new();
        for (i, view) in texts.iter().enumerate() {
            let part = Part::Text(n, i);
            let depends = view
                .rule
                .as_ref()
                .and_then(|s| s.editor.read(cx).rule().map(|r| r.field.clone()));
            // Those of a new field are here already.
            let depends = depends.filter(|name| asked_name.as_ref() != Some(name));
            let edit_field = depends.map(|name| {
                Button::new(("edit-field", i))
                    .ghost()
                    .xsmall()
                    .icon(AppIcon::Sliders)
                    .tooltip("Change what the form asks")
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_option(&name, window, cx)),
                    )
            });
            let offer = self.offer(part, false, cx);
            let library = cx.entity().downgrade();
            let add = Button::new(("add-to-text", i))
                .ghost()
                .xsmall()
                .icon(AppIcon::Plus)
                .tooltip("Add a field or value to this text")
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                    let library = library.clone();
                    tag_editor::add_menu(menu, &offer, cx, move |pick, window, cx| {
                        let _ =
                            library.update(cx, |lib, cx| lib.add_picked(part, pick, window, cx));
                    })
                });
            let remove = (i > 0).then(|| {
                Button::new(("remove-text", i))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .tooltip("Remove this text")
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.remove_text(i, window, cx)),
                    )
            });
            let when = match &view.rule {
                Some(settings) => settings.editor.clone().into_any_element(),
                None => div().text_sm().child("Otherwise").into_any_element(),
            };
            // The first one that depends on the field has its settings.
            let own_asked = asked
                .as_ref()
                .filter(|_| {
                    let is_it = |t: &TextView| {
                        t.rule.as_ref().is_some_and(|s| {
                            s.editor.read(cx).rule().map(|r| &r.field) == asked_name.as_ref()
                        })
                    };
                    texts.iter().position(is_it).unwrap_or(0) == i
                })
                .map(|settings| {
                    div()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.border)
                        .child(settings.editor.clone())
                });
            rows.push(
                v_flex()
                    .gap_2()
                    .children(own_asked)
                    .child(
                        h_flex()
                            .gap_1()
                            .items_start()
                            .child(div().flex_1().min_w_0().child(when))
                            .children(edit_field)
                            .child(add)
                            .children(remove),
                    )
                    .child(self.text_input(part, window, cx)),
            );
        }
        // A dropdown can have a text for each choice.
        let mut buttons: Vec<(&str, &str, Vec<TagKind>)> = Vec::new();
        let rule = condition_of(&parts.sources[0], &self.options)
            .and_then(|source| body_edit::simple_rule(&source, &fields))
            .filter(|rule| rule.op == RuleOp::Is);
        if let Some(rule) = rule
            && let Some(FieldKind::Select { options, .. }) = fields
                .iter()
                .find(|f| f.name == rule.field)
                .map(|f| &f.kind)
        {
            let used = body_edit::used_choices(&text[parts.range.clone()], &rule.field);
            let rest: Vec<TagKind> = options
                .iter()
                .filter(|o| !used.contains(o))
                .map(|o| {
                    TagKind::ElseIf(body_edit::condition(Rule {
                        value: o.clone(),
                        ..rule.clone()
                    }))
                })
                .collect();
            if rest.len() > 1 {
                buttons.push(("add-choices", "Every other choice", rest.clone()));
            }
            if let Some(next) = rest.into_iter().next() {
                buttons.insert(0, ("add-choice", "Another choice", vec![next]));
            }
        }
        if parts.sources.last() != Some(&TagKind::Else.to_tag()) {
            buttons.push(("add-otherwise", "Otherwise", vec![TagKind::Else]));
        }
        let view = v_flex()
            .gap_4()
            .children(rows)
            .when(!buttons.is_empty(), |d| {
                d.child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .children(buttons.into_iter().map(|(id, label, tags)| {
                            Button::new(id)
                                .ghost()
                                .small()
                                .icon(AppIcon::Plus)
                                .label(label)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.add_texts(&tags, window, cx)
                                }))
                        })),
                )
            });
        let written: Vec<usize> = (0..parts.texts.len())
            .filter(|i| !parts.texts[*i].trim().is_empty())
            .collect();
        let kept = written
            .iter()
            .map(|&i| {
                let label = if written.len() == 1 {
                    "Keep the text".to_owned()
                } else {
                    let words = chips::quote(&text, &all, &fields, parts.spots[i].clone(), 32);
                    format!("Keep \u{201c}{words}\u{201d}")
                };
                (label, i)
            })
            .collect();
        (view.into_any_element(), kept)
    }

    /// The button for adding something to the text, for who doesn't type `/`.
    pub(in crate::ui::library) fn add_button(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let library = cx.entity().downgrade();
        let offer = self.offer(Part::Body, false, cx);
        Button::new("add")
            .outline()
            .small()
            .icon(AppIcon::Plus)
            .label("Add")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                let library = library.clone();
                tag_editor::add_menu(menu, &offer, cx, move |pick, window, cx| {
                    let _ =
                        library.update(cx, |lib, cx| lib.add_picked(Part::Body, pick, window, cx));
                })
            })
    }

    /// The side panel: everything in the snippet that isn't plain text, in one list. A click on
    /// a row, or on a pill, shows its settings here instead.
    pub(in crate::ui::library) fn panel(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let border = cx.theme().border;
        let content = match self.panes.len().checked_sub(1) {
            Some(top) => self.pane_view(top, window, cx),
            None => self.list(cx),
        };
        div()
            .w(em(PANEL_W))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(border)
            .child(content)
            .into_any_element()
    }

    fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let all = self.tags(cx);
        let rows = self.rows(&all, cx);
        v_flex()
            .size_full()
            .child(
                panel_header(cx).px_5().child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child("In this snippet"),
                ),
            )
            .child(
                v_flex()
                    .id("overview")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_3()
                    .py_3()
                    .gap_1()
                    .map(|d| {
                        if rows.is_empty() {
                            d.child(div().px_2().child(tag_editor::hint_text(
                                "Only plain text so far. Type / in the text or press Add for \
                                 something to fill in when inserting, a value like today's date, \
                                 or text that's only inserted sometimes. You can also highlight \
                                 text to turn it into one of those.",
                                cx,
                            )))
                        } else {
                            d.children(rows)
                        }
                    }),
            )
            .into_any_element()
    }

    /// The rows for the fields that are asked first, in the form's order, then everything else in
    /// the order of the text.
    fn rows(&self, all: &[Tag], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, option) in self.options.iter().enumerate() {
            rows.push(self.option_row(i, option, all, cx));
        }
        for (i, tag) in all.iter().enumerate() {
            let is_repeat = matches!(
                tag.kind,
                TagKind::Field {
                    first_use: false,
                    ..
                }
            );
            if !is_repeat && !is_part(tag) {
                rows.push(self.tag_row(i, tag, cx));
            }
        }
        rows
    }

    /// The row for an option: a field that's asked before those in the text.
    fn option_row(
        &self,
        index: usize,
        option: &Field,
        all: &[Tag],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let kind = ChipKind::of_field(&option.kind);
        let name = option.name.clone();
        let hover = SharedString::from(format!("option-{index}"));
        let arrow = |id: &'static str, icon: IconName, tip: &'static str, other: Option<usize>| {
            Button::new((id, index))
                .ghost()
                .xsmall()
                .icon(icon)
                .disabled(other.is_none())
                .tooltip(tip)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(other) = other {
                        this.swap_options(index, other, cx)
                    }
                }))
        };
        let before = index.checked_sub(1);
        let after = (index + 1 < self.options.len()).then_some(index + 1);
        // If its answer is inserted in one place, the row is for that place too.
        let mut places = all.iter().filter(
            |t| matches!(&t.kind, TagKind::Field { field, .. } if field.name == option.name),
        );
        let single = match (places.next(), places.next()) {
            (Some(tag), None) => Some(tag.range.start),
            _ => None,
        };
        let label = option.label().to_owned();
        list_row(("option", index), kind.tinted_icon(&theme), label, &theme)
            .group(hover.clone())
            // It isn't asked until something depends on it.
            .when(!self.option_used(&name, cx), |d| {
                d.child(row_detail("Not used".to_owned(), theme.warning))
            })
            .when(before.or(after).is_some(), |d| {
                d.child(
                    h_flex()
                        .flex_none()
                        .invisible()
                        .group_hover(hover, |s| s.visible())
                        .child(arrow(
                            "option-up",
                            IconName::ChevronUp,
                            "Ask earlier",
                            before,
                        ))
                        .child(arrow(
                            "option-down",
                            IconName::ChevronDown,
                            "Ask later",
                            after,
                        )),
                )
            })
            .on_click(cx.listener(move |this, _, window, cx| match single {
                Some(start) => this.open_tag(start, false, window, cx),
                None => this.open_option(&name, window, cx),
            }))
            .into_any_element()
    }

    /// A row for a tag in the text, with how it's changed on the way in.
    fn tag_row(&self, index: usize, tag: &Tag, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let icon = ChipKind::of(&tag.kind).tinted_icon(theme);
        let start = tag.range.start;
        list_row(("tag", index), icon, chips::label(&tag.kind, &[]), theme)
            .when_some(chips::describe_style(&tag.kind), |d, style| {
                d.child(row_detail(style, theme.muted_foreground))
            })
            .on_click(
                cx.listener(move |this, _, window, cx| this.open_tag(start, false, window, cx)),
            )
            .into_any_element()
    }
}

/// Something that floats above the text.
fn float(at: Point<Pixels>, anchor: Anchor, content: impl IntoElement) -> AnyElement {
    deferred(
        anchored()
            .position(at)
            .anchor(anchor)
            .snap_to_window_with_margin(px(8.))
            .child(content),
    )
    .with_priority(50)
    .into_any_element()
}

/// The top of the side panel, which stays the same height whatever it shows.
fn panel_header(cx: &App) -> gpui::Div {
    h_flex()
        .h(em(48.))
        .flex_none()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.5))
}

/// A pane's buttons. Removing a condition asks whether its text goes too; `kept` is which of its
/// texts can stay, as shown and by number.
fn pane_footer(kept: Vec<(String, usize)>, cx: &mut Context<Library>) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    let button = Button::new("pane-remove")
        .ghost()
        .small()
        .icon(AppIcon::Trash)
        .label("Remove");
    let button = if kept.is_empty() {
        button
            .on_click(cx.listener(|this, _, window, cx| this.remove_open(None, window, cx)))
            .into_any_element()
    } else {
        let library = cx.entity().downgrade();
        button
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |mut menu, _, _| {
                let item = |label: String, keep: Option<usize>| {
                    let library = library.clone();
                    PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        let _ = library.update(cx, |lib, cx| {
                            lib.remove_open(keep, window, cx);
                        });
                    })
                };
                for (label, keep) in &kept {
                    menu = menu.item(item(label.clone(), Some(*keep)));
                }
                menu.separator()
                    .item(item("Remove the text too".to_owned(), None))
            })
            .into_any_element()
    };
    h_flex()
        .flex_none()
        .px_3()
        .py_2()
        .border_t_1()
        .border_color(theme.border.opacity(0.5))
        .child(button)
        .child(div().flex_1())
        .child(
            Button::new("pane-done")
                .outline()
                .small()
                .label("Done")
                .on_click(cx.listener(|this, _, window, cx| this.finish_pane(window, cx))),
        )
}
