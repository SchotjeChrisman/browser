//! Turns the text typed into the address bar or command bar into a place to go, and gives the
//! short form of a URL that the address bar shows.
//!
//! Typed text is untrusted. [`resolve`] decides between a URL and a search by these rules, in
//! order:
//!
//! 1. Whitespace around the text is dropped. If nothing is left, the result is
//!    [`Destination::Empty`].
//! 2. Text that starts with a scheme and a colon (`https:`, `about:`, `javascript:`) is a URL only
//!    when the scheme is one of [`LOADABLE_SCHEMES`] and the text parses as a URL. Otherwise it is
//!    a search for the literal text, unless it holds a password (rule 4). A colon followed by a
//!    port number (`localhost:8080`, `example.org:8080/docs`), or by nothing because the port is
//!    still to be typed (`localhost:`), does not make a scheme, and neither does the colon of
//!    rule 4.
//! 3. Text with whitespace inside is a search, unless it starts with a loadable scheme and `//`
//!    (`file:///home/chris/My Documents/plan.pdf`) or holds a password (rule 4).
//! 4. Text holds a password when one of its words, the runs of text between whitespace, has the
//!    shape `user:password@host`, with or without a scheme and slashes in front
//!    (`chris:secret@example.org`, `ftp://chris:secret@example.org`, `//chris:secret@example.org`).
//!    The password is what stands between the first colon and the last at sign before the first
//!    `/`, `\`, `?` or `#`, and is not empty; the user name may be. A word also holds a password
//!    when a colon stands before its last at sign with text in between (`alice:pa/ss@intranet`),
//!    unless that colon ends a scheme the browser knows or one that two slashes follow; behind
//!    such a scheme only what follows it is looked at. Text that holds a password is
//!    never a search, which would hand the password to the search engine: when it is not loaded,
//!    the result is [`Destination::Empty`] and nothing is sent anywhere
//!    (`chris:secret@example.org is down`, `https://chris:secret@example.org:x`,
//!    `ftp://chris:secret@example.org`, `mailto:chris:secret@example.org`). A password is only
//!    looked for inside one word, so `fatal: could not read from git@github.com` and
//!    `chris:my secret@example.org` are searches. Text with whitespace that holds a password is
//!    never loaded either, not even behind a loadable scheme (`https://chris:secret@example.org/ x`).
//!
//!    Text that is one such word with no scheme in front loads as `https`, exactly as if
//!    `https://` had been typed in front, where the parser skips the `//` such a word may start
//!    with. That holds for names rule 5 refuses (`chris:secret@nas`) and for local names and IP
//!    addresses, so a guessed scheme never sends a password unencrypted. It is not loaded when
//!    it is no URL even with `https://` in front (`chris:secret@`), or when its host is an IPv4
//!    address not written as four decimal numbers without leading zeros (`chris:secret@127.1`,
//!    `chris:secret@010.0.0.1`), or when the sign-in details hold more than one colon
//!    (`view-source:chris:secret@example.org`): the first word is then a scheme, not a user name.
//!    With one colon, the word before it is a scheme instead of a user name only when it is one of
//!    [`LOADABLE_SCHEMES`] or [`SEARCHED_SCHEMES`], so `mailto:chris@example.org` stays a search.
//! 5. A bare host, with or without a port, path, query and fragment, is a URL. A host is
//!    `localhost` or a name under it, an IPv4 address written as four decimal numbers without
//!    leading zeros, a bracketed IPv6 address, or a name with a dot in it. Local names and IP
//!    addresses get `http`, every other name gets `https`. A local name or IP address that only
//!    the URL parser finds in the text (`localhost` behind a zero-width space or before a NUL
//!    byte) does not count as one. Sign-in details without a password (`name@example.org`) are
//!    not accepted without a scheme, so an email address is a search.
//! 6. Everything else is a search.
//!
//! Whatever the rules decide, [`resolve`] never returns a URL to load whose scheme is outside
//! [`LOADABLE_SCHEMES`].

use std::fmt;
use std::net::Ipv4Addr;

use url::{Host, Position, Url};

/// The only schemes the browser asks the engine to load, whether the URL was typed or restored.
pub const LOADABLE_SCHEMES: [&str; 4] = ["http", "https", "file", "about"];

/// Schemes that are never loaded, yet are read as a scheme where a user name could stand:
/// `mailto:chris@example.org` is an email address to search for, not the user `mailto` signing
/// in.
// ponytail: a fixed list. Any other word before `:password@host` is a user name, so
// `sip:alice@example.org` loads as https, and a user who is really called `data` gets a search.
// Grow the list if either bites.
pub const SEARCHED_SCHEMES: [&str; 5] = ["javascript", "data", "vbscript", "blob", "mailto"];

/// Where a [`SearchTemplate`] puts the percent-encoded query.
pub const QUERY_PLACEHOLDER: &str = "{query}";

/// The search engine used when the caller has not chosen one.
pub const DEFAULT_SEARCH_TEMPLATE: &str = "https://duckduckgo.com/?q={query}";

const SECURE_SCHEME: &str = "https";
const PLAIN_SCHEME: &str = "http";
const LOCAL_NAME: &str = "localhost";
/// What stands in front of the sign-in details and host, behind a scheme or with none typed.
const AUTHORITY_START: &str = "//";
/// What ends the host and port. The parser reads a backslash as a slash in web URLs.
const AUTHORITY_END: [char; 4] = ['/', '\\', '?', '#'];
/// What the parser reads as a slash in web URLs.
const SLASHES: [char; 2] = ['/', '\\'];
/// What ends the path: the query starts at `?`, the fragment at `#`.
const PATH_END: [char; 2] = ['?', '#'];

/// What typed text stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// Nothing was typed, so there is nowhere to go.
    Empty,
    /// A page to load as typed.
    Url(Url),
    /// The search engine's results page for the typed text.
    Search(Url),
}

/// Decides what typed text stands for, by the rules in the module documentation.
pub fn resolve(text: &str, search_template: &SearchTemplate) -> Destination {
    let text = text.trim();
    if text.is_empty() {
        return Destination::Empty;
    }
    let has_whitespace = text.contains(char::is_whitespace);
    if has_whitespace && holds_password(text) {
        return Destination::Empty;
    }
    match typed_url(text).filter(is_loadable) {
        Some(url) => Destination::Url(url),
        None if holds_password(text) => Destination::Empty,
        None => Destination::Search(search_template.search_url(text)),
    }
}

/// Whether a search for the text would hand a password to the search engine: one of its words
/// has the shape `user:password@host`, with or without a scheme in front.
pub fn holds_password(text: &str) -> bool {
    text.split_whitespace().any(has_password)
}

/// The URL without its user name and password: what the browser keeps of an address, so that
/// neither reaches the session file. A token is often put where the user name goes, so both go.
pub fn without_sign_in(url: &Url) -> Url {
    let mut kept = url.clone();
    // Both setters refuse only a URL that cannot hold a sign-in part, which has none to drop.
    let _ = kept.set_username("");
    let _ = kept.set_password(None);
    kept
}

/// The short form of a URL for the address bar: the host without one leading `www.`, plus the
/// port when the URL names one. A URL without a host, such as `about:blank`, is shown whole.
pub fn short_form(url: &Url) -> String {
    let Some(host) = url.host_str() else {
        return url.to_string();
    };
    let host = host.strip_prefix("www.").unwrap_or(host);
    match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

/// A search engine's URL with one [`QUERY_PLACEHOLDER`] in its query or fragment, checked so that
/// no typed text can change which site and page the search goes to, and so that the text reads
/// back from the search URL exactly as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchTemplate {
    before_query: String,
    after_query: String,
}

