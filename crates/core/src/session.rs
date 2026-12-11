//! The session file: the browser's state as versioned JSON, read at start and written after
//! changes.
//!
//! [`encode`] and [`decode`] are pure. [`load`], [`save`] and [`set_aside`] are the only functions
//! of the crate that touch the file system.

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::model::BrowserState;

/// The version [`encode`] writes and the only one [`decode`] reads.
pub const VERSION: u64 = 1;

const VERSION_KEY: &str = "version";
const BAD_FILE_EXTENSION: &str = "bad";
const TEMPORARY_FILE_EXTENSION: &str = "tmp";

/// The session holds browsing history, so other users of the machine cannot read it.
#[cfg(unix)]
const OWNER_ONLY: u32 = 0o600;

/// The largest `next_id` a file may claim: every whole number up to here survives any JSON tool,
/// and counting on from it cannot overflow in the lifetime of a browser.
const MAX_SAVED_NEXT_ID: u64 = 1 << 53;

#[derive(Serialize)]
struct SessionFile<'a> {
    version: u64,
    #[serde(flatten)]
    state: &'a BrowserState,
}

/// The session file's text for the state. What only the web engine knows about a tab (loading,
/// back and forward) is left out.
pub fn encode(state: &BrowserState) -> String {
    let file = SessionFile {
        version: VERSION,
        state,
    };
    serde_json::to_string_pretty(&file).expect("the state holds nothing JSON cannot express")
}

/// The state a session file holds, with every tab unloaded. The text is untrusted: the state
/// comes back whole or not at all.
pub fn decode(json: &[u8]) -> Result<BrowserState, DecodeError> {
    // `Value` keeps only the last of two equal keys, so no check below would see the first:
    // a version 2 before a version 1, or a `next_id` that is too low before one that is not.
    // ponytail: the text is parsed twice. Build the `Value` in the visitor if a session file ever
    // gets large enough for that to show.
    serde_json::from_slice::<UniqueKeys>(json).map_err(DecodeError::Malformed)?;
    let mut file: Value = serde_json::from_slice(json).map_err(DecodeError::Malformed)?;
    // Taken out, because the state refuses every key it does not know.
    let version = file
        .as_object_mut()
        .and_then(|keys| keys.remove(VERSION_KEY))
        .ok_or_else(|| DecodeError::Malformed(serde::de::Error::missing_field(VERSION_KEY)))?;
    if version.as_u64() != Some(VERSION) {
        return Err(DecodeError::UnknownVersion(version.to_string()));
    }
    let mut state = BrowserState::deserialize(file).map_err(DecodeError::Malformed)?;
    // The rules judge the file as written; only a file that keeps them is then cleaned.
    check_rules(&state).map_err(DecodeError::BrokenRule)?;
    state.forget_sign_in();
    Ok(state)
}

fn check_rules(state: &BrowserState) -> Result<(), String> {
    if state.workspaces.is_empty() {
        return Err("the session has no workspace".to_owned());
    }
    if state.next_id > MAX_SAVED_NEXT_ID {
        return Err(format!(
            "next_id {} is above {MAX_SAVED_NEXT_ID}",
            state.next_id
        ));
    }
    state.validate()
}

/// Any JSON in which no object has the same key twice.
struct UniqueKeys;

impl<'de> Deserialize<'de> for UniqueKeys {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(UniqueKeysVisitor)
    }
}

struct UniqueKeysVisitor;

