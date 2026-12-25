//! Dock tile badge: unread messages outside muted and archived chats, like WhatsApp. Kept up to date
//! while the window is closed (the app keeps running).

use std::sync::LazyLock;

use block2::RcBlock;
use gpui_kit::{App, Entity};
use objc2::MainThreadMarker;
use objc2::runtime::Bool;
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNNotificationSetting, UNNotificationSettings, UNUserNotificationCenter,
};
use wa_backend::ChatSummary;

use crate::state::Store;

/// Whether macOS keeps our notifications from showing, from its callback threads.
static STATUS: LazyLock<(flume::Sender<bool>, flume::Receiver<bool>)> = LazyLock::new(flume::unbounded);

pub fn track(store: &Entity<Store>, cx: &mut App) {
    request_badge_permission();
    let known = store.downgrade();
    cx.spawn(async move |cx| {
        while let Ok(off) = STATUS.1.recv_async().await {
            let changed = known.update(cx, |s, cx| {
                if s.notifications_off != off {
                    s.notifications_off = off;
                    cx.notify();
                }
            });
            if changed.is_err() {
                break;
            }
        }
    })
    .detach();
    // Test hook: act as if notifications were denied.
    if std::env::var_os("WA_DEBUG_NOTIFICATIONS_OFF").is_some() {
        let _ = STATUS.0.send(true);
    }
    let mut shown = None;
    cx.observe(store, move |store, cx| {
        let total = unread_total(&store.read(cx).chats);
        // Store notifies often (typing, statuses): only touch AppKit on a change.
        if shown != Some(total) {
            shown = Some(total);
            set_badge(total);
        }
    })
    .detach();
}

pub fn unread_total(chats: &[ChatSummary]) -> u32 {
    chats.iter().filter(|c| !c.muted && !c.archived).map(|c| c.unread_count).sum()
}

fn set_badge(count: u32) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let label = (count > 0).then(|| NSString::from_str(&count.to_string()));
    let tile = NSApplication::sharedApplication(mtm).dockTile();
    tile.setBadgeLabel(label.as_deref());
    log::info!("Dock badge now {:?}", tile.badgeLabel().map(|l| l.to_string()));
}

/// macOS only shows an app's Dock badge with notification permission that includes badges,
/// so ask at launch (with alerts and sounds, as the first banner would).
fn request_badge_permission() {
    // Outside an app bundle (`cargo run`) the notification center aborts the process.
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return;
    }
    let done = RcBlock::new(|granted: Bool, error: *mut NSError| {
        // SAFETY: when non-null, `error` is a valid NSError for the callback's duration.
        match unsafe { error.as_ref() } {
            Some(e) => log::warn!("notification permission request failed: {}", e.localizedDescription()),
            None => log::info!("notification permission (badge) granted: {}", granted.as_bool()),
        }
        check_permission();
    });
    let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound | UNAuthorizationOptions::Badge;
    UNUserNotificationCenter::currentNotificationCenter().requestAuthorizationWithOptions_completionHandler(options, &done);
}

/// Ask macOS whether it shows our notifications, now and whenever the user comes back (they
/// may have been to System Settings). The badge has a switch of its own there.
pub fn check_permission() {
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return;
    }
    let done = RcBlock::new(|settings: std::ptr::NonNull<UNNotificationSettings>| {
        // SAFETY: a valid settings object for the callback's duration.
        let settings = unsafe { settings.as_ref() };
        let status = settings.authorizationStatus();
        let badge = settings.badgeSetting();
        let _ = STATUS.0.send(status == UNAuthorizationStatus::Denied);
        let status = match status {
            UNAuthorizationStatus::Authorized => "authorized",
            UNAuthorizationStatus::Denied => "denied",
            UNAuthorizationStatus::NotDetermined => "not determined",
            UNAuthorizationStatus::Provisional => "provisional",
            _ => "other",
        };
        let badge = match badge {
            UNNotificationSetting::Enabled => "on",
            UNNotificationSetting::Disabled => "off",
            UNNotificationSetting::NotSupported => "not supported",
            _ => "other",
        };
        log::info!("notifications {status}, Dock badge setting {badge}");
    });
    UNUserNotificationCenter::currentNotificationCenter().getNotificationSettingsWithCompletionHandler(&done);
}
