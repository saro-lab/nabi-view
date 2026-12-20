use super::*;

impl Viewer {
    pub(super) fn open_mobile_home(&mut self, ctx: &egui::Context) {
        if !self.source_list_pending() {
            self.remember_page();
        }
        #[cfg(target_os = "ios")]
        self.cancel_ios_recovery();
        #[cfg(not(target_os = "ios"))]
        self.cancel_library_preview();
        #[cfg(all(test, not(target_os = "ios")))]
        self.discard_mobile_seed();
        #[cfg(target_os = "android")]
        crate::platform::mobile::cancel_android_open();
        self.menu_open = false;
        self.settings_open = false;
        self.close_shortcut_editing();
        self.inspector.close();
        self.fullscreen = false;
        self.zoom_input = None;
        self.slideshow = false;
        self.mobile_swipe = None;
        self.touch_gesture.cancel();
        self.release_held_input();
        self.cancel_prefetch();
        egui::Popup::close_all(ctx);
        ctx.memory_mut(|memory| {
            if let Some(focused) = memory.focused() {
                memory.surrender_focus(focused);
            }
        });
        self.library.open = true;
        self.reload_library();
        ctx.request_repaint();
    }
}
