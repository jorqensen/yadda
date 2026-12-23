//! The overview: folders and snippets to browse, or what matches the search.

use gpui::{
    AnyElement, App, Context, ElementId, FontWeight, HighlightStyle, MouseButton, SharedString,
    StyledText, WeakEntity, Window, div, point, prelude::*, px,
};
use std::ops::Range;
use std::time::{Duration, Instant};

use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, Theme, h_flex, v_flex};

use super::{Library, Page, chips};
use crate::store::{FolderRecord, SnippetRecord};
use crate::ui::icons::AppIcon;

/// The list stays readable on a wide window.
const MAX_W: f32 = 960.;
const COLUMNS: u16 = 3;
const FOLDER_H: f32 = 200.;
/// The strip with a folder's name, in front of its slips.
const LABEL_H: f32 = 56.;
/// How many of its snippets a folder shows.
const SLIPS: usize = 3;
/// How long a folder's slips take to spread out or close up.
const FAN_TIME: Duration = Duration::from_millis(220);
const CARD_H: f32 = 128.;
/// How much of a snippet's text its card starts with; what doesn't fit is cut off.
const EXCERPT_LINES: usize = 8;

impl Library {
    /// The folder being browsed; `None` for the top level.
    pub(super) fn browsed_folder(&self, cx: &App) -> Option<FolderRecord> {
        self.folder
            .and_then(|id| self.store.read(cx).folder(id).cloned())
    }

