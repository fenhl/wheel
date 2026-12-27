//! Utilities for graphical user interfaces

use {
    dark_light::Mode,
    iced::{
        Subscription,
        Theme,
        futures::{
            Stream,
            StreamExt as _,
            stream,
        },
    },
};
#[cfg(all(target_os = "linux", not(doc)))] use gio::prelude::*;

#[cfg(all(target_os = "linux", not(doc)))]
fn gnome_settings() -> Option<gio::Settings> {
    // Settings::new aborts the process if the schema is missing.
    let schema = gio::SettingsSchemaSource::default()?.lookup("org.gnome.desktop.interface", true)?;
    schema.has_key("color-scheme").then(|| gio::Settings::new_full(&schema, gio::SettingsBackend::NONE, None))
}

fn from_mode(mode: Mode) -> Option<Theme> {
    match mode {
        Mode::Dark => Some(Theme::Dark),
        Mode::Light => Some(Theme::Light),
        Mode::Unspecified => None,
    }
}

/// A function which can be used in [`iced::Application::theme`] or [`iced::Daemon::theme`] and returns the built-in light or dark theme based on system preferences.
///
/// Compared to iced's `linux-theme-detection` feature, this function adds compatibility with GNOME.
/// Use [`theme_changes`] to keep an application up to date while it is running.
pub fn theme() -> Option<Theme> {
    #[cfg(all(target_os = "linux", not(doc)))]
    if let Some(settings) = gnome_settings() {
        match settings.string("color-scheme").as_str() {
            "prefer-light" => return Some(Theme::Light),
            "prefer-dark" => return Some(Theme::Dark),
            _ => {}
        }
    }
    match dark_light::detect() {
        Ok(mode) => from_mode(mode),
        #[cfg_attr(not(debug_assertions), allow(unused))] Err(e) => {
            #[cfg(debug_assertions)] { eprintln!("error determining system theme: {e} ({e:?}), letting iced pick") }
            None
        }
    }
}

#[cfg(all(target_os = "linux", not(doc)))]
fn gnome_changes() -> impl Stream<Item = ()> {
    use iced::futures::channel::{mpsc, oneshot};

    // GSettings dispatches signals on the thread-default GLib context, which iced doesn't drive.
    let (tx, rx) = mpsc::unbounded();
    let (mut stop, stopped) = oneshot::channel::<()>();
    std::thread::spawn(move || gio::glib::MainContext::new().block_on(async move {
        let Some(settings) = gnome_settings() else { return };
        let notify = tx.clone();
        settings.connect_changed(Some("color-scheme"), move |_, _| { let _ = notify.unbounded_send(()); });
        // A read after connecting enables notifications. Refresh in case the setting changed during setup.
        let _ = settings.string("color-scheme");
        let _ = tx.unbounded_send(());
        stop.cancellation().await;
    }));
    // Dropping this stream wakes the GLib thread even if the theme never changes again.
    rx.take_until(stopped)
}

fn theme_updates(initial: Option<Theme>, changes: impl Stream<Item = Option<Theme>>) -> impl Stream<Item = Option<Theme>> {
    let mut previous = None;
    stream::iter([initial]).chain(changes).filter(move |theme| {
        let changed = previous.as_ref() != Some(theme);
        if changed { previous = Some(theme.clone()); }
        std::future::ready(changed)
    })
}

fn theme_stream() -> impl Stream<Item = Option<Theme>> {
    let changes = match dark_light::stream() {
        Ok(changes) => changes.left_stream(),
        #[cfg_attr(not(debug_assertions), allow(unused))] Err(e) => {
            #[cfg(debug_assertions)] { eprintln!("error watching system theme: {e} ({e:?})") }
            stream::empty().right_stream()
        }
    };
    // GNOME may override the portal, so resolve the effective preference on either signal.
    #[cfg(all(target_os = "linux", not(doc)))]
    let changes = stream::select(changes.map(|_| ()), gnome_changes()).map(|()| theme());
    #[cfg(not(all(target_os = "linux", not(doc))))]
    let changes = changes.map(from_mode);
    theme_updates(theme(), changes)
}

/// Emits the current [`theme`] once, then each change to the effective system theme.
/// `None` means that iced should choose the theme. If watching isn't supported, the
/// initial theme is still emitted.
///
/// ```
/// use iced::{Subscription, Theme};
///
/// enum Message {
///     ThemeChanged(Option<Theme>),
/// }
///
/// fn subscription() -> Subscription<Message> {
///     wheel::gui::theme_changes().map(Message::ThemeChanged)
/// }
/// ```
pub fn theme_changes() -> Subscription<Option<Theme>> {
    Subscription::run(theme_stream)
}

#[cfg(test)]
mod tests {
    use {
        iced::futures::executor::block_on,
        super::*,
    };

    #[test]
    fn emits_initial_theme_without_a_watcher() {
        let themes = block_on(theme_updates(Some(Theme::Light), stream::empty()).collect::<Vec<_>>());
        assert_eq!(themes, [Some(Theme::Light)]);
    }

    #[test]
    fn emits_initial_theme_and_only_actual_changes() {
        use Mode::*;

        let modes = stream::iter([Unspecified, Dark, Dark, Light, Unspecified, Dark]);
        let themes = block_on(theme_updates(None, modes.map(from_mode)).collect::<Vec<_>>());
        assert_eq!(themes, [None, Some(Theme::Dark), Some(Theme::Light), None, Some(Theme::Dark)]);
    }
}
