//! Offline to WhatsApp while the app isn't used: no key, click, scroll or mouse movement in
//! it for [`IDLE_AFTER`], or the Mac asleep, its screens off or locked. A linked device
//! that's online keeps the phone's notifications quiet, so being the front window isn't
//! enough: that can last for hours with the user elsewhere.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use gpui_kit::{App, Entity};
use objc2_app_kit::{
    NSEvent, NSEventMask, NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceScreensDidSleepNotification,
    NSWorkspaceScreensDidWakeNotification, NSWorkspaceSessionDidBecomeActiveNotification,
    NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSOperationQueue, NSString};
use wa_backend::Command;

use crate::state::Store;

/// How long going to sleep waits for WhatsApp to hear we're offline.
const SLEEP_WAIT: Duration = Duration::from_secs(2);
/// No input to the app for this long counts as not using it (`WA_IDLE_SECS` overrides it,
/// for testing).
const IDLE_AFTER: Duration = Duration::from_secs(30);
thread_local! {
    /// Set by [`track`], which runs on the main thread like everything here.
    static AWAY: RefCell<Option<Away>> = const { RefCell::new(None) };
}

/// How often the time since the last input is checked.
const IDLE_POLL: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq)]
enum Reason {
    Asleep,
    ScreensOff,
    Locked,
    SwitchedOut,
    Idle,
}

impl Reason {
    fn label(self) -> &'static str {
        match self {
            Reason::Asleep => "asleep",
            Reason::ScreensOff => "screens off",
            Reason::Locked => "locked",
            Reason::SwitchedOut => "switched out",
            Reason::Idle => "idle",
        }
    }
}

/// Why we're away, one bit per [`Reason`] (main thread only).
#[derive(Clone)]
struct Away {
    reasons: Rc<Cell<u8>>,
    last_input: Rc<Cell<Instant>>,
    commands: flume::Sender<Command>,
    /// Whether the app isn't used, and whether that's because nobody is at the Mac.
    store: flume::Sender<(bool, bool)>,
}

impl Away {
    fn has(&self, reason: Reason) -> bool {
        self.reasons.get() & (1 << reason as u8) != 0
    }

    fn set(&self, reason: Reason, on: bool) {
        let bit = 1 << reason as u8;
        let was_away = self.reasons.get() != 0;
        self.reasons.set(if on { self.reasons.get() | bit } else { self.reasons.get() & !bit });
        let away = self.reasons.get() != 0;
        log::info!("power: {} {}, away={away}", if on { "now" } else { "no longer" }, reason.label());
        if away && !was_away {
            // Straight to the backend: the Mac may be asleep before the UI's next turn.
            let (done, heard) = flume::bounded(1);
            let _ = self.commands.send(Command::SetActive { active: false, done: Some(done) });
            if reason == Reason::Asleep && heard.recv_timeout(SLEEP_WAIT).is_err() {
                log::warn!("power: going to sleep before WhatsApp heard we're offline");
            }
        }
        let mac_away = self.reasons.get() & !(1 << Reason::Idle as u8) != 0;
        let _ = self.store.send((away, mac_away));
    }

    fn used(&self) {
        self.last_input.set(Instant::now());
        if self.has(Reason::Idle) {
            self.set(Reason::Idle, false);
        }
    }
}

/// The user did something in the app, or came to it.
pub fn used() {
    AWAY.with_borrow(|away| {
        if let Some(away) = away {
            away.used();
        }
    });
}

pub fn track(store: &Entity<Store>, cx: &mut App) {
    let (tx, rx) = flume::unbounded::<(bool, bool)>();
    let last_input = Rc::new(Cell::new(Instant::now()));
    let away = Away { reasons: Rc::default(), last_input, commands: store.read(cx).commands(), store: tx };
    AWAY.set(Some(away.clone()));

    let observe = |center: &NSNotificationCenter, name: &NSString, reason: Reason, on: bool| {
        let away = away.clone();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| away.set(reason, on));
        let queue = NSOperationQueue::mainQueue();
        // SAFETY: a main-queue block observing a notification by name, kept for the app's life.
        let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, Some(&queue), &block) };
        std::mem::forget(token);
    };
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: AppKit's notification name constants.
    unsafe {
        observe(&workspace, NSWorkspaceWillSleepNotification, Reason::Asleep, true);
        observe(&workspace, NSWorkspaceDidWakeNotification, Reason::Asleep, false);
        observe(&workspace, NSWorkspaceScreensDidSleepNotification, Reason::ScreensOff, true);
        observe(&workspace, NSWorkspaceScreensDidWakeNotification, Reason::ScreensOff, false);
        observe(&workspace, NSWorkspaceSessionDidResignActiveNotification, Reason::SwitchedOut, true);
        observe(&workspace, NSWorkspaceSessionDidBecomeActiveNotification, Reason::SwitchedOut, false);
    }
    let distributed = NSDistributedNotificationCenter::defaultCenter();
    observe(&distributed, &NSString::from_str("com.apple.screenIsLocked"), Reason::Locked, true);
    observe(&distributed, &NSString::from_str("com.apple.screenIsUnlocked"), Reason::Locked, false);

    watch_input(away.clone());

    let idle_after = std::env::var("WA_IDLE_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .map_or(IDLE_AFTER, Duration::from_secs);
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(IDLE_POLL).await;
            // Coming back is noticed at once, by `used`.
            if away.last_input.get().elapsed() >= idle_after && !away.has(Reason::Idle) {
                away.set(Reason::Idle, true);
            }
        }
    })
    .detach();

    let store = store.downgrade();
    cx.spawn(async move |cx| {
        while let Ok((away, mac_away)) = rx.recv_async().await {
            if store.update(cx, |s, cx| s.set_away(away, mac_away, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

/// Notes every key, click, scroll and mouse movement that macOS gives to this app.
fn watch_input(away: Away) {
    let mask = NSEventMask::KeyDown
        | NSEventMask::FlagsChanged
        | NSEventMask::LeftMouseDown
        | NSEventMask::RightMouseDown
        | NSEventMask::OtherMouseDown
        | NSEventMask::LeftMouseDragged
        | NSEventMask::MouseMoved
        | NSEventMask::ScrollWheel;
    let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        away.used();
        event.as_ptr()
    });
    // SAFETY: the block gives back the event it was given; the monitor stays for the app's life.
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &block) };
    std::mem::forget(monitor);
}
