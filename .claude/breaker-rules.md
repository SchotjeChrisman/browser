# Breaker rules

Rules the finished code must obey. Approved by Chris one at a time; wording is kept as approved.

## 2026-12-10, from "ultracode start building the app" (milestone 1: address input and session file)

Entry points: `crates/core/examples/address_probe.rs` and `crates/core/examples/session_probe.rs`, run through `scripts/dev.sh`.

1. Address bar: typed text is only ever loaded as a URL when its scheme is http, https, file or about, whatever the casing, surrounding whitespace, or tabs, newlines and control characters inside it. Everything else, such as javascript:, data:, vbscript:, blob: or mailto:, becomes a search. Exception: text with another scheme that holds sign-in details with a password does nothing instead of searching.
2. Search: for every accepted search template and any typed text, the search URL keeps the template's scheme, host and port, and the text at the placeholder's position decodes back to exactly the typed text. Text the template itself puts around the placeholder is allowed.
3. Search template: a search template is refused unless it is http or https, has exactly one {query} placeholder, and has it in the query or fragment, never in the scheme, sign-in part, host, port or path.
4. Session file: a session file may name a tab with any URL that parses, but the browser never asks the engine to load a URL outside http, https, file and about: such a restored tab opens blank.
5. Session file: after a start on a rejected session file, its exact bytes survive in a new session.json.bad (or .bad.2, .bad.3 and so on), no earlier .bad file is replaced or changed, and session.json then holds a fresh valid session.
6. Session file: a start leaves session.json readable and writable by its owner only (mode 0600), writes nothing outside the session folder, and leaves no temporary file behind.
7. Session file: a session file is rejected whole when it breaks any of these: an id used twice anywhere; a next id at or below an id in use; an active tab that is a group, missing or in another workspace; a version other than the number 1; no workspace; more than 1000 history entries; a repeated history URL; a history URL that is not http, https or file.
8. Address bar display: the short form shown for a URL never contains the sign-in part (user or password); for a URL with a host it is plain ASCII and equals the host without one leading www., plus the port when it is not the default.
9. Address bar: text without a scheme becomes an http URL only for localhost, names under localhost, an IPv4 address written as four decimal numbers, or a bracketed IPv6 address. Every other host gets https, and short forms such as 127.1 or 0x7f.0.0.1 are searches, not addresses. Text with a password never gets http: it gets https or does nothing (rule 12). An IPv4 part with a leading zero makes the text a search.
10. Both: neither the address input nor the session reader ever panics, aborts or hangs. Every typed line gives a destination and every session file is either accepted or rejected with a reason, including deeply nested JSON, very long strings, invalid UTF-8 and NUL bytes.
11. Session file: reading an accepted session file and writing it out again gives a file that is accepted too and writes out identically.
12. Address bar: empty or whitespace-only text does nothing; text with whitespace and no scheme, or a single word without a dot (other than localhost), is a search. A typed password is never sent to a search engine: a password counts when a single word of the text has the shape user:password@host, after an optional scheme, or holds that shape right behind one or more slashes or backslashes anywhere in it (view-source:https://user:password@host, view-source:https:/user:password@host, notes/user:password@host), with a password that is not empty. A word also holds a password when a colon stands before its last @ with text in between (alice:pa/ss@intranet), unless that colon ends a scheme the browser knows (mailto:chris@example.org) or one followed by two slashes (ftp://chris@example.org), behind which only what follows counts. Text that is one such word without a scheme loads as https, the same as when https:// is typed in front, unless that is no URL, its host is an IPv4 address not written as four decimal numbers without leading zeros, or its sign-in details hold more than one colon (view-source:alice:secret@host, read as a scheme in front of user:password); then it does nothing. Text with whitespace that holds such a word does nothing. An address without a password, such as chris@example.org, stays a search.

Rules 2, 3, 9 and 12 were reworded by Chris on 2026-12-10 after the first breaker rounds showed gaps in their wording.
Rules 1, 9 and 12 were reworded again on 2026-12-10 from three decisions Chris made after the verify rounds: a password counts only inside one word; a password before an IPv4 host in a short, hex or leading-zero form does nothing; a password behind another scheme does nothing instead of searching. The sentences are Claude's wording of those decisions.
Rule 12 was reworded on 2026-12-11 from Chris's decision that text such as view-source:https://alice:hunter2@intranet/ does nothing instead of being searched; the added clause is Claude's wording of it.
Rule 12 was reworded again on 2026-12-11 from Chris's decision that a word with two or more colons before its at sign (scheme:user:password@host) does nothing instead of loading as https; the added clause is Claude's wording of it.
Rule 12 was widened on 2026-12-11 from Chris's decision that a password right behind a single slash counts too (view-source:https:/alice:hunter2@intranet was searched with the password); the changed clause is Claude's wording of it.
Rule 12 was widened again on 2026-12-11 from Chris's decision that a password with a slash in it, typed without a scheme (alice:pa/ss@intranet), does nothing instead of being searched; the added sentence is Claude's wording of it.

## 2026-12-11, from a verifier's finding on milestone 1: "A tab address typed with a password (alice:hunter2@intranet) loads as https and the password is written into session.json history and the tab URL."

Entry point: `crates/core/examples/state_probe.rs`, run through `scripts/dev.sh`.

13. Session file: no tab address or history URL in the session file has a user name or a password, whatever was typed into the address bar or command bar or reported by the web engine before. Page titles are not covered.
14. Kept addresses: taking out the sign-in part changes nothing else of an address: scheme, host, port, path, query and fragment stay byte for byte. Text after the host that only looks like sign-in details (/@alice:hunter2, ?u=alice:hunter2@x, #a:b@c) stays.
15. Loads: an address typed with a sign-in part is sent to the web engine with that sign-in part once, when it is typed. Nothing done later (another address, a page event) leads to a load that carries it again.
