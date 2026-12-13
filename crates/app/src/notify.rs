//! macOS notifications for agent tabs that finish or need the user while
//! Box is in the background. Clicking one jumps to its tab.

use std::sync::Mutex;

use block2::RcBlock;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AllocAnyThread, define_class, msg_send};
use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNNotificationSettings, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

/// Where clicked notifications are sent: (session, tab id).
static CLICKS: Mutex<Option<UnboundedSender<(String, u64)>>> = Mutex::new(None);

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "BoxNotificationDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            // Box is in front, so the sidebar already shows it.
            handler.call((UNNotificationPresentationOptions::empty(),));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            handler: &block2::DynBlock<dyn Fn()>,
        ) {
            let id = response.notification().request().identifier().to_string();
            if let Some(target) = parse_id(&id)
                && let Some(tx) = CLICKS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
            {
                let _ = tx.unbounded_send(target);
            }
            handler.call(());
        }
    }
);

/// Notifications need a bundle identifier; without one (e.g. `cargo run`)
/// the notification center throws.
fn available() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

fn center() -> Option<Retained<UNUserNotificationCenter>> {
    available().then(UNUserNotificationCenter::currentNotificationCenter)
}

/// Start listening for clicks. Returns the clicked tabs.
pub fn init() -> UnboundedReceiver<(String, u64)> {
    let (tx, rx) = unbounded();
    *CLICKS.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    if let Some(center) = center() {
        let delegate: Retained<Delegate> = unsafe { msg_send![super(Delegate::alloc().set_ivars(())), init] };
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The center only holds it weakly.
        std::mem::forget(delegate);
    }
    rx
}

fn id(session: &str, tab_id: u64) -> String {
    format!("{tab_id}/{session}")
}

fn parse_id(id: &str) -> Option<(String, u64)> {
    let (tab, session) = id.split_once('/')?;
    Some((session.to_string(), tab.parse().ok()?))
}

/// Ask macOS for permission to show notifications. It only prompts the
/// first time; after that the user changes it in System Settings.
pub fn request_permission() {
    let Some(center) = center() else {
        zellij::debug::event("notify", None, "no bundle identifier");
        return;
    };
    let block = RcBlock::new(|granted: Bool, error: *mut NSError| {
        let error = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
        zellij::debug::event("notify", None, format!("permission granted={} error={error:?}", granted.as_bool()));
    });
    center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &block);
    let block = RcBlock::new(|settings: std::ptr::NonNull<UNNotificationSettings>| {
        let s = unsafe { settings.as_ref() };
        zellij::debug::event(
            "notify",
            None,
            format!("settings status={:?} alert={:?} style={:?}", s.authorizationStatus(), s.alertSetting(), s.alertStyle()),
        );
    });
    center.getNotificationSettingsWithCompletionHandler(&block);
}

/// Show a banner for a tab, replacing any earlier one for it. Banners
/// are dropped if permission hasn't been given.
pub fn post(session: &str, tab_id: u64, title: &str, body: &str) {
    let Some(center) = center() else { return };
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    let id = id(session, tab_id);
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&id), &content, None);
    let block = RcBlock::new(move |error: *mut NSError| {
        let error = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
        zellij::debug::event("notify", None, format!("posted {id} error={error:?}"));
    });
    center.addNotificationRequest_withCompletionHandler(&request, Some(&block));
}

/// Take down a tab's banner once it's been seen.
pub fn remove(session: &str, tab_id: u64) {
    let Some(center) = center() else { return };
    let ids = NSArray::from_retained_slice(&[NSString::from_str(&id(session, tab_id))]);
    center.removeDeliveredNotificationsWithIdentifiers(&ids);
}

/// Whether a tab that's now Done or Blocked should get a banner.
pub fn should_notify<T: PartialEq>(previous: Option<T>, now: T, seen: bool, box_active: bool, enabled: bool) -> bool {
    enabled && !box_active && !seen && previous != Some(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        assert_eq!(parse_id(&id("a/b", 7)), Some(("a/b".into(), 7)));
        assert_eq!(parse_id("x"), None);
    }

    #[test]
    fn notifies_only_on_change_in_the_background() {
        assert!(should_notify(None, 1, false, false, true));
        assert!(should_notify(Some(2), 1, false, false, true));
        assert!(!should_notify(Some(1), 1, false, false, true));
        assert!(!should_notify(None, 1, true, false, true));
        assert!(!should_notify(None, 1, false, true, true));
        assert!(!should_notify(None, 1, false, false, false));
    }
}
