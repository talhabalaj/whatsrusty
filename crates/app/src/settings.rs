//! What the user chose (`settings.json` in the app data folder), and the rows of the
//! Settings window, which `panel` draws with AppKit's own controls.

use std::path::PathBuf;
use std::sync::Mutex;

use gpui_kit::{App, Entity, KeyBinding, actions};
use serde_json::{Value, json};

use crate::panel::{Control, Page, Panel, Row};
use crate::state::Store;

actions!(whatsrusty_settings, [ShowSettings]);

/// When the phone gets WhatsApp's notifications. It doesn't while we're online.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Phone {
    /// Online while the app is being used (see `power`).
    #[default]
    WhenNotUsing,
    /// Never online.
    Always,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Accent {
    #[default]
    Blue,
    Green,
    Purple,
    Pink,
    Orange,
    Graphite,
}

impl Phone {
    const ALL: [(Self, &str, &str); 2] =
        [(Self::WhenNotUsing, "unused", "When I'm not using WhatsRusty"), (Self::Always, "always", "Always")];
}

impl Accent {
    pub const ALL: [(Self, &str); 6] = [
        (Self::Blue, "Blue"),
        (Self::Green, "Green"),
        (Self::Purple, "Purple"),
        (Self::Pink, "Pink"),
        (Self::Orange, "Orange"),
        (Self::Graphite, "Graphite"),
    ];

    /// On light and on dark. White text goes on both.
    pub fn colors(self) -> (u32, u32) {
        match self {
            Self::Blue => (0x0a7cff, 0x0a84ff),
            Self::Green => (0x1f8a4c, 0x2a9d5c),
            Self::Purple => (0x8e4ec6, 0x9d5bd8),
            Self::Pink => (0xd6336c, 0xe0457b),
            Self::Orange => (0xc2570c, 0xd0661a),
            Self::Graphite => (0x6b6b70, 0x7c7c82),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Settings {
    pub phone: Phone,
    pub accent: Accent,
}

static CURRENT: Mutex<Option<Settings>> = Mutex::new(None);

pub fn get() -> Settings {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| {
        std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).map(|v| read(&v)).unwrap_or_default()
    })
}

fn set(settings: Settings) {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(settings);
    let path = path();
    let saved = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&path, write(settings).to_string()));
    if let Err(e) = saved {
        log::warn!("saving {}: {e}", path.display());
    }
}

fn path() -> PathBuf {
    // Mock runs keep theirs apart from the real app's.
    let dir = match std::env::var_os("WA_MOCK") {
        Some(_) => std::env::temp_dir().join("WhatsRustyMock"),
        None => crate::identity::data_dir(),
    };
    dir.join("settings.json")
}

/// Anything missing or unknown keeps its default.
fn read(value: &Value) -> Settings {
    let word = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default();
    Settings {
        phone: Phone::ALL.iter().find(|p| p.1 == word("phone_notifications")).map(|p| p.0).unwrap_or_default(),
        accent: Accent::ALL.iter().find(|a| a.1 == word("accent")).map(|a| a.0).unwrap_or_default(),
    }
}

