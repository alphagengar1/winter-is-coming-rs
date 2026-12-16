//! The Objective-C face of the app: application, menu and Preferences window delegate, and the target
//! of every menu item and Preferences control. Each method hands over to [`App`](super::App).

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{NSApplication, NSApplicationDelegate, NSButton, NSMenu, NSMenuDelegate, NSMenuItem, NSWindowDelegate};
use objc2_foundation::NSNotification;

use super::app::{App, MenuAction};
use super::{with_app, Launch};

pub struct Ivars {
    launch: RefCell<Option<Launch>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and `Delegate` does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterAppDelegate"]
    #[ivars = Ivars]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _n: &NSNotification) {
            let launch = self.ivars().launch.borrow_mut().take().unwrap_or_default();
            let me = self.retain();
            let app = App::launch(self.mtm(), me, launch);
            super::install(app);
            with_app(|a| a.after_launch());
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _n: &NSNotification) {
            super::uninstall();
        }
    }

    unsafe impl NSMenuDelegate for Delegate {
        /// The menu is rebuilt each time it opens, so it always shows the current settings
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            with_app(|a| a.fill_menu(menu));
        }
    }

    unsafe impl NSWindowDelegate for Delegate {
        /// Preferences came back: show the current state
        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _n: &NSNotification) {
            with_app(|a| a.refresh_preferences());
        }

        /// Hand focus back to whatever the user was working in
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _n: &NSNotification) {
            NSApplication::sharedApplication(self.mtm()).deactivate();
        }
    }

    impl Delegate {
        /// Every menu item: its tag says what it does
        #[unsafe(method(menuAction:))]
        fn menu_action(&self, sender: &NSMenuItem) {
            let action = MenuAction::decode(sender.tag());
            with_app(|a| a.menu_action(action));
            if matches!(action, MenuAction::Preferences) {
                // Activating and showing the window calls back into the delegate: do it unborrowed
                let w = with_app(|a| a.preferences_window());
                if let Some(Some(w)) = w {
                    #[allow(deprecated)]
                    NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
                    w.makeKeyAndOrderFront(None);
                }
            }
        }

        /// A button on a Claude Code card: its tag holds the card and the action
        #[unsafe(method(claudeCard:))]
        fn claude_card(&self, sender: &NSButton) {
            let tag = sender.tag();
            with_app(|a| a.claude_card(tag));
        }

        /// Return in a Claude card's reply box: its tag is the card id
        #[unsafe(method(claudeReply:))]
        fn claude_reply(&self, sender: &objc2_app_kit::NSTextField) {
            let tag = sender.tag();
            let text = sender.stringValue().to_string();
            with_app(|a| a.claude_reply(tag, &text));
        }

        /// Every Preferences control: its tag is its index in the control table
        #[unsafe(method(prefChanged:))]
        fn pref_changed(&self, sender: &AnyObject) {
            let tag: isize = unsafe { msg_send![sender, tag] };
            let result = with_app(|a| a.pref_changed(tag, sender));
            if let Some(Some(alert)) = result {
                // Shown outside the app borrow: a modal alert runs the event loop
                alert.runModal();
                with_app(|a| a.refresh_preferences());
            }
        }
    }
);

impl Delegate {
    pub fn new(mtm: MainThreadMarker, launch: Launch) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars { launch: RefCell::new(Some(launch)) });
        unsafe { msg_send![super(this), init] }
    }
}
