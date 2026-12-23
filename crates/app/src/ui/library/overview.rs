//! The overview: folders and snippets to browse, or what matches the search.

use gpui::{
    AnyElement, App, Context, ElementId, FontWeight, HighlightStyle, MouseButton, SharedString,
    StyledText, WeakEntity, Window, canvas, div, point, prelude::*, px,
};
use std::ops::Range;

use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, Theme, h_flex, v_flex};

use super::paper::{self, Tones};
use super::{Library, Page, chips};
use crate::store::{FolderRecord, SnippetRecord};
use crate::ui::icons::AppIcon;

/// The list stays readable on a wide window.
const MAX_W: f32 = 960.;
const COLUMNS: u16 = 3;
const FOLDER_H: f32 = 204.;
/// The part of a folder's pocket that holds its name.
const LABEL_H: f32 = 56.;
/// How many of its snippets a folder shows.
const SLIPS: usize = 3;
/// Low, since there can be hundreds: laid out like the part of a folder with its name.
const CARD_H: f32 = 60.;
/// How much of its text a folder's first slip starts with; what doesn't fit is cut off.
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
            let cards = snippets
                .into_iter()
                .map(|s| snippet_card(s, &theme, window, cx));
            grid().gap_3().children(cards).into_any_element()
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

    /// A folder with its first snippets in it. They're stacked until the mouse is over it;
    /// then they slide up and fan out, so the names can be read.
    fn folder_tile(
        &self,
        folder: FolderRecord,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = folder.id;
        let (open, on_hover) =
            paper::hover(("folder-hover", id).into(), paper::FOLDER_TIME, window, cx);
        let tones = Tones::new(theme);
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
        let slips: Vec<_> = (0..shown)
            .rev()
            .map(|i| {
                let slip = Slip::new(i, shown - 1 - i, open);
                div()
                    .absolute()
                    .top(px(slip.top))
                    .bottom(px(LABEL_H - 24.))
                    .left(px(slip.inset + slip.shift))
                    // Beside the tab, not over it.
                    .right(px(slip.inset - slip.shift + paper::TAB_W - 12.))
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                paper::paint_slip(bounds, slip.degrees, &tones, window)
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    )
                    .child(
                        div()
                            .size_full()
                            .px_3()
                            .pt_1p5()
                            .overflow_hidden()
                            .child(name_line(&inside[i].name))
                            .when(i == 0, |d| d.child(excerpt_text(inside[i], theme))),
                    )
            })
            .collect();
        let label = h_flex()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(LABEL_H))
            .pl_4()
            .pr_3()
            .gap_2()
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
                h_flex()
                    .flex_none()
                    .gap_1p5()
                    // Pressing a button doesn't also open the folder.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        round_button(("folder-new", id), AppIcon::Plus, 32., cx)
                            .tooltip("New snippet here")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.create_in(Some(id), window, cx)
                            })),
                    )
                    .child({
                        let library = library.clone();
                        round_button(("folder-options", id), IconName::Ellipsis, 32., cx)
                            .tooltip("Folder options")
                            .dropdown_menu(move |menu, _, _| folder_menu(menu, id, &library))
                    }),
            );
        div()
            .id(ElementId::NamedInteger("folder".into(), id))
            .relative()
            .min_w_0()
            .h(px(FOLDER_H))
            .cursor_pointer()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| paper::paint_folder_back(bounds, &tones, window),
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .children(slips)
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| paper::paint_pocket(bounds, open, &tones, window),
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(label)
            .on_hover(on_hover)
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
        let library = cx.entity().downgrade();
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
            .child(snippet_options(id, &library, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.select(Some(id), window, cx)))
            .context_menu(move |menu, window, cx| snippet_menu(menu, id, &library, window, cx))
            .into_any_element()
    }
}

/// Where a snippet's slip is in its folder.
#[derive(Clone, Copy)]
struct Slip {
    top: f32,
    /// From the folder's sides.
    inset: f32,
    /// To the right.
    shift: f32,
    degrees: f32,
}

impl Slip {
    /// The slip `i` from the front with `behind` slips behind it, in a folder that's `open`
    /// (0 to 1). They stick out over its back. In a closed one only the edges of the back
    /// slips show; in an open one, their names do.
    fn new(i: usize, behind: usize, open: f32) -> Self {
        // (shift, degrees when closed, degrees when open): each lies its own way.
        let (shift, closed, opened) = match i {
            0 => (0., 0., -0.6),
            1 => (5., 0.8, 2.),
            _ => (-4., -0.9, -2.4),
        };
        let behind = behind as f32;
        Self {
            top: paper::mix(10. + 9. * behind, -4. + 27. * behind, open),
            inset: 14. + 7. * i as f32,
            shift: shift * open,
            degrees: paper::mix(closed, opened, open),
        }
    }
}