fn write(settings: Settings) -> Value {
    json!({
        "phone_notifications": Phone::ALL.iter().find(|p| p.0 == settings.phone).map(|p| p.1),
        "accent": Accent::ALL.iter().find(|a| a.0 == settings.accent).map(|a| a.1),
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Phone,
    MacNotifications,
    Accent,
    Login,
    Updates,
}

fn rows(store: &Store) -> Vec<Row> {
    let settings = get();
    let mut rows = vec![Row {
        item: Item::Accent,
        page: Page::General,
        name: "Accent color",
        control: Control::Values {
            names: Accent::ALL.iter().map(|a| a.1).collect(),
            at: Accent::ALL.iter().position(|a| a.0 == settings.accent),
            colors: Accent::ALL.iter().map(|a| a.0.colors().0).collect(),
        },
        about: "For your messages, the selected chat and unread dots.",
    }];
    if crate::login_item::is_available() {
        rows.push(Row {
            item: Item::Login,
            page: Page::General,
            name: "At login",
            control: Control::Check("Open WhatsRusty", crate::login_item::is_enabled()),
            about: "",
        });
    }
    if crate::updater::is_available() {
        rows.push(Row {
            item: Item::Updates,
            page: Page::General,
            name: "Updates",
            control: Control::Button { name: "Check Now…", says: "" },
            about: "",
        });
    }
    rows.push(Row {
        item: Item::Phone,
        page: Page::Notifications,
        name: "Notify my phone",
        control: Control::Values {
            names: Phone::ALL.iter().map(|p| p.2).collect(),
            at: Phone::ALL.iter().position(|p| p.0 == settings.phone),
            colors: Vec::new(),
        },
        about: match settings.phone {
            Phone::WhenNotUsing => {
                "WhatsApp keeps your phone quiet while you're online here. You go offline 30 seconds after \
                 you last typed, clicked or moved the mouse in WhatsRusty, or as soon as you switch to another app."
            }
            Phone::Always => {
                "WhatsRusty never shows you as online, so your phone always gets notifications. You may \
                 not see when others are typing."
            }
        },
    });
    rows.push(Row {
        item: Item::MacNotifications,
        page: Page::Notifications,
        name: "On this Mac",
        control: Control::Button { name: "Open System Settings…", says: if store.notifications_off { "Off" } else { "On" } },
        about: if store.notifications_off { "macOS doesn't let WhatsRusty show notifications. Turn them on in System Settings." } else { "" },
    });
    rows
}

/// macOS's own page for this app's notifications.
pub fn open_system_notifications(cx: &App) {
    cx.open_url(&format!("x-apple.systempreferences:com.apple.Notifications-Settings.extension?id={}", crate::identity::bundle_id()));
}

pub fn init(store: &Entity<Store>, cx: &mut App) {
    for context in [None, Some("Input")] {
        cx.bind_keys([KeyBinding::new("cmd-,", ShowSettings, context)]);
    }
    let (picked_tx, picked) = flume::unbounded::<(Item, usize)>();
    let Some(panel) = Panel::new(picked_tx) else { return };
    let panel = std::rc::Rc::new(panel);

    let (open, open_store) = (panel.clone(), store.clone());
    cx.on_action(move |_: &ShowSettings, cx| {
        open.show(rows(open_store.read(cx)));
        open.open();
    });
    // The Mac's permission can change while the window is open.
    let shown = panel.clone();
    cx.observe(store, move |store, cx| {
        if shown.is_open() {
            shown.show(rows(store.read(cx)));
        }
    })
    .detach();

    let store = store.clone();
    // Test hook: WA_DEBUG_SETTINGS="general.png,notifications.png" saves both pages, unseen.
    if let Ok(files) = std::env::var("WA_DEBUG_SETTINGS") {
        panel.show(rows(store.read(cx)));
        for (page, file) in [Page::General, Page::Notifications].into_iter().zip(files.split(',')) {
            panel.save_image(page, file);
        }
    }
    cx.spawn(async move |cx| {
        while let Ok((item, at)) = picked.recv_async().await {
            cx.update(|cx| {
                let mut settings = get();
                match item {
                    Item::Phone => settings.phone = Phone::ALL[at.min(1)].0,
                    Item::Accent => settings.accent = Accent::ALL[at.min(Accent::ALL.len() - 1)].0,
                    Item::MacNotifications => open_system_notifications(cx),
                    Item::Login => crate::login_item::toggle(),
                    Item::Updates => crate::updater::check_for_updates(),
                }
                if settings != get() {
                    set(settings);
                    store.update(cx, |s, _| s.sync_presence());
                    cx.refresh_windows();
                }
                panel.show(rows(store.read(cx)));
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_restart() {
        for (phone, ..) in Phone::ALL {
            for (accent, _) in Accent::ALL {
                let settings = Settings { phone, accent };
                assert_eq!(read(&write(settings)), settings);
            }
        }
    }

    #[test]
    fn unknown_settings_keep_their_defaults() {
        assert_eq!(read(&json!({ "accent": "Plaid", "phone_notifications": 3 })), Settings::default());
    }
}
