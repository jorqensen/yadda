//! The overview: folders and snippets to browse, or what matches the search.

use gpui::{
    AnyElement, App, Context, ElementId, FontWeight, HighlightStyle, MouseButton, SharedString,
    StyledText, WeakEntity, Window, canvas, div, point, prelude::*, px, relative,
};
use std::ops::Range;

use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, Theme, h_flex, v_flex};

use super::Library;
use super::paper::{self, Emblem, Tones};
use crate::id::Id;
use crate::settings::LibraryView;
use crate::store::share::Selection;
use crate::store::{FolderRecord, SnippetRecord};
use crate::ui::chips;
use crate::ui::icons::AppIcon;
use crate::ui::{em, share};

/// The list stays readable on a wide window.
const MAX_W: f32 = 960.;
const COLUMNS: u16 = 3;
const FOLDER_H: f32 = 204.;
/// The part of a folder's pocket that holds its name.
const LABEL_H: f32 = 56.;
/// How many of its snippets a folder shows.
const SLIPS: usize = 3;
/// Low, since there can be hundreds: laid out like the part of a folder with its name.
const TILE_H: f32 = 60.;
/// A folder or snippet in the list view.
const ROW_H: f32 = 44.;
/// How much of a row its name takes, so what follows lines up.
const ROW_NAME: f32 = 0.32;
/// How much of its text a folder's first slip starts with; what doesn't fit is cut off.
const EXCERPT_LINES: usize = 8;

impl Library {
    /// The folder being browsed; `None` for the top level.
    pub(super) fn browsed_folder(&self, cx: &App) -> Option<FolderRecord> {
        self.folder
            .and_then(|id| self.store.read(cx).folder(id).cloned())
    }

