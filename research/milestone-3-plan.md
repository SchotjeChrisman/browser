# Milestone 3: macOS

Chris's decisions (2026-12-14): WKWebView as a native view inside the window, not snapshots; objc2 0.6,
block2 0.6, objc2-foundation, objc2-app-kit, objc2-web-kit 0.3 approved as macOS-only dependencies of the
engine crate; an unsigned (ad-hoc signed) .app in a DMG; Apple Silicon only; macOS 14 and newer. No Mac is available to Claude: every macOS
check runs on GitHub's macOS runners (arm64), and Chris tries the DMG at the end.

## What carries the design

gpui 0.3.0 has `gpui::NativeView` (gpui/src/window/native_view.rs, macOS only): it attaches an `NSView`
to the window, composited *beneath* gpui's content wherever the handle is painted as an element, so
overlays drawn later cover it. gpui owns the view's frame, hiding (unpainted means hidden) and order.
Mouse input over it goes to the view; it has its own `FocusHandle`, takes the keyboard while focused
(a click focuses it), hands keys it leaves back to gpui's dispatch, offers Command/Control keys to the
view as key equivalents, and `reserve_action::<A>()` makes a binding win over the view.

So on macOS the engine owns WKWebViews and reports page state; the shell wraps each in a `NativeView`.
Frames, resizing, scale, visibility, focus and input are gpui's and AppKit's, not the engine's.

## Engine crate

- `Cargo.toml`: `glib`, `wpe-platform`, `wpe-webkit` under `[target.'cfg(target_os = "linux")'.dependencies]`;
  `objc2`, `objc2-foundation`, `objc2-app-kit`, `objc2-web-kit` (0.3, features as needed) under
  `cfg(target_os = "macos")`. The `engine` test runs on Linux only (`required-features` is not
  per-target, so its `main` is `cfg`-gated and prints that it is skipped elsewhere).
- `lib.rs`: the public types (`command`, `event`) stay shared. The WPE modules (`ffi`, `frames`,
  `input`, `session`, `thread`, `view`) move under `wpe/`, the WKWebView ones under `apple/`, each
  exporting `Engine`. `EngineConfig` stays shared.
- macOS `Engine`:
  - `start(config, on_event)` stores the config and the sink. Same signature; it creates nothing,
    because the shell calls it before the application exists.
  - Runs on the main thread: every method takes a `MainThreadMarker` internally
    (`MainThreadMarker::new().expect(...)`). `on_event` is called on the main thread, from WebKit's
    callbacks; the shell's sink only sends on a channel, so there is no re-entry.
  - `send`: `Open` makes a `WKWebView` with a shared `WKWebViewConfiguration` and loads the URL;
    `Close` drops it and its delegates; `Load`, `GoBack`, `GoForward`, `Reload` call WebKit;
    `SetDarkMode` sets each view's `appearance` (Aqua or DarkAqua) and remembers it for new views.
    `Resize`, `SetScale`, `SetVisible`, `SetFocused` and `Input` do nothing: gpui and AppKit own those.
  - `take_frame` always returns `None`; `FrameReady` is never sent.
  - New, macOS only: `native_view(ViewId) -> Option<NonNull<c_void>>`, the `WKWebView` as an
    `NSView` pointer for `gpui::NativeView::new`. The engine keeps its own strong reference.
- Events:
  - `Title`, `Url`, `LoadStarted`/`LoadFinished` (`isLoading`), `History` (`canGoBack`,
    `canGoForward`, deduplicated as on Linux): key-value observing of the `WKWebView`, through one
    observer object per view (`define_class!` with `observeValueForKeyPath:ofObject:change:context:`),
    removed before the view is released.
  - `LoadFailed`: `WKNavigationDelegate` `didFailProvisionalNavigation` and `didFailNavigation`,
    skipping `NSURLErrorCancelled` and WebKit's frame-load-interrupted error (102), reason from
    `localizedDescription`.
  - `Crashed`: `webViewWebContentProcessDidTerminate:`.
  - `OpenRequested`: `WKUIDelegate` `createWebViewWithConfiguration:forNavigationAction:windowFeatures:`
    returns nil and reports the request's URL.
  - `Favicon`: WebKit on macOS has no icon API. After `didFinishNavigation`, the page is asked by
    `evaluateJavaScript` for its `link[rel~=icon]` addresses with sizes (falling back to `/favicon.ico`),
    the largest is fetched with `NSURLSession` (ephemeral, no cookies), decoded with `NSImage`, drawn
    into a premultiplied BGRA `NSBitmapImageRep` and sent as a `Bitmap`. Its own step.
- Security, as on Linux:
  - TLS: no `didReceiveAuthenticationChallenge` is implemented, so WebKit's default handling refuses a
    certificate that does not check out. Nothing ever answers a challenge with a credential.
  - Permissions: `WKUIDelegate` `requestMediaCapturePermissionForOrigin:...` answers deny. Location:
    the app has no location usage string, so WebKit gets no access.
- Site data: WebKit on macOS cannot keep site data in a given folder. Each profile gets
  `WKWebsiteDataStore.dataStoreForIdentifier:` (macOS 14+) with a UUID derived from
  `data_directory` (a 128-bit FNV-1a hash of the path, a few lines), so profiles stay apart and a
  test profile never sees the user's cookies. `EngineConfig`'s docs say so.

## Shell crate

- `web_view.rs`: on macOS each `Page` holds the `gpui::NativeView` made in `open` (needs the
  `Window`, so `open` takes it). The card draws the native view element where Linux draws the frame;
  a page with a notice (crash, failed load) shows the notice instead, which leaves the view unpainted
  and so hidden. The card's input listeners are Linux only.
