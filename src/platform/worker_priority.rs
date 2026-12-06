
pub(crate) fn background() {
    #[cfg(target_os = "android")]
    unsafe {
        unsafe extern "C" {
            fn nabi_android_background_worker();
        }
        nabi_android_background_worker();
    }
}
