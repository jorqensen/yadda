//! The overview: folders and snippets to browse, or what matches the search.

use gpui::{
    AnyElement, App, Bounds, Context, ElementId, FontWeight, HighlightStyle, Hsla, MouseButton,
    Path, PathBuilder, Pixels, Point, SharedString, StyledText, WeakEntity, Window, canvas, div,
    linear_color_stop, linear_gradient, point, prelude::*, px, relative,
};
use std::ops::Range;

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
const FOLDER_H: f32 = 208.;
/// How far a folder's tab sticks out.
const TAB_H: f32 = 14.;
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

    pub(super) fn overview_page(&self, cx: &mut Context<Self>) -> AnyElement {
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
                .map(|f| self.folder_tile(f, &theme, cx))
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

    /// A folder with its first snippets sticking out behind its front.
    fn folder_tile(
        &self,
        folder: FolderRecord,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = folder.id;
        let library = cx.entity().downgrade();
        let inside: Vec<&SnippetRecord> = self
            .store
            .read(cx)
            .snippets()
            .iter()
            .filter(|s| s.folder == Some(id))
            .collect();
        let count = inside.len();
        let colors = FolderColors::new(theme);
        let paper = inside.first().map(|s| {
            div()
                .absolute()
                .top(px(32.))
                .bottom(px(16.))
                .left(relative(0.1))
                .right(relative(0.1))
                .px_3()
                .py_2p5()
                .overflow_hidden()
                .rounded_lg()
                .border_1()
                .border_color(theme.border)
                .bg(colors.paper)
                .child(name_line(&s.name))
                .child(excerpt_text(s, theme))
        });
        let front = v_flex()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(112.))
            .justify_end()
            .rounded_xl()
            .border_1()
            .border_color(theme.border)
            // See-through at the top, like frosted plastic, and solid behind the name.
            .bg(linear_gradient(
                180.,
                linear_color_stop(colors.front.opacity(0.45), 0.),
                linear_color_stop(colors.front, 0.55),
            ))
            .group_hover(FOLDER_GROUP, {
                let border = theme.muted_foreground.opacity(0.5);
                move |d| d.border_color(border)
            })
            .child(
                h_flex()
                    .pl_4()
                    .pr_2()
                    .pb_3()
                    .gap_1()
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
                            // Pressing a button doesn't also open the folder.
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(
                                div()
                                    .invisible()
                                    .group_hover(FOLDER_GROUP, |d| d.visible())
                                    .child(
                                        Button::new(("folder-new", id))
                                            .ghost()
                                            .small()
                                            .icon(AppIcon::Plus)
                                            .tooltip("New snippet here")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.create_in(Some(id), window, cx)
                                            })),
                                    ),
                            )
                            .child({
                                let library = library.clone();
                                Button::new(("folder-options", id))
                                    .ghost()
                                    .small()
                                    .icon(IconName::Ellipsis)
                                    .tooltip("Folder options")
                                    .dropdown_menu(move |menu, _, _| {
                                        folder_menu(menu, id, &library)
                                    })
                            }),
                    ),
            );
        let border = theme.border;
        div()
            .id(ElementId::NamedInteger("folder".into(), id))
            .group(FOLDER_GROUP)
            .relative()
            .min_w_0()
            .h(px(FOLDER_H))
            .cursor_pointer()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        paint_folder_back(bounds, count, &colors, border, window)
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(paper)
            .child(front)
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

const FOLDER_GROUP: &str = "folder";

/// The tones of a folder, mixed from the theme so they work in light and dark.
struct FolderColors {
    back: Hsla,
    paper: Hsla,
    front: Hsla,
}

impl FolderColors {
    fn new(theme: &Theme) -> Self {
        let mix = |amount| theme.background.blend(theme.foreground.opacity(amount));
        Self {
            back: mix(0.13),
            paper: mix(0.015),
            front: mix(0.045),
        }
    }
}

/// The folder's back with its tab, and the papers behind the first one, slightly turned.
fn paint_folder_back(
    bounds: Bounds<Pixels>,
    papers: usize,
    colors: &FolderColors,
    border: Hsla,
    window: &mut Window,
) {
    let (w, h) = (bounds.size.width, bounds.size.height);
    let at = |x: Pixels, y: Pixels| bounds.origin + point(x, y);
    let (zero, r, tab) = (px(0.), px(12.), px(TAB_H));
    let corner = point(r, r);
    // Ends above the bottom, where the front covers it.
    let bottom = h - px(6.);
    let tab_end = w * 0.36;
    let mut back = PathBuilder::fill();
    back.move_to(at(zero, r));
    back.arc_to(corner, zero, false, true, at(r, zero));
    back.line_to(at(tab_end, zero));
    // The tab slopes down in an S.
    back.cubic_bezier_to(
        at(tab_end + px(28.), tab),
        at(tab_end + px(14.), zero),
        at(tab_end + px(14.), tab),
    );
    back.line_to(at(w - r, tab));
    back.arc_to(corner, zero, false, true, at(w, tab + r));
    back.line_to(at(w, bottom - r));
    back.arc_to(corner, zero, false, true, at(w - r, bottom));
    back.line_to(at(r, bottom));
    back.arc_to(corner, zero, false, true, at(zero, bottom - r));
    back.close();
    if let Ok(path) = back.build() {
        window.paint_path(path, colors.back);
    }

    let center = at(w * 0.5, h * 0.5);
    for angle in [3.5_f32, -2.5].into_iter().take(papers.saturating_sub(1)) {
        let sheet = |builder| paper(builder, center, w * 0.8, h * 0.72, angle.to_radians());
        if let Some(path) = sheet(PathBuilder::fill()) {
            window.paint_path(path, colors.paper);
        }
        if let Some(path) = sheet(PathBuilder::stroke(px(1.))) {
            window.paint_path(path, border);
        }
    }
}

/// A rounded sheet of `w`×`h` around `center`, turned by `angle` (radians).
fn paper(
    mut path: PathBuilder,
    center: Point<Pixels>,
    w: Pixels,
    h: Pixels,
    angle: f32,
) -> Option<Path> {
    let (sin, cos) = angle.sin_cos();
    let at = |x: Pixels, y: Pixels| center + point(x * cos - y * sin, x * sin + y * cos);
    let (x, y, r) = (w * 0.5, h * 0.5, px(8.));
    let arc = |path: &mut PathBuilder, to| path.arc_to(point(r, r), px(0.), false, true, to);
    path.move_to(at(-x, r - y));
    arc(&mut path, at(r - x, -y));
    path.line_to(at(x - r, -y));
    arc(&mut path, at(x, r - y));
    path.line_to(at(x, y - r));
    arc(&mut path, at(x - r, y));
    path.line_to(at(r - x, y));
    arc(&mut path, at(-x, y - r));
    path.close();
    path.build().ok()
}

/// A snippet as a sheet of paper: its name and the start of its text.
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
        .bg(FolderColors::new(theme).front)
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

/// What can be done with folder `id`.
fn folder_menu(menu: PopupMenu, id: u64, library: &WeakEntity<Library>) -> PopupMenu {
    let action = |f: fn(&mut Library, u64, &mut Window, &mut Context<Library>)| {
        let library = library.clone();
        move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = library.update(cx, |lib, cx| f(lib, id, window, cx));
        }
    };
    menu.item(
        PopupMenuItem::new("New snippet here")
            .icon(AppIcon::Plus)
            .on_click(action(|lib, id, window, cx| {
                lib.create_in(Some(id), window, cx)
            })),
    )
    .item(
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