impl SearchTemplate {
    /// Accepts an `http` or `https` URL with one [`QUERY_PLACEHOLDER`] in its query or fragment.
    pub fn parse(template: &str) -> Result<Self, SearchTemplateError> {
        // The parser drops tabs and line breaks, which can join a second placeholder
        // (`{que\try}`), and control characters at either end. Without any of them the template
        // the parser reads is the one that was written.
        if template.contains(|character: char| character.is_ascii_control()) {
            return Err(SearchTemplateError::ControlCharacter);
        }
        let mut parts = template.split(QUERY_PLACEHOLDER);
        let (Some(before_query), Some(after_query), None) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(SearchTemplateError::NotOnePlaceholder);
        };
        let template = SearchTemplate {
            before_query: before_query.to_owned(),
            after_query: after_query.to_owned(),
        };
        template.check_site_is_fixed()?;
        // Behind the site, the placeholder is in the path unless the query or fragment starts
        // before it. Filling it in cannot tell: the parser drops the segment of `/{query}/..`.
        if !template.before_query.contains(PATH_END) {
            return Err(SearchTemplateError::QueryInPath);
        }
        if ends_in_unfinished_escape(&template.before_query) {
            return Err(SearchTemplateError::QueryCompletesEscape);
        }
        Ok(template)
    }

    /// The results page for `query`.
    pub fn search_url(&self, query: &str) -> Url {
        // ponytail: the URL parser refuses text over 4 GiB, which panics here. Cap the query
        // length if typed text can ever be that long.
        Url::parse(&self.filled_with(query))
            .expect("a checked template filled with an encoded query is a URL")
    }

    fn filled_with(&self, query: &str) -> String {
        format!(
            "{}{}{}",
            self.before_query,
            percent_encode(query),
            self.after_query
        )
    }

    /// Fills in two different queries. If the scheme, sign-in details, host and port come out the
    /// same for both, the placeholder sits behind them, where an encoded query cannot reach them.
    fn check_site_is_fixed(&self) -> Result<(), SearchTemplateError> {
        let [first, second] = ["a", "b"].map(|probe| Url::parse(&self.filled_with(probe)));
        let (Ok(first), Ok(second)) = (first, second) else {
            return Err(SearchTemplateError::NotAWebUrl);
        };
        if !matches!(first.scheme(), "http" | "https") {
            return Err(SearchTemplateError::NotAWebUrl);
        }
        let site = &first[..Position::BeforePath];
        // The parser decodes the host, so `%7Bquery%7D` there comes out as a placeholder that
        // nothing fills in.
        if site != &second[..Position::BeforePath] || site.contains(QUERY_PLACEHOLDER) {
            return Err(SearchTemplateError::QueryChangesSite);
        }
        Ok(())
    }
}

impl Default for SearchTemplate {
    fn default() -> Self {
        SearchTemplate::parse(DEFAULT_SEARCH_TEMPLATE)
            .expect("the default search template is valid")
    }
}

/// Why a search template was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchTemplateError {
    /// The template contains a tab, a line break or another ASCII control character.
    ControlCharacter,
    /// The placeholder is missing or appears more than once.
    NotOnePlaceholder,
    /// The template is not an `http` or `https` URL.
    NotAWebUrl,
    /// The placeholder sits in the scheme, the sign-in details, the host or the port.
    QueryChangesSite,
    /// The placeholder sits in the path.
    QueryInPath,
    /// A `%`, alone or with one hex digit, stands right before the placeholder, where the first
    /// characters of a query would turn it into a percent escape.
    QueryCompletesEscape,
}

impl fmt::Display for SearchTemplateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ControlCharacter => formatter.write_str(
                "a search template must not contain a tab, a line break or another control character",
            ),
            Self::NotOnePlaceholder => write!(
                formatter,
                "a search template needs {QUERY_PLACEHOLDER} exactly once"
            ),
            Self::NotAWebUrl => {
                formatter.write_str("a search template must be an http or https URL")
            }
            Self::QueryChangesSite => write!(
                formatter,
                "a search template needs {QUERY_PLACEHOLDER} after its path, not before it"
            ),
            Self::QueryInPath => write!(
                formatter,
                "a search template needs {QUERY_PLACEHOLDER} in its query or fragment, not its path"
            ),
            Self::QueryCompletesEscape => write!(
                formatter,
                "{QUERY_PLACEHOLDER} must not follow half a percent escape in a search template"
            ),
        }
    }
}

impl std::error::Error for SearchTemplateError {}

/// Whether the browser may ask the engine to load the URL.
pub fn is_loadable(url: &Url) -> bool {
    LOADABLE_SCHEMES.contains(&url.scheme())
}

/// Whether the word has the shape `user:password@host`, with or without a scheme and slashes in
/// front, or holds that shape behind a slash anywhere in it, as in
/// `view-source:https://alice:secret@example.org/` or `view-source:https:/alice:secret@example.org`.
fn has_password(word: &str) -> bool {
    has_password_without_scheme(word)
        || scheme_and_rest(word).is_some_and(|(_, after_scheme)| {
            // The parser skips the slashes between a scheme and the sign-in details, however many.
            starts_with_password(after_scheme.trim_start_matches(SLASHES))
        })
        || behind_slashes(word).any(starts_with_password)
        || has_password_with_a_slash(word)
}

/// Whether a colon stands before the word's last `@` with text in between, as in
/// `alice:pa/ss@intranet`: the URL parser would end the host at the slash and see no password,
/// yet that is what was typed. Only what follows the last colon with two slashes behind it is
/// looked at, or else what follows a scheme the browser knows, so `ftp://chris@example.org`,
/// `view-source:https://chris@example.org` and `mailto:chris@example.org` stay searches.
fn has_password_with_a_slash(word: &str) -> bool {
    let after_scheme = after_last_authority_start(word)
        .or_else(|| {
            scheme_and_rest(word)
                .filter(|(scheme, _)| is_known_scheme(scheme))
                .map(|(_, rest)| rest)
        })
        .unwrap_or(word);
    let Some((sign_in, _)) = after_scheme.rsplit_once('@') else {
        return false;
    };
    sign_in
        .rsplit_once(':')
        .is_some_and(|(_, password)| !password.is_empty())
}

/// What follows each slash in the word, the slashes that follow it left out too.
fn behind_slashes(word: &str) -> impl Iterator<Item = &str> {
    word.match_indices(SLASHES)
        .map(|(start, _)| word[start..].trim_start_matches(SLASHES))
}

/// Whether the word has the shape `user:password@host` with no scheme in front, behind `//` or
/// not: what stands before the first colon is a user name unless it is a scheme the browser knows.
fn has_password_without_scheme(word: &str) -> bool {
    let starts_with_known_scheme =
        scheme_and_rest(word).is_some_and(|(scheme, _)| is_known_scheme(scheme));
    !starts_with_known_scheme && starts_with_password(without_authority_start(word))
}

/// The word without the `//` it may start with when no scheme is typed in front.
fn without_authority_start(word: &str) -> &str {
    word.strip_prefix(AUTHORITY_START).unwrap_or(word)
}

/// The scheme the word starts with and what follows its colon.
fn scheme_and_rest(word: &str) -> Option<(&str, &str)> {
    // The parser drops control characters in front of a scheme, so `\u{1}mailto:` is one too.
    let (name, rest) = word
        .trim_start_matches(|character: char| character < ' ')
        .split_once(':')?;
    is_scheme_name(name).then_some((name, rest))
}

/// What follows the last colon that has two slashes behind it, the slashes left out.
fn after_last_authority_start(word: &str) -> Option<&str> {
    word.rmatch_indices(':')
        .map(|(colon, _)| &word[colon + 1..])
        .find(|after_colon| starts_with_two_slashes(after_colon))
        .map(|after_colon| after_colon.trim_start_matches(SLASHES))
}