- Every browser action in `keymap` is reserved on each native view, so the page can never take the
  shell's keys, as on Linux where they never reach the page.
- Focus: `focus_page` focuses the shown tab's native view; `sync_keyboard_focus` uses
  `contains_focused` on the page focus, which the native view's element sits inside. After a tab
  switch while the page had the keyboard, the new view is focused.
- `keymap.rs`, `text_input.rs`: a primary-modifier constant, `cmd` on macOS and `ctrl` elsewhere (gpui
  0.3.0 does not resolve `secondary-`); back and forward are `cmd-[`/`cmd-]` on macOS. Ctrl-Tab stays.
- `main.rs`: on macOS the window has a transparent title bar (`TitlebarOptions { appears_transparent:
  true, traffic_light_position }`) with the traffic lights where the design puts them, in the
  sidebar's toolbar row; no client decorations, no Linux strip, no resize edges, no round-corner
  drawing (the system rounds the window). The app menu holds Quit; an Edit menu holds Cut, Copy,
  Paste and Select All as `OsAction`s, which AppKit sends to the first responder (the web view).
- `layout.rs`: the card's top is `CARD_MARGIN` on macOS, `LINUX_STRIP_HEIGHT` on Linux, as the
  generator's `content_top`. The toolbar leaves room for the traffic lights (design: three 12 px
  circles, gap 8, then the toolbar's gap 14).
- `profile.rs`: on macOS the default folders are `~/Library/Application Support/Browser` (session,
  data) and `~/Library/Caches/Browser`; `BROWSER_PROFILE` works as before.

## Packaging and CI

- `packaging/macos/Info.plist`: identifier `io.github.SchotjeChrisman.Browser`, executable `browser`,
  `LSMinimumSystemVersion` 14.0, `NSHighResolutionCapable`, version from the release channel.
- `.github/workflows/macos.yml` (reusable, `macos-15`, arm64): Rust 1.100.1 through the runner's
  rustup; cargo registry cached; `cargo clippy --workspace --all-targets -D warnings`, `cargo test
  --workspace`, `cargo build --release`; the bundle (icon made with `iconutil` from the repository's
  icon), `codesign --force --sign -` for the ad-hoc signature, a DMG with `hdiutil` holding the app and
  an `/Applications` link; artifact `Browser-<version>-arm64.dmg`.
- A smoke run in the same job: the app starts with a `BROWSER_PROFILE` whose session has one tab on a
  local fixture page (`python3 -m http.server`), `screencapture -x` after a few seconds, uploaded as an
  artifact for Claude to look at. If the runner's screen recording permission yields an empty desktop,
  that is reported, not hidden.
- `checks.yml` calls `macos.yml`; `release.yml` adds it to `publish`'s needs, so the DMG joins every
  release channel.

## Steps (each its own commit, each green in CI)

1. Engine split: WPE under `wpe/`, Linux-only deps, test gated; Linux unchanged (local checks).
2. macOS engine without icons, plus `macos.yml` running clippy/test/build on `macos-15`.
3. Shell on macOS: native views, focus, reserved keys, primary modifier, title bar, menus, layout,
   profile folders. `macos.yml` builds the .app, the DMG and the smoke screenshot.
4. Icons on macOS.
5. Release: DMG in `release.yml`.
6. Verifier, then merge to main; Chris tries the DMG.

## Not in this milestone

Developer ID signing and notarization, Intel and universal builds, downloads, file pickers, JavaScript
dialogs (not on Linux either), engine scenario tests on macOS (they need a running AppKit loop; the
smoke screenshot stands in).

## Changes after the critique (research: critic run of 2026-12-14)

- Info.plist: `NSAppTransportSecurity` / `NSAllowsArbitraryLoadsInWebContent` true, or http sites fail;
  `CFBundlePackageType APPL`, `NSPrincipalClass NSApplication`; `CFBundleShortVersionString` is the
  numeric part of the version, the whole version goes in `CFBundleVersion`'s place only where allowed.
- Failed loads: WKWebView shows no error page of its own, so `web_view/load_failure.rs`'s "the first
  finished load after a failure is WebKit's error page" does not hold. The engine keeps the last
  address it was asked for, and `Reload` after a failed first navigation loads that address.
- Engine scenarios run on macOS: `Probe` waits by turning the main run loop
  (`NSRunLoop` `runMode:beforeDate:`) instead of a blocking receive; scenarios that need frames or
  input are Linux only; a new scenario checks that two data folders never share a cookie.
- Screenshot: one CI run decides whether `screencapture` sees the window; if not, the app is
  captured from inside (`NSView` `bitmapImageRepForCachingDisplay`).
- Navigation policy: `decidePolicyForNavigationAction` allows http, https, about, blob and data and
  cancels the rest, so pages cannot hand addresses to other apps or open `file:`.
- WKWebView's layer gets `cornerRadius` 8 and `masksToBounds`, as the design's card.
- Keys: the workspace digits (a `capture_key_down`) must not reach a focused web view; the text input
  gets a macOS table (Option-arrow words, Cmd-arrow line ends, Cmd-Backspace). `KeyBinding::new` does
  not resolve `secondary-` (`KeyBinding::load` would); the shell names `cmd` on macOS.
- Every Linux-only shell module (`key_translation`, `page_input`, `held_inputs`, frame images, strip,
  resize edges) is gated, or clippy fails on macOS.
- Icons: fetched at most 1 MB, 10 s timeout, decoded by `NSImage`.
- App icon: drawn from the repository's SVG to PNGs (rsvg in the Linux job or a checked-in PNG set),
  `iconutil` on the runner. `hdiutil` retried. Chris gets the "Open Anyway" steps for an unsigned app.
- Close drops the engine's view, which removes its observers and delegates first, whatever the shell
  still holds.
