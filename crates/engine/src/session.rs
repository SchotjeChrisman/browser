//! The WebKit objects every view shares: the display, and the network session that keeps
//! cookies and cache in the folders the shell chose.

use std::path::Path;

use wpe_platform::{DisplayExt, SettingsSource};
use wpe_webkit::{CookiePersistentStorage, NetworkSession, TLSErrorsPolicy, WebContext};

use crate::EngineConfig;
use crate::ffi::headless_display;

const DARK_MODE_SETTING: &str = "/wpe-platform/dark-mode";
const COOKIE_FILE: &str = "cookies.sqlite";

pub(crate) struct Session {
    pub(crate) display: wpe_platform::Display,
    pub(crate) network_session: NetworkSession,
    pub(crate) web_context: WebContext,
}

impl Session {
    pub(crate) fn new(config: &EngineConfig) -> Self {
        let network_session = NetworkSession::new(
            Some(utf8(&config.data_directory)),
            Some(utf8(&config.cache_directory)),
        );
        // A page behind a certificate that does not check out is never shown.
        network_session.set_tls_errors_policy(TLSErrorsPolicy::Fail);
        // Without a file WebKit keeps cookies in memory and forgets them when it stops.
        network_session
            .cookie_manager()
            .expect("a network session has a cookie manager")
            .set_persistent_storage(
                utf8(&config.data_directory.join(COOKIE_FILE)),
                CookiePersistentStorage::Sqlite,
            );
        // Off by default; with it on, WebKit fetches page icons and keeps them in the cache folder.
        network_session
            .website_data_manager()
            .expect("a network session has a data manager")
            .set_favicons_enabled(true);

        Self {
            display: headless_display(),
            network_session,
            web_context: WebContext::new(),
        }
    }

    pub(crate) fn set_dark_mode(&self, is_dark: bool) {
        self.display
            .settings()
            .expect("a display has settings")
            .set_boolean(DARK_MODE_SETTING, is_dark, SettingsSource::Application)
            .expect("WPE registers the dark mode setting as a boolean");
    }
}

fn utf8(path: &Path) -> &str {
    path.to_str()
        .unwrap_or_else(|| panic!("WebKit needs a UTF-8 path, got {path:?}"))
}
