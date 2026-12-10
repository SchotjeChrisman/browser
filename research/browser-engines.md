# Embeddable web engines for a custom desktop browser (state as of 2026-12-10)

Targets: Linux (native Wayland; AppImage, Flatpak, Snap, nixpkgs) and macOS. Shell = own UI (sidebar tabs, workspaces, tab groups) around a standalone engine, not a fork.

Method: 17 scraper runs (11 first pass, 6 follow-ups) read primary sources (project docs, repositories, crate tarballs, release indexes, vendor blogs). Every fact below has its URL and a verbatim quote. Tags: [P] primary, [S] secondary (search snippet, Wikipedia, press). Nothing was installed and no binary was measured. Where a fact is missing, it was not confirmed. It does not mean the feature is absent.

---

## 1. Chromium family

### 1.1 CEF (Chromium Embedded Framework)

- **Embedding API and stability.** C API, wrapped by C++: "The libcef shared library exports a C API ... wraps this exported C API in a C++ API" [P] https://chromiumembedded.github.io/cef/general_usage. ABI stability is opt-in: "Stable API is guaranteed to provide back/forward ABI compatibility and a fixed C/C++ API within a specific (supported) range of binary builds." But "By default, client applications are built with Experimental API enabled (no explicit CEF_API_VERSION define)", which "doesn't support back/forward ABI compatibility". "API versioning support was added in M133 (January 2025)." "API versioning does not does not guarantee behavioral compatibility, particularly when moving between major Chromium versions." [P] https://chromiumembedded.github.io/cef/api_versioning
- **Bindings.** Listed in the README as external: "These external projects are not maintained by CEF". The list includes ".Net (CEF3) - https://github.com/cefsharp/CefSharp", ".Net/Mono (CEF3) - https://gitlab.com/xiliumhq/chromiumembedded/cefglue", "Go - https://github.com/CzarekTomczak/cef2go", "Go - https://github.com/energye/energy", "Java - https://github.com/chromiumembedded/java-cef", "Python - http://code.google.com/p/cefpython/" [P] https://raw.githubusercontent.com/chromiumembedded/cef/master/README.md. Latest releases (GitHub API) [P]:
  - CefSharp v158.0.70, 2026-12-08
  - cefpython "CEF Python 147.0.dev1324 (development release)", 2026-11-24
  - java-cef: pushed 2026-12-02, no tagged releases
  - Rust cef-rs (tauri-apps) "cef-v158.1.0+158.0.7", 2026-12-06
