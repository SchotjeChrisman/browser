//! A load that failed, and how long the notice for it stays in the card.

use url::Url;

/// WebKit answers a failed load by loading a page of its own with the reason, under the address
/// that failed. That keeps the address in the view, so reloading tries it again, but it also
/// means that a load starts and finishes right after each failure without being a new try.
pub struct LoadFailure {
    address: Url,
    /// Why, in the engine's words.
    pub reason: String,
    has_engine_page_finished: bool,
}

impl LoadFailure {
    pub fn new(address: Url, reason: String) -> Self {
        Self {
            address,
            reason,
            has_engine_page_finished: false,
        }
    }

    /// Whether the failure still stands now that the view has gone on to `address`: only the
    /// address that failed keeps it.
    pub fn is_of(&self, address: &Url) -> bool {
        self.address == *address
    }

    /// Whether the failure still stands now that a load has finished in the view. The first one
    /// after the failure is WebKit's own page. The next is a new try, which ends the failure: if
    /// it failed as well, the engine says so right after.
    pub fn outlasts_a_finished_load(&mut self) -> bool {
        let was_new_try = std::mem::replace(&mut self.has_engine_page_finished, true);
        !was_new_try
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure() -> LoadFailure {
        let address = Url::parse("https://example.org/page").unwrap();
        LoadFailure::new(address, "Connection refused".to_owned())
    }

    #[test]
    fn the_engines_own_page_leaves_the_failure_and_a_new_try_ends_it() {
        let mut failure = failure();

        assert!(failure.outlasts_a_finished_load());
        assert!(!failure.outlasts_a_finished_load());
    }

    #[test]
    fn only_the_address_that_failed_keeps_the_failure() {
        let failure = failure();
        let is_of = |address: &str| failure.is_of(&Url::parse(address).unwrap());

        assert!(is_of("https://example.org/page"));
        assert!(!is_of("https://example.org/other"));
        assert!(!is_of("https://example.com/page"));
    }
}
