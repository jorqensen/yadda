//! The "Insert field" dialog's content: pick a kind, then fill in only what that kind
//! needs. It builds the `{{…}}` tag, so nobody has to know the syntax.

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FontWeight, SharedString, Window, div, prelude::*,
    px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputState, Textarea, TextareaState};
use gpui_component::{ActiveTheme, Disableable, Icon, IconName, Sizable, h_flex, v_flex};
use snippets_core::{DateFormat, DateTime, Field, FieldKind, TagKind, field_name};

use super::chips::ChipKind;
use super::icons::AppIcon;

const DATE_FORMATS: &[&str] = &[
    "%Y-%m-%d",
    "%d/%m/%Y",
    "%m/%d/%Y",
    "%d.%m.%Y",
    "%e %B %Y",
    "%B %e, %Y",
    "%A %e %B",
    "%A %d/%m/%Y",
];
const TIME_FORMATS: &[&str] = &["%H:%M", "%I:%M %p", "%H:%M:%S"];
/// Separators between multiple choices, with how they're shown.
const SEPARATORS: &[(&str, &str)] = &[
    (", ", "A, B"),
    (" / ", "A / B"),
    ("; ", "A; B"),
    ("\n", "One per line"),
];
const DEFAULT_SEPARATOR: &str = ", ";

struct Choice {
    input: Entity<InputState>,
    default: bool,
}

pub struct FieldEditor {
    kind: ChipKind,
    /// The field's name when editing one: kept, so other uses of it still match.
    original_name: Option<String>,
    /// Field names already used in the snippet, other than this one.
    taken: Vec<String>,
    /// The snippet already has a cursor position elsewhere (there can be only one).
    cursor_taken: bool,
    label: Entity<InputState>,
    default: Entity<InputState>,
    long_default: Entity<TextareaState>,
    choices: Vec<Choice>,
    date_format: String,
    time_format: String,
    separator: String,
    error: Option<SharedString>,
}