impl<'de> Visitor<'de> for UniqueKeysVisitor {
    type Value = UniqueKeys;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("JSON without a repeated key")
    }

    fn visit_bool<E>(self, _: bool) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_i64<E>(self, _: i64) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_u64<E>(self, _: u64) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_f64<E>(self, _: f64) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_str<E>(self, _: &str) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_unit<E>(self) -> Result<UniqueKeys, E> {
        Ok(UniqueKeys)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<UniqueKeys, A::Error> {
        while items.next_element::<UniqueKeys>()?.is_some() {}
        Ok(UniqueKeys)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<UniqueKeys, A::Error> {
        let mut seen_keys = HashSet::new();
        while let Some(key) = entries.next_key::<String>()? {
            if seen_keys.contains(&key) {
                return Err(de::Error::custom(format_args!("duplicate key `{key}`")));
            }
            seen_keys.insert(key);
            entries.next_value::<UniqueKeys>()?;
        }
        Ok(UniqueKeys)
    }
}

/// Reads the session file. A missing file is a first start and yields the default state.
pub fn load(path: &Path) -> Result<BrowserState, LoadError> {
    match fs::read(path) {
        Ok(json) => decode(&json).map_err(LoadError::Rejected),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BrowserState::default()),
        Err(error) => Err(LoadError::Unreadable(error)),
    }
}

/// Writes the session file so that a crash at any moment leaves either the old file or the new
/// one: the text goes to a temporary file beside the target, which then takes the target's name.
pub fn save(path: &Path, state: &BrowserState) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary_path = path.with_added_extension(TEMPORARY_FILE_EXTENSION);
    // What an interrupted save left behind is never written into: it keeps the permissions it
    // has, and it may be a link to a file somewhere else.
    match fs::remove_file(&temporary_path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut temporary_file = create_owner_only(&temporary_path)?;
    temporary_file.write_all(encode(state).as_bytes())?;
    // Without this, a power cut just after the rename can leave an empty file under the real name.
    temporary_file.sync_all()?;
    fs::rename(&temporary_path, path)
}

/// Takes a rejected session file out of the way of the next [`save`] and returns where its bytes
/// are kept: `session.json.bad`, or `session.json.bad.2` and so on while an earlier one is still
/// there. The bytes go into a new file instead of the old one getting a new name, because the old
/// one may be a link to a file that changes later.
pub fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let rejected_bytes = fs::read(path)?;
    let (bad_path, mut bad_file) = create_bad_file(path)?;
    bad_file.write_all(&rejected_bytes)?;
    bad_file.sync_all()?;
    fs::remove_file(path)?;
    Ok(bad_path)
}