fn starts_with_two_slashes(text: &str) -> bool {
    let mut characters = text.chars();
    characters
        .by_ref()
        .take(2)
        .filter(|character| SLASHES.contains(character))
        .count()
        == 2
}

fn is_known_scheme(scheme: &str) -> bool {
    LOADABLE_SCHEMES
        .iter()
        .chain(&SEARCHED_SCHEMES)
        .any(|known| scheme.eq_ignore_ascii_case(known))
}

fn is_scheme_name(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_alphabetic())
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "+-.".contains(character))
}

fn starts_with_password(text: &str) -> bool {
    typed_sign_in(text)
        .and_then(|(sign_in, _)| sign_in.split_once(':'))
        .is_some_and(|(_, password)| !password.is_empty())
}

/// The sign-in details and the host with its port, split where the URL parser splits them.
fn typed_sign_in(text: &str) -> Option<(&str, &str)> {
    typed_authority(text).rsplit_once('@')
}

fn typed_authority(text: &str) -> &str {
    text.split(AUTHORITY_END).next().unwrap_or_default()
}

/// What `https://` in front of a word with a password gives, unless that is no URL or its host
/// is an IPv4 address in a form the parser rewrites.
fn password_url(word: &str) -> Option<Url> {
    let word = without_authority_start(word);
    let (sign_in, typed_host_and_port) = typed_sign_in(word)?;
    // `scheme:user:password@host`: a user name never stands in front of a scheme.
    if sign_in.matches(':').count() > 1 {
        return None;
    }
    let url = Url::parse(&format!("{SECURE_SCHEME}://{word}")).ok()?;
    match url.host() {
        Some(Host::Ipv4(address)) => {
            is_typed_as_written(address, typed_host(typed_host_and_port)).then_some(url)
        }
        _ => Some(url),
    }
}

fn typed_url(text: &str) -> Option<Url> {
    let is_one_word = !text.contains(char::is_whitespace);
    if is_one_word && has_password_without_scheme(text) {
        return password_url(text);
    }
    if let Some(after_scheme) = after_typed_scheme(text) {
        // `file: not found` is a question, `file:///home/chris/My Documents` is an address.
        if !is_one_word && !after_scheme.starts_with("//") {
            return None;
        }
        return Url::parse(text).ok();
    }
    if !is_one_word {
        return None;
    }
    bare_host_url(text)
}

/// What follows the scheme and colon the text starts with, if it starts with one.
fn after_typed_scheme(text: &str) -> Option<&str> {
    let (name, rest) = text.split_once(':')?;
    (is_scheme_name(name) && !starts_with_port(rest)).then_some(rest)
}

fn starts_with_port(text: &str) -> bool {
    let digits = text.split(AUTHORITY_END).next().unwrap_or_default();
    let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    // Nothing after the colon is a port still to be typed. Calling it a scheme would turn
    // `localhost:` into a search halfway through typing `localhost:8080`.
    is_number || text.is_empty()
}

fn bare_host_url(text: &str) -> Option<Url> {
    let typed_authority = typed_authority(text);
    // Without this the parser would skip leading slashes and take the first path segment as the
    // host, or take what stands before an at sign as sign-in details.
    if typed_authority.is_empty() || typed_authority.contains('@') {
        return None;
    }
    // Which scheme a host gets is only known once the parser has said what kind of host it is.
    let parsed = Url::parse(&format!("{SECURE_SCHEME}://{text}")).ok()?;
    let scheme = bare_host_scheme(parsed.host()?, typed_authority)?;
    Url::parse(&format!("{scheme}://{text}")).ok()
}

/// The scheme a bare host gets, or `None` where the parser found a host in text that a person
/// would not mean as one.
fn bare_host_scheme(host: Host<&str>, typed_authority: &str) -> Option<&'static str> {
    let typed_host = typed_host(typed_authority);
    match host {
        Host::Domain(name) => {
            // A full name may end in the dot of the DNS root.
            let unrooted_name = name.strip_suffix('.').unwrap_or(name);
            // The parser also finds `localhost` behind invisible characters, percent escapes and
            // full-width letters. Only the name as the parser writes it back was typed as a local
            // name.
            // ponytail: so `bücher.localhost` gets https, because the parser writes it back as
            // `xn--bcher-kva.localhost`. Compare label by label if that bites.
            if is_local_name(unrooted_name) && typed_host.eq_ignore_ascii_case(name) {
                Some(PLAIN_SCHEME)
            } else if is_dotted_name(unrooted_name) {
                Some(SECURE_SCHEME)
            } else {
                None
            }
        }
        // Any other number is far more often one someone wants to search for.
        Host::Ipv4(address) => is_typed_as_written(address, typed_host).then_some(PLAIN_SCHEME),
        // The parser drops control characters at the end of the text, also behind the bracket.
        Host::Ipv6(_) => {
            (typed_host.starts_with('[') && typed_host.ends_with(']')).then_some(PLAIN_SCHEME)
        }
    }
}

/// Whether the host was typed as four decimal numbers without leading zeros. The parser also
/// reads `1.5`, `12345` and `1.2.3.0x` as IPv4 addresses, and `010` as the octal number 8; only
/// the address as the parser writes it back was typed that way.
fn is_typed_as_written(address: Ipv4Addr, typed_host: &str) -> bool {
    typed_host == address.to_string()
}

/// The typed authority without its port, or whole when no port number ends it.
fn typed_host(typed_authority: &str) -> &str {
    match typed_authority.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => host,
        _ => typed_authority,
    }
}

fn is_local_name(name: &str) -> bool {
    name.strip_suffix(LOCAL_NAME)
        .is_some_and(|parent| parent.is_empty() || parent.ends_with('.') && is_dotted_name(name))
}

// ponytail: any name with a dot counts as a host, so `readme.md` is loaded, not searched. Check
// the last label against the public suffix list if that bites.
fn is_dotted_name(name: &str) -> bool {
    name.contains('.') && name.split('.').all(|label| !label.is_empty())
}