impl FieldEditor {
    /// `existing` is the tag being edited, or `None` for a new one.
    pub fn new(
        existing: Option<&TagKind>,
        taken: Vec<String>,
        cursor_taken: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            kind: ChipKind::Text,
            original_name: None,
            taken,
            cursor_taken,
            label: cx.new(|cx| InputState::new(window, cx).placeholder("e.g. Customer name")),
            default: cx.new(|cx| InputState::new(window, cx).placeholder("Optional")),
            long_default: cx.new(|cx| TextareaState::new(window, cx).placeholder("Optional")),
            choices: Vec::new(),
            date_format: DATE_FORMATS[0].to_owned(),
            time_format: TIME_FORMATS[0].to_owned(),
            separator: DEFAULT_SEPARATOR.to_owned(),
            error: None,
        };
        if let Some(tag) = existing {
            this.load(tag, window, cx);
        }
        this
    }

    fn load(&mut self, tag: &TagKind, window: &mut Window, cx: &mut Context<Self>) {
        self.kind = ChipKind::of(tag);
        match tag {
            TagKind::Field { field, .. } => {
                self.original_name = Some(field.name.clone());
                let label = field.label().to_owned();
                self.label
                    .update(cx, |s, cx| s.set_value(label, window, cx));
                match &field.kind {
                    FieldKind::Text { default } => {
                        let value = default.clone().unwrap_or_default();
                        self.default
                            .update(cx, |s, cx| s.set_value(value, window, cx));
                    }
                    FieldKind::Multiline { default } => {
                        let value = default.clone().unwrap_or_default();
                        self.long_default
                            .update(cx, |s, cx| s.set_value(value, window, cx));
                    }
                    FieldKind::Date { format } => self.date_format = format.to_source(),
                    FieldKind::Select { options, default } => {
                        for (i, option) in options.iter().enumerate() {
                            self.add_choice(option, *default == Some(i), window, cx);
                        }
                    }
                    FieldKind::Multi {
                        options,
                        default,
                        separator,
                    } => {
                        for (i, option) in options.iter().enumerate() {
                            self.add_choice(option, default.contains(&i), window, cx);
                        }
                        self.separator = separator.clone();
                    }
                }
            }
            TagKind::Date(format) => self.date_format = format.to_source(),
            TagKind::Time(format) => self.time_format = format.to_source(),
            TagKind::Clipboard => {}
            // Editing the cursor itself: it's the one the snippet has.
            TagKind::Cursor => self.cursor_taken = false,
        }
    }

    /// Focuses the first input of the current kind.
    pub fn focus(editor: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let this = editor.read(cx);
        if this.kind.is_field() {
            let label = this.label.clone();
            label.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    fn add_choice(
        &mut self,
        text: &str,
        default: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.to_owned();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(format!("Choice {}", self.choices.len() + 1))
                .default_value(text)
        });
        self.choices.push(Choice { input, default });
    }

    fn set_kind(&mut self, kind: ChipKind, window: &mut Window, cx: &mut Context<Self>) {
        self.kind = kind;
        self.error = None;
        if matches!(kind, ChipKind::Select | ChipKind::Multi) {
            while self.choices.len() < 2 {
                self.add_choice("", false, window, cx);
            }
            if kind == ChipKind::Select {
                // A dropdown has at most one default.
                let mut seen = false;
                for c in &mut self.choices {
                    c.default &= !seen;
                    seen |= c.default;
                }
            }
        }
        if kind.is_field() {
            self.label.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    fn toggle_default(&mut self, index: usize, cx: &mut Context<Self>) {
        let single = self.kind == ChipKind::Select;
        for (i, c) in self.choices.iter_mut().enumerate() {
            if i == index {
                c.default = !c.default;
            } else if single {
                c.default = false;
            }
        }
        cx.notify();
    }

    /// The tag's source, or `None` (and an error shown) if something is missing.
    pub fn build(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let result = self.try_build(cx);
        self.error = result.as_ref().err().map(|e| SharedString::from(*e));
        cx.notify();
        result.ok()
    }

    fn try_build(&self, cx: &App) -> Result<String, &'static str> {
        let format = |src: &str| DateFormat::parse(src).map_err(|_| "That format isn't valid.");
        let field_kind = match self.kind {
            ChipKind::Today => return Ok(TagKind::Date(format(&self.date_format)?).to_tag()),
            ChipKind::Time => return Ok(TagKind::Time(format(&self.time_format)?).to_tag()),
            ChipKind::Clipboard => return Ok(TagKind::Clipboard.to_tag()),
            ChipKind::Cursor => return Ok(TagKind::Cursor.to_tag()),
            ChipKind::Text => FieldKind::Text {
                default: non_empty(self.default.read(cx).value().to_string()),
            },
            ChipKind::Multiline => FieldKind::Multiline {
                default: non_empty(self.long_default.read(cx).value().to_string()),
            },
            ChipKind::Date => FieldKind::Date {
                format: format(&self.date_format)?,
            },
            ChipKind::Select | ChipKind::Multi => {
                let mut options = Vec::new();
                let mut defaults = Vec::new();
                for c in &self.choices {
                    let text = c.input.read(cx).value().trim().to_owned();
                    if text.is_empty() {
                        continue;
                    }
                    if options.contains(&text) {
                        return Err("Each choice must be different.");
                    }
                    if c.default {
                        defaults.push(options.len());
                    }
                    options.push(text);
                }
                if options.is_empty() {
                    return Err("Add at least one choice.");
                }
                if self.kind == ChipKind::Select {
                    FieldKind::Select {
                        options,
                        default: defaults.first().copied(),
                    }
                } else {
                    FieldKind::Multi {
                        options,
                        default: defaults,
                        separator: self.separator.clone(),
                    }
                }
            }
        };
        let label = self.label.read(cx).value().trim().to_owned();
        if label.is_empty() {
            return Err("Give the field a name.");
        }
        let name = self
            .original_name
            .clone()
            .unwrap_or_else(|| field_name(&label, |n| self.taken.iter().any(|t| t == n)));
        let field = Field {
            label: (label != name).then_some(label),
            name,
            kind: field_kind,
        };
        Ok(field.to_tag())
    }

    fn kind_button(&self, kind: ChipKind, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = kind != ChipKind::Cursor || !self.cursor_taken;
        let id = ElementId::Name(format!("kind-{}", kind.name()).into());
        pill(
            id,
            kind.name(),
            Some(kind.icon()),
            self.kind == kind,
            enabled,
            cx,
        )
        .when(enabled, |d| {
            d.on_click(cx.listener(move |this, _, window, cx| this.set_kind(kind, window, cx)))
        })
    }

    /// Format choices shown as examples of today's date or time.
    fn formats(
        &self,
        id: &'static str,
        presets: &[&'static str],
        current: &str,
        set: fn(&mut Self, String),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let now = snippets_win::local_now();
        let mut sources: Vec<String> = presets.iter().map(|s| (*s).to_owned()).collect();
        if !sources.iter().any(|s| s == current) {
            sources.push(current.to_owned());
        }
        h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(sources.into_iter().enumerate().map(|(i, source)| {
                let example = example(&source, now);
                let selected = source == current;
                pill((id, i), example, None, selected, true, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        set(this, source.clone());
                        cx.notify();
                    },
                ))
            }))
    }

    fn separators(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut options: Vec<(String, String)> = SEPARATORS
            .iter()
            .map(|(s, label)| ((*s).to_owned(), (*label).to_owned()))
            .collect();
        if !options.iter().any(|(s, _)| *s == self.separator) {
            options.push((self.separator.clone(), format!("A{}B", self.separator)));
        }
        h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(options.into_iter().enumerate().map(|(i, (sep, label))| {
                let selected = sep == self.separator;
                pill(("sep", i), label, None, selected, true, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.separator = sep.clone();
                        cx.notify();
                    },
                ))
            }))
    }

    fn choices(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let removable = self.choices.len() > 1;
        v_flex()
            .gap_1p5()
            .children(self.choices.iter().enumerate().map(|(i, c)| {
                h_flex()
                    .gap_1()
                    .child(div().flex_1().child(Input::new(&c.input).small()))
                    .child(
                        Button::new(("default", i))
                            .small()
                            .label("Default")
                            .tooltip("Chosen until you pick something else")
                            .map(|b| if c.default { b.primary() } else { b.ghost() })
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.toggle_default(i, cx)),
                            ),
                    )
                    .child(
                        Button::new(("remove", i))
                            .small()
                            .ghost()
                            .icon(IconName::Close)
                            .tooltip("Remove choice")
                            .disabled(!removable)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.choices.len() > 1 {
                                    this.choices.remove(i);
                                    cx.notify();
                                }
                            })),
                    )
            }))
            .child(
                div().child(
                    Button::new("add-choice")
                        .small()
                        .ghost()
                        .icon(AppIcon::Plus)
                        .label("Add choice")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add_choice("", false, window, cx);
                            if let Some(c) = this.choices.last() {
                                c.input.update(cx, |s, cx| s.focus(window, cx));
                            }
                            cx.notify();
                        })),
                ),
            )
    }

    fn settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = || section("Name", "Shown next to the box in the form.", cx);
        let name_input = div().child(Input::new(&self.label));
        match self.kind {
            ChipKind::Text => v_flex()
                .gap_4()
                .child(label().child(name_input))
                .child(
                    section("Pre-filled text", "Already typed in, ready to change.", cx)
                        .child(Input::new(&self.default)),
                )
                .into_any_element(),
            ChipKind::Multiline => v_flex()
                .gap_4()
                .child(label().child(name_input))
                .child(
                    section("Pre-filled text", "Already typed in, ready to change.", cx)
                        .child(Textarea::new(&self.long_default).h(px(72.))),
                )
                .into_any_element(),
            ChipKind::Date => v_flex()
                .gap_4()
                .child(label().child(name_input))
                .child(
                    section("Looks like", "The form starts at today.", cx).child(self.formats(
                        "date-format",
                        DATE_FORMATS,
                        &self.date_format,
                        |this, f| this.date_format = f,
                        cx,
                    )),
                )
                .into_any_element(),
            ChipKind::Select | ChipKind::Multi => {
                let hint = if self.kind == ChipKind::Select {
                    "Pick one when inserting."
                } else {
                    "Pick any number when inserting."
                };
                v_flex()
                    .gap_4()
                    .child(label().child(name_input))
                    .child(section("Choices", hint, cx).child(self.choices(cx)))
                    .when(self.kind == ChipKind::Multi, |d| {
                        d.child(
                            section("Written as", "How several choices are joined.", cx)
                                .child(self.separators(cx)),
                        )
                    })
                    .into_any_element()
            }
            ChipKind::Today => section("Looks like", "Filled in with the date you insert on.", cx)
                .child(self.formats(
                    "today-format",
                    DATE_FORMATS,
                    &self.date_format,
                    |this, f| this.date_format = f,
                    cx,
                ))
                .into_any_element(),
            ChipKind::Time => section("Looks like", "Filled in with the time you insert at.", cx)
                .child(self.formats(
                    "time-format",
                    TIME_FORMATS,
                    &self.time_format,
                    |this, f| this.time_format = f,
                    cx,
                ))
                .into_any_element(),
            ChipKind::Clipboard => note("Filled in with whatever text you last copied.", cx),
            ChipKind::Cursor => note(
                "Where the cursor ends up after inserting. A snippet can have one.",
                cx,
            ),
        }
    }
}