    /// Browses `folder` (`None`: the top level).
    pub(super) fn browse(&mut self, folder: Option<u64>, cx: &mut Context<Self>) {
        self.folder = folder;
        self.list_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    fn query(&self, cx: &App) -> String {
        self.filter.read(cx).value().trim().to_lowercase()
    }

    /// The snippets listed: the matches in every folder while searching, or else what's in
    /// the browsed folder.
    pub(super) fn listed(&self, cx: &App) -> Vec<SnippetRecord> {
        let query = self.query(cx);
        let folder = self.browsed_folder(cx).map(|f| f.id);
        self.store
            .read(cx)
            .snippets()
            .iter()
            .filter(|s| {
                if query.is_empty() {
                    s.folder == folder
                } else {
                    s.name.to_lowercase().contains(&query) || s.body.to_lowercase().contains(&query)
                }
            })
            .cloned()
            .collect()
    }

    pub(super) fn overview_page(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let searching = !self.query(cx).is_empty();
        let folder = self.browsed_folder(cx).filter(|_| !searching);
        let snippets = self.listed(cx);
        let count = snippets.len();

        let folders: Vec<AnyElement> = if searching || folder.is_some() {
            Vec::new()
        } else {
            let folders = self.store.read(cx).folders().to_vec();
            folders
                .into_iter()
                .map(|f| self.folder_tile(f, &theme, window, cx))
                .collect()
        };
        let has_folders = !folders.is_empty();
        let empty = (count == 0 && !has_folders).then(|| {
            div()
                .py_6()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(if searching {
                    "Nothing matches your search"
                } else if folder.is_some() {
                    "This folder is empty"
                } else {
                    "No snippets yet"
                })
        });
        // Cards to browse, a list to scan for results.
        let list = if searching {
            let rows = snippets.into_iter().map(|s| self.result_row(s, &theme, cx));
            v_flex().mx(px(-12.)).children(rows).into_any_element()
        } else {
            let cards = snippets.into_iter().map(|s| snippet_card(s, &theme, cx));
            grid().gap_4().children(cards).into_any_element()
        };

        v_flex()
            .size_full()
            .child(self.header(folder, searching, count, cx))
            .child(
                div()
                    .id("overview")
                    .track_scroll(&self.list_scroll)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(MAX_W))
                            .mx_auto()
                            .px_8()
                            .pt_2()
                            .pb_8()
                            .gap_8()
                            .when(has_folders, |d| {
                                d.child(
                                    v_flex()
                                        .gap_3()
                                        .child(caption("Folders", &theme))
                                        .child(grid().gap_5().children(folders)),
                                )
                            })
                            .when(count > 0, |d| {
                                d.child(
                                    v_flex()
                                        .gap_3()
                                        .when(has_folders, |d| d.child(caption("Snippets", &theme)))
                                        .child(list),
                                )
                            })
                            .children(empty),
                    ),
            )
            .into_any_element()
    }

    /// Where we are (the top level, a folder, or search results), and the search, new and
    /// settings controls.
    fn header(
        &self,
        folder: Option<FolderRecord>,
        searching: bool,
        count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let detail = if searching {
            format!("{count} of {}", self.store.read(cx).snippets().len())
        } else if folder.is_some() {
            count_label(count)
        } else {
            let hotkey = self.store.read(cx).settings().hotkey();
            format!("Press {hotkey} anywhere to search and insert.")
        };
        let in_folder = folder.is_some();
        let menu = folder.as_ref().map(|f| {
            let (library, id) = (cx.entity().downgrade(), f.id);
            Button::new("folder-menu")
                .ghost()
                .icon(IconName::Ellipsis)
                .tooltip("Folder options")
                .dropdown_menu(move |menu, _, _| folder_menu(menu, id, &library))
        });
        let title = match folder {
            _ if searching => "Results".to_owned(),
            Some(folder) => folder.name,
            None => "Snippets".to_owned(),
        };
        let search = Input::new(&self.filter)
            .cleanable(true)
            .bordered(false)
            .bg(theme.muted)
            .rounded_lg()
            .prefix(
                Icon::new(AppIcon::Search)
                    .small()
                    .text_color(theme.muted_foreground),
            );
        let new = Button::new("new").icon(AppIcon::Plus).ghost();
        // Folders are only at the top level.
        let new = if in_folder {
            new.tooltip("New snippet here")
                .on_click(cx.listener(|this, _, window, cx| this.add(window, cx)))
                .into_any_element()
        } else {
            let library = cx.entity().downgrade();
            new.tooltip("New snippet or folder")
                .dropdown_menu(move |menu, _, _| new_menu(menu, &library))
                .into_any_element()
        };
        h_flex()
            .flex_none()
            .w_full()
            .max_w(px(MAX_W))
            .mx_auto()
            .px_8()
            .pt_7()
            .pb_4()
            .gap_1()
            .when(in_folder, |d| {
                d.child(
                    Button::new("folder-back")
                        .ghost()
                        .icon(IconName::ArrowLeft)
                        .tooltip("All snippets (Esc)")
                        .on_click(cx.listener(|this, _, _, cx| this.browse(None, cx))),
                )
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .when(in_folder, |d| d.pl_2())
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(SharedString::from(title)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(detail),
                    ),
            )
            .child(div().w(px(220.)).flex_none().mx_2().child(search))
            .child(new)
            .children(menu)
            .child(
                Button::new("settings")
                    .icon(AppIcon::Settings)
                    .ghost()
                    .tooltip("Settings")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_page(Page::Settings, window, cx)
                    })),
            )
    }

    /// A folder as a tray of slips, one per snippet. They're stacked until the mouse is over
    /// it; then they spread out, so the names can be read.
    fn folder_tile(
        &self,
        folder: FolderRecord,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = folder.id;
        let fan = window.use_keyed_state(("folder-fan", id), cx, |_, _| Fan::default());
        let now = Instant::now();
        let spread = if cx.reduce_motion() {
            fan.read(cx).target()
        } else {
            if fan.read(cx).is_moving(now) {
                window.request_animation_frame();
            }
            fan.read(cx).position(now)
        };
        let library = cx.entity().downgrade();
        let inside: Vec<&SnippetRecord> = self
            .store
            .read(cx)
            .snippets()
            .iter()
            .filter(|s| s.folder == Some(id))
            .collect();
        let count = inside.len();
        let shown = count.min(SLIPS);
        // From the back to the front one, which is the first snippet.
        let slips = (0..shown).rev().map(|i| {
            let inset = px(14. + 8. * i as f32);
            div()
                .absolute()
                .top(px(slip_top(shown - 1 - i, spread)))
                .bottom(px(LABEL_H - 12.))
                .left(inset)
                .right(inset)
                .px_3()
                .pt_1p5()
                .overflow_hidden()
                .rounded_lg()
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .child(name_line(&inside[i].name))
                .when(i == 0, |d| d.child(excerpt_text(inside[i], theme)))
        });
        let slips: Vec<_> = slips.collect();
        let label = h_flex()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(LABEL_H))
            .pl_4()
            .pr_2()
            .gap_2p5()
            .rounded_b(px(11.))
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(
                Icon::new(AppIcon::Folder)
                    .small()
                    .text_color(theme.muted_foreground),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(name_line(&folder.name))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(count_label(count)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    // Pressing the button doesn't also open the folder.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child({
                        let library = library.clone();
                        Button::new(("folder-options", id))
                            .ghost()
                            .small()
                            .icon(IconName::Ellipsis)
                            .tooltip("Folder options")
                            .dropdown_menu(move |menu, _, _| folder_menu(menu, id, &library))
                    }),
            );
        let hover = theme.muted_foreground.opacity(0.5);
        div()
            .id(ElementId::NamedInteger("folder".into(), id))
            .relative()
            .min_w_0()
            .h(px(FOLDER_H))
            .rounded_xl()
            .border_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .cursor_pointer()
            .hover(move |d| d.border_color(hover))
            .children(slips)
            .child(label)
            .on_hover(move |&hovered, _, cx| {
                fan.update(cx, |fan, cx| {
                    fan.set_open(hovered, Instant::now());
                    cx.notify();
                })
            })
            .on_click(cx.listener(move |this, _, _, cx| this.browse(Some(id), cx)))
            .context_menu(move |menu, _, _| folder_menu(menu, id, &library))
            .into_any_element()
    }

    /// A match: its name over the start of its text, and the folder it's in.
    fn result_row(
        &self,
        record: SnippetRecord,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = record.id;
        let muted = theme.muted_foreground;
        let (line, labels) = chips::summary_line(&record.option_fields(), &record.body);
        let preview = with_labels(line, labels);
        // Snippets with fields get a different icon, so they're easy to spot.
        let icon = if record.body.contains("{{") {
            AppIcon::Braces
        } else {
            AppIcon::FileText
        };
        let folder = record
            .folder
            .and_then(|f| self.store.read(cx).folder(f))
            .map(|f| SharedString::from(f.name.clone()));
        let languages = languages_note(&record, theme);
        let hover = theme.accent.opacity(0.5);
        h_flex()
            .id(ElementId::NamedInteger("snippet".into(), id))
            .w_full()
            .h(px(54.))
            .flex_none()
            .px_3()
            .gap_3()
            .rounded_lg()
            .cursor_pointer()
            .hover(move |d| d.bg(hover))
            .child(Icon::new(icon).small().text_color(muted))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(name_line(&record.name))
                    .child(div().truncate().text_xs().text_color(muted).child(preview)),
            )
            .children(folder.map(|f| note(AppIcon::Folder, f, theme)))
            .children(languages)
            .on_click(cx.listener(move |this, _, window, cx| this.select(Some(id), window, cx)))
            .into_any_element()
    }
}