    /// Browses `folder` (`None`: the top level).
    pub(super) fn browse(&mut self, folder: Option<Id>, cx: &mut Context<Self>) {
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
                    std::iter::once(&s.name)
                        .chain([&s.body])
                        .chain(s.translations.iter().map(|t| &t.body))
                        .any(|text| text.to_lowercase().contains(&query))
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
        let rows = self.store.read(cx).settings().library_view == LibraryView::List;

        let folders: Vec<AnyElement> = if searching || folder.is_some() {
            Vec::new()
        } else {
            let folders = self.store.read(cx).folders().to_vec();
            folders
                .into_iter()
                .map(|f| {
                    if rows {
                        self.folder_row(f, &theme, window, cx)
                    } else {
                        self.folder_tile(f, &theme, window, cx)
                    }
                })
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
        let tiles: Vec<_> = snippets
            .into_iter()
            .map(|s| self.snippet_tile(s, rows, searching, &theme, window, cx))
            .collect();
        // A list is quicker to scan for results.
        let list = if rows {
            v_flex().gap_1()
        } else if searching {
            v_flex().gap_3()
        } else {
            grid().gap_y_3()
        };
        let list = list.children(tiles);
        let folder_list = if rows {
            v_flex().gap_1()
        } else {
            grid().gap_y_5()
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
                                        .child(folder_list.children(folders)),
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

    /// A glance at where we are (the top level, a folder, or search results), and the search
    /// and new controls.
    fn header(
        &self,
        folder: Option<FolderRecord>,
        searching: bool,
        count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let tones = Tones::new(theme);
        let store = self.store.read(cx);
        let total = count_label(store.snippets().len());
        let (emblem, detail) = if searching {
            (Emblem::Found, format!("{count} of {total}"))
        } else if folder.is_some() {
            (Emblem::Folder(count), count_label(count))
        } else {
            let folders = match store.folders().len() {
                0 => String::new(),
                1 => "1 folder \u{b7} ".to_owned(),
                n => format!("{n} folders \u{b7} "),
            };
            let hotkey = store.settings().hotkey();
            let detail = format!("{folders}{total} \u{b7} {hotkey} to insert anywhere");
            (Emblem::Pages, detail)
        };
        let in_folder = folder.is_some();
        let folder_id = folder.as_ref().map(|f| f.id);
        let title = match folder {
            _ if searching => "Results".to_owned(),
            Some(folder) => folder.name,
            None => "Snippets".to_owned(),
        };
        let title = div()
            .min_w_0()
            .text_2xl()
            .font_weight(FontWeight::SEMIBOLD)
            .truncate()
            .child(SharedString::from(title));
        // A folder is renamed by its title. The rest of its menu is a right-click away, like on
        // its tile.
        let title = match folder_id {
            None => title.into_any_element(),
            Some(id) => {
                let library = cx.entity().downgrade();
                let hover = theme.muted;
                h_flex()
                    .id("folder-title")
                    .child(
                        title
                            .id("folder-name")
                            // The highlight goes around the name, which stays in line.
                            .ml(px(-8.))
                            .px_2()
                            .rounded(theme.radius)
                            .cursor_pointer()
                            .hover(|d| d.bg(hover))
                            .tooltip(|window, cx| Tooltip::new("Rename folder").build(window, cx))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.folder_dialog(Some(id), false, window, cx)
                            })),
                    )
                    .context_menu(move |menu, _, _| folder_menu(menu, id, &library))
                    .into_any_element()
            }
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
        let new = Button::new("new")
            .icon(AppIcon::Plus)
            .label("New")
            .rounded_lg();
        // Folders are only at the top level.
        let new = if in_folder {
            new.tooltip("New snippet here")
                .on_click(cx.listener(|this, _, window, cx| this.add(window, cx)))
                .into_any_element()
        } else {
            let library = cx.entity().downgrade();
            new.tooltip("New snippet or folder, or import")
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
            .pb_5()
            .gap_2()
            // On every page, so the title is always in the same place.
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| paper::paint_emblem(bounds, emblem, &tones, window),
                )
                .flex_none()
                .mr_2()
                .w(px(paper::EMBLEM_W))
                .h(px(paper::EMBLEM_H)),
            )
            .child(
                v_flex().flex_1().min_w_0().gap_0p5().child(title).child(
                    div()
                        .text_sm()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(detail),
                ),
            )
            .child(div().w(px(240.)).flex_none().ml_2().child(search))
            .child(new)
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
        let (open, on_hover) = paper::hover(
            ("folder-hover", id.short()).into(),
            paper::FOLDER_TIME,
            window,
            cx,
        );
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
                    .right(px(slip.inset - slip.shift))
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                paper::paint_slip(bounds, slip.degrees, open, &tones, window)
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
                            .px_4()
                            .pt_2p5()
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
            .child(folder_buttons(id, false, cx));
        div()
            .id(ElementId::NamedInteger("folder".into(), id.short()))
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

    /// A folder on one line.
    fn folder_row(
        &self,
        folder: FolderRecord,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = folder.id;
        let (position, on_hover) = paper::hover(
            ("folder-row-hover", id.short()).into(),
            paper::PAGE_TIME,
            window,
            cx,
        );
        let library = cx.entity().downgrade();
        let snippets = self.store.read(cx).snippets().iter();
        let count = snippets.filter(|s| s.folder == Some(id)).count();
        row(position, theme)
            .id(ElementId::NamedInteger("folder".into(), id.short()))
            .child(
                h_flex()
                    .flex_none()
                    .justify_center()
                    .w(px(paper::PAGE_W))
                    .child(Icon::new(AppIcon::Folder).text_color(theme.muted_foreground)),
            )
            .child(row_text(
                &folder.name,
                SharedString::from(count_label(count)),
                theme,
            ))
            .child(folder_buttons(id, true, cx))
            .on_hover(on_hover)
            .on_click(cx.listener(move |this, _, _, cx| this.browse(Some(id), cx)))
            .context_menu(move |menu, _, _| folder_menu(menu, id, &library))
            .into_any_element()
    }

    /// A snippet: a small page beside its name and a line of its text, which are on the same
    /// line in a `compact` one. The page moves a little when the mouse is over it. With
    /// `show_folder` it says which folder it's in.
    fn snippet_tile(
        &self,
        record: SnippetRecord,
        compact: bool,
        show_folder: bool,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = record.id;
        let (position, on_hover) = paper::hover(
            ("snippet-hover", id.short()).into(),
            paper::PAGE_TIME,
            window,
            cx,
        );
        let tones = Tones::new(theme);
        let library = cx.entity().downgrade();
        let (line, labels) = chips::summary_line(&record.option_fields(), &record.body);
        let has_fields = record.body.contains("{{");
        let folder = record
            .folder
            .filter(|_| show_folder)
            .and_then(|f| self.store.read(cx).folder(f))
            .map(|f| SharedString::from(f.name.clone()));
        let text = with_labels(line, labels);
        let text = if compact {
            row_text(&record.name, text, theme).into_any_element()
        } else {
            v_flex()
                .flex_1()
                .min_w_0()
                .child(name_line(&record.name))
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(text),
                )
                .into_any_element()
        };
        row(position, theme)
            .id(ElementId::NamedInteger("snippet".into(), id.short()))
            .when(!compact, |d| d.h(px(TILE_H)))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        paper::paint_page(bounds, position, has_fields, &tones, window)
                    },
                )
                .flex_none()
                .w(px(paper::PAGE_W))
                .h(px(paper::PAGE_H)),
            )
            .child(text)
            .children(folder.map(|f| note(AppIcon::Folder, f, theme)))
            .children(languages_note(&record, theme))
            .child(snippet_options(id, &library, cx))
            .on_hover(on_hover)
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
            top: paper::mix(10. + 9. * behind, -4. + 30. * behind, open),
            inset: 14. + 7. * i as f32,
            shift: shift * open,
            degrees: paper::mix(closed, opened, open),
        }
    }
}

