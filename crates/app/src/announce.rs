//! Spoken announcements for VoiceOver.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAccessibilityAnnouncementKey, NSAccessibilityAnnouncementRequestedNotification, NSAccessibilityPostNotificationWithUserInfo,
    NSAccessibilityPriorityKey, NSAccessibilityPriorityLevel, NSApplication, NSWorkspace,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString};

pub fn voice_over_enabled() -> bool {
    NSWorkspace::sharedWorkspace().isVoiceOverEnabled()
}

/// Asks VoiceOver to read `text` out, without moving its cursor.
pub fn announce(text: &str) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let Some(window) = app.keyWindow().or_else(|| app.mainWindow()) else { return };
    let text = NSString::from_str(text);
    let priority = NSNumber::new_isize(NSAccessibilityPriorityLevel::High.0);
    unsafe {
        let info: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::from_retained_objects(
            &[NSAccessibilityAnnouncementKey, NSAccessibilityPriorityKey],
            &[Retained::into_super(Retained::into_super(text)), Retained::into_super(Retained::into_super(Retained::into_super(priority)))],
        );
        NSAccessibilityPostNotificationWithUserInfo(&window, NSAccessibilityAnnouncementRequestedNotification, Some(&info));
    }
}
