//! A page's icon and the address it arrived under, which decides how long it stays.

use std::sync::Arc;

use gpui::RenderImage;
use url::Url;

pub struct PageIcon {
    pub image: Arc<RenderImage>,
    /// The address the tab had when the page sent the icon.
    pub address: Url,
}

impl PageIcon {
    /// Whether the icon still stands for a tab that has gone on to `address`. A page without an
    /// icon sends none, so the icon of the page before has to go when the tab leaves its site.
    // ponytail: a page of the same site that has no icon of its own keeps the site's last one.
    // Drop the icon on every load once the engine says that a page has none.
    pub fn stands_for(&self, address: &Url) -> bool {
        let site = |url: &Url| {
            (
                url.scheme().to_owned(),
                url.host_str().map(str::to_owned),
                url.port(),
            )
        };
        if site(&self.address) != site(address) {
            return false;
        }
        // Addresses without a host, such as files, share no site: each path is its own.
        address.has_host() || self.address.path() == address.path()
    }
}

#[cfg(test)]
mod tests {
    use image::{Frame, RgbaImage};

    use super::*;

    fn icon_of(address: &str) -> PageIcon {
        let one_pixel = RgbaImage::from_raw(1, 1, vec![0, 0, 0, 255]).unwrap();
        PageIcon {
            image: Arc::new(RenderImage::new([Frame::new(one_pixel)])),
            address: Url::parse(address).unwrap(),
        }
    }

    fn stands_for(icon_address: &str, address: &str) -> bool {
        icon_of(icon_address).stands_for(&Url::parse(address).unwrap())
    }

    #[test]
    fn an_icon_stays_while_the_tab_stays_on_the_site() {
        assert!(stands_for(
            "https://example.org/",
            "https://example.org/docs?page=2#top"
        ));
    }

    #[test]
    fn an_icon_goes_when_host_scheme_or_port_changes() {
        assert!(!stands_for("https://example.org/", "https://example.com/"));
        assert!(!stands_for("https://example.org/", "http://example.org/"));
        assert!(!stands_for(
            "http://localhost:8080/",
            "http://localhost:9090/"
        ));
    }

    #[test]
    fn a_file_keeps_its_icon_only_for_itself() {
        assert!(stands_for(
            "file:///pages/one.html",
            "file:///pages/one.html#tall"
        ));
        assert!(!stands_for(
            "file:///pages/one.html",
            "file:///pages/two.html"
        ));
        assert!(!stands_for("file:///pages/one.html", "about:blank"));
    }
}
