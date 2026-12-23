//! The overview: folders and snippets to browse, or what matches the search.

use gpui::{
    AnyElement, App, Context, ElementId, FontWeight, HighlightStyle, SharedString, StyledText,
    WeakEntity, Window, div, point, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, Theme, h_flex, v_flex};

use super::{Library, chips};
use crate::store::{FolderRecord, SnippetRecord};
use crate::ui::icons::AppIcon;

/// The list stays readable on a wide window.
const MAX_W: f32 = 960.;
const FOLDER_COLUMNS: u16 = 3;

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
        let rows: Vec<AnyElement> = snippets
            .into_iter()
            .map(|s| self.snippet_row(s, searching, &theme, cx))
            .collect();

        v_flex()
            .size_full()
            .child(self.search_bar(cx))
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
                            .px_6()
                            .py_6()
                            .gap_6()
                            .child(self.heading(folder, searching, count, cx))
                            .when(has_folders, |d| {
                                d.child(
                                    v_flex().gap_2().child(caption("Folders", &theme)).child(
                                        div()
                                            .grid()
                                            .grid_cols(FOLDER_COLUMNS)
                                            .gap_2()
                                            .children(folders),
                                    ),
                                )
                            })
                            .when(count > 0, |d| {
                                d.child(
                                    v_flex()
                                        .gap_1()
                                        .when(has_folders, |d| d.child(caption("Snippets", &theme)))
                                        // Lines the rows' icons up with the headings.
                                        .child(v_flex().mx(px(-12.)).children(rows)),
                                )
                            })
                            .children(empty),
                    ),
            )
            .into_any_element()
    }

    fn search_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        div()
            .flex_none()
            .w_full()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .w_full()
                    .max_w(px(MAX_W))
                    .mx_auto()
                    .px_6()
                    .py_3()
                    .gap_2()
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.filter).cleanable(true).prefix(
                                Icon::new(AppIcon::Search)
                                    .small()
                                    .text_color(theme.muted_foreground),
                            ),
                        ),
                    )
                    .child(
                        Button::new("new-folder")
                            .icon(AppIcon::FolderPlus)
                            .ghost()
                            .tooltip("New folder")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.folder_dialog(None, false, window, cx)
                            })),
                    )
                    .child(
                        Button::new("new")
                            .icon(AppIcon::Plus)
                            .label("New snippet")
                            .primary()
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    ),
            )
    }

    /// Where we are: the top level, a folder, or search results.
    fn heading(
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
            match count {
                1 => "1 snippet".to_owned(),
                n => format!("{n} snippets"),
            }
        } else {
            let hotkey = self.store.read(cx).settings().hotkey();
            format!("Press {hotkey} anywhere to search and insert.")
        };
        let in_folder = folder.is_some();
        let menu = folder.as_ref().map(|f| {
            let (library, id) = (cx.entity().downgrade(), f.id);
            Button::new("folder-menu")
                .ghost()
                .small()
                .icon(IconName::Ellipsis)
                .tooltip("Folder options")
                .dropdown_menu(move |menu, _, _| folder_menu(menu, id, &library))
        });
        let title = match folder {
            _ if searching => "Results".to_owned(),
            Some(folder) => folder.name,
            None => "Snippets".to_owned(),
        };
        h_flex()
            .gap_3()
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
                    .min_w_0()
                    .gap_0p5()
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
                            .text_color(theme.muted_foreground)
                            .child(detail),
                    ),
            )
            .children(menu)
    }

    fn folder_tile(
        &self,
        folder: FolderRecord,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = folder.id;
        let library = cx.entity().downgrade();
        let count = self
            .store
            .read(cx)
            .snippets()
            .iter()
            .filter(|s| s.folder == Some(id))
            .count();
        let hover = theme.accent.opacity(0.5);
        h_flex()
            .id(ElementId::NamedInteger("folder".into(), id))
            .min_w_0()
            .h(px(48.))
            .px_3()
            .gap_2p5()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .cursor_pointer()
            .hover(move |d| d.bg(hover))
            .child(
                Icon::new(AppIcon::Folder)
                    .small()
                    .text_color(theme.muted_foreground),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(SharedString::from(folder.name)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(count.to_string()),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.browse(Some(id), cx)))
            .context_menu(move |menu, _, _| folder_menu(menu, id, &library))
            .into_any_element()
    }

    /// A snippet's name over the start of its text. Search results say which folder they're in.
    fn snippet_row(
        &self,
        record: SnippetRecord,
        searching: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = record.id;
        let muted = theme.muted_foreground;
        let (line, labels) = chips::summary_line(&record.option_fields(), &record.body);
        let label_style = HighlightStyle {
            font_weight: Some(FontWeight::MEDIUM),
            ..Default::default()
        };
        let preview = StyledText::new(SharedString::from(line))
            .with_highlights(labels.into_iter().map(move |r| (r, label_style)));
        // Snippets with fields get a different icon, so they're easy to spot.
        let icon = if record.body.contains("{{") {
            AppIcon::Braces
        } else {
            AppIcon::FileText
        };
        let folder = record
            .folder
            .filter(|_| searching)
            .and_then(|f| self.store.read(cx).folder(f))
            .map(|f| SharedString::from(f.name.clone()));
        let languages = record.translations.len() + 1;
        let name = if record.name.trim().is_empty() {
            SharedString::from("Untitled")
        } else {
            SharedString::from(record.name)
        };
        let note = |icon: AppIcon, text: SharedString| {
            h_flex()
                .flex_none()
                .max_w(px(180.))
                .gap_1()
                .text_xs()
                .text_color(muted)
                .child(Icon::new(icon).xsmall().text_color(muted))
                .child(div().min_w_0().truncate().child(text))
        };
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
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child(name),
                    )
                    .child(div().truncate().text_xs().text_color(muted).child(preview)),
            )
            .children(folder.map(|f| note(AppIcon::Folder, f)))
            .when(languages > 1, |d| {
                d.child(note(
                    AppIcon::Globe,
                    SharedString::from(format!("{languages} languages")),
                ))
            })
            .on_click(cx.listener(move |this, _, window, cx| this.select(Some(id), window, cx)))
            .into_any_element()
    }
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