/// What a folder or snippet lies on, lit by `position` (0 to 1).
fn row(position: f32, theme: &Theme) -> gpui::Div {
    h_flex()
        .min_w_0()
        .h(px(ROW_H))
        .flex_none()
        .px_3()
        .gap_3()
        .rounded(px(10.))
        .bg(Tones::new(theme).tile(position))
        .cursor_pointer()
}

/// A name with `detail` after it, on one line.
fn row_text(name: &str, detail: impl IntoElement, theme: &Theme) -> gpui::Div {
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_4()
        .child(
            div()
                .flex_none()
                .w(relative(ROW_NAME))
                .child(name_line(name)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(detail),
        )
}

/// Folder `id`'s buttons: a new snippet in it, and its menu.
fn folder_buttons(id: Id, compact: bool, cx: &mut Context<Library>) -> impl IntoElement + use<> {
    let library = cx.entity().downgrade();
    let button = |name: &'static str, icon: Icon| {
        let size = if compact { 26. } else { 32. };
        round_button((name, id.short()), icon, size, cx).when(compact, |b| b.small())
    };
    h_flex()
        .flex_none()
        .gap_1p5()
        // Pressing a button doesn't also open the folder.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            button("folder-new", AppIcon::Plus.into())
                .tooltip("New snippet here")
                .on_click(
                    cx.listener(move |this, _, window, cx| this.create_in(Some(id), window, cx)),
                ),
        )
        .child(
            button("folder-options", IconName::Ellipsis.into())
                .tooltip("Folder options")
                .dropdown_menu(move |menu, _, _| folder_menu(menu, id, &library)),
        )
}

/// The button with snippet `id`'s menu.
fn snippet_options(id: Id, library: &WeakEntity<Library>, cx: &App) -> impl IntoElement + use<> {
    let library = library.clone();
    div()
        .flex_none()
        // Pressing the button doesn't also open the snippet.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            round_button(("snippet-options", id.short()), IconName::Ellipsis, 26., cx)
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
    id: Id,
    library: &WeakEntity<Library>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let (copy, target) = (library.clone(), library.clone());
    let (export, delete) = (library.clone(), library.clone());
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
    .item(
        PopupMenuItem::new("Export…")
            .icon(AppIcon::Upload)
            .on_click(move |_, window, cx| {
                let _ = export.update(cx, |lib, cx| {
                    share::export(&lib.store, Selection::Snippet(id), window, cx)
                });
            }),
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
fn move_menu(menu: PopupMenu, id: Id, library: &WeakEntity<Library>, cx: &App) -> PopupMenu {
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

/// A round icon button, `size` pixels wide, that stands out on folders and tiles.
fn round_button(id: impl Into<ElementId>, icon: impl Into<Icon>, size: f32, cx: &App) -> Button {
    let tone = |light, dark| paper::tone(cx.theme(), light, dark);
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                // Colors the border. As the fill it's shown at a fifth of its strength, so
                // that's set apart.
                .color(tone(0.25, 0.3))
                .hover(tone(0.21, 0.27))
                .active(tone(0.26, 0.34)),
        )
        .bg(tone(0.16, 0.21))
        .border_1()
        .size(px(size))
        .rounded(px(size / 2.))
        .icon(icon.into())
}

/// Folders and snippets share its columns, so they line up.
fn grid() -> gpui::Div {
    div().grid().grid_cols(COLUMNS).gap_x_5()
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
        .line_height(em(18.))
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

/// What can be made or added at the top level.
fn new_menu(menu: PopupMenu, library: &WeakEntity<Library>) -> PopupMenu {
    let (snippet, folder, import) = (library.clone(), library.clone(), library.clone());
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
    .separator()
    .item(
        PopupMenuItem::new("Import…")
            .icon(AppIcon::Download)
            .on_click(move |_, window, cx| {
                let _ = import.update(cx, |lib, cx| share::import(&lib.store, window, cx));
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
fn folder_menu(menu: PopupMenu, id: Id, library: &WeakEntity<Library>) -> PopupMenu {
    let action = |f: fn(&mut Library, Id, &mut Window, &mut Context<Library>)| {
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
    .item(
        PopupMenuItem::new("Export…").on_click(action(|lib, id, window, cx| {
            share::export(&lib.store, Selection::Folder(id), window, cx)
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
