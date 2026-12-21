//! M4 probe: does GPUI meet our memory, latency and hidden-window requirements?
//!
//! A borderless, always-on-top popup created hidden at startup. Ctrl+Shift+F10 shows it; type
//! to filter, ↑/↓ to move, Enter inserts the item into the previous window, Escape or
//! clicking elsewhere hides it. Logs hotkey-to-render time.

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, SharedString, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, prelude::*, px, rgb,
    size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use snippets_core::Rendered;
use snippets_win::{Hotkey, Options, Shell, ShellEvent, Target};

const HOTKEY: Hotkey = Hotkey {
    ctrl: true,
    shift: true,
    alt: false,
    win: false,
    vk: 0x79, // VK_F10
};

const ITEMS: &[&str] = &[
    "Greeting: Hi there, thanks for reaching out!",
    "Signature: Best regards",
    "Address: Example Street 1, 1234 Town",
    "Meeting: Does Tuesday at 10:00 work for you?",
    "Follow-up: Just checking in on this.",
    "Thanks: Thank you so much for your help!",
    "Out of office: I'm away until Monday.",
    "Code review: LGTM, nice work.",
];

/// State shared between the Win32 shell (hotkey) and the GPUI view, all on the main thread.
#[derive(Default)]
struct Shared {
    hwnd: Cell<isize>,
    target: Cell<Option<Target>>,
    shown_at: Cell<Option<Instant>>,
    visible: Cell<bool>,
}

impl Shared {
    fn hide(&self, restore_focus: bool) {
        if !self.visible.replace(false) {
            return;
        }
        snippets_win::hide_popup(self.hwnd.get());
        if restore_focus
            && let Some(target) = self.target.get()
            && let Err(e) = target.activate(Duration::from_millis(300))
        {
            log::warn!("couldn't restore focus: {e}");
        }
    }
}

struct Spotlight {
    shared: Rc<Shared>,
    focus: FocusHandle,
    query: String,
    selected: usize,
}

impl Spotlight {
    fn matches(&self) -> Vec<&'static str> {
        let q = self.query.to_lowercase();
        ITEMS
            .iter()
            .copied()
            .filter(|item| item.to_lowercase().contains(&q))
            .collect()
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let count = self.matches().len();
        match ks.key.as_str() {
            "escape" => self.shared.hide(true),
            "enter" => {
                if let Some(item) = self.matches().get(self.selected).copied() {
                    self.insert(item);
                }
            }
            "up" => self.selected = self.selected.saturating_sub(1),
            "down" => self.selected = (self.selected + 1).min(count.saturating_sub(1)),
            "backspace" => {
                self.query.pop();
                self.selected = 0;
            }
            _ => {
                if !ks.modifiers.control
                    && let Some(ch) = &ks.key_char
                {
                    self.query.push_str(ch);
                    self.selected = 0;
                }
            }
        }
        cx.notify();
    }

    fn insert(&self, item: &'static str) {
        let target = self.shared.target.get();
        self.shared.hide(false);
        let Some(target) = target else { return };
        let text = item.split_once(": ").map_or(item, |(_, body)| body);
        let rendered = Rendered {
            text: text.to_owned(),
            cursor: None,
        };
        // Off the UI thread: insert blocks while it waits for focus and modifiers.
        thread::spawn(move || {
            if let Err(e) = snippets_win::insert(target, &rendered, &Options::default()) {
                log::warn!("insert failed: {e}");
            }
        });
    }

    fn on_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            self.query.clear();
            self.selected = 0;
            window.focus(&self.focus, cx);
            cx.notify();
        } else {
            // Clicked elsewhere: hide without stealing focus back.
            self.shared.hide(false);
        }
    }
}

impl Render for Spotlight {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(t) = self.shared.shown_at.take() {
            log::info!(
                "hotkey → render: {:.1} ms",
                t.elapsed().as_secs_f64() * 1000.0
            );
        }
        let matches = self.matches();
        let query: SharedString = if self.query.is_empty() {
            "Search snippets…".into()
        } else {
            self.query.clone().into()
        };
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .font_family("Segoe UI")
            .bg(rgb(0x1e1e2e))
            .border_1()
            .border_color(rgb(0x45475a))
            .rounded_xl()
            .overflow_hidden()
            .text_color(rgb(0xcdd6f4))
            .child(
                div()
                    .px_4()
                    .py_3()
                    .text_xl()
                    .border_b_1()
                    .border_color(rgb(0x313244))
                    .when(self.query.is_empty(), |d| d.text_color(rgb(0x6c7086)))
                    .child(query),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .p_2()
                    .gap_1()
                    .children(matches.iter().enumerate().map(|(i, item)| {
                        let (name, body) = item.split_once(": ").unwrap_or((item, ""));
                        div()
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .flex()
                            .justify_between()
                            .when(i == self.selected, |d| d.bg(rgb(0x313244)))
                            .child(div().text_color(rgb(0xcdd6f4)).child(name.to_owned()))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(0x7f849c))
                                    .child(body.to_owned()),
                            )
                    })),
            )
    }
}

fn hwnd_of(window: &Window) -> Option<isize> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

fn main() {
    log::set_logger(&StderrLogger).ok();
    log::set_max_level(log::LevelFilter::Info);

    let shared = Rc::new(Shared::default());
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(640.), px(400.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        };
        let view_shared = shared.clone();
        let opening = cx.open_window(options, move |window, cx| {
            if let Some(hwnd) = hwnd_of(window) {
                view_shared.hwnd.set(hwnd);
            }
            cx.new(|cx| {
                let view = Spotlight {
                    shared: view_shared,
                    focus: cx.focus_handle(),
                    query: String::new(),
                    selected: 0,
                };
                cx.observe_window_activation(window, Spotlight::on_activation)
                    .detach();
                view
            })
        });
        opening.detach_and_log_err(cx);

        let hotkey_shared = shared.clone();
        let shell = Shell::new(HOTKEY, "Snippets (GPUI probe)", move |event| match event {
            ShellEvent::Hotkey => {
                let s = &hotkey_shared;
                if s.visible.get() {
                    s.hide(true);
                    return;
                }
                s.target.set(Target::foreground());
                s.shown_at.set(Some(Instant::now()));
                s.visible.set(true);
                snippets_win::show_popup(s.hwnd.get(), s.target.get());
            }
            ShellEvent::Paused(_) => {}
            ShellEvent::Quit => snippets_win::quit(),
        });
        match shell {
            // Lives until the process exits; the tray icon is removed on Quit.
            Ok(shell) => std::mem::forget(shell),
            Err(e) => log::error!("couldn't create the shell: {e}"),
        }
    });
}

struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
            || m.target().starts_with("spike_gpui")
            || m.target().starts_with("snippets")
    }
    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        eprintln!(
            "{:<5} [{}] {}",
            record.level(),
            record.target(),
            record.args()
        );
    }
    fn flush(&self) {}
}
