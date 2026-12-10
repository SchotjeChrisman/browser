//! Writes the session file: a second after the last change, and when the window goes away.

use std::time::Duration;

use browser_core::session;
use gpui::Context;

use super::BrowserWindow;

const SAVE_DELAY: Duration = Duration::from_secs(1);

impl BrowserWindow {
    pub(super) fn save_session_soon(&mut self, cx: &mut Context<Self>) {
        self.is_session_unsaved = true;
        self.session_save = cx.spawn(async move |browser, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            // A window that is gone by now has saved on its way out.
            browser.update(cx, |browser, _| browser.save_session()).ok();
        });
    }

    /// Saves if something changed since the last save. A save that fails is tried again with the
    /// next change and when the window goes away.
    // ponytail: writes and syncs the file on the UI thread, at most once a second. Move the
    // write to the background executor if a slow disk makes it felt.
    pub(super) fn save_session(&mut self) {
        if !self.is_session_unsaved {
            return;
        }
        match session::save(&self.session_file, &self.state) {
            Ok(()) => self.is_session_unsaved = false,
            Err(error) => eprintln!(
                "browser: the session could not be saved to {}: {error}",
                self.session_file.display()
            ),
        }
    }
}