/// A snippet as a loose sheet: its name over a line of its text. It turns a
/// little, and its corner curls, when the mouse is over it.
fn snippet_card(
    record: SnippetRecord,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Library>,
) -> AnyElement {
    let id = record.id;
    let (position, on_hover) =
        paper::hover(("snippet-hover", id).into(), paper::SHEET_TIME, window, cx);
    let tones = Tones::new(theme);
    let library = cx.entity().downgrade();
    let (line, labels) = chips::summary_line(&record.option_fields(), &record.body);
    let sheet = h_flex()
        .relative()
        .size_full()
        .pl_4()
        .pr_3()
        .gap_2()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    paper::paint_sheet(bounds, position, id.is_multiple_of(2), &tones, window)
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(name_line(&record.name))
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(with_labels(line, labels)),
                ),
        )
        .children(languages_note(&record, theme))
        .child(snippet_options(id, &library, cx));
    div()
        .id(ElementId::NamedInteger("snippet".into(), id))
        .min_w_0()
        .h(px(CARD_H))
        .cursor_pointer()
        .child(sheet)
        .on_hover(on_hover)
        .on_click(cx.listener(move |this, _, window, cx| this.select(Some(id), window, cx)))
        .context_menu(move |menu, window, cx| snippet_menu(menu, id, &library, window, cx))
        .into_any_element()
}

/// The button with snippet `id`'s menu.
fn snippet_options(id: u64, library: &WeakEntity<Library>, cx: &App) -> impl IntoElement + use<> {
    let library = library.clone();
    div()
        .flex_none()
        // Pressing the button doesn't also open the snippet.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            round_button(("snippet-options", id), IconName::Ellipsis, 26., cx)
                .small()
                .tooltip("Snippet options")
                .dropdown_menu(move |menu, window, cx| {
                    snippet_menu(menu, id, &library, window, cx)
                }),
        )
}

/// What can be done with snippet `id` without opening it.
fn snippet_menu(
    menu: PopupMenu,
    id: u64,
    library: &WeakEntity<Library>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let (copy, target, delete) = (library.clone(), library.clone(), library.clone());
    menu.item(
        PopupMenuItem::new("Duplicate")
            .icon(AppIcon::Copy)
            .on_click(move |_, _, cx| {
                let _ = copy.update(cx, |lib, cx| lib.copy_snippet(id, cx));
            }),
    )
    .submenu_with_icon(
        Some(Icon::new(AppIcon::Folder)),
        "Move to",
        window,
        cx,
        move |menu, _, cx| move_menu(menu, id, &target, cx),
    )
    .separator()
    .item(
        PopupMenuItem::new("Delete…")
            .icon(AppIcon::Trash)
            .danger()
            .on_click(move |_, window, cx| {
                let _ = delete.update(cx, |lib, cx| lib.confirm_delete(id, window, cx));
            }),
    )
}

/// The folders snippet `id` can move to, with the one it's in checked.
fn move_menu(menu: PopupMenu, id: u64, library: &WeakEntity<Library>, cx: &App) -> PopupMenu {
    let Some(library) = library.upgrade() else {
        return menu;
    };
    let store = library.read(cx).store.clone();
    let current = store.read(cx).get(id).and_then(|s| s.folder);
    let folders = store.read(cx).folders().iter();
    let places = std::iter::once((None, "No folder".to_owned()))
        .chain(folders.map(|f| (Some(f.id), f.name.clone())));
    places.fold(menu, |menu, (folder, name)| {
        let store = store.clone();
        menu.item(
            PopupMenuItem::new(name)
                .checked(folder == current)
                .on_click(move |_, _, cx| {
                    store.update(cx, |s, cx| s.set_folder(id, folder, cx));
                }),
        )
    })
}

/// A round icon button, `size` pixels wide, that stands out on folders and sheets.
fn round_button(id: impl Into<ElementId>, icon: impl Into<Icon>, size: f32, cx: &App) -> Button {
    let tone = |amount| cx.theme().foreground.opacity(amount);
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                // Colors the border. As the fill it's shown at a fifth of its strength, so
                // that's set apart.
                .color(tone(0.16))
                .hover(tone(0.18))
                .active(tone(0.26)),
        )
        .bg(tone(0.1))
        .border_1()
        .size(px(size))
        .rounded(px(size / 2.))
        .icon(icon.into())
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
        .text_color(theme.foreground.opacity(0.7))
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

/// Managing folder `id`. New snippets are made with the + buttons.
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