impl Render for FieldEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        v_flex()
            .gap_5()
            .child(
                section("Ask when inserting", "", cx).child(
                    h_flex().flex_wrap().gap_1p5().children(
                        ChipKind::ASKED
                            .into_iter()
                            .map(|k| self.kind_button(k, cx).into_any_element())
                            .collect::<Vec<_>>(),
                    ),
                ),
            )
            .child(
                section("Fill in automatically", "", cx).child(
                    h_flex().flex_wrap().gap_1p5().children(
                        ChipKind::AUTOMATIC
                            .into_iter()
                            .map(|k| self.kind_button(k, cx).into_any_element())
                            .collect::<Vec<_>>(),
                    ),
                ),
            )
            .child(div().h_px().bg(theme.border))
            .child(self.settings(cx))
            .when_some(self.error.clone(), |d, error| {
                d.child(
                    h_flex()
                        .gap_1p5()
                        .text_sm()
                        .text_color(theme.danger)
                        .child(Icon::new(IconName::CircleAlert).small())
                        .child(error),
                )
            })
    }
}

fn non_empty(s: String) -> Option<String> {
    (!s.trim().is_empty()).then_some(s)
}

/// `source` applied to now, e.g. `21/12/2026`.
fn example(source: &str, now: Option<DateTime>) -> String {
    match (DateFormat::parse(source), now) {
        (Ok(format), Some(now)) => format.format(now).trim().to_owned(),
        _ => source.to_owned(),
    }
}

/// A titled group, with an optional one-line explanation.
fn section(title: &'static str, hint: &'static str, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    v_flex().gap_1p5().child(
        h_flex()
            .gap_2()
            .items_baseline()
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
            .when(!hint.is_empty(), |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(hint),
                )
            }),
    )
}

fn note(text: &'static str, cx: &App) -> AnyElement {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

/// A selectable pill: a kind or format choice.
fn pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: Option<AppIcon>,
    selected: bool,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .h(px(30.))
        .px_2p5()
        .gap_1p5()
        .rounded_md()
        .border_1()
        .text_sm()
        .map(|d| {
            if selected {
                d.bg(theme.primary)
                    .border_color(theme.primary)
                    .text_color(theme.primary_foreground)
            } else {
                d.bg(theme.background).border_color(theme.input)
            }
        })
        .map(|d| {
            if enabled {
                d.cursor_pointer()
                    .when(!selected, |d| d.hover(|d| d.bg(theme.accent)))
            } else {
                d.opacity(0.45)
            }
        })
        .when_some(icon, |d, icon| d.child(Icon::new(icon).small()))
        .child(label.into())
}