/// Creates the first bad file of the session file whose name is still free.
fn create_bad_file(session_path: &Path) -> io::Result<(PathBuf, File)> {
    let mut bad_path = session_path.with_added_extension(BAD_FILE_EXTENSION);
    let mut copies = 1;
    loop {
        match create_owner_only(&bad_path) {
            Ok(bad_file) => return Ok((bad_path, bad_file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        copies += 1;
        bad_path = session_path.with_added_extension(format!("{BAD_FILE_EXTENSION}.{copies}"));
    }
}

/// Creates a file for writing that only its owner can read. Fails if the name is taken, also by
/// a link, so nothing that is already there is written into.
fn create_owner_only(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(OWNER_ONLY);
    options.open(path)
}

/// Why the text of a session file was refused.
#[derive(Debug)]
pub enum DecodeError {
    /// Not JSON, or JSON that does not have the shape of a session.
    Malformed(serde_json::Error),
    /// Written by a version of the browser this one cannot read. Holds the version as written.
    UnknownVersion(String),
    /// Well formed, but it breaks a rule the browser relies on. Holds the rule.
    BrokenRule(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(error) => write!(formatter, "not a session: {error}"),
            Self::UnknownVersion(version) => write!(
                formatter,
                "session version {version} is unknown, only version {VERSION} can be read"
            ),
            Self::BrokenRule(rule) => write!(formatter, "broken session: {rule}"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Why [`load`] returned no state.
#[derive(Debug)]
pub enum LoadError {
    /// The file is there but could not be read. Its content may be fine: leave it alone and do
    /// not [`save`] over it.
    Unreadable(io::Error),
    /// The file was read and refused. Keep it with [`set_aside`] before the next [`save`], which
    /// would replace it.
    Rejected(DecodeError),
}

impl fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(error) => {
                write!(formatter, "the session file could not be read: {error}")
            }
            Self::Rejected(error) => write!(formatter, "the session file was refused: {error}"),
        }
    }
}

impl std::error::Error for LoadError {}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use url::Url;

    use super::*;
    use crate::history::MAX_VISITS;
    use crate::model::{GroupColor, TabId, WorkspaceColor};
    use crate::state::{Action, BLANK_PAGE, Effect, PageChange};

    const FILE_NAME: &str = "session.json";

    /// A folder of its own for one test, removed when the test ends.
    struct TemporaryFolder(PathBuf);

    impl TemporaryFolder {
        fn new(test_name: &str) -> Self {
            let name = format!("browser-core-{test_name}-{}", std::process::id());
            let path = std::env::temp_dir().join(name);
            // Left behind only if an earlier run with the same process id was killed.
            let _ = fs::remove_dir_all(&path);
            fs::create_dir(&path).unwrap();
            TemporaryFolder(path)
        }

        fn session_path(&self) -> PathBuf {
            self.0.join(FILE_NAME)
        }

        fn file_names(&self) -> Vec<String> {
            let entries = fs::read_dir(&self.0).unwrap();
            let mut names: Vec<String> = entries
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for TemporaryFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn page(name: &str) -> Url {
        Url::parse(&format!("https://{name}.test/")).unwrap()
    }

    /// Two workspaces. Personal: tab 3 active, then the collapsed group Reading with tabs 1 and
    /// 2. Work, on screen: tab 6 pinned and active. Tab 3 has loaded a titled page and can go
    /// back and forward; tabs 3 and 6 have web views. Two pages are in the history.
    fn busy_state() -> BrowserState {
        let mut state = BrowserState::default();
        let open = |name: &str| Action::OpenTab {
            url: page(name),
            group: None,
        };
        let changed = |tab, change| Action::PageChanged {
            tab: TabId(tab),
            change,
        };
        state.apply(open("one"));
        state.apply(open("two"));
        state.apply(open("three"));
        state.apply(Action::CreateGroup {
            name: "Reading".to_owned(),
            color: GroupColor::Amber,
            tabs: vec![TabId(1), TabId(2)],
        });
        let reading = state.active_workspace().groups().next().unwrap().id;
        state.apply(Action::ToggleGroupCollapsed { group: reading });
        state.apply(changed(3, PageChange::Url(page("three"))));
        state.apply(changed(3, PageChange::Title("Three".to_owned())));
        state.apply(changed(3, PageChange::Loading(true)));
        let history = PageChange::History {
            can_go_back: true,
            can_go_forward: true,
        };
        state.apply(changed(3, history));
        state.apply(Action::CreateWorkspace {
            name: "Work".to_owned(),
            color: WorkspaceColor::Teal,
        });
        state.apply(open("six"));
        state.apply(Action::PinTab { tab: TabId(6) });
        state.apply(changed(6, PageChange::Url(page("six"))));
        assert_eq!(state.validate(), Ok(()));
        state
    }

    /// The saved form of [`busy_state`], for tests that break one thing in it.
    fn busy_file() -> Value {
        serde_json::from_str(&encode(&busy_state())).unwrap()
    }

    fn decode_value(file: &Value) -> Result<BrowserState, DecodeError> {
        decode(file.to_string().as_bytes())
    }

    fn malformed(json: &[u8]) -> String {
        match decode(json) {
            Err(DecodeError::Malformed(error)) => error.to_string(),
            other => panic!("expected a malformed session, got {other:?}"),
        }
    }

    #[test]
    fn encoded_file_starts_with_the_version_and_holds_the_state() {
        let mut state = BrowserState::default();
        state.apply(Action::OpenTab {
            url: page("one"),
            group: None,
        });
        state.apply(Action::PageChanged {
            tab: TabId(1),
            change: PageChange::Url(page("one")),
        });
        let expected = json!({
            "version": 1,
            "active_workspace": 0,
            "next_id": 2,
            "workspaces": [{
                "id": 0,
                "name": "Personal",
                "color": "violet",
                "active_tab": 1,
                "pinned": [],
                "tabs": [{"kind": "tab", "id": 1, "url": "https://one.test/", "title": ""}],
            }],
            "history": [{"url": "https://one.test/", "title": ""}],
        });

        let encoded = encode(&state);

        assert!(encoded.starts_with("{\n  \"version\": 1,"), "{encoded}");
        assert_eq!(serde_json::from_str::<Value>(&encoded).unwrap(), expected);
    }

    #[test]
    fn a_session_saved_with_sign_in_details_is_read_without_them() {
        let mut file = busy_file();
        file["workspaces"][0]["tabs"][0]["url"] = json!("https://alice:hunter2@intranet.test/a");
        file["history"] = json!([
            {"url": "https://intranet.test/a", "title": "Later"},
            {"url": "https://token@intranet.test/a", "title": "Earlier"},
            {"url": "https://bob:pw@other.test/", "title": "Other"},
        ]);

        let state = decode_value(&file).unwrap();

        let saved = encode(&state);
        for secret in ["alice", "hunter2", "token", "bob", ":pw@"] {
            assert!(!saved.contains(secret), "{secret} in {saved}");
        }
        let visits: Vec<(&str, &str)> = state
            .history
            .visits()
            .iter()
            .map(|visit| (visit.url.as_str(), visit.title.as_str()))
            .collect();
        assert_eq!(
            visits,
            [
                ("https://intranet.test/a", "Later"),
                ("https://other.test/", "Other")
            ]
        );
        assert_eq!(encode(&decode(saved.as_bytes()).unwrap()), saved);
    }

    #[test]
    fn round_trip_keeps_structure_urls_titles_and_history() {
        let state = busy_state();

        let restored = decode(encode(&state).as_bytes()).unwrap();

        assert_eq!(encode(&restored), encode(&state));
        assert_eq!(restored.active_workspace, state.active_workspace);
        assert_eq!(restored.next_id, state.next_id);
        assert_eq!(restored.history, state.history);
        assert_eq!(restored.history.visits().len(), 2);
        let tab = restored.tab(TabId(3)).unwrap();
        assert_eq!(
            (tab.url.clone(), tab.title.as_str()),
            (page("three"), "Three")
        );
        let reading = restored.workspaces[0].groups().next().unwrap();
        assert!(reading.is_collapsed);
        assert_eq!(
            (reading.name.as_str(), reading.color),
            ("Reading", GroupColor::Amber)
        );
    }

    #[test]
    fn restored_tabs_are_unloaded() {
        let state = busy_state();
        let live_tab = state.tab(TabId(3)).unwrap();
        assert!(live_tab.is_loading && live_tab.can_go_back);
        assert!(live_tab.can_go_forward && live_tab.has_view);

        let restored = decode(encode(&state).as_bytes()).unwrap();

        let tabs: Vec<_> = restored
            .workspaces
            .iter()
            .flat_map(|workspace| workspace.all_tabs())
            .collect();
        assert_eq!(tabs.len(), 4);
        for tab in tabs {
            assert!(!tab.is_loading && !tab.can_go_back, "{tab:?}");
            assert!(!tab.can_go_forward && !tab.has_view, "{tab:?}");
        }
    }

    #[test]
    fn text_that_is_not_json_is_malformed() {
        let encoded = encode(&busy_state());
        let cut_short = &encoded.as_bytes()[..encoded.len() / 2];

        for not_json in [&b""[..], b"   ", b"not json", b"\xff\xfe\x00", cut_short] {
            malformed(not_json);
        }
        assert!(malformed(b"{\"version\": 1,}").contains("line 1 column 15"));
    }

    #[test]
    fn json_of_another_shape_is_malformed() {
        for no_version in ["null", "1", "\"session\"", "[]", "[1]", "{}"] {
            assert_eq!(
                malformed(no_version.as_bytes()),
                "missing field `version`",
                "{no_version}"
            );
        }
        assert_eq!(
            malformed(b"{\"version\": 1}"),
            "missing field `active_workspace`"
        );

        type Break = fn(&mut Value);
        let cases: [(Break, &str); 7] = [
            (
                |file| {
                    file.as_object_mut().unwrap().remove("history");
                },
                "missing field `history`",
            ),
            (
                |file| file["workspaces"] = json!("none"),
                "expected a sequence",
            ),
            (|file| file["next_id"] = json!(-1), "expected u64"),
            (|file| file["next_id"] = json!(1.5), "expected u64"),
            (
                |file| file["workspaces"][0]["color"] = json!("pink"),
                "unknown variant `pink`",
            ),
            (
                |file| file["workspaces"][0]["tabs"][0]["kind"] = json!("window"),
                "unknown variant `window`",
            ),
            (
                |file| file["workspaces"][0]["tabs"][0]["title"] = json!(null),
                "expected a string",
            ),
        ];
        for (break_shape, message) in cases {
            let mut file = busy_file();
            break_shape(&mut file);
            let error = malformed(file.to_string().as_bytes());
            assert!(error.contains(message), "{error:?} lacks {message:?}");
        }
    }

    #[test]
    fn a_key_the_format_does_not_have_is_malformed_wherever_it_stands() {
        type Place = fn(&mut Value) -> &mut Value;
        let places: [Place; 6] = [
            |file| file,
            |file| &mut file["workspaces"][0],
            |file| &mut file["workspaces"][0]["tabs"][0],
            |file| &mut file["workspaces"][0]["tabs"][1],
            |file| &mut file["workspaces"][0]["tabs"][1]["tabs"][0],
            |file| &mut file["history"][0],
        ];
        // Its id is the one of a tab, which no check would see if the key were skipped.
        let group = json!({"kind": "group", "id": 3, "name": "g", "color": "teal", "tabs": []});
        for place in places {
            let mut file = busy_file();
            let holder = place(&mut file);
            assert!(holder.is_object(), "the fixture has no object there");
            holder["groups"] = json!([group]);
            let error = malformed(file.to_string().as_bytes());
            assert!(error.contains("unknown field `groups`"), "{error:?}");
        }
    }

    #[test]
    fn a_key_written_twice_is_malformed_wherever_it_stands() {
        let encoded = encode(&busy_state());
        // A key, the value the file holds for it, and the value written for it once more in front.
        let cases = [
            ("version", "1", "2"),
            ("version", "1", "1"),
            // Not above the ids in use, which the value the file holds is.
            ("next_id", "7", "3"),
            // A tab in a group, first with the id of the tab beside it.
            ("id", "2", "1"),
            ("kind", "\"group\"", "\"tab\""),
            ("title", "\"Three\"", "\"\""),
        ];
        for (key, held, in_front) in cases {
            let once = format!("\"{key}\": {held}");
            let twice = format!("\"{key}\": {in_front}, {once}");
            let file = encoded.replacen(&once, &twice, 1);
            assert_ne!(file, encoded, "the fixture has no {once}");
            let error = malformed(file.as_bytes());
            let message = format!("duplicate key `{key}`");
            assert!(error.contains(&message), "{error:?} lacks {message:?}");
        }
    }

    #[test]
    fn a_url_that_does_not_parse_is_malformed() {
        type Place = fn(&mut Value) -> &mut Value;
        let places: [Place; 3] = [
            |file| &mut file["workspaces"][0]["tabs"][0]["url"],
            |file| &mut file["workspaces"][0]["tabs"][1]["tabs"][0]["url"],
            |file| &mut file["history"][0]["url"],
        ];
        for place in places {
            for not_a_url in ["", "no scheme", "https://", "//host.test/path"] {
                let mut file = busy_file();
                let url = place(&mut file);
                assert!(url.is_string(), "the fixture has no URL there");
                *url = json!(not_a_url);
                let error = malformed(file.to_string().as_bytes());
                assert!(error.contains(not_a_url), "{error:?} lacks {not_a_url:?}");
            }
        }
    }

    #[test]
    fn a_tab_url_the_browser_never_loads_is_accepted_and_kept_and_opens_blank() {
        for url in [
            "javascript:alert(1)",
            "data:text/html,<b>",
            "ftp://host.test/",
        ] {
            let mut file = busy_file();
            file["workspaces"][1]["pinned"][0]["url"] = json!(url);
            let open_blank = Effect::OpenView {
                tab: TabId(6),
                url: Url::parse(BLANK_PAGE).unwrap(),
            };

            let mut state = decode_value(&file).unwrap();
            let effects = state.apply(Action::Start);

            assert_eq!(effects.first(), Some(&open_blank), "{url}");
            assert_eq!(state.tab(TabId(6)).unwrap().url.as_str(), url);
            assert_eq!(
                encode(&decode(encode(&state).as_bytes()).unwrap()),
                encode(&state)
            );
        }
    }

    #[test]
    fn an_unknown_version_is_refused_whatever_else_the_file_holds() {
        let versions = [
            (json!(0), "0"),
            (json!(2), "2"),
            (json!(-1), "-1"),
            (json!(1.5), "1.5"),
            (json!("1"), "\"1\""),
            (json!(null), "null"),
            (json!([1]), "[1]"),
        ];
        for (version, as_written) in versions {
            let version_alone = json!({ VERSION_KEY: version });
            let mut whole_session = busy_file();
            whole_session[VERSION_KEY] = version;
            for file in [whole_session, version_alone] {
                match decode_value(&file) {
                    Err(DecodeError::UnknownVersion(found)) => assert_eq!(found, as_written),
                    other => panic!("expected an unknown version, got {other:?}"),
                }
            }
        }
    }

    #[test]
    fn a_file_that_breaks_a_rule_is_refused_with_the_rule() {
        type Break = fn(&mut Value);
        let visit = |number: usize| json!({"url": format!("https://p{number}.test/"), "title": ""});
        let cases: [(Break, &str); 12] = [
            (
                |file| file["workspaces"] = json!([]),
                "the session has no workspace",
            ),
            (
                |file| file["active_workspace"] = json!(99),
                "active workspace 99 does not exist",
            ),
            (
                |file| file["workspaces"][0]["active_tab"] = json!(99),
                "active tab 99 of workspace 0 is not one of its visible tabs",
            ),
            (
                // Tab 6 exists, but in the other workspace.
                |file| file["workspaces"][0]["active_tab"] = json!(6),
                "active tab 6 of workspace 0 is not one of its visible tabs",
            ),
            (
                |file| file["workspaces"][0]["active_tab"] = json!(null),
                "workspace 0 has visible tabs but no active tab",
            ),
            (
                |file| file["workspaces"][0]["tabs"][1]["tabs"][0]["id"] = json!(1),
                "id 1 is used twice",
            ),
            (
                // A tab with the id of the second workspace.
                |file| file["workspaces"][0]["tabs"][1]["tabs"][1]["id"] = json!(5),
                "id 5 is used twice",
            ),
            (|file| file["next_id"] = json!(3), "is not below next_id 3"),
            (
                |file| file["next_id"] = json!(u64::MAX),
                "next_id 18446744073709551615 is above 9007199254740992",
            ),
            (
                |file| file["workspaces"][0]["tabs"][1]["tabs"] = json!([]),
                "has no tabs",
            ),
            (
                |file| file["history"][1] = file["history"][0].clone(),
                "history lists https://six.test/ twice",
            ),
            (
                |file| file["history"][0]["url"] = json!("javascript:alert(1)"),
                "history holds javascript:alert(1), which is not a kind of page it keeps",
            ),
        ];
        for (break_rule, rule) in cases {
            let mut file = busy_file();
            break_rule(&mut file);
            match decode_value(&file) {
                Err(DecodeError::BrokenRule(found)) => {
                    assert!(found.contains(rule), "{found:?} lacks {rule:?}")
                }
                other => panic!("expected the broken rule {rule:?}, got {other:?}"),
            }
        }

        let mut file = busy_file();
        file["history"] = (0..=MAX_VISITS).map(visit).collect();
        let error = decode_value(&file).unwrap_err().to_string();
        assert_eq!(
            error,
            "broken session: history has 1001 pages, more than the 1000 it keeps"
        );
    }

    #[test]
    fn a_missing_file_yields_the_default_state() {
        let folder = TemporaryFolder::new("missing");

        let state = load(&folder.session_path()).unwrap();

        assert_eq!(state, BrowserState::default());
        assert_eq!(state.workspaces.len(), 1);
        assert_eq!(state.workspaces[0].all_tabs().count(), 0);
        assert_eq!(folder.file_names(), [] as [&str; 0]);
    }

    #[test]
    fn save_then_load_restores_the_session() {
        let folder = TemporaryFolder::new("save-load");
        let path = folder.session_path();
        let state = busy_state();

        save(&path, &state).unwrap();
        let restored = load(&path).unwrap();

        assert_eq!(encode(&restored), encode(&state));
        assert_eq!(fs::read_to_string(&path).unwrap(), encode(&state));
        assert_eq!(folder.file_names(), [FILE_NAME]);
    }

    #[test]
    fn save_replaces_the_file_and_leaves_no_temporary_one() {
        let folder = TemporaryFolder::new("replace");
        let path = folder.session_path();
        // What a save interrupted before its rename leaves behind.
        let stale_temporary_path = folder.0.join("session.json.tmp");
        fs::write(&stale_temporary_path, "x".repeat(100_000)).unwrap();
        save(&path, &busy_state()).unwrap();

        save(&path, &BrowserState::default()).unwrap();

        assert_eq!(load(&path).unwrap(), BrowserState::default());
        assert_eq!(folder.file_names(), [FILE_NAME]);
    }

    #[test]
    fn save_creates_the_folder() {
        let folder = TemporaryFolder::new("create-folder");
        let path = folder.0.join("state").join("browser").join(FILE_NAME);

        save(&path, &busy_state()).unwrap();

        assert_eq!(encode(&load(&path).unwrap()), encode(&busy_state()));
    }

    #[test]
    fn a_save_that_fails_keeps_the_old_file() {
        let folder = TemporaryFolder::new("failed-save");
        let path = folder.session_path();
        save(&path, &busy_state()).unwrap();
        let saved_before = fs::read(&path).unwrap();
        // A folder under the temporary file's name makes writing it fail.
        fs::create_dir(folder.0.join("session.json.tmp")).unwrap();

        let result = save(&path, &BrowserState::default());

        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), saved_before);
    }

    #[cfg(unix)]
    #[test]
    fn the_saved_file_is_readable_by_its_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let folder = TemporaryFolder::new("owner-only");
        let path = folder.session_path();

        save(&path, &busy_state()).unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn save_gives_up_the_temporary_file_an_interrupted_save_left_behind() {
        use std::os::unix::fs::PermissionsExt;
        let folder = TemporaryFolder::new("stale-temporary");
        let path = folder.session_path();
        let stale_temporary_path = folder.0.join("session.json.tmp");
        fs::write(&stale_temporary_path, "junk").unwrap();
        fs::set_permissions(&stale_temporary_path, fs::Permissions::from_mode(0o644)).unwrap();

        save(&path, &busy_state()).unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(folder.file_names(), [FILE_NAME]);
    }

    #[cfg(unix)]
    #[test]
    fn save_does_not_write_through_a_link_under_the_temporary_name() {
        let folder = TemporaryFolder::new("linked-temporary");
        let path = folder.session_path();
        let linked_path = folder.0.join("elsewhere.json");
        fs::write(&linked_path, "untouched").unwrap();
        std::os::unix::fs::symlink(&linked_path, folder.0.join("session.json.tmp")).unwrap();

        save(&path, &busy_state()).unwrap();

        assert_eq!(fs::read_to_string(&linked_path).unwrap(), "untouched");
        assert!(fs::symlink_metadata(&path).unwrap().is_file());
        assert_eq!(folder.file_names(), ["elsewhere.json", FILE_NAME]);
    }

    #[test]
    fn a_rejected_file_is_left_untouched_by_load() {
        let folder = TemporaryFolder::new("rejected");
        let path = folder.session_path();
        let mut future_file = busy_file();
        future_file[VERSION_KEY] = json!(2);
        let contents: [&[u8]; 4] = [
            b"",
            b"{ not json",
            b"\xff\xfe",
            &future_file.to_string().into_bytes(),
        ];

        for content in contents {
            fs::write(&path, content).unwrap();

            let error = load(&path).unwrap_err();

            assert!(matches!(error, LoadError::Rejected(_)), "{error:?}");
            assert_eq!(fs::read(&path).unwrap(), content);
            assert_eq!(folder.file_names(), [FILE_NAME]);
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_a_rejected_one() {
        let folder = TemporaryFolder::new("unreadable");
        let path = folder.session_path();
        fs::create_dir(&path).unwrap();

        let error = load(&path).unwrap_err();

        assert!(matches!(error, LoadError::Unreadable(_)), "{error:?}");
    }

    #[test]
    fn set_aside_keeps_the_rejected_file_as_bad() {
        let folder = TemporaryFolder::new("set-aside");
        let path = folder.session_path();
        fs::write(&path, "{ not json").unwrap();
        assert!(load(&path).is_err());

        let bad_path = set_aside(&path).unwrap();

        assert_eq!(bad_path, folder.0.join("session.json.bad"));
        assert_eq!(fs::read_to_string(&bad_path).unwrap(), "{ not json");
        assert_eq!(folder.file_names(), ["session.json.bad"]);

        // With the bad file aside, the browser starts fresh and saving does not disturb it.
        assert_eq!(load(&path).unwrap(), BrowserState::default());
        save(&path, &busy_state()).unwrap();
        assert_eq!(fs::read_to_string(&bad_path).unwrap(), "{ not json");
        assert_eq!(folder.file_names(), [FILE_NAME, "session.json.bad"]);
    }

    #[cfg(unix)]
    #[test]
    fn set_aside_keeps_the_bytes_of_a_linked_file_in_a_file_of_its_own() {
        let folder = TemporaryFolder::new("set-aside-link");
        let path = folder.session_path();
        let linked_path = folder.0.join("elsewhere.json");
        fs::write(&linked_path, "{ not json").unwrap();
        std::os::unix::fs::symlink(&linked_path, &path).unwrap();

        let bad_path = set_aside(&path).unwrap();
        fs::write(&linked_path, "changed later").unwrap();

        assert!(fs::symlink_metadata(&bad_path).unwrap().is_file());
        assert_eq!(fs::read_to_string(&bad_path).unwrap(), "{ not json");
        assert_eq!(folder.file_names(), ["elsewhere.json", "session.json.bad"]);
    }

    #[test]
    fn set_aside_never_replaces_an_earlier_bad_file() {
        let folder = TemporaryFolder::new("set-aside-again");
        let path = folder.session_path();

        for content in ["first", "second", "third"] {
            fs::write(&path, content).unwrap();
            set_aside(&path).unwrap();
        }

        let read = |name: &str| fs::read_to_string(folder.0.join(name)).unwrap();
        assert_eq!(read("session.json.bad"), "first");
        assert_eq!(read("session.json.bad.2"), "second");
        assert_eq!(read("session.json.bad.3"), "third");
        assert_eq!(folder.file_names().len(), 3);
    }

    #[test]
    fn set_aside_without_a_file_is_an_error() {
        let folder = TemporaryFolder::new("set-aside-missing");

        let error = set_aside(&folder.session_path()).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(folder.file_names(), [] as [&str; 0]);
    }

    #[test]
    fn errors_say_why() {
        let future = decode(b"{\"version\": 7}").unwrap_err();
        assert_eq!(
            future.to_string(),
            "session version 7 is unknown, only version 1 can be read"
        );
        let not_json = LoadError::Rejected(decode(b"oops").unwrap_err());
        assert_eq!(
            not_json.to_string(),
            "the session file was refused: not a session: expected value at line 1 column 1"
        );
        let denied = LoadError::Unreadable(io::Error::other("denied"));
        assert_eq!(
            denied.to_string(),
            "the session file could not be read: denied"
        );
    }
}
