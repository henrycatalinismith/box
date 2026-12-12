use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;
use objc2_foundation::NSString;

/// Show or hide the red dot on the dock icon, which Cmd-Tab shows too.
pub fn set_badge(on: bool) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let tile = NSApplication::sharedApplication(mtm).dockTile();
    let label = on.then(|| NSString::from_str(" "));
    tile.setBadgeLabel(label.as_deref());
}
