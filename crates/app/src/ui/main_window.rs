//! The main window: our own title bar over the library (snippets and settings).

use gpui::{Context, Entity, Window, div, prelude::*};
use gpui_component::{ActiveTheme, v_flex};

use super::chrome;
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nav = self
            .library
            .update(cx, |library, cx| library.nav(cx).into_any_element());
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.foreground)
            .font_family(theme.font_family.clone())
            .text_size(theme.font_size)
            .child(chrome::title_bar(nav, window, cx))
            .child(div().flex_1().min_h_0().child(self.library.clone()))
    }
}