/// Whether the text ends in a `%` with fewer than two hex digits after it. A query put behind it
/// would be read as the rest of the escape: `%` and `41` decode as `A`.
fn ends_in_unfinished_escape(text: &str) -> bool {
    text.rsplit_once('%').is_some_and(|(_, after_percent)| {
        after_percent.len() < 2 && after_percent.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

/// Encodes every byte except letters, digits and `-._~`, so the result is safe in a query and a
/// fragment alike.
fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(text: &str) -> Destination {
        resolve(text, &SearchTemplate::default())
    }

    #[test]
    fn without_sign_in_drops_the_user_name_and_the_password_only() {
        let kept = |url: &str| without_sign_in(&Url::parse(url).unwrap()).to_string();

        assert_eq!(
            kept("https://alice:hunter2@a.test:8443/p?q#f"),
            "https://a.test:8443/p?q#f"
        );
        assert_eq!(kept("https://token@a.test/"), "https://a.test/");
        assert_eq!(kept("https://:hunter2@a.test/"), "https://a.test/");
        assert_eq!(
            kept("https://a.test/@alice:hunter2"),
            "https://a.test/@alice:hunter2"
        );
        assert_eq!(kept("file:///home/alice/notes"), "file:///home/alice/notes");
        assert_eq!(kept("about:blank"), "about:blank");
    }

    fn loads(url: &str) -> Destination {
        Destination::Url(Url::parse(url).unwrap())
    }

    /// The default engine's results page for a query that is already percent-encoded.
    fn searches(encoded_query: &str) -> Destination {
        let url = format!("https://duckduckgo.com/?q={encoded_query}");
        Destination::Search(Url::parse(&url).unwrap())
    }

    fn template_error(template: &str) -> SearchTemplateError {
        SearchTemplate::parse(template).unwrap_err()
    }

    /// The text a percent-encoded text stands for. Panics on a `%` that starts no escape.
    fn percent_decoded(encoded: &str) -> String {
        let mut decoded = Vec::new();
        let mut rest = encoded.as_bytes();
        while let [first, after_first @ ..] = rest {
            if *first != b'%' {
                decoded.push(*first);
                rest = after_first;
                continue;
            }
            let (hex, after_escape) = after_first.split_at(2);
            assert!(hex.iter().all(u8::is_ascii_hexdigit), "{encoded}");
            let hex = std::str::from_utf8(hex).unwrap();
            decoded.push(u8::from_str_radix(hex, 16).unwrap());
            rest = after_escape;
        }
        String::from_utf8(decoded).unwrap()
    }

    #[test]
    fn nothing_typed_is_empty() {
        for text in ["", " ", "\t\n ", "\u{3000}"] {
            assert_eq!(resolved(text), Destination::Empty, "{text:?}");
        }
    }

    #[test]
    fn a_full_url_loads_as_typed() {
        assert_eq!(
            resolved("https://github.com/chris/browser/pulls?q=is%3Aopen#top"),
            loads("https://github.com/chris/browser/pulls?q=is%3Aopen#top")
        );
        assert_eq!(resolved("http://example.org"), loads("http://example.org/"));
        assert_eq!(
            resolved("HTTPS://Example.ORG/Path"),
            loads("https://example.org/Path")
        );
    }

    #[test]
    fn a_typed_scheme_keeps_hosts_that_a_bare_word_would_not_get() {
        assert_eq!(resolved("http://nas/"), loads("http://nas/"));
        assert_eq!(
            resolved("https://localhost:8443"),
            loads("https://localhost:8443/")
        );
        assert_eq!(
            resolved("https://chris:secret@example.org/"),
            loads("https://chris:secret@example.org/")
        );
    }

    #[test]
    fn a_url_with_a_scheme_may_have_spaces_after_the_host() {
        assert_eq!(
            resolved("https://example.org/my notes"),
            loads("https://example.org/my%20notes")
        );
        assert_eq!(
            resolved("file:///home/chris/My Documents/plan.pdf"),
            loads("file:///home/chris/My%20Documents/plan.pdf")
        );
    }

    #[test]
    fn a_loadable_scheme_that_does_not_parse_is_a_search() {
        assert_eq!(resolved("http://"), searches("http%3A%2F%2F"));
        assert_eq!(
            resolved("https://example.org is down"),
            searches("https%3A%2F%2Fexample.org%20is%20down")
        );
        assert_eq!(
            resolved("http: what is it"),
            searches("http%3A%20what%20is%20it")
        );
        assert_eq!(
            resolved("file: not found"),
            searches("file%3A%20not%20found")
        );
        assert_eq!(
            resolved("about:time travel"),
            searches("about%3Atime%20travel")
        );
    }

    #[test]
    fn file_and_about_urls_load() {
        assert_eq!(resolved("file:///etc/hosts"), loads("file:///etc/hosts"));
        assert_eq!(resolved("about:blank"), loads("about:blank"));
    }

    #[test]
    fn a_bare_host_gets_https() {
        assert_eq!(resolved("example.org"), loads("https://example.org/"));
        assert_eq!(resolved("Example.ORG"), loads("https://example.org/"));
        assert_eq!(
            resolved("www.example.org."),
            loads("https://www.example.org./")
        );
    }

    #[test]
    fn a_bare_host_keeps_its_path_query_and_fragment() {
        assert_eq!(
            resolved("github.com/chris/browser?tab=readme#install"),
            loads("https://github.com/chris/browser?tab=readme#install")
        );
        assert_eq!(resolved("servo.org/blog"), loads("https://servo.org/blog"));
        assert_eq!(
            resolved("mastodon.social/@chris"),
            loads("https://mastodon.social/@chris")
        );
        assert_eq!(
            resolved("en.wikipedia.org/wiki/Help:Contents"),
            loads("https://en.wikipedia.org/wiki/Help:Contents")
        );
    }

    #[test]
    fn a_bare_host_keeps_its_port() {
        assert_eq!(
            resolved("example.org:8080"),
            loads("https://example.org:8080/")
        );
        assert_eq!(
            resolved("example.org:8080/docs"),
            loads("https://example.org:8080/docs")
        );
        assert_eq!(resolved("example.org:443"), loads("https://example.org/"));
        assert_eq!(
            resolved("example.org:8080\\docs"),
            loads("https://example.org:8080/docs")
        );
    }

    #[test]
    fn localhost_gets_http() {
        assert_eq!(resolved("localhost"), loads("http://localhost/"));
        assert_eq!(resolved("localhost:8080"), loads("http://localhost:8080/"));
        assert_eq!(
            resolved("LocalHost:3000/admin"),
            loads("http://localhost:3000/admin")
        );
        assert_eq!(resolved("localhost:443"), loads("http://localhost:443/"));
        assert_eq!(resolved("localhost:80"), loads("http://localhost/"));
        assert_eq!(
            resolved("app.localhost:3000"),
            loads("http://app.localhost:3000/")
        );
        assert_eq!(resolved("localhost."), loads("http://localhost./"));
    }

    #[test]
    fn a_colon_with_the_port_still_to_be_typed_keeps_the_host() {
        assert_eq!(resolved("localhost:"), loads("http://localhost/"));
        assert_eq!(resolved("example.org:"), loads("https://example.org/"));
        assert_eq!(resolved("127.0.0.1:"), loads("http://127.0.0.1/"));
    }

    #[test]
    fn a_name_that_only_ends_like_localhost_is_not_local() {
        assert_eq!(resolved("notlocalhost"), searches("notlocalhost"));
        assert_eq!(
            resolved("notlocalhost.org"),
            loads("https://notlocalhost.org/")
        );
    }

    #[test]
    fn text_the_parser_only_reads_as_a_local_host_never_gets_http() {
        // The parser drops invisible characters and control characters at the end, decodes
        // percent escapes and reads full-width characters as plain ones.
        for text in [
            "\u{200b}localhost",
            "\u{feff}localhost",
            "localhost\u{200b}",
            "local\u{ad}host",
            "localhost\u{0}",
            "ｌocalhost",
            "localhost。",
            "%6cocalhost",
            "\u{200b}localhost:8080/admin",
            "[::1]\u{0}",
            "[::1]:8080\u{1}",
            "127.0.0.1:8080\u{0}",
        ] {
            assert!(
                matches!(resolved(text), Destination::Search(_)),
                "{text:?} gives {:?}",
                resolved(text)
            );
        }
        assert_eq!(
            resolved("\u{200b}app.localhost:3000"),
            loads("https://app.localhost:3000/")
        );
        assert_eq!(resolved("app。localhost"), loads("https://app.localhost/"));
    }

    #[test]
    fn an_ipv4_address_gets_http() {
        assert_eq!(resolved("127.0.0.1"), loads("http://127.0.0.1/"));
        assert_eq!(
            resolved("192.168.1.10:8006/status?full=1"),
            loads("http://192.168.1.10:8006/status?full=1")
        );
    }

    #[test]
    fn a_number_that_is_not_four_decimal_parts_is_a_search() {
        for number in ["12345", "1.5", "3.14", "1.2.3", "0x7f.1", "010.0.0.1"] {
            assert_eq!(resolved(number), searches(number), "{number}");
        }
    }

    #[test]
    fn an_ipv4_address_with_more_than_its_four_decimal_numbers_is_a_search() {
        for number in [
            "1.2.3.00",
            "1.2.3.01",
            "1.2.3.0x",
            "127.000.000.001",
            "1.2.3.4.",
        ] {
            assert_eq!(resolved(number), searches(number), "{number}");
        }
        assert_eq!(resolved("1.2.3.00:8080"), searches("1.2.3.00%3A8080"));
        assert_eq!(resolved("1.2.3.0:8080"), loads("http://1.2.3.0:8080/"));
    }

    #[test]
    fn an_ipv4_part_with_a_leading_zero_is_a_search() {
        for address in [
            "010.0.0.1",
            "10.00.0.1",
            "10.0.01.1",
            "10.0.0.01",
            "00.0.0.0",
            "0127.0.0.1",
            "192.168.001.010",
        ] {
            assert_eq!(resolved(address), searches(address), "{address}");
        }
        assert_eq!(resolved("10.0.0.01:8080"), searches("10.0.0.01%3A8080"));
        assert_eq!(resolved("010.0.0.1/admin"), searches("010.0.0.1%2Fadmin"));
        assert_eq!(
            resolved("10.0.01.1?full=1"),
            searches("10.0.01.1%3Ffull%3D1")
        );
    }

    #[test]
    fn an_ipv4_part_that_is_zero_or_ends_in_zero_keeps_the_address() {
        assert_eq!(resolved("0.0.0.0"), loads("http://0.0.0.0/"));
        assert_eq!(resolved("10.0.0.100"), loads("http://10.0.0.100/"));
        assert_eq!(resolved("10.0.0.1:080"), loads("http://10.0.0.1/"));
    }

    #[test]
    fn a_bracketed_ipv6_address_gets_http() {
        assert_eq!(resolved("[::1]"), loads("http://[::1]/"));
        assert_eq!(
            resolved("[::1]:8080/health"),
            loads("http://[::1]:8080/health")
        );
        assert_eq!(resolved("[2001:db8::1]"), loads("http://[2001:db8::1]/"));
    }

    #[test]
    fn an_ipv6_address_without_brackets_is_a_search() {
        assert_eq!(resolved("::1"), searches("%3A%3A1"));
        assert_eq!(resolved("fe80::1"), searches("fe80%3A%3A1"));
    }

    #[test]
    fn an_international_name_loads_in_its_encoded_form() {
        assert_eq!(
            resolved("bücher.example"),
            loads("https://xn--bcher-kva.example/")
        );
        assert_eq!(
            resolved("例え.テスト/道"),
            loads("https://xn--r8jz45g.xn--zckzah/%E9%81%93")
        );
        assert_eq!(resolved("example。org"), loads("https://example.org/"));
    }

    #[test]
    fn text_with_spaces_is_a_search() {
        assert_eq!(
            resolved("train amsterdam berlin friday"),
            searches("train%20amsterdam%20berlin%20friday")
        );
        assert_eq!(
            resolved("example.org is down"),
            searches("example.org%20is%20down")
        );
        assert_eq!(
            resolved("example.org/my notes"),
            searches("example.org%2Fmy%20notes")
        );
        assert_eq!(resolved("servo\tembedding"), searches("servo%09embedding"));
        assert_eq!(
            resolved("servo\u{3000}embedding"),
            searches("servo%E3%80%80embedding")
        );
    }

    #[test]
    fn a_single_word_without_a_dot_is_a_search() {
        for word in ["serv", "Rust", "nas", "c-3po"] {
            assert_eq!(resolved(word), searches(word), "{word}");
        }
    }

    #[test]
    fn text_that_only_looks_like_a_host_to_the_parser_is_a_search() {
        assert_eq!(resolved("hello."), searches("hello."));
        assert_eq!(resolved(".hidden"), searches(".hidden"));
        assert_eq!(resolved("wait..what"), searches("wait..what"));
        assert_eq!(resolved(".."), searches(".."));
        assert_eq!(resolved("what?"), searches("what%3F"));
        assert_eq!(resolved("and/or"), searches("and%2For"));
        assert_eq!(resolved("#rust"), searches("%23rust"));
        assert_eq!(resolved("/etc/hosts"), searches("%2Fetc%2Fhosts"));
        assert_eq!(
            resolved("//example.org/a"),
            searches("%2F%2Fexample.org%2Fa")
        );
        assert_eq!(
            resolved("\\\\nas.lan\\share"),
            searches("%5C%5Cnas.lan%5Cshare")
        );
        assert_eq!(resolved("example.org:x"), searches("example.org%3Ax"));
        assert_eq!(resolved("about:"), searches("about%3A"));
        assert_eq!(resolved("localhost:99999"), searches("localhost%3A99999"));
        assert_eq!(resolved(".localhost"), searches(".localhost"));
        assert_eq!(resolved("app..localhost"), searches("app..localhost"));
    }

    #[test]
    fn sign_in_details_without_a_password_are_a_search() {
        assert_eq!(
            resolved("chris@example.org"),
            searches("chris%40example.org")
        );
        assert_eq!(resolved("@example.org"), searches("%40example.org"));
        assert_eq!(
            resolved("chris:@example.org"),
            searches("chris%3A%40example.org")
        );
        assert_eq!(resolved(":@example.org"), searches("%3A%40example.org"));
        assert_eq!(
            resolved("git@github.com:chris/browser.git"),
            searches("git%40github.com%3Achris%2Fbrowser.git")
        );
    }

    #[test]
    fn sign_in_details_with_a_password_load_as_if_https_were_typed_in_front() {
        assert_eq!(
            resolved("chris:secret@example.org"),
            loads("https://chris:secret@example.org/")
        );
        for text in [
            "chris:secret@example.org",
            "chris:1234@example.org",
            "Chris:Secret@Example.ORG",
            "chris:secret@example.org:8080/inbox?unread=1#top",
            "chris:secret@example.org/@chris",
            "chris:p%40ss@example.org",
            "chris:p@ss@example.org",
            ":secret@example.org",
            "example.org:8080@other.example",
            "sip:alice@example.org",
            "chris:sec\u{1}ret@bücher.example",
            "a:b@c",
            "chris:secret@nas",
            "user:pass@host/x",
            "user:pass@host:8080",
        ] {
            let with_scheme = format!("https://{text}");
            assert_eq!(resolved(text), resolved(&with_scheme), "{text}");
            let Destination::Url(url) = resolved(text) else {
                panic!("{text} is not loaded");
            };
            assert_eq!(url.scheme(), "https", "{text}");
            assert!(url.password().is_some(), "{text}");
        }
        assert_eq!(
            resolved("  chris:secret@example.org\n"),
            loads("https://chris:secret@example.org/")
        );
    }

    #[test]
    fn a_password_gets_https_for_local_names_and_ip_addresses_too() {
        assert_eq!(
            resolved("chris:secret@localhost:8080"),
            loads("https://chris:secret@localhost:8080/")
        );
        assert_eq!(
            resolved("chris:secret@app.localhost"),
            loads("https://chris:secret@app.localhost/")
        );
        assert_eq!(
            resolved("chris:secret@192.168.1.10/status"),
            loads("https://chris:secret@192.168.1.10/status")
        );
        assert_eq!(
            resolved("chris:secret@[::1]:8080"),
            loads("https://chris:secret@[::1]:8080/")
        );
    }

    #[test]
    fn a_password_before_an_ipv4_address_not_typed_as_four_decimal_numbers_goes_nowhere() {
        for host in [
            "127.1",
            "0x7f.0.0.1",
            "010.0.0.1",
            "12345",
            "1.5",
            "10.0.0.01:8080",
            "127.0.0.1.",
            "%31.2.3.4",
            "１.2.3.4/status",
        ] {
            let text = format!("chris:secret@{host}");
            assert_eq!(resolved(&text), Destination::Empty, "{text}");
            let with_scheme = format!("https://{text}");
            assert_eq!(
                resolved(&with_scheme),
                Destination::Url(Url::parse(&with_scheme).unwrap())
            );
        }
        assert_eq!(
            resolved("chris:secret@10.0.0.1:080"),
            loads("https://chris:secret@10.0.0.1:80/")
        );
        assert_eq!(
            resolved("chris:secret@0.0.0.0"),
            loads("https://chris:secret@0.0.0.0/")
        );
    }

    #[test]
    fn a_password_behind_two_slashes_and_no_scheme_is_never_searched_for() {
        assert_eq!(resolved("//a:b@c.com"), loads("https://a:b@c.com/"));
        for text in [
            "//a:b@c.com",
            "//user:pw@example.com/inbox?unread=1",
            "//:secret@example.org",
            "//chris:secret@localhost:8080",
            "//chris:secret@127.0.0.1",
            "//mailto:secret@example.org",
        ] {
            let with_scheme = format!("https://{text}");
            assert_eq!(resolved(text), resolved(&with_scheme), "{text}");
            let Destination::Url(url) = resolved(text) else {
                panic!("{text} is not loaded");
            };
            assert_eq!(url.scheme(), "https", "{text}");
            assert!(url.password().is_some(), "{text}");
        }
        for text in [
            "//chris:secret@127.1",
            "//chris:secret@010.0.0.1",
            "//chris:secret@",
            "//chris:secret@example.org:x",
            "see //chris:secret@example.org",
            "//chris:secret@example.org is down",
        ] {
            assert_eq!(resolved(text), Destination::Empty, "{text:?}");
        }
        assert_eq!(
            resolved("//chris@example.org"),
            searches("%2F%2Fchris%40example.org")
        );
        assert_eq!(
            resolved("//chris:@example.org"),
            searches("%2F%2Fchris%3A%40example.org")
        );
    }

    #[test]
    fn a_password_before_text_that_is_no_host_goes_nowhere() {
        for text in [
            "chris:secret@",
            "chris:secret@/",
            "chris:secret@example.org:x",
            "chris:secret@example.org:99999",
            "chris:secret@exa<mple.org",
            "chris:secret@::1",
        ] {
            assert_eq!(resolved(text), Destination::Empty, "{text}");
        }
    }

    #[test]
    fn a_password_before_a_host_is_never_searched_for() {
        let users = [
            "", "chris", "Chris.M", "a@b", "c++", "\u{1}x", "ftp", "über",
        ];
        let passwords = ["secret", "1234", "8080", "p:w", "p@w", "%", "\u{0}", "ü"];
        let rewritten_ipv4_address = "1.5";
        let hosts = [
            "example.org",
            "example.org:8080/a",
            "localhost",
            "127.0.0.1",
            "[::1]",
            "nas",
            rewritten_ipv4_address,
            "",
            "example.org:x",
            "..",
            "bücher.example/ä?ö#ü",
        ];
        for user in users {
            for password in passwords {
                for host in hosts {
                    let text = format!("{user}:{password}@{host}");
                    let with_https_in_front = Url::parse(&format!("https://{text}"));
                    match resolved(&text) {
                        Destination::Search(_) => panic!("{text:?} is searched for"),
                        Destination::Empty => assert!(
                            with_https_in_front.is_err()
                                || host == rewritten_ipv4_address
                                || password.contains(':'),
                            "{text:?}"
                        ),
                        Destination::Url(url) => {
                            assert_eq!(url.scheme(), "https", "{text:?}");
                            assert_eq!(Ok(url), with_https_in_front, "{text:?}");
                        }
                    }
                    for scheme in ["https://", "http:", "HTTPS:\\\\", "file://"] {
                        let text = format!("{scheme}{text}");
                        match resolved(&text) {
                            Destination::Search(_) => panic!("{text:?} is searched for"),
                            Destination::Empty => assert!(Url::parse(&text).is_err(), "{text:?}"),
                            Destination::Url(url) => assert_eq!(Ok(url), Url::parse(&text)),
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_password_behind_a_loadable_scheme_in_text_that_is_not_loaded_goes_nowhere() {
        for text in [
            "https://a:b@:",
            "https://a:b@c:99999",
            "http://chris:secret@",
            "https:chris:secret@example.org:x",
            "HTTPS:\\\\chris:secret@exa<mple.org",
            "https://chris:secret@example.org is down",
            "http: chris:secret@example.org",
            "ht\ttps://a:b@:",
            "\u{1}https://a:b@:",
            "file://chris:secret@nas/share",
            "see https://a:b@c:99999 please",
            "see https://chris:secret@example.org",
            "x \u{1}https://a:b@:",
        ] {
            assert_eq!(resolved(text), Destination::Empty, "{text:?}");
        }
    }

    #[test]
    fn a_password_behind_a_word_and_a_colon_goes_nowhere() {
        for text in [
            "view-source:a:b@x",
            "ftp:alice:hunter2@x",
            "x-javascript:alice:hunter2@x",
            "view-source:mailto:alice:hunter2@x",
            "view-source:https:%2F%2Falice:hunter2@intranet/",
            "alice:pass:word@intranet",
        ] {
            assert_eq!(resolved(text), Destination::Empty, "{text:?}");
        }
        assert_eq!(
            resolved("alice:hunter2@intranet"),
            loads("https://alice:hunter2@intranet/")
        );
        assert_eq!(
            resolved("https://alice:pass:word@intranet/"),
            loads("https://alice:pass%3Aword@intranet/")
        );
    }

    #[test]
    fn text_with_whitespace_and_a_password_is_never_loaded() {
        for text in [
            "https://a:b@c/ x",
            "https://alice:hunter2@intranet/ is down",
            "file://alice:hunter2@host/My Documents",
            "https://chris:secret@example.org/my notes",
        ] {
            assert_eq!(resolved(text), Destination::Empty, "{text:?}");
        }
        assert_eq!(
            resolved("https://example.org/a b"),
            loads("https://example.org/a%20b")
        );
    }

    #[test]
    fn a_password_behind_slashes_anywhere_in_a_word_goes_nowhere() {
        for text in [
            "view-source:https://alice:hunter2@intranet/",
            "view-source:HTTPS:\\\\alice:hunter2@intranet",
            "(https://alice:hunter2@example.org)",
            "jar:ftp://alice:hunter2@example.org!/x",
            "wrapped//alice:hunter2@intranet",
            "see view-source:https://alice:hunter2@intranet/",
            "view-source:https:/alice:hunter2@intranet",
            "view-source:https:\\alice:hunter2@intranet",
            "notes/alice:hunter2@intranet",
            "ftp://example.org/chris:secret@home",
            "see example.org/a:b@c",
            "alice:pa/ss@intranet",
            "a:/@d",
            "alice:c/d@host",
        ] {
            assert_eq!(resolved(text), Destination::Empty, "{text:?}");
        }
        assert_eq!(
            resolved("view-source:https://alice@intranet/"),
            searches("view-source%3Ahttps%3A%2F%2Falice%40intranet%2F")
        );
        assert_eq!(
            resolved("notes/alice@intranet"),
            searches("notes%2Falice%40intranet")
        );
        assert_eq!(
            resolved("notes/chris:@example.org"),
            searches("notes%2Fchris%3A%40example.org")
        );
        assert_eq!(
            resolved("mailto:chris@example.org"),
            searches("mailto%3Achris%40example.org")
        );
    }

    #[test]
    fn a_password_behind_a_scheme_that_is_never_loaded_goes_nowhere() {
        for text in [
            "ftp://chris:secret@example.org",
            "ftp://:secret@example.org/pub",
            "FTP:\\\\chris:secret@example.org",
            "ssh://chris:secret@nas:22",
            "view-source://chris:secret@example.org",
            "mailto:chris:secret@example.org",
            "javascript:a:b@example.org",
            "data:a:b@example.org",
            "\u{1}blob:a:b@example.org",
            "see ftp://chris:secret@example.org",
            "ftp://chris:secret@example.org is down",
        ] {
            assert_eq!(resolved(text), Destination::Empty, "{text:?}");
        }
        assert_eq!(
            resolved("ftp://chris@example.org"),
            searches("ftp%3A%2F%2Fchris%40example.org")
        );
        assert_eq!(
            resolved("ftp://chris:@example.org"),
            searches("ftp%3A%2F%2Fchris%3A%40example.org")
        );
    }

    #[test]
    fn a_known_scheme_before_the_colon_is_not_a_user_name() {
        assert_eq!(
            resolved("MailTo:chris@example.org"),
            searches("MailTo%3Achris%40example.org")
        );
        assert_eq!(
            resolved("javascript:alert(1)@example.org"),
            searches("javascript%3Aalert%281%29%40example.org")
        );
        assert_eq!(
            resolved("\u{1}data:x@example.org"),
            searches("%01data%3Ax%40example.org")
        );
        assert_eq!(
            resolved("https:secret@example.org"),
            loads("https://secret@example.org/")
        );
        assert_eq!(
            resolved("http://chris:secret@localhost/"),
            loads("http://chris:secret@localhost/")
        );
    }

    #[test]
    fn text_with_whitespace_and_a_word_with_a_password_goes_nowhere() {
        for text in [
            "u:p@h x",
            "user:pw@a b",
            "chris:secret@example.org is down",
            "chris:secret@example.org/my notes",
            "login chris:secret@example.org",
            "login\tchris:secret@example.org\nplease",
            "try :secret@example.org",
            "java\tscript:a:b@example.org",
        ] {
            assert_eq!(resolved(text), Destination::Empty, "{text:?}");
        }
    }

    #[test]
    fn text_with_whitespace_and_no_word_with_a_password_is_a_search() {
        assert_eq!(
            resolved("fatal: could not read from git@github.com"),
            searches("fatal%3A%20could%20not%20read%20from%20git%40github.com")
        );
        assert_eq!(
            resolved("Re: mail me at bob@example.com"),
            searches("Re%3A%20mail%20me%20at%20bob%40example.com")
        );
        assert_eq!(
            resolved("git@github.com: permission denied"),
            searches("git%40github.com%3A%20permission%20denied")
        );
        assert_eq!(
            resolved("chris:\t@example.org"),
            searches("chris%3A%09%40example.org")
        );
        assert_eq!(
            resolved("mail chris:@example.org"),
            searches("mail%20chris%3A%40example.org")
        );
    }

    #[test]
    fn a_password_with_whitespace_inside_is_not_found() {
        assert_eq!(
            resolved("chris:my secret@example.org"),
            searches("chris%3Amy%20secret%40example.org")
        );
        assert_eq!(
            resolved("chris:sec\tret@example.org"),
            searches("chris%3Asec%09ret%40example.org")
        );
    }

    #[test]
    fn whitespace_around_the_text_is_dropped() {
        assert_eq!(resolved("  example.org \n"), loads("https://example.org/"));
        assert_eq!(
            resolved("\thttps://example.org/a  "),
            loads("https://example.org/a")
        );
        assert_eq!(
            resolved("  servo  embedding  "),
            searches("servo%20%20embedding")
        );
    }

    #[test]
    fn a_scheme_outside_the_allow_list_is_a_search_for_the_literal_text() {
        assert_eq!(
            resolved("javascript:alert(1)"),
            searches("javascript%3Aalert%281%29")
        );
        assert_eq!(
            resolved("JavaScript:alert(1)"),
            searches("JavaScript%3Aalert%281%29")
        );
        assert_eq!(
            resolved("data:text/html,<script>alert(1)</script>"),
            searches("data%3Atext%2Fhtml%2C%3Cscript%3Ealert%281%29%3C%2Fscript%3E")
        );
        assert_eq!(
            resolved("vbscript:msgbox(1)"),
            searches("vbscript%3Amsgbox%281%29")
        );
        assert_eq!(
            resolved("ftp://example.org/"),
            searches("ftp%3A%2F%2Fexample.org%2F")
        );
        assert_eq!(
            resolved("mailto:chris@example.org"),
            searches("mailto%3Achris%40example.org")
        );
        assert_eq!(
            resolved("view-source:https://example.org"),
            searches("view-source%3Ahttps%3A%2F%2Fexample.org")
        );
        assert_eq!(resolved("rust: lifetimes"), searches("rust%3A%20lifetimes"));
    }

    #[test]
    fn a_scheme_the_parser_would_find_behind_ignored_characters_is_a_search() {
        // The parser drops tabs and line breaks inside a URL and control characters before it.
        assert_eq!(
            resolved("java\tscript:alert(1)"),
            searches("java%09script%3Aalert%281%29")
        );
        assert_eq!(
            resolved("java\nscript:alert(1)"),
            searches("java%0Ascript%3Aalert%281%29")
        );
        assert_eq!(
            resolved("\u{1}javascript:alert(1)"),
            searches("%01javascript%3Aalert%281%29")
        );
        assert_eq!(resolved("javascript:1"), searches("javascript%3A1"));
        assert_eq!(
            resolved("javascript:1/alert(1)"),
            searches("javascript%3A1%2Falert%281%29")
        );
    }

    #[test]
    fn no_typed_text_loads_a_scheme_outside_the_allow_list() {
        let schemes = [
            "javascript",
            "JavaScript",
            "java\tscript",
            "j\navascript",
            "data",
            "vbscript",
            "blob",
            "ftp",
            "chrome",
            "ws",
        ];
        let prefixes = [
            "",
            " ",
            "\t",
            "\n",
            "\u{0}",
            "\u{1}\u{1f}",
            "\u{feff}",
            "//",
            "https://",
        ];
        let rests = [
            "alert(1)",
            "//example.org/",
            "1",
            "80/x",
            "text/html,<b>",
            " a",
            "",
        ];
        for scheme in schemes {
            for prefix in prefixes {
                for rest in rests {
                    let text = format!("{prefix}{scheme}:{rest}");
                    if let Destination::Url(url) = resolved(&text) {
                        assert!(is_loadable(&url), "{text:?} loads {url}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_search_query_is_percent_encoded() {
        assert_eq!(resolved("c++"), searches("c%2B%2B"));
        assert_eq!(resolved("100% & more"), searches("100%25%20%26%20more"));
        assert_eq!(resolved("über uns"), searches("%C3%BCber%20uns"));
        assert_eq!(resolved("a-b_c~d"), searches("a-b_c~d"));
    }

    #[test]
    fn the_search_engine_comes_from_the_template() {
        let template =
            SearchTemplate::parse("https://search.example/find?q={query}&lang=en").unwrap();
        assert_eq!(
            resolve("tab groups", &template),
            Destination::Search(
                Url::parse("https://search.example/find?q=tab%20groups&lang=en").unwrap()
            )
        );
    }

    #[test]
    fn a_template_needs_exactly_one_placeholder() {
        assert_eq!(
            template_error("https://search.example/?q="),
            SearchTemplateError::NotOnePlaceholder
        );
        assert_eq!(
            template_error("https://search.example/?q={query}#{query}"),
            SearchTemplateError::NotOnePlaceholder
        );
    }

    #[test]
    fn a_template_with_a_control_character_is_refused() {
        for template in [
            "https://search.example/?q={query}&again={que\try}",
            "https://search.example/?q={query}#{\nquery}",
            "https://search.example/?q=\t{query}",
            "https://search.example/?q={query}\r\n",
            "\u{0}https://search.example/?q={query}",
            "https://search.example/?q={query}\u{1f}",
            "https://search.example/?q={query}&x=\u{7f}",
        ] {
            assert_eq!(
                template_error(template),
                SearchTemplateError::ControlCharacter,
                "{template:?}"
            );
        }
    }

    #[test]
    fn a_template_must_be_a_web_url() {
        for template in [
            "javascript:{query}",
            "data:text/html,{query}",
            "file:///{query}",
            "search.example/?q={query}",
            "{query}",
            "http{query}://search.example/",
            "https://search.example:80{query}/",
        ] {
            assert_eq!(
                template_error(template),
                SearchTemplateError::NotAWebUrl,
                "{template}"
            );
        }
    }

    #[test]
    fn a_template_keeps_the_query_out_of_the_site() {
        for template in [
            "https://{query}/",
            "https://{query}.search.example/",
            "https://search.example{query}",
            "https://{query}@search.example/",
            "https://name:{query}@search.example/",
            "https:{query}",
        ] {
            assert_eq!(
                template_error(template),
                SearchTemplateError::QueryChangesSite,
                "{template}"
            );
        }
    }

    #[test]
    fn a_template_keeps_the_query_out_of_the_path() {
        for template in [
            "https://search.example/{query}",
            "https://search.example/find/{query}?lang=en",
            "https://search.example/a/{query}/b#top",
            "https://search.example/{query}/..",
            "https://search.example/./{query}/../?q=1",
            "https://search.example\\{query}",
            "https://search.example/%{query}",
            "https://search.example/;q={query}",
        ] {
            assert_eq!(
                template_error(template),
                SearchTemplateError::QueryInPath,
                "{template}"
            );
        }
    }

    #[test]
    fn a_template_keeps_text_the_parser_decodes_to_the_placeholder_out_of_the_host() {
        for template in [
            "https://%7Bquery%7D/?q={query}",
            "https://%7BQUERY%7D/#{query}",
            "https://%7bquery%7d.search.example/?q={query}",
        ] {
            assert_eq!(
                template_error(template),
                SearchTemplateError::QueryChangesSite,
                "{template}"
            );
        }
    }

    #[test]
    fn a_template_cannot_leave_half_a_percent_escape_for_the_query_to_finish() {
        for template in [
            "https://search.example/?q=%{query}",
            "https://search.example/?q=%4{query}",
            "https://search.example/#%{query}",
        ] {
            assert_eq!(
                template_error(template),
                SearchTemplateError::QueryCompletesEscape,
                "{template}"
            );
        }
    }

    #[test]
    fn a_whole_percent_escape_beside_the_placeholder_leaves_the_query_as_typed() {
        let filled = |template: &str| SearchTemplate::parse(template).unwrap().search_url("41");
        assert_eq!(
            filled("https://search.example/?q=%25{query}").as_str(),
            "https://search.example/?q=%2541"
        );
        assert_eq!(
            filled("https://search.example/?q={query}%41").as_str(),
            "https://search.example/?q=41%41"
        );
    }

    #[test]
    fn typed_text_reads_back_from_the_placeholder_and_leaves_the_site_alone() {
        let templates = [
            DEFAULT_SEARCH_TEMPLATE,
            "https://search.example?{query}",
            "https://search.example/#{query}",
            "http://localhost:8080/find?lang=en&q={query}&page=1#results",
            "https://name:word@search.example/?q=site:example.org+{query}+-ads",
            "https://search.example/?q=%25{query}%41",
            "https://search.example/?q=41{query}41",
            "https://search.example/?q=%zz{query}%",
            "https://search.example/?q=\"{query}\"",
            "https://search.example/?q= {query} ",
            "https://search.example/?q=ü{query}ü",
            "https://search.example/a/../b?q=1#/find/{query}/all",
            "  HTTPS://Search.Example:443/?q={query}  ",
        ];
        let typed_texts = [
            "tab groups",
            "41",
            "%41",
            "%",
            "100% & more",
            "c++",
            "a=b&q=other#top",
            "..",
            "../../",
            "//evil.example/",
            "@evil.example",
            "\\\\evil.example",
            "?#",
            "%2F%2Fevil.example",
            "{query}",
            "über uns",
            " \t\n\u{0}\u{7f}",
            "'\"<>`",
        ];
        for template_text in templates {
            let template = SearchTemplate::parse(template_text).unwrap();
            // The template as the parser writes it shows where the placeholder stands.
            let template_url = Url::parse(template_text).unwrap();
            let (before_placeholder, after_placeholder) =
                template_url.as_str().split_once(QUERY_PLACEHOLDER).unwrap();
            for typed_text in typed_texts {
                let url = template.search_url(typed_text);
                let at_placeholder = url
                    .as_str()
                    .strip_prefix(before_placeholder)
                    .and_then(|rest| rest.strip_suffix(after_placeholder))
                    .unwrap_or_else(|| panic!("{url} lost text of {template_text:?}"));
                assert_eq!(
                    percent_decoded(at_placeholder),
                    typed_text,
                    "{template_text:?}"
                );
                assert_eq!(
                    url[..Position::AfterPath],
                    template_url[..Position::AfterPath],
                    "{typed_text:?} in {template_text:?}"
                );
            }
        }
    }

    #[test]
    fn template_errors_explain_themselves() {
        assert_eq!(
            SearchTemplateError::NotOnePlaceholder.to_string(),
            "a search template needs {query} exactly once"
        );
        assert_eq!(
            SearchTemplateError::QueryInPath.to_string(),
            "a search template needs {query} in its query or fragment, not its path"
        );
    }

    #[test]
    fn the_short_form_is_the_host() {
        let url = Url::parse("https://github.com/chris/browser/pulls").unwrap();
        assert_eq!(short_form(&url), "github.com");
    }

    #[test]
    fn the_short_form_drops_a_leading_www() {
        let short = |url: &str| short_form(&Url::parse(url).unwrap());
        assert_eq!(short("https://www.example.org/a"), "example.org");
        assert_eq!(short("https://www.com/"), "com");
        assert_eq!(short("http://www.com:8080/"), "com:8080");
        assert_eq!(short("https://www.www.com/"), "www.com");
        assert_eq!(short("https://wwwexample.org/"), "wwwexample.org");
    }

    #[test]
    fn the_short_form_keeps_a_port_the_url_names() {
        let short = |url: &str| short_form(&Url::parse(url).unwrap());
        assert_eq!(short("http://localhost:8080/admin"), "localhost:8080");
        assert_eq!(short("https://example.org:443/"), "example.org");
        assert_eq!(short("http://[::1]:3000/"), "[::1]:3000");
        assert_eq!(short("http://192.168.1.10/"), "192.168.1.10");
    }

    #[test]
    fn the_short_form_of_an_international_name_is_its_encoded_form() {
        let url = Url::parse("https://bücher.example/").unwrap();
        assert_eq!(short_form(&url), "xn--bcher-kva.example");
    }

    #[test]
    fn the_short_form_of_a_url_without_a_host_is_the_whole_url() {
        let short = |url: &str| short_form(&Url::parse(url).unwrap());
        assert_eq!(short("about:blank"), "about:blank");
        assert_eq!(short("file:///etc/hosts"), "file:///etc/hosts");
    }
}