- **Several views in one window.** "Views-hosted browsers are aware of the containing CefWindow" [P] general_usage. Browser styles: "Both Chrome style and Alloy style browsers/windows can now be created while using the Chrome bootstrap. The Alloy bootstrap has been removed starting with the M128 release." [P] https://chromiumembedded.github.io/cef/architecture. Chrome runtime: "requires use of the Views framework ... and does not support off-screen rendering" [P] same. Off-screen rendering: "Off-screen rendering does not currently support accelerated compositing" [P] general_usage.
- **Wayland.** Not supported for embedding in a third-party Wayland app. Issue #2804 is OPEN. Maintainer, 2022-01-31: "Ozone builds can currently run with different platform backends (Wayland, X11, etc). Usage of the Views framework is required, and the cefclient sample application is not supported." and "What's currently missing ... is the ability to embed CEF windows in third-party Wayland applications." [P] https://github.com/chromiumembedded/cef/issues/2804. A third-party fork has commits from Nov/Dec 2026 referencing wl_display sharing; they are not upstream [P, same issue]. Phoronix says native Wayland in ANGLE (May 2026) "may remove the last blocker" [S].
- **macOS.** "macOS 13.0+ deployment, 26.6+ build system w/ 27.0 base SDK (Xcode 27.0), Ninja, 64-bit only" [P] https://chromiumembedded.github.io/cef/branches_and_building. Single-executable mode is "supported on Windows and Linux but not on MacOS." [P] general_usage
- **Process model and sandbox.** "CEF3 ... uses the same multi process architecture as the Chromium Web browser" [P] architecture. Linux ships the "chrome-sandbox <= sandbox support binary". The macOS helper uses "CefScopedSandboxContext sandbox_context;" [P] general_usage
- **Web compatibility.** "Both the Alloy runtime and the Chrome runtime support modern web platform features and provide the safety/security expected from an up-to-date Chromium-based browser." [P] architecture
- **WebExtensions.** The Chrome runtime "adds implementations for many advanced features (including datalist/autofill, extensions, gamepad, webhid, webmidi, etc.)" [P] architecture. "The Chrome extension API is supported with Chrome style browsers/windows only." [S, search snippet tied to issue https://github.com/chromiumembedded/cef/issues/1947]
- **DRM/EME.** Google's Widevine platform table lists "Chromium Embedded Framework (CEF) / Electron" with "Yes" [P] https://developers.google.com/widevine/drm/overview. "by default CEF dynamically downloads and updates the Widevine DRM library from a Google CDN" [S] https://gitlab.eclipse.org/eclipse/set/browser/-/merge_requests/16. VMP signing for CEF: not confirmed.
- **Cadence.** "CEF is currently tracking even-numbered Chromium milestone branches (new CEF branch every ~4 weeks, adjusted for holidays)." Stable branches "receive broad security fixes for ~2 weeks after entering the stable channel"; Extended branches "~8 weeks total"; LTC/LTS branches "~9 months total". "Updating CEF branches is currently a manual process so there will likely be a delay" [P] branches_and_building. Latest stable build is 158.0.7+chromium-158.0.8127.108, dated 2026-12-03 [P] https://cef-builds.spotifycdn.com/index.json
- **License.** "CEF is a BSD-licensed open source project" [P] README. Chromium's own licenses apply as well.
- **Size.** Compressed download archives for 158.0.7 [P] index.json. These are archive sizes, not the size of what ships:
  - linux64 minimal .tar.bz2: 339,832,832 B
  - linux64 standard: 709,070,088 B
  - macosarm64 minimal: 140,860,980 B
  - macosx64 minimal: 149,281,486 B

  The libcef.so size was not found.
- **Products.** "There are currently over 100 million installed instances of CEF" [P] README. Wikipedia lists the Steam client, OBS Studio browser plugin, NVIDIA App, League of Legends launcher, OnlyOffice and Adobe Acrobat/Illustrator/Creative Cloud [S] https://en.wikipedia.org/wiki/Chromium_Embedded_Framework.

### 1.2 Chromium content layer (//content)

- **API.** "`//content/public` is the API exposed to embedders of the content module." [P] https://chromium.googlesource.com/chromium/src/+/main/content/public/README.md. That page has no stability or change-notice promise. "We've created an API around `content`, similar to our Blink API. This isolates embedders from content's inner workings" and "`content` doesn't depend on chrome at all" [P] https://chromium.googlesource.com/chromium/src/+/main/content/README.md. C++ only; you build inside the Chromium tree.
- **Reference shell and embedders.** "We now have a basic browser built on top of `content` (\"`content_shell`\")". "Know that there are `content` embedders beyond //chrome (e.g., Android Webview)." [P] content/README.md
- **Wayland.** "By default, Linux enables the following Ozone backends - X11, Wayland and Headless." and "Chrome/Linux uses X11 Ozone backend by default." [P] https://chromium.googlesource.com/chromium/src/+/main/docs/ozone_overview.md. This doc looks stale. Electron's blog says "Chromium turned on Wayland by default" [P, Electron's statement] https://www.electronjs.org/blog/tech-talk-wayland, and omgubuntu reports Chrome 140 auto-detects Wayland [S].
- **Sandbox.** Linux uses namespaces plus "seccomp(2) BPF"; "On modern Linuxes, we use the filter mode of seccomp(2)..." [P] https://chromium.googlesource.com/chromium/src/+/main/sandbox/linux/README.md. "On macOS, the sandbox uses the `sandbox(7)` API, sometimes referred to as \"Seatbelt\"." [P] https://chromium.googlesource.com/chromium/src/+/main/sandbox/mac/README.md
- **Cadence.** "Chrome ships a new milestone (major version) to the stable channel every two weeks." "weekly updates (called refreshes) are shipped to stable to deploy security fixes." Extended stable is "every eight weeks" and "only available to enterprises on the Windows and Mac platforms." [P] https://chromium.googlesource.com/chromium/src/+/main/docs/process/release_cycle.md. This conflicts with CEF's and Electron's "4-week" wording (see section 9).
- **Third-party desktop products embedding //content directly** (rather than via CEF or Electron): none confirmed.

### 1.3 Electron

- **API and stability.** Node.js/JS API. "Electron's cadence between major version releases is 8 weeks long." "The latest three _stable_ major versions are supported by the Electron team." [P] https://raw.githubusercontent.com/electron/electron/main/docs/tutorial/electron-timelines.md. Current stable: "45.0.0 ... Oct 20, 2026 ... M156". Electron 46 beta came out Dec 7, 2026; stable is tentatively Jan 5, 2027 [P] https://releases.electronjs.org/schedule
- **Several views in one window.** WebContentsView is "A View that displays a WebContents." Placed with `win.contentView.addChildView(view1)` / `view1.setBounds(...)` [P] https://raw.githubusercontent.com/electron/electron/main/docs/api/web-contents-view.md. "The `BrowserView` class is deprecated, and replaced by the new [`WebContentsView`] class." [P] browser-view.md. "We currently recommend to not use the `webview` tag and to consider alternatives, like `iframe`, a `WebContentsView`" [P] webview-tag.md
- **Wayland.** "Wayland is supported out of the box in Electron 38.2 and newer. As long as your apps are up-to-date, it just works." "In late September, Electron followed Chromium's lead and began defaulting to Wayland." Caveat: "Apps cannot unilaterally move, resize, or focus their windows without user input, and they can only interact with the rest of the desktop through optional protocol extensions and XDG portals." [P] https://www.electronjs.org/blog/tech-talk-wayland (2026-03-17). "Electron uses Wayland when XDG_SESSION_TYPE is wayland, and X11 otherwise." [P] docs/api/command-line-switches.md
- **macOS.** "macOS (Ventura and up): Electron provides 64-bit Intel and Apple Silicon / ARM binaries for macOS." [P] https://raw.githubusercontent.com/electron/electron/main/README.md
- **Process model and sandbox.** "Each Electron app spawns a separate renderer process for each open `BrowserWindow` (and each web embed)." [P] docs/tutorial/process-model.md. "Starting from Electron 20, the sandbox is enabled for renderer processes without any further configuration." But "setting `nodeIntegration: true` _disables the sandbox_" [P] docs/tutorial/sandbox.md
- **WebExtensions.** Partial: "Electron supports a subset of the Chrome Extensions API ... primarily to support DevTools extensions and Chromium-internal extensions". "Electron does not support arbitrary Chrome extensions from the store, and it is a **non-goal** of the Electron project to be perfectly compatible with Chrome's implementation of Extensions." Extensions load "only ... in persistent sessions" [P] docs/api/extensions.md
- **DRM/EME.** Stock Electron: no Widevine statement found. castLabs ECS: "Electron for Content Security (ECS) is a fork of Electron created by Castlabs ... drop-in replacement for stock Electron and supports Windows, macOS and Linux, although VMP is not available on Linux." "The provided builds are VMP-signed for development ... For production use you can sign up for our EVS service, to obtain production VMP signing capabilities." [P] https://github.com/castlabs/electron-releases
- **License.** MIT [P] https://raw.githubusercontent.com/electron/electron/main/LICENSE
- **Size.** Not found.
- **Products.** Min browser (see section 7).

### 1.4 Qt WebEngine

- **API and stability.** C++ widgets (QWebEngineView) and QML (WebEngineView). "An instance of QWebEngineView has one QWebEnginePage." "Each QWebEnginePage belongs to a QWebEngineProfile" [P] https://doc.qt.io/qt-6/qtwebengine-overview.html. Qt's general promise: "Minor releases are backwards binary and source compatible." [P] https://wiki.qt.io/Qt-Version-Compatibility (old page). Since 2026 it is released separately: "Qt WebEngine is a Qt Extension Module compatible and supported with a range of Qt framework releases." "Compared to the Qt framework, it does not reset the minor version number." [P] https://doc.qt.io/qtwebengine/qwe-releases.html. No binary-compatibility promise was found for the separately released module.
- **Versioning and cadence.** "A version number combines the Qt major version and the Chromium major version, for example, \"6.140.0\"". "Qt WebEngine and Qt PDF will have a minor release about every 3 months. Each minor release is based on a new Chromium major version and is maintained until the next one is available." [P] https://www.qt.io/blog/new-release-cadence-for-qt-webengine-and-qt-pdf. "supported and maintained for around 3 months, i.e., a maximum of six major versions of Chromium." [P] qwe-releases.html
- **Chromium base.** "Qt WebEngine 6.11 was based on Chromium 140". The first separate release "will reuse the Chromium 140 version" [P] https://www.qt.io/blog/qt-webengine-will-release-separate (2026-09-24). Security fixes: "Additional security patches are cherry picked from newer Chrome releases on every patch release" [P] overview. The latest advisory, dated 2026-12-07, is "Multiple third-party Chromium vulnerabilities fixed in Chrome 155.0.8059.40 impact Qt WebEngine", fixed in Qt 6.11.3 and Qt WebEngine 6.140.0 [P] https://www.qt.io/blog/security-advisory-chrome-155-0-8059-40-webengine. So the engine is about 16 Chromium majors behind Chrome (140 vs 156), with patches cherry-picked.
- **Bindings.** C++ and QML [P]. PySide6/PyQt6-WebEngine: not confirmed from a page, but qutebrowser uses PyQt (section 7).
- **Platforms.** "Qt WebEngine currently supports only Windows, Linux, and macOS." [P] overview
- **Wayland.** No primary statement. QTBUG-107669: "on Wayland, QtWebengine works only with EGL and disables Vulkan renderer" [S].
- **Process model and sandbox.** "The Qt WebEngine Process is a separate executable that is used to render web pages and execute JavaScript." Site-per-process by default [P] overview. Linux: "Qt WebEngine provides out-of-the-box sandboxing support for Chromium render processes." It needs seccomp-bpf and user namespaces, and "does not ship with a setuid sandbox". macOS App Store: "The App Sandbox feature interferes with Chromium's own sandbox initialization" [P] https://doc.qt.io/qt-6/qtwebengine-platform-notes.html
- **WebExtensions.** Yes, since 6.10: "Added support for Chromium extensions, using QWebEngineExtensionManager and QWebEngineExtensionInfo" [P] https://doc.qt.io/qt-6/whatsnew610.html. "Only the ManifestV3 specification is supported — packages using other manifest versions are rejected outright. This capability is not available for off-the-record profiles." [P] https://doc.qt.io/qt-6/qwebengineextensionmanager.html. "Extensions are always loaded in disabled state." [P] qwebengineextensioninfo.html. Which chrome.* APIs are covered: not documented.
- **DRM/EME.** "Qt WebEngine supports displaying DRM-protected videos if the Widevine CDM plugin has been installed." "The Widevine plugin is not shipped with Qt WebEngine." MP4/H.264 need `-webengine-proprietary-codecs`, and "When distributing proprietary codec libraries, you must acquire licenses for them." [P] https://doc.qt.io/qt-6/qtwebengine-features.html
- **License.** "The Qt specific parts ... available under commercial licenses ... Alternatively ... LGPL v3.0, or GPL v3.0, or GPL v2.0." "The Chromium part ... most restrictive license being the GNU Lesser General Public License v2.1" [P] https://doc.qt.io/qt-6/qtwebengine-licensing.html
- **Size.** Not found.
- **Flatpak.** Flathub BaseApp https://github.com/flathub/io.qt.qtwebengine.BaseApp exists; not read.
- **Products.** qutebrowser and KDE Angelfish (section 7). Falkon and Konqueror: not confirmed.

---

## 2. WebKit family

### 2.1 WebKitGTK

- **API and stability.** GObject C API. "webkitgtk-6.0 is a new API version of WebKitGTK designed for use with GTK 4 and libsoup 3. This API version obsoletes webkit2gtk-4.0 and webkit2gtk-4.1" [P] https://webkitgtk.org/reference/webkitgtk/stable/migrating-to-webkitgtk-6.0.html. "The WebKit/GTK API follows a stable additions-only policy." [P] https://trac.webkit.org/wiki/WebKitGTK
- **Bindings.** GObject introspection. Rust: webkit6 "Rust bindings for WebKit 6.0", 0.6.1, updated 2026-03-11 [P] https://crates.io/api/v1/crates/webkit6. PyGObject/GJS: not checked.
- **Several views in one window.** WebKitWebView is a GtkWidget, so views go into any GTK4 container. GNOME Web subclasses it (section 7).
- **Wayland.** Wayland target on by default when GTK supports it (`ENABLE_WAYLAND_TARGET ... ON`) [P] https://raw.githubusercontent.com/WebKit/WebKit/main/Source/cmake/OptionsGTK.cmake. GTK4 minimum is 4.6.0. Skia is the default renderer (`USE_SKIA PRIVATE ON`).
- **macOS.** Not supported in practice. The build file only says "gtk-doc does not really work when building on Mac". "WebKit's maintainers said no WebKit developers work on WebKitGTK for macOS" [S]. A MacPorts port exists [S].
- **Process model and sandbox.** Multiprocess (web processes and a network process). The reference mentions "web processes created by this context" [P] https://webkitgtk.org/reference/webkitgtk/stable/class.WebContext.html. Bubblewrap sandbox is on by default on Linux (`ENABLE_BUBBLEWRAP_SANDBOX PUBLIC ON`) [P] OptionsGTK.cmake. Process-per-view, process swap and site isolation details: not confirmed.
- **Web compatibility.** Same WebCore as Safari, but GTK-port feature flags differ. No compatibility statement was found.
- **WebExtensions.** None in WebKitGTK itself. Epiphany carries its own: "This is an experimental implementation of WebExtensions." "It is a work in progress and should be assumed insecure, incomplete, and full of issues for now." "All of these APIs follow Firefox in behavior." [P] https://gitlab.gnome.org/GNOME/epiphany/-/raw/main/src/webextension/README.md
- **DRM/EME.** EME is behind experimental features; the Thunder CDM is developer-mode only (`ENABLE_ENCRYPTED_MEDIA PRIVATE ${ENABLE_EXPERIMENTAL_FEATURES}`, `ENABLE_THUNDER PRIVATE ${ENABLE_DEVELOPER_MODE}`) [P] OptionsGTK.cmake. Widevine for desktop WebKitGTK: not found.
- **Cadence.** "We do one stable release every 6 months, at the same time than the stable GNOME release." "Our stable releases are generally maintained until the next one is out" [P] https://trac.webkit.org/wiki/WebKitGTK/StableRelease. Releases [P] https://webkitgtk.org/releases/:
  - 2.50.0: 2025-09-17
  - 2.52.0: 2026-03-18
  - 2.54.0: 2026-09-16
  - current: 2.54.4 stable and 2.55.1 unstable, both 2026-12-02

  Security advisories run WSA-2026-0001 (18 Mar) through WSA-2026-0007 (18 Nov 2026) [P] https://webkitgtk.org/security.html
- **License.** "License BSD, LGPL-2.1" [P] https://webkitgtk.org/reference/webkitgtk/stable/
- **Size.** Not found.
- **Products.** "It's the official web engine of the GNOME platform and is used in browsers such as Epiphany, Wike, and Web Apps." [P] https://webkitgtk.org/. Also Tauri/wry on Linux (section 4).

### 2.2 WPE WebKit

- **What it is.** "WPE is the official port of the WebKit Web rendering engine for embedded platforms ... it doesn't depend on any user-interface toolkits such as the traditional Cocoa, GTK, etc toolkits." Its targets are "digital signage, professional audio, home appliances, set-top-boxes, automotive, and inflight infotainment." [P] https://wpewebkit.org/
- **API.** New WPE Platform API: "Since WPE WebKit 2.50, a new system has been designed to replace all this by a more modern and intuitive approach". "the WPE Platform is still in development and the official release is foreseen for the next stable ... version 2.54. Nevertheless, it is already stable enough to start playing with it." It runs on a Wayland compositor. "with NVidia graphic cards, it may crash" [S, Igalia maintainer blog] https://blogs.igalia.com/llepage/the-wpe-platform-api/. Whether it shipped as stable in 2.54: not confirmed.
- **Backends.** `ENABLE_WPE_PLATFORM_DRM`, `_HEADLESS`, `_WAYLAND`, plus Android buffers. Bubblewrap is on by default on Linux [P] https://raw.githubusercontent.com/WebKit/WebKit/main/Source/cmake/OptionsWPE.cmake
- **macOS.** Not found.
- **Versions.** "Stable 2.54.4 Development 2.55.1". Same cadence as WebKitGTK [P] https://wpewebkit.org/release/
- **Not found.** Bindings, WebExtensions, EME on desktop, size. No desktop browser was found built on WPE (Cog not checked).
- **Fit.** WPE has no toolkit integration, so a shell would have to composite WPE output itself. Built for kiosks and devices, not desktop shells.

### 2.3 WKWebView (macOS only)

- **API.** Public SDK. "An object that displays interactive web content, such as for an in-app browser." `@MainActor class WKWebView`, macOS 10.10+. "Embed a WKWebView object programmatically into your view hierarchy, or add it using Interface Builder." [P] https://developer.apple.com/documentation/webkit/wkwebview. SwiftUI: "Connect WebView to a WebPage to interact with and react to changes in web content" (WebPage requires macOS 26.0) [P] Apple WebKit-for-SwiftUI docs.
- **Bindings.** Swift and Objective-C.
- **Several views in one window.** NSView, "a platform-native view that you use to incorporate web content seamlessly into your app's UI." [P]. Profiles and workspaces: "To implement private browsing, create a nonpersistent data store using the nonPersistent() method instead." "To implement profile browsing, create a persistent data store using the init(forIdentifier:) method" [P] WKWebsiteDataStore docs. Configuration is fixed at creation time [P] WKWebViewConfiguration docs.
- **Process model and sandbox.** "Because a WebContent process can Just-in-Time compile arbitrary JavaScript code loaded from the internet ... this process is tightly sandboxed." [P] https://docs.webkit.org/Deep%20Dive/Architecture/WebKit2.html
- **WebExtensions.** Yes, since macOS 15.4. WKWebExtension "reads and parses the manifest file along with the supporting resources like icons and localizations." WKWebExtensionContext "provides methods for managing the extension's permissions, allowing it to inject content, run background logic, show popovers, and display other web-based UI to the user." The host app supplies tabs and windows through the WKWebExtensionTab / WKWebExtensionWindow protocols and delegate callbacks (didOpenTab, didActivateTab, didOpenWindow, didFocusWindow). "You can have one or more extension controller instances, allowing different parts of the app to use different sets of extensions." [P] Apple WKWebExtension* docs. Supported manifest versions: not confirmed.
- **DRM/EME.** Not confirmed. The only lead is WebKit bug 284841, "macCatalyst WKWebView FairPlay Not Supported" [P] https://bugs.webkit.org/show_bug.cgi?id=284841. No evidence of Widevine.
- **Cadence.** Ships with OS and Safari updates. Latest: "Safari 27.2" for "macOS Sequoia and macOS Tahoe", 26 Oct 2026 [P] https://support.apple.com/en-us/100100
- **License.** System framework. "WebKit is open source software with portions licensed under the LGPL and BSD licenses" [P] https://webkit.org/licensing-webkit/
- **Size.** Zero added; it ships with the OS.
- **Products.** Orion (WebKit-based; whether it uses the system framework or its own fork is unclear, see section 7). DuckDuckGo macOS: not confirmed from source.

---

## 3. Servo

- **API and stability.** "This is our first crates.io release of the servo crate that allows Servo to be used as a library." "this release is not a 1.0 release. In fact, we still haven't finished discussing what 1.0 means for Servo." Breaking changes in monthly releases "are expected" [P] https://servo.org/blog/2026/04/13/servo-0.1.0-release/ (2026-04-13). Latest is servo 0.8.0 (crates.io, 2026-11-07) [P]. "Servo does not have a 1.0 release yet, which means that production usage of Servo should be carefully evaluated." [P] https://book.servo.org/embedding/lts-release.html
- **Bindings.** Rust crate `servo`. C API crate `servo-capi` 0.8.0, "C API for the Servo rendering engine" [P] https://crates.io/api/v1/crates/servo-capi. "Users of the C API can set preferences ... as well as the HiDPI scale factor for each WebView" and "WebViews can also be resized via the C API" [P] https://servo.org/blog/2026/11/25/october-in-servo/
- **Several views in one window.** "For each [`WebView`] in your application, create a [`WebViewBuilder`] by passing it the [`RenderingContext`] and [`Servo`] instance". Re-exports "OffscreenRenderingContext, RenderingContext, SoftwareRenderingContext, WindowRenderingContext" [P] servo-0.8.0 lib.rs (https://static.crates.io/crates/servo/servo-0.8.0.crate). servoshell draws webviews inside an egui UI (section 7).
- **Platforms.** "64-bit macOS, 64-bit Linux, 64-bit Windows, 64-bit OpenHarmony, and Android" [P] https://raw.githubusercontent.com/servo/servo/main/README.md
- **Wayland.** Not confirmed. The only lead is the Servo book's WSL note to set `WAYLAND_DISPLAY=''` to avoid a winit crash [S].
- **Process model and sandbox.** The default crate features include `"multiprocess"` [P] Cargo.toml. Sandbox: the old gaol sandbox "should work on Mac and Linux, but hasn't been audited" [S, 2016 mailing list]. The current default was not confirmed.
- **Web compatibility.** A WPT dashboard exists at https://servo.org/wpt/ (JS-rendered, figure not read). The October post says "Flutter web content no longer hangs" [P].
- **WebExtensions and DRM.** Not found.
- **Cadence.** Monthly releases 0.1.0 to 0.8.0. "A new LTS release / branch is introduced every 6 months ... The expected support duration is 9 months". "The LTS release will receive security fixes only. Patch releases will be released as needed; there is no fixed schedule." "Servo is provided AS IS and no specific guarantees are given." [P] book LTS page
- **License.** MPL-2.0 [P] crates.io
- **Size.** No figure. Devtools can be disabled, "which can reduce the size of the final binary" [P] October post.
- **Products.** Verso: "Verso is currently no longer maintained." [P] https://github.com/versotile-org/verso. servoshell is the demo browser: "We currently do not have any plans of publishing our demo browser servoshell to crates.io." [P] 0.1.0 post. No shipped third-party desktop product was confirmed.

---

## 4. Ladybird / LibWeb

- **Status.** "Ladybird is now in alpha. You can download it for macOS and Linux." "The alpha is a rolling channel, and we'll be pushing out automatic updates regularly." [P] https://ladybird.org/posts/alpha (2026-11-23). Roadmap: "2027: beta release for Linux and macOS." "2028: stable release for general use" [P] Documentation/FAQ.md. Latest release 2026.50.1, 2026-12-10 [P] GitHub API.
- **Embedding API.** None for third parties was found. Internal classes are `WebView::ViewImplementation` and `Hub::View` [P] Documentation/ProcessArchitecture.md. Only C++. UI/ holds only a Qt front end: `class WebContentView final : public WebContentViewBase, public RemoteView` [P] UI/Qt/WebContentView.h. LWN reports "Qt would be the only supported GUI" [S].
- **Wayland and macOS.** The Qt UI has WaylandWindow.cpp, WaylandPageSurface.cpp, X11Window.cpp and WebContentViewMac.mm [P] repo tree. "Linux still composites everything itself." On macOS, "Frames also go from our compositor to the window server without passing through the UI process" [P] https://ladybird.org/newsletter/2026-11-30
- **Process model and sandbox.** "Web content runs in sandboxed processes, and work that handles untrusted data, such as parsing images, is split off into further sandboxed helpers." "Every process in the table above except UI and Hub runs in a sandbox". "On Linux, sandboxes are built from seccomp and Landlock." "On macOS, sandboxes use Seatbelt." The UI "shows pages as rendered images and receives some of their text, but it never hosts a page's DOM or runs its JavaScript." [P] ProcessArchitecture.md
- **Web compatibility.** "We ended the month at 2,204,810 WPT subtests, a gain of 20,088." "Just over half of our web API interfaces are now implemented in Rust" [P] Nov 2026 newsletter.
- **WebExtensions, DRM and size.** Not found. Only "It supports WebDriver for automated testing, as well as the Firefox DevTools protocol." [P] alpha post.
- **Updates.** Delivered "through Sparkle on macOS ... and through your package manager on Linux" [P] newsletter. No LTS or security policy was found.
- **License.** "Ladybird is licensed under a 2-clause BSD license." [P] README
- **Products.** No third-party products found.

---

## 5. Gecko

- **Embedding API.** No supported desktop embedding API was found. GeckoView "is particularly suited for building mobile browsers, but it can be embedded as a web engine component in any kind of app." [P] https://firefox-source-docs.mozilla.org/mobile/android/geckoview/index.html. It is Android only, with Javadoc API. The last desktop embedding effort was "Lite-weight Embedding API for Mozilla based applications with native UI.", last edited "23 November 2014" [P] https://wiki.mozilla.org/Embedding/IPCLiteAPI
- **Desktop path is a fork.** On desktop the only route is Firefox's own front end: "gBrowser displays and manages the contents of a window's tabs. Older code and documentation often call it <xul:tabbrowser>... That element no longer exists" [P] https://firefox-source-docs.mozilla.org/browser/components/tabbrowser/docs/index.html. That route is a fork (Zen, Floorp, LibreWolf), which is out of scope.
- **Process model and sandbox.** "we heavily sandbox content processes to protect from external code." "Linux sandboxing mostly works by allowing / blocking system calls for child processes." [P] https://firefox-source-docs.mozilla.org/ipc/processes.html
- **Cadence.** "Firefox is moving to a two-week release cycle. The first release on the new cadence is Firefox 155 on September 1, 2026." [P] https://blog.mozilla.org/sumo/2026/08/19/firefox-new-release-cadence-and-what-to-expect/. ESR 153 is the next ESR [S, ghacks].
- **Not confirmed.** Wayland, WebExtensions, EME, license page, size and Sailfish embedlite status. Gecko is MPL-2.0 by common knowledge, but no license page was fetched.

---

## 6. System-webview wrappers

- **wry (Tauri).** "[WebKitGTK] is used to provide webviews on Linux which requires GTK", "WebKit is native on macOS", Windows uses WebView2. Child webviews are "supported on macOS, Windows and Linux (X11 Only)." [P] https://raw.githubusercontent.com/tauri-apps/wry/dev/README.md. wry 0.58.2 (2026-11-26) `build_as_child`: "Linux: ... Only X11 is supported. This method won't work on Wayland." "If you want to support child webviews on X11 and Wayland at the same time, we recommend using `WebViewBuilderExtUnix::build_gtk` with `gtk::Fixed`." [P] src/lib.rs in https://static.crates.io/crates/wry/wry-0.58.2.crate
- **Tauri 2.13.0.** "**unstable**: Enables unstable features... It unlocks the multiwebview APIs". `Window::add_child` is gated behind `unstable`. "x11 *(enabled by default)*: Enables X11 support. Disable this if you only target Wayland." [P] src/lib.rs in https://static.crates.io/crates/tauri/tauri-2.13.0.crate. "Tauri uses WebKit on macOS (through WKWebView ) and Linux (through webkit2gtk )." [P] https://v2.tauri.app/reference/webview-versions/. Note: webkit2gtk means GTK3 / webkit2gtk-4.1, not GTK4.
- **tauri-runtime-cef.** 3.0.0-alpha.7, 2026-11-06, "Tauri runtime interface for Chromium Embedded Framework", Apache-2.0 OR MIT. alpha.6 added "Allow CEF windowless browsers with an application-provided render handler and native window event callback." Pins `cef =154.5.0` [P] crates.io. Pre-release.
- **webview/webview (C/C++).** GTK + WebKitGTK on Linux, Cocoa + WebKit on macOS [P] https://raw.githubusercontent.com/webview/webview/master/README.md. Neutralino uses it ("Cross-platform webview library: MIT from [webview/webview]") [P].
- **saucer (C++).** "Linux | GTK4 & WebKitGtk", "MacOS | Cocoa & WKWebView"; "Licensed under MIT!" [P] https://raw.githubusercontent.com/saucer/saucer/master/README.md
- **Wails (Go).** "Uses native rendering engines - _no embedded browser_!" [P] https://raw.githubusercontent.com/wailsapp/wails/master/README.md
- **Common traits.** These wrappers add no engine of their own. Process model, sandbox, compatibility, extensions and DRM are those of WebKitGTK on Linux and WKWebView on macOS, so web behaviour differs per OS. No browser built on them was found.

---

## 7. Other engines

- **Microsoft Edge WebView2.** Windows only. "The Windows operating systems that are supported by Webview2 are the same as those supported by Microsoft Edge" [P] https://learn.microsoft.com/en-us/microsoft-edge/webview2/. Reports that a macOS/Linux port was halted are secondary.
- **Ultralight.** Proprietary. "Ultralight is a custom fork of WebKit supporting most of the modern web spec." It runs on Windows, macOS and Linux and renders "via the CPU to an offscreen bitmap, or integrate the GPU renderer". "A portion of our WebCore source code is available under LGPL on GitHub. Full source access is available with an Enterprise license." [P] https://ultralig.ht/. It is meant for in-app UI; Wayland, multiprocess and DRM were not found.
- **Blitz (Dioxus).** "Blitz is currently in a **beta** state. It can already render many popular no-JS websites" and "we *don't* want to support the entirety of browser features" [P] https://raw.githubusercontent.com/DioxusLabs/blitz/main/README.md. Not a browser engine.
- **Sciter.** Uses "HTML, CSS, and JS-like scripts" [P] https://sciter.com/. Commercial; not a modern-web engine.
- **litehtml.** "Using it as a full-featured browser engine is not recommended." [P]
- **NetSurf.** Own layout engine, GPL-2. Last release "NetSurf 3.11 released 28 Dec 2023" [P] https://www.netsurf-browser.org/. Not modern-web.
- **Flow (Ekioh).** Proprietary; no public embedding terms found [P] https://www.ekioh.com/flow/
- **Lightpanda.** Headless only, AGPL-3.0 [S].
- **Verso.** Archived (section 3).
- **Not checked.** Goanna/UXP (Pale Moon) and Igalia Ozone embedders.

---

## 8. How existing embedded-engine browsers are built

| Browser | Engine and layer | Shell toolkit | Shell to engine | Evidence |
|---|---|---|---|---|
| **Min** (v1.35.8, 2026-11-16) | Chromium via Electron 45.3.2 | HTML/JS shell running in its own WebContentsView (`nodeIntegration: true, contextIsolation: false`) | Shell page sends `ipc.send('createView', …)` / `ipc.send('callViewMethod', …)`. The main process creates one `WebContentsView` per tab, calls `win.getContentView().addChildView(...)` and positions it with `view.setBounds(...)` | [P] https://raw.githubusercontent.com/minbrowser/min/master/package.json, main/main.js, main/viewManager.js, js/webviews.js |
| **GNOME Web / Epiphany** | WebKitGTK (webkitgtk-6.0) | GTK4 + libadwaita (`dependency('gtk4')`, `dependency('libadwaita-1')`) | In-process GObject calls. `EphyWebView` subclasses `WebKitWebView` (`G_DECLARE_FINAL_TYPE (EphyWebView, …, WebKitWebView)`). Page-side features go through a web-process extension using `webkit_web_view_send_message_to_page (…, webkit_user_message_new ("EphyAutofill.Fill", …` | [P] https://gitlab.gnome.org/GNOME/epiphany/-/raw/main/meson.build, embed/ephy-web-view.h/.c |
| **servoshell** | Servo (libservo, in-process) | egui on winit via `egui_glow` | Direct Rust calls plus a command queue (`UserInterfaceCommand::CloseWebView(webview.id())`). Each webview is an egui `WebViewWidget` | [P] https://raw.githubusercontent.com/servo/servo/main/ports/servoshell/desktop/gui.rs, webview_widget.rs |
| **qutebrowser** (v3.7.0, 2026-04-03) | QtWebEngine | PyQt6 widgets ("A keyboard-driven, vim-like browser based on Python and Qt.") | `class WebEngineView(QWebEngineView)`, one per tab, with direct Qt API calls in-process. Chromium's renderer processes sit behind QtWebEngine | [P] README.asciidoc, qutebrowser/browser/webengine/webview.py |
| **KDE Angelfish** | QtWebEngine | QML + Kirigami ("Qt (including … QtQuick …)", "Kirigami2") | QML WebEngineView ("Touch actions … (done in QtWebEngine)") | [P] https://invent.kde.org/plasma-mobile/angelfish/-/raw/master/README.md |
| **Ladybird** | LibWeb (own) | Qt only in-tree | IPC: the UI process hosts `WebContentView : RemoteView`; WebContent and Compositor processes render, and the UI "never hosts a page's DOM or runs its JavaScript" | [P] ProcessArchitecture.md, UI/Qt/WebContentView.h |
| **Orion (Kagi)** | WebKit; "Forking WebKit, porting hundreds of APIs" | AppKit (macOS) | Own WebExtensions on top of WebKit ("run them natively on top of WebKit rendering engine", "support is still experimental") | [P] https://help.kagi.com/orion/faq/faq.html, https://help.kagi.com/orion/browser-extensions/macos-extensions.html |
| **Nyxt** (5.1.0, 2026-11-24) | Not named in the README | Common Lisp | Not confirmed | [P] README.org: "GNU/Linux - macOS (in development)" |
| **Verso** | Servo | n/a | Archived | [P] |
| *Forks, for contrast* | Arc (Chromium + Swift, to be sunset 22 Dec 2026), Vivaldi, Zen | | | [S] |

Orion's Linux status is disputed: the Kagi FAQ says "We are working on Orion for Linux and Windows" [P]. Digital Trends says "the Linux beta already stopped getting updates on October 2, 2026" [S].

Patterns:
1. **Native toolkit with an in-process engine widget.** GTK + WebKitWebView, Qt + QWebEngineView, AppKit + WKWebView, egui + Servo. The shell calls the engine API directly; the engine manages its own child processes.
2. **Web-tech shell.** Electron: the shell is a privileged web page, and tab views are created over IPC by the main process.

Page-side logic (autofill, reader mode) goes through engine-specific channels. Examples are the WebKit web-process extension with WebKitUserMessage, and Electron preload scripts.

---

## 9. Comparison table

Legend: Y = yes, P = partial or with caveats, N = no, ? = not confirmed. Web compat: "Chrome stable" means it tracks Chrome; "Chromium −N" means N majors behind Chrome.

| Engine | Embedding API (stability) | Bindings | Many views + own UI | Native Wayland embed | macOS | Multiproc + sandbox | Web compat | WebExtensions | DRM (Widevine) | Updates | License | Size (data found) | Shipped on it |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **CEF** | C/C++. ABI-stable only if CEF_API_VERSION is pinned; behaviour may change per major | C, C++; external .NET, Java, Python (dev), Go, Rust cef-rs | Y (Views; OSR without GPU compositing) | **N**: "missing ... embed CEF windows in third-party Wayland applications" (issue open) | Y (13+) | Y / Y | Chrome stable (M158) | P (Chrome-style browsers only) | Y (Google lists CEF; CDM download) | branch ~4 wk; stable fixes ~2 wk; LTS ~9 mo | BSD + Chromium | ~140–340 MB minimal archive | Steam, OBS, Adobe [S] |
| **Chromium //content** | C++, no stability promise | C++ | Y (as the embedder writes it) | Y (Ozone Wayland) | Y | Y / Y | Chrome stable | N (that is //chrome) | ? | Chrome cadence: "every two weeks" per current doc (conflict) | BSD + mix | ? | Android WebView |
| **Electron** | JS API; 3 majors supported | JS/TS | Y (BaseWindow + WebContentsView) | **Y** (default since 38.2) | Y (Ventura+) | Y / Y (off if nodeIntegration) | Chrome stable −0 (M156 in E45) | P (subset; "non-goal") | P (castLabs ECS fork; VMP not on Linux) | major every 8 wk | MIT | ? | Min |
| **Qt WebEngine** | C++/QML; Qt compatibility promise, no separate one for split releases | C++, QML, Python (PyQt/PySide) | Y (widgets/QML) | ? (no primary statement) | Y | Y / Y (seccomp + userns) | Chromium 140 + backports (≈ −16) | Y (MV3 only, since 6.10) | P (bring your own Widevine; codecs via build flag) | minor ~3 mo, security in patches | LGPLv3/GPL/commercial + Chromium LGPL2.1 | ? | qutebrowser, Angelfish |
| **WebKitGTK** | GObject C; additions-only policy | C, Rust (webkit6), GI languages | Y (GtkWidget) | **Y** | **N** | Y / Y (bubblewrap) | Safari-class WebCore, port gaps | N (Epiphany has its own, experimental) | N (EME experimental, Thunder dev-only) | stable 6-monthly, regular WSAs | LGPL-2.1/BSD | ? | GNOME Web, Tauri (Linux) |
| **WPE WebKit** | C; new WPE Platform API (2.50+, maturing) | C | P (own compositing) | Y (Wayland backend) | ? / N | Y / Y (bubblewrap) | as WebKitGTK | N | P (Thunder, embedded) | as WebKitGTK | LGPL/BSD | ? | set-top boxes, signage |
| **WKWebView** | Public Apple SDK | Swift, ObjC | Y (NSView/SwiftUI) | n/a (macOS only) | Y | Y / Y | Safari | **Y** (WKWebExtension, macOS 15.4+) | ? (FairPlay unclear) | with OS/Safari updates | system (WebKit LGPL/BSD) | 0 added | Orion (fork?), many apps |
| **Servo** | Rust crate 0.x; breaking changes monthly; LTS 9 mo best-effort | Rust, C (servo-capi) | Y (WebView per RenderingContext) | ? | Y | P (multiprocess feature; sandbox ?) | Partial (WPT not read) | N | N | monthly; LTS every 6 mo | MPL-2.0 | ? | servoshell (demo) |
| **Ladybird** | No third-party API | (C++/Rust internal) | Internal only | Y (Qt UI has Wayland code) | Y | Y / Y (seccomp + Landlock, Seatbelt) | Alpha (2.2 M WPT subtests) | N | ? | rolling alpha; beta 2027, stable 2028 | BSD-2 | ? | Ladybird only |
| **Gecko** | None for desktop (GeckoView = Android) | Java/Kotlin (Android) | Only by forking Firefox | n/a | n/a | Y / Y | Firefox | (Firefox has it, but only via fork) | (Firefox) | 2-week release | MPL-2.0 | ? | Firefox forks |
| **wry/Tauri** | Rust; multiwebview behind `unstable` | Rust (JS front end) | P (child webviews X11-only; GTK Fixed workaround) | **P** | Y (WKWebView) | inherits engine | per OS | N | N | frequent crates releases | MIT/Apache-2.0 | ? | none (browser) |
| **Ultralight** | C++ proprietary | C/C++ | offscreen bitmaps | ? | Y | ? | "most of the modern web spec" | N | ? | ? | proprietary (+ partial LGPL) | ? | game/app UIs |

Practical reading for a Linux-Wayland + macOS shell. Only two routes give native Wayland and macOS with one engine:
- **Electron** (Chromium, full compatibility, Wayland default, MIT; extensions partial; Widevine only via castLabs and unsigned VMP on Linux).
- **Qt WebEngine** (Chromium behind by ~16 majors with backports; MV3 extensions; Widevine bring-your-own; Wayland status not documented).

**CEF** is the strongest raw engine but cannot be embedded in a native Wayland window today. A per-OS split, WebKitGTK on Linux and WKWebView on macOS (what wry/Tauri do), gives native widgets on both. The cost is two engines, no WebExtensions on Linux, no Widevine on Linux, and different web behaviour per OS. **Servo** and **Ladybird** are not production-ready for this (Servo 0.x API; Ladybird alpha with no embedding API). **Gecko** is fork-only on desktop.

---

## 10. Could not be confirmed

- **Chrome release cadence.** Current Chromium `release_cycle.md` says a new major "every two weeks". CEF says branches "every ~4 weeks" and Electron says "Chromium's 4-week release schedule". Commit dates of the doc were not retrieved.
- **Chromium Wayland default.** `ozone_overview.md` still says X11 is the default. Electron's blog says Chromium defaults to Wayland. Chrome 140 auto-detection is secondary only.
- **CEF.**
  - Widevine handling: official docs are silent; the CDN download comes from a secondary source.
  - Extension API coverage per style.
  - libcef.so size.
  - Spotify and JetBrains as users.
  - Status of the fork-side Wayland patches.
- **Electron.** Stock Widevine status; app binary size.
- **Qt WebEngine.**
  - Native Wayland support (no primary doc).
  - Release and Chromium base of the next WebEngine minor: the dev branch says Chromium 146; the wiki lists 6.152.0 (unreleased).
  - Size; Flatpak sandbox behaviour.
  - Falkon and Konqueror engine use.
- **WebKitGTK and WPE.**
  - Per-view process model and site isolation.
  - Widevine availability.
  - Whether the WPE Platform API shipped stable in 2.54.
  - GNOME Flatpak runtime contents.
  - macOS support (secondary only).
- **WKWebView.**
  - FairPlay or any DRM for third-party macOS apps.
  - Supported manifest versions for WKWebExtension.
  - Whether Orion uses the system framework or its own WebKit build.
  - DuckDuckGo macOS engine use from source.
- **Servo.** Wayland support, sandbox default, current WPT pass rate, C header path, packaging.
- **Ladybird.**
  - EME, WebExtensions, binary size, Linux packaging formats.
  - Whether an AppKit front end still exists: LWN says Qt-only; only the Qt tree was seen.
- **Gecko.** Wayland and EME details; current Sailfish embedlite status; ESR 115 end date (sources conflict).
- **Tauri.** Whether `Window::add_child` inherits wry's X11-only limit; Tauri's process and security docs; any browser built on wry/Tauri.
- **Other engines.** Ultralight pricing, Wayland and multiprocess. Flow's embedding terms. Goanna/UXP and Igalia Ozone embedders were not checked.
- **Shells.** Falkon, Konqueror, Luakit, vimb, surf, Badwolf, DuckDuckGo macOS, Sailfish Browser and the Nyxt renderer were not checked from source. Epiphany's tab container was not checked either (AdwTabView assumed, unread).
- **Binary sizes.** No shipped-runtime size was measured for any engine. Only CEF's download archive sizes were found.
