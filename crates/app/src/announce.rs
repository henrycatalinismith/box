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

/// How announcements reach VoiceOver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// The value of an assertive live region under the terminal, which
    /// AccessKit turns into a High priority announcement.
    Live,
    /// `announce`, posted on the window by Box itself.
    Direct,
}

impl Via {
    /// From `BOX_ANNOUNCE=live|direct`, live by default.
    pub fn from_env() -> Self {
        Self::parse(std::env::var("BOX_ANNOUNCE").ok().as_deref())
    }

    fn parse(value: Option<&str>) -> Self {
        match value {
            Some(v) if v.eq_ignore_ascii_case("direct") => Self::Direct,
            _ => Self::Live,
        }
    }
}

/// The live region's next value for `text`. AccessKit only announces
/// when the value changes, so a repeat gets a trailing space added or
/// removed.
pub fn next_live_value(previous: &str, text: &str) -> String {
    if previous == text { format!("{text} ") } else { text.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn via_defaults_to_live() {
        assert_eq!(Via::parse(None), Via::Live);
        assert_eq!(Via::parse(Some("live")), Via::Live);
        assert_eq!(Via::parse(Some("nonsense")), Via::Live);
        assert_eq!(Via::parse(Some("Direct")), Via::Direct);
    }

    #[test]
    fn new_text_is_used_as_is() {
        assert_eq!(next_live_value("", "hi"), "hi");
        assert_eq!(next_live_value("hi", "ls"), "ls");
    }

    #[test]
    fn repeats_still_change_the_value() {
        let first = next_live_value("", "hi");
        let second = next_live_value(&first, "hi");
        let third = next_live_value(&second, "hi");
        assert_ne!(first, second);
        assert_ne!(second, third);
        assert_eq!(third, "hi");
    }
}
