//! The two WPE calls the binding crates leave out.

use glib::translate::{ToGlibPtr, from_glib_full};

// The crates are generated without the headless platform's header. The symbol is in
// libWPEWebKit-2.0.so, which wpe-webkit-sys already links.
unsafe extern "C" {
    fn wpe_display_headless_new() -> *mut wpe_platform::ffi::WPEDisplay;
}

/// A display that draws into memory and needs no compositor.
pub(crate) fn headless_display() -> wpe_platform::Display {
    // SAFETY: the function takes no arguments and returns a new reference the caller owns.
    unsafe { from_glib_full(wpe_display_headless_new()) }
}

/// The hardware key that produces `keysym` in the keymap, if the keymap has one.
pub(crate) fn keycode_for_keysym(keymap: &wpe_platform::Keymap, keysym: u32) -> Option<u32> {
    let mut entries = std::ptr::null_mut();
    let mut entry_count = 0;
    // SAFETY: the keymap pointer lives for the call and both out pointers are valid. On
    // success `entries` is an array of `entry_count` entries that the caller frees with g_free.
    unsafe {
        let has_entries = wpe_platform::ffi::wpe_keymap_get_entries_for_keyval(
            keymap.to_glib_none().0,
            keysym,
            &mut entries,
            &mut entry_count,
        );
        if has_entries == glib::ffi::GFALSE || entry_count == 0 {
            return None;
        }
        let keycode = (*entries).keycode;
        glib::ffi::g_free(entries.cast());
        Some(keycode)
    }
}