/// How far a folder's slips are spread: 0 stacked, 1 fully. Turning around halfway
/// continues from where they are.
struct Fan {
    open: bool,
    /// Where the slips were when `open` last changed.
    from: f32,
    since: Instant,
}

impl Default for Fan {
    fn default() -> Self {
        Self {
            open: false,
            from: 0.,
            since: Instant::now(),
        }
    }
}

impl Fan {
    fn target(&self) -> f32 {
        if self.open { 1. } else { 0. }
    }

    fn set_open(&mut self, open: bool, now: Instant) {
        if self.open != open {
            self.from = self.position(now);
            self.since = now;
            self.open = open;
        }
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.from != self.target() && now.duration_since(self.since) < FAN_TIME
    }

    fn position(&self, now: Instant) -> f32 {
        let elapsed = now.duration_since(self.since).as_secs_f32() / FAN_TIME.as_secs_f32();
        // Fast at first, then slowing down.
        let eased = 1. - (1. - elapsed.min(1.)).powi(3);
        self.from + (self.target() - self.from) * eased
    }
}

/// The top of the slip with `behind` slips behind it. Stacked, only their edges show; spread
/// out, their names do.
fn slip_top(behind: usize, spread: f32) -> f32 {
    let behind = behind as f32;
    let (stacked, open) = (20. + 10. * behind, 14. + 29. * behind);
    stacked + (open - stacked) * spread
}

/// A snippet as a card: its name and the start of its text.
fn snippet_card(record: SnippetRecord, theme: &Theme, cx: &mut Context<Library>) -> AnyElement {
    let id = record.id;
    let hover = theme.muted_foreground.opacity(0.5);
    v_flex()
        .id(ElementId::NamedInteger("snippet".into(), id))
        .min_w_0()
        .h(px(CARD_H))
        .px_4()
        .py_3p5()
        .gap_1()
        .rounded_xl()
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .cursor_pointer()
        .hover(move |d| d.border_color(hover))
        .child(
            h_flex()
                .flex_none()
                .gap_2()
                .child(div().flex_1().min_w_0().child(name_line(&record.name)))
                .children(languages_note(&record, theme)),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(excerpt_text(&record, theme)),
        )
        .on_click(cx.listener(move |this, _, window, cx| this.select(Some(id), window, cx)))
        .into_any_element()
}

