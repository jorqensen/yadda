//! The way back, the path to what's shown, and the settings. They're in the window's title bar,
//! so they're in the same place on every page.

use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme, Disableable, Icon, IconName, Selectable, Sizable, h_flex};

use super::{CloseSnippet, Library, Page};
use crate::ui::icons::AppIcon;

impl Library {
    pub fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // The folder to link to, and the name of what's shown; without one it's the top level.
        let (folder, current) = if self.page == Page::Settings {
            (None, Some("Settings".to_owned()))
        } else if let Some(record) = self.selected_record(cx) {
            // Where it's saved; the editor's toolbar moves it.
            let folder = record
                .folder
                .and_then(|f| self.store.read(cx).folder(f).cloned());
            let name = self.name.read(cx).value().trim().to_owned();
            let name = if name.is_empty() {
                "Untitled".to_owned()
            } else {
                name
            };
            (folder, Some(name))
        } else if !self.filter.read(cx).value().trim().is_empty() {
            (None, Some("Results".to_owned()))
        } else {
            (None, self.browsed_folder(cx).map(|f| f.name))
        };
        let theme = cx.theme();
        let (muted, foreground) = (theme.muted_foreground, theme.foreground);
        let (hover, radius) = (theme.muted, theme.radius);
        let separator = || {
            Icon::new(IconName::ChevronRight)
                .xsmall()
                .text_color(muted.opacity(0.7))
        };
        let link = |id: &'static str, name: String, folder: Option<u64>| {
            div()
                .id(id)
                .occlude()
                .flex_none()
                .max_w(px(180.))
                .px_2()
                .py_1()
                .rounded(radius)
                .truncate()
                .cursor_pointer()
                .hover(|d| d.bg(hover).text_color(foreground))
                .child(SharedString::from(name))
                .on_click(cx.listener(move |this, _, window, cx| this.leave_to(folder, window, cx)))
        };
        let at_top = current.is_none();
        h_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .text_sm()
            .text_color(muted)
            .child(
                div().occlude().flex_none().mr_1().child(
                    Button::new("nav-back")
                        .ghost()
                        .icon(IconName::ArrowLeft)
                        .disabled(at_top)
                        .tooltip("Back (Esc)")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_snippet(&CloseSnippet, window, cx)
                        })),
                ),
            )
            .map(|d| match current {
                None => d.child(
                    div()
                        .px_2()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(foreground)
                        .child("Snippets"),
                ),
                Some(current) => d
                    .child(link("nav-top", "Snippets".to_owned(), None))
                    .when_some(folder, |d, f| {
                        d.child(separator())
                            .child(link("nav-folder", f.name, Some(f.id)))
                    })
                    .child(separator())
                    .child(
                        div()
                            .min_w_0()
                            .max_w(px(260.))
                            .px_2()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(foreground)
                            .child(SharedString::from(current)),
                    ),
            })
            .child(div().flex_1())
            .child(
                div().occlude().flex_none().child(
                    Button::new("nav-settings")
                        .ghost()
                        .icon(AppIcon::Settings)
                        .selected(self.page == Page::Settings)
                        .tooltip("Settings")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_page(Page::Settings, window, cx)
                        })),
                ),
            )
    }
}
