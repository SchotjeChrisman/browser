//! The pages visited lately, for the command bar: newest first, one entry per URL.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::address;

/// How many pages the history keeps. Past it, the page visited longest ago is forgotten.
pub const MAX_VISITS: usize = 1000;

/// The kinds of URL the history keeps: pages worth going back to. Internal pages such as
/// `about:blank`, and `data:` or `blob:` URLs a page moves itself to, are left out.
pub const RECORDED_SCHEMES: [&str; 3] = ["http", "https", "file"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Visit {
    pub url: Url,
    /// Empty until the page reports one.
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct History {
    visits: Vec<Visit>,
}

impl History {
    /// The visited pages, the latest first.
    pub fn visits(&self) -> &[Visit] {
        &self.visits
    }

    /// Puts the page first, keeping the title it is known by. Returns whether the history changed.
    pub fn record_visit(&mut self, url: &Url) -> bool {
        if !is_recorded(url) {
            return false;
        }
        // ponytail: a scan and a shift of the whole list per visit, fine at MAX_VISITS = 1000.
        // Keep an index by URL if the cap grows by orders of magnitude.
        let known_at = self.visits.iter().position(|visit| visit.url == *url);
        let visit = match known_at {
            Some(0) => return false,
            Some(position) => self.visits.remove(position),
            None => Visit {
                url: url.clone(),
                title: String::new(),
            },
        };
        self.visits.insert(0, visit);
        self.visits.truncate(MAX_VISITS);
        true
    }

    /// Drops the user name and password from every visited URL. A page that was visited with and
    /// without them is then listed once, where it was visited last.
    pub fn forget_sign_in(&mut self) {
        let mut seen_urls = HashSet::new();
        self.visits.retain_mut(|visit| {
            visit.url = address::without_sign_in(&visit.url);
            seen_urls.insert(visit.url.clone())
        });
    }

    /// Stores the title a visited page reported. Returns whether the history changed.
    pub fn set_title(&mut self, url: &Url, title: &str) -> bool {
        // An engine clears the title while the next page loads; the title the page was last
        // known by is the better label until the new one arrives, or if it never does.
        if title.is_empty() {
            return false;
        }
        let Some(visit) = self.visits.iter_mut().find(|visit| visit.url == *url) else {
            return false;
        };
        if visit.title == title {
            return false;
        }
        visit.title = title.to_owned();
        true
    }

    /// Checks what recording keeps true. A history read from a file must pass before it is used;
    /// the error says which rule it breaks.
    pub fn validate(&self) -> Result<(), String> {
        if self.visits.len() > MAX_VISITS {
            return Err(format!(
                "history has {} pages, more than the {MAX_VISITS} it keeps",
                self.visits.len()
            ));
        }
        let mut seen_urls = HashSet::new();
        for visit in &self.visits {
            if !is_recorded(&visit.url) {
                return Err(format!(
                    "history holds {}, which is not a kind of page it keeps",
                    visit.url
                ));
            }
            if !seen_urls.insert(&visit.url) {
                return Err(format!("history lists {} twice", visit.url));
            }
        }
        Ok(())
    }
}

fn is_recorded(url: &Url) -> bool {
    RECORDED_SCHEMES.contains(&url.scheme())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn page(name: &str) -> Url {
        Url::parse(&format!("https://{name}.test/")).unwrap()
    }

    fn history_of(names: &[&str]) -> History {
        let mut history = History::default();
        for name in names {
            history.record_visit(&page(name));
        }
        history
    }

    /// The history on one line, the latest visit first: `name` or `name=title`.
    fn listed(history: &History) -> String {
        let visit = |visit: &Visit| {
            let name = visit.url.host_str().unwrap().trim_end_matches(".test");
            if visit.title.is_empty() {
                name.to_owned()
            } else {
                format!("{name}={}", visit.title)
            }
        };
        history
            .visits()
            .iter()
            .map(visit)
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn the_latest_visit_comes_first() {
        let mut history = History::default();

        assert!(history.record_visit(&page("a")));
        assert!(history.record_visit(&page("b")));
        assert!(history.record_visit(&page("c")));

        assert_eq!(listed(&history), "c b a");
    }

    #[test]
    fn a_page_visited_again_moves_to_the_front_and_keeps_its_title() {
        let mut history = history_of(&["a", "b", "c"]);
        history.set_title(&page("a"), "Alpha");

        assert!(history.record_visit(&page("a")));

        assert_eq!(listed(&history), "a=Alpha c b");
        assert_eq!(history.validate(), Ok(()));
    }

    #[test]
    fn visiting_the_latest_page_again_changes_nothing() {
        let mut history = history_of(&["a", "b"]);
        let before = history.clone();

        assert!(!history.record_visit(&page("b")));

        assert_eq!(history, before);
    }

    #[test]
    fn urls_that_differ_anywhere_are_different_pages() {
        let mut history = History::default();
        let urls = [
            "https://a.test/",
            "https://a.test/docs",
            "https://a.test/docs?page=2",
            "https://a.test/docs#install",
            "http://a.test/",
        ];

        for url in urls {
            assert!(history.record_visit(&Url::parse(url).unwrap()), "{url}");
        }

        assert_eq!(history.visits().len(), urls.len());
    }

    #[test]
    fn only_web_pages_and_files_are_recorded() {
        let mut history = History::default();
        let left_out = [
            "about:blank",
            "data:text/html,<p>hello",
            "blob:https://a.test/7c2f",
            "javascript:alert(1)",
            "ftp://a.test/file",
        ];

        for url in left_out {
            assert!(!history.record_visit(&Url::parse(url).unwrap()), "{url}");
        }
        assert_eq!(history, History::default());

        for url in [
            "http://a.test/",
            "https://a.test/",
            "file:///home/notes.txt",
        ] {
            assert!(history.record_visit(&Url::parse(url).unwrap()), "{url}");
        }
        assert_eq!(history.visits().len(), 3);
    }

    #[test]
    fn the_cap_forgets_the_page_visited_longest_ago() {
        let mut history = History::default();
        let numbered = |number: usize| page(&format!("p{number}"));
        for number in 0..MAX_VISITS {
            history.record_visit(&numbered(number));
        }
        assert_eq!(history.visits().len(), MAX_VISITS);
        assert_eq!(history.visits().last().unwrap().url, numbered(0));

        assert!(history.record_visit(&numbered(MAX_VISITS)));

        assert_eq!(history.visits().len(), MAX_VISITS);
        assert_eq!(history.visits()[0].url, numbered(MAX_VISITS));
        assert_eq!(history.visits().last().unwrap().url, numbered(1));
        assert_eq!(history.validate(), Ok(()));

        // A page already in a full history moves; nothing is forgotten for it.
        assert!(history.record_visit(&numbered(1)));
        assert_eq!(history.visits().len(), MAX_VISITS);
        assert_eq!(history.visits().last().unwrap().url, numbered(2));
    }

    #[test]
    fn set_title_names_a_visited_page_without_moving_it() {
        let mut history = history_of(&["a", "b"]);

        assert!(history.set_title(&page("a"), "Alpha"));
        assert_eq!(listed(&history), "b a=Alpha");

        assert!(!history.set_title(&page("a"), "Alpha"));
        assert!(history.set_title(&page("a"), "Alpha, renamed"));
        assert_eq!(listed(&history), "b a=Alpha, renamed");
    }

    #[test]
    fn set_title_ignores_unvisited_pages_and_empty_titles() {
        let mut history = history_of(&["a"]);
        history.set_title(&page("a"), "Alpha");
        let before = history.clone();

        assert!(!history.set_title(&page("never-visited"), "Title"));
        assert!(!history.set_title(&page("a"), ""));

        assert_eq!(history, before);
    }

    #[test]
    fn saved_shape_is_a_list_of_urls_and_titles() {
        let mut history = history_of(&["a", "b"]);
        history.set_title(&page("b"), "Beta");
        let expected = json!([
            {"url": "https://b.test/", "title": "Beta"},
            {"url": "https://a.test/", "title": ""},
        ]);

        assert_eq!(serde_json::to_value(&history).unwrap(), expected);
        let restored: History = serde_json::from_value(expected).unwrap();
        assert_eq!(restored, history);
    }

    #[test]
    fn validate_names_the_broken_rule() {
        let read = |saved: serde_json::Value| -> History { serde_json::from_value(saved).unwrap() };
        let visit = |url: &str| json!({"url": url, "title": ""});
        let over_the_cap: Vec<_> = (0..=MAX_VISITS)
            .map(|number| visit(&format!("https://p{number}.test/")))
            .collect();

        let twice = read(json!([
            visit("https://a.test/"),
            visit("https://b.test/"),
            visit("https://a.test/")
        ]));
        assert_eq!(
            twice.validate().unwrap_err(),
            "history lists https://a.test/ twice"
        );
        let script = read(json!([visit("javascript:alert(1)")]));
        assert_eq!(
            script.validate().unwrap_err(),
            "history holds javascript:alert(1), which is not a kind of page it keeps"
        );
        assert_eq!(
            read(json!(over_the_cap)).validate().unwrap_err(),
            "history has 1001 pages, more than the 1000 it keeps"
        );
        assert_eq!(read(json!([])).validate(), Ok(()));
    }
}
