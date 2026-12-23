//! The main window: our own title bar over the library (snippets and settings).

use gpui::{Context, Entity, Window, div, prelude::*};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme, Sizable, v_flex};

use super::chrome;
use super::icons::AppIcon;
use super::library::{Library, Page};

pub struct MainWindow {
    library: Entity<Library>,
}

impl MainWindow {
    pub fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            library: cx.new(|cx| Library::new(page, window, cx)),
        }
    }

    pub fn set_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.library
            .update(cx, |library, cx| library.open_page(page, window, cx));
    }

    pub fn library(&self) -> &Entity<Library> {
        &self.library
    }
}

impl Render for MainWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Goes to the settings, and back.
        let settings = Button::new("settings")
            .icon(AppIcon::Settings)
            .ghost()
            .small()
            .tooltip("Settings")
            .on_click(cx.listener(|this, _, window, cx| {
                let page = match this.library.read(cx).page() {
                    Page::Settings => Page::Snippets,
                    Page::Snippets => Page::Settings,
                };
                this.set_page(page, window, cx);
            }));
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.foreground)
            .font_family(theme.font_family.clone())
            .text_size(theme.font_size)
            .child(chrome::title_bar("Snippets", cx).child(settings))
            .child(div().flex_1().min_h_0().child(self.library.clone()))
    }
}
