//! The Mac's Accessibility › Display settings: Reduce Motion stops our animations and
//! Increase Contrast darkens secondary text and separators. (Liquid Glass follows Reduce
//! Transparency by itself.)

use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};

use block2::RcBlock;
use gpui_kit::App;
use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};
use objc2_foundation::{NSNotification, NSOperationQueue};

static MORE_CONTRAST: AtomicBool = AtomicBool::new(false);

pub fn more_contrast() -> bool {
    MORE_CONTRAST.load(Ordering::Relaxed)
}

fn apply(cx: &mut App) {
    // Test hook: WA_DEBUG_A11Y="motion,contrast" acts as if those were on.
    let forced = std::env::var("WA_DEBUG_A11Y").unwrap_or_default();
    let workspace = NSWorkspace::sharedWorkspace();
    cx.set_reduce_motion(workspace.accessibilityDisplayShouldReduceMotion() || forced.contains("motion"));
    let contrast = workspace.accessibilityDisplayShouldIncreaseContrast() || forced.contains("contrast");
    MORE_CONTRAST.store(contrast, Ordering::Relaxed);
    cx.refresh_windows();
}

pub fn init(cx: &mut App) {
    apply(cx);
    let (tx, rx) = flume::unbounded::<()>();
    let changed = RcBlock::new(move |_: NonNull<NSNotification>| {
        let _ = tx.send(());
    });
    // SAFETY: a main-queue block observing a notification by name, kept for the app's life.
    let token = unsafe {
        NSWorkspace::sharedWorkspace().notificationCenter().addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &changed,
        )
    };
    std::mem::forget(token);
    cx.spawn(async move |cx| {
        while rx.recv_async().await.is_ok() {
            cx.update(apply);
        }
    })
    .detach();
}