fn grid() -> gpui::Div {
    div().grid().grid_cols(COLUMNS)
}

fn name_line(name: &str) -> impl IntoElement + use<> {
    let name = match name.trim() {
        "" => "Untitled",
        name => name,
    };
    div()
        .truncate()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(SharedString::from(name.to_owned()))
}

fn excerpt_text(record: &SnippetRecord, theme: &Theme) -> impl IntoElement + use<> {
    let (text, labels) = chips::excerpt(&record.option_fields(), &record.body, EXCERPT_LINES);
    div()
        .text_xs()
        .line_height(px(18.))
        .text_color(theme.muted_foreground)
        .child(with_labels(text, labels))
}

/// `text` with the names of its fields set apart.
fn with_labels(text: String, labels: Vec<Range<usize>>) -> StyledText {
    let style = HighlightStyle {
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    };
    StyledText::new(SharedString::from(text))
        .with_highlights(labels.into_iter().map(move |r| (r, style)))
}

fn note(icon: AppIcon, text: SharedString, theme: &Theme) -> gpui::Div {
    h_flex()
        .flex_none()
        .max_w(px(180.))
        .gap_1()
        .text_xs()
        .text_color(theme.muted_foreground)
        .child(Icon::new(icon).xsmall().text_color(theme.muted_foreground))
        .child(div().min_w_0().truncate().child(text))
}

/// How many languages it's written in, if there are several.
fn languages_note(record: &SnippetRecord, theme: &Theme) -> Option<gpui::Div> {
    let count = record.translations.len() + 1;
    (count > 1).then(|| note(AppIcon::Globe, SharedString::from(count.to_string()), theme))
}

fn count_label(count: usize) -> String {
    match count {
        1 => "1 snippet".to_owned(),
        n => format!("{n} snippets"),
    }
}

/// What can be made at the top level.
fn new_menu(menu: PopupMenu, library: &WeakEntity<Library>) -> PopupMenu {
    let (snippet, folder) = (library.clone(), library.clone());
    menu.item(
        PopupMenuItem::new("New snippet")
            .icon(AppIcon::FileText)
            .on_click(move |_, window, cx| {
                let _ = snippet.update(cx, |lib, cx| lib.add(window, cx));
            }),
    )
    .item(
        PopupMenuItem::new("New folder…")
            .icon(AppIcon::FolderPlus)
            .on_click(move |_, window, cx| {
                let _ = folder.update(cx, |lib, cx| lib.folder_dialog(None, false, window, cx));
            }),
    )
}

fn caption(text: &'static str, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted_foreground)
        .child(text)
}

/// Managing folder `id`. New snippets are made with the header's button, inside the folder.
fn folder_menu(menu: PopupMenu, id: u64, library: &WeakEntity<Library>) -> PopupMenu {
    let action = |f: fn(&mut Library, u64, &mut Window, &mut Context<Library>)| {
        let library = library.clone();
        move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = library.update(cx, |lib, cx| f(lib, id, window, cx));
        }
    };
    menu.item(
        PopupMenuItem::new("Rename…").on_click(action(|lib, id, window, cx| {
            lib.folder_dialog(Some(id), false, window, cx)
        })),
    )
    .separator()
    .item(
        PopupMenuItem::new("Delete folder, keep its snippets").on_click(action(
            |lib, id, window, cx| lib.delete_folder(id, false, window, cx),
        )),
    )
    .item(
        PopupMenuItem::new("Delete folder and its snippets…")
            .danger()
            .on_click(action(|lib, id, window, cx| {
                lib.delete_folder(id, true, window, cx)
            })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_turns_around_where_it_is() {
        let start = Instant::now();
        let mut fan = Fan::default();
        assert!(!fan.is_moving(start));
        fan.set_open(true, start);
        let half = start + FAN_TIME / 2;
        let reached = fan.position(half);
        assert!(reached > 0. && reached < 1.);
        fan.set_open(false, half);
        assert!((fan.position(half) - reached).abs() < 1e-6);
        assert_eq!(fan.position(half + FAN_TIME), 0.);
        assert!(!fan.is_moving(half + FAN_TIME));
    }
}
