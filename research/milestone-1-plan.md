# Milestone 1 plan: GPUI shell with WPE WebKit

Nothing was built or run for this plan. Every claim marked "read" was checked in source Claude downloaded to `/home/claude/.cache/claude-1000/s/284452648681/scratchpad/plan` (crate tarballs in `crates/`, WebKit 2.54 branch files in `webkit/`, kumo and nixpkgs files in `misc/`). No file was written in the repository and nothing was installed on the host.

Four findings change the research picture:

- **nixpkgs has no WPE WebKit package.** nixos-unstable has `webkitgtk_6_0` 2.54.3, `libwpe` and `libwpe-fdo` only (`pkgs/by-name/wp`, `li`, `we` and `all-packages.nix` read). The flake has to build WPE WebKit from the release tarball, which takes hours on this 6-core VM.
- **GPUI cannot build a frame without the `image` crate.** `RenderImage::new` takes `image::Frame`, and gpui does not re-export `image` (`src/assets.rs`, `src/gpui.rs` read).
- **`gpui-pre` is Zed's weekly snapshot, not a fork.** Its description reads "gpui-pre snapshot of zed@344bcda". `gpui` 0.3.0 is the official release from the new `zed-industries/gpui` repository, published 2026-12-09.
- **The WPE Rust crates are generated against kumo's WebKit fork.** The fork is upstream plus three context-menu commits. The crates carry no headless-display binding.

## 1. Verdict

Yes on paper. Each link exists in released code and each half has a shipping precedent, but nobody is known to have joined GPUI and WPE, so the spike has to prove it.

**Frame path, first choice**

1. `wpe_display_headless_new()` creates the stock headless display. It is passed to the web view with `WebView::builder().display(&display)`.
2. The view's `buffer-rendered` signal fires per frame (`connect_buffer_rendered` in the `wpe-platform` crate).
3. `wpe_buffer_import_to_pixels()` returns a `GBytes` (Rust: `Buffer::import_to_pixels() -> Result<glib::Bytes, glib::Error>`).
4. The pixels are BGRA8888 premultiplied, tightly packed, `width * 4` bytes per row. That is the byte order `RenderImage` documents ("in BGRA format"), so no channel swap.
5. The engine thread copies the bytes inside the signal handler, because the buffer owns them and is reused after release.
6. The shell wraps them: `image::RgbaImage::from_raw`, `image::Frame::new`, `gpui::RenderImage::new(vec![frame])`.
7. A `canvas` element paints with `Window::paint_image(bounds, bounds, corner_radii, frame, 0, false)`. The previous frame is released with `Window::drop_image`.

Which buffer kind arrives depends on the machine, and both go through the same call:

- Without a DRM device (this VM), WebKit sends `WPEBufferSHM`, and `import_to_pixels` returns its bytes without a copy.
- With a GPU, it sends `WPEBufferDMABuf`, and `import_to_pixels` reads it back with `gbm_bo_map`.

Precedents, all read:

- WebKit's own `Tools/WebKitTestRunner/wpe/PlatformWebViewClientWPE.cpp` does steps 1 to 4 exactly.
- GStreamer's `ext/wpe2` does the same for SHM buffers, on a dedicated thread.
- Zed's `remote_video_track_view.rs` draws live video on Linux with `gpui::img(Arc<RenderImage>)` and `window.drop_image(old)`.

**Input path**

- GPUI listeners on the web content element: `on_mouse_down`, `on_mouse_up`, `on_mouse_move`, `on_scroll_wheel`, and `on_key_down` / `on_key_up` with `track_focus`.
- Position is `event.position` minus the element origin, in logical pixels.
- The engine builds `Event::pointer_button_new`, `pointer_move_new`, `scroll_new` or `keyboard_new` and delivers it with `View::event`.
- Focus uses `focus_in` / `focus_out`. Size uses `Toplevel::resize`. Scale uses `Toplevel::scale_changed`.
- WebKit's test runner injects input into a headless view the same way (`EventSenderProxyClientWPE.cpp`, read).

Two gaps need translation:

- **Keys.** GPUI's `Keystroke` has only `key`, `key_char` and `modifiers`, no keycode or keysym. The shell maps it to an XKB keysym: a Unicode rule for printable characters, a small table for named keys. The engine gets the keycode from `wpe_keymap_get_entries_for_keyval` on the display's default US keymap, as the test runner does.
- **Scroll sign.** The WPE Wayland seat negates Wayland axis values (`WPEWaylandSeat.cpp`, read). GPUI's convention was not read, so the spike confirms the sign.

**Threading**

WebKit lives on one engine thread with its own `GMainContext` pushed as thread default.

- This is the GStreamer wpe2 pattern (`gstwpethreadedview.cpp`, read).
- WebKit's main thread is whichever thread initialises it (`MainThreadGeneric.cpp`), and its run loop takes the thread-default context (`RunLoopGLib.cpp`).
- GPUI's Linux loop is calloop and uses no GLib.
- Commands go in with `MainContext::invoke`. Events come out through a callback into an async channel that a GPUI foreground task awaits.

**Fallbacks, in order**

1. Frames: Claude's own `WPEDisplay` / `WPEView` subclass through `wpe_platform::{DisplayImpl, ViewImpl}`, taking buffers in the `render_buffer` vfunc with `get_drm_device` returning null to force SHM. kumo and GStreamer wpe2 work this way.
2. Threading: pump the GLib context from GPUI's main thread on a short timer.
3. Drawing: vendor `gpui_renderer_wgpu` and add a texture-update path, as herdr vendors `gpui-pre-linux`.
4. GPUI itself: `gpui-pre` pinned to `=0.3.16` if `gpui` 0.3.0 has a Linux defect.

**The stack is unworkable if any of these holds after the fallbacks**

- WPE WebKit 2.54 or later with WPEPlatform cannot be built in a Nix flake.
- Frames do not reach a GPUI window through either the signal or the vfunc.
- `View::event` input has no effect on the page.
- WebKit will not run beside GPUI's loop, on its own thread or pumped.
- On a real GPU machine, a 1168x858 view cannot hold 30 frames per second. This VM cannot test that, so it stays open until Chris runs the build on a desktop.

## 2. Spike

One agent. The WebKit build runs in the background from the first minute; the agent proves the GPUI half meanwhile.

**Rust to WPE: the existing crates plus one hand-written declaration**

- Use `wpe-webkit` and `wpe-platform` 2.54.3. They cover the web view, events, buffers and signals, and kumo ships on them.
- Hand-write `unsafe extern "C" { fn wpe_display_headless_new() -> *mut wpe_platform::ffi::WPEDisplay; }`. The symbol is in `libWPEWebKit-2.0.so`, which the sys crate already links (Arch's file list shows no separate platform library).
- Generating bindings would need the GIR toolchain for one function.
- Avoid the context-menu functions: they exist only in kumo's fork and would fail at link time.

**flake.nix shape**

```nix
{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs }: let
    system = "x86_64-linux";
    pkgs = nixpkgs.legacyPackages.${system};
    wpewebkit = pkgs.callPackage ./nix/wpewebkit.nix { };
    rust = with pkgs; [ cargo rustc clippy rustfmt pkg-config ];   # nixpkgs rustc is 1.99; the WPE crates need 1.92
    gpuiLibs = with pkgs; [ wayland libxkbcommon fontconfig freetype ];
    env = {
      LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (with pkgs; [ wayland libxkbcommon vulkan-loader libGL ]);  # dlopened by wgpu and gpui
      FONTCONFIG_FILE = pkgs.makeFontsConf { fontDirectories = [ pkgs.inter pkgs.dejavu_fonts ]; };
      BROWSER_MESA = "${pkgs.mesa}";                                # read only by the headless check script
    };
  in {
    packages.${system}.wpewebkit = wpewebkit;
    devShells.${system} = {
      gpui = pkgs.mkShell { nativeBuildInputs = rust; buildInputs = gpuiLibs; inherit env; };   # spike only, usable before WebKit is built
      default = pkgs.mkShell {
        nativeBuildInputs = rust;
        buildInputs = gpuiLibs ++ [ wpewebkit pkgs.glib pkgs.libsoup_3 ];
        env = env // {
          GIO_EXTRA_MODULES = "${pkgs.glib-networking}/lib/gio/modules";   # TLS, without it no https page loads
          SSL_CERT_FILE = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
        };
      };
    };
  };
}
```

`nix/wpewebkit.nix` is `webkitgtk_6_0.overrideAttrs`:

- `src` is `https://wpewebkit.org/releases/wpewebkit-2.54.3.tar.xz`. That version matches the nixpkgs recipe's patches and the crates; bump to 2.54.4 afterwards.
- `-DPORT=GTK` is replaced by `-DPORT=WPE -DENABLE_WPE_PLATFORM=ON -DENABLE_WPE_PLATFORM_HEADLESS=ON -DENABLE_WPE_PLATFORM_WAYLAND=OFF -DENABLE_WPE_PLATFORM_DRM=OFF -DENABLE_WPE_LEGACY_API=OFF`. These names were read in `OptionsWPE.cmake` on the 2.54 branch.
- Also switch off the minibrowser, documentation, introspection and webdriver. Those flag names were not read and must be checked against `OptionsWPE.cmake`.
- `propagatedBuildInputs = [ libsoup_3 ]`, `separateDebugInfo = false`.
- If the override fights back, write a standalone derivation from the same input list.
- The recipe requires the `big-parallel` system feature. Pass `--option system-features big-parallel` if Nix refuses.

The headless check script, not the dev shell, sets the software-GPU variables, so the same shell works on a GPU machine:

- `VK_ICD_FILENAMES=$BROWSER_MESA/share/vulkan/icd.d/lvp_icd.x86_64.json`
- `__EGL_VENDOR_LIBRARY_DIRS=$BROWSER_MESA/share/glvnd/egl_vendor.d`
- `LIBGL_ALWAYS_SOFTWARE=1`
- `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1`, because bubblewrap cannot nest in rootless podman. This is for the container check only, never for the packaged app.
- `WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1`

**Steps**

1. **Container and WebKit build.**
   - Run `podman volume create browser-nix`.
   - Add a wrapper script around the skill's `podman run ... docker.io/nixos/nix` line, with a host folder mounted as `CARGO_HOME`.
   - Write `flake.nix` and `nix/wpewebkit.nix`, then `git add -N` them (intent to add, not a commit).
   - Start `nix build .#wpewebkit --print-build-logs --no-link` in the background.
   - Take the tarball hash from the first hash-mismatch error.
2. **GPUI alone, while WebKit builds.**
   - In `devShells.gpui`, build a `spike/` crate with `gpui` and `gpui_platform` 0.3.0 that opens an 1100x760 window.
   - The window has a 264 px coloured sidebar with a label, and a `canvas` that paints a generated `RenderImage`, replaced every 500 ms, with `drop_image` on the old one.
   - Run it under `sway-unwrapped` headless and take two `grim` shots.
   - This settles whether GPUI presents on headless sway with lavapipe, which the research never found reported, and whether per-frame `paint_image` works.
   - If Vulkan fails, try wgpu's GL backend.
   - Also log `on_mouse_down` and try `swaymsg seat seat0 cursor press button1` and `wlrctl pointer click`. The skill says pointer clicks do not arrive for GTK; the answer for GPUI shapes the Milestone 1 test plan.
3. **WPE alone, no GPUI and no compositor.**
   - `spike/src/bin/wpe_probe.rs` starts the engine thread: context, headless display, web view, `toplevel.resize(1168, 858)`.
   - It loads `spike/test.html` by `file://`.
   - The page has:
     - a pure red block at a known spot;
     - a button that sets the title to `clicked`;
     - an autofocus input that sets `typed:<value>`;
     - a 3000 px body with colour bands and a scroll handler that sets `scrolled:<y>`;
     - a counter that repaints each second.
   - The probe logs each frame's size and the bytes at the red block, expected `[0, 0, 255, 255]`.
   - It then injects a click, the keys `hello` and a scroll, and logs the title changes.
4. **Joined.**
   - `spike/src/main.rs` is the step 2 window with the step 3 engine: frames into the canvas, GPUI listeners forwarding input, focus on click.
   - Under sway, take shots after start, after `wtype -s 1000 hello`, after a click and a scroll, and two shots one second apart.
   - Use the real pointer if step 2 showed it works. Otherwise use a `--self-test` flag that calls the same forwarding functions the listeners call.
   - Load `https://example.org` once to check TLS.
5. **Numbers and report.**
   - Log frames per second received and time per paint.
   - Keep the `browser-nix` volume: Milestone 1 reuses the built WebKit, and rebuilding costs hours.

**Pass**

- Step 3 logs the three titles and the red bytes.
- Step 4 shots show the page beside the sidebar, the typed text, the clicked state, a different band after the scroll, and a changed counter.
- The scroll direction is right.

**Fail**

Any item missing after the section 1 fallbacks.

**Time box**

Two failed WebKit build attempts beyond trivial flag fixes ends the spike with the logs. Steps 2 and 3 still report separately.

## 3. Milestone 1 architecture

A Cargo workspace with three crates. Dependencies point one way: `shell` depends on `core` and `engine`; neither of those knows the other or GPUI.

**`crates/core` (serde, serde_json, url; no toolkit)**

| Module | Job |
|---|---|
| `model.rs` | Ids, `Tab`, `TabGroup`, `Entry` (tab or group), `Workspace`, `BrowserState`. Navigation flags on `Tab` are `#[serde(skip)]`. |
| `state.rs` | `BrowserState::apply(&mut self, Action) -> Vec<Effect>`, the only place state changes. |
| `address.rs` | Typed text to a `Url` or a search URL; the short form the URL bar shows. |
| `commands.rs` | Command bar results for a query: open tabs, open URL, search, history, commands; the inline completion. |
| `history.rs` | Capped list of visited pages for the command bar. |
| `session.rs` | Versioned JSON encode and decode, load and save. |

- `Action` covers tabs, pins, groups, workspaces, address submit, and page updates coming from the engine.
- `Effect` is what the shell must do: `OpenView`, `LoadUrl`, `Navigate`, `CloseView`, `ShowView`, `CopyText`, `PersistSession`.

**`crates/engine` (wpe-webkit, wpe-platform, glib; no GPUI)**

```rust
pub struct Engine;
impl Engine {
    pub fn start(config: EngineConfig, on_event: impl Fn(EngineEvent) + Send + 'static) -> Engine;
    pub fn send(&self, command: EngineCommand);
}
pub enum EngineCommand { Open { view, size, url }, Close(view), Load { view, url }, GoBack(view), GoForward(view),
    Reload(view), Resize { view, size }, SetVisible { view, visible }, SetFocused { view, focused },
    Input { view, event: InputEvent }, SetDarkMode(bool) }
pub enum InputEvent { PointerMove {..}, PointerButton {..}, Scroll {..}, Key { keysym, pressed, modifiers } }
pub enum EngineEvent { Frame { view, width, height, pixels: Vec<u8> }, Title {..}, Url {..}, Loading {..},
    History { view, can_go_back, can_go_forward }, Favicon {..}, OpenRequested { view, url }, Crashed(view) }
```

- Modules: `thread.rs` (context, loop, command dispatch), `view.rs` (one web view: signals out, commands in), `input.rs` (`InputEvent` to `wpe_platform::Event`), `ffi.rs` (the headless declaration).
- The types are plain data. A later Ladybird or WKWebView engine implements the same two enums.
- There is no trait until the second engine exists.
- `EngineConfig` carries the data and cache directories for one shared `NetworkSession`.
- Background tabs get `SetVisible(false)`.
- `OpenRequested` comes from WebKit's `create` signal, so `target=_blank` opens a tab.
- Dark mode is the WPE setting `/wpe-platform/dark-mode`, as kumo sets it.

**`crates/shell` (binary `browser`: gpui, gpui_platform, image, futures)**

| File | Job |
|---|---|
| `main.rs` | Edges: environment, XDG paths, load session, start engine and app. |
| `app.rs` | Root view `BrowserWindow`: owns state, runs effects, applies engine events. |
| `keymap.rs` | All Milestone 1 key bindings. |
| `theme.rs`, `assets.rs` | Design tokens to `Theme`; icons and the Inter font. |
| `web_view.rs` | The canvas that paints the frame, input listeners, resize. |
| `key_translation.rs` | `Keystroke` to keysym; pure. |
| `text_input.rs` | Single-line input for the URL bar, command bar and group name. |
| `window_controls.rs` | The Linux strip: minimise, maximise, close, drag, resize edges. |
| `sidebar/` | `toolbar.rs`, `address_bar.rs`, `tab_list.rs`, `tab_row.rs`, `group.rs`, `bottom_bar.rs`. |
| `overlays/` | `popover.rs`, `workspace_switcher.rs`, `command_bar.rs`, `group_menu.rs`. |

- `text_input.rs` is adapted from gpui's `examples/input.rs` (Apache-2.0). `gpui-component` pins `gpui-pre =0.3.16` and cannot be used with `gpui` 0.3.0.
- `window_controls.rs` follows gpui's `examples/window_shadow.rs`.
- Overlays use `deferred(anchored())` with `occlude()`. The page is an image in GPUI's scene, so popovers draw over it with no extra work.

**Where state lives**

- `BrowserWindow`, one GPUI entity, owns `BrowserState` plus UI-only state: the open overlay, and per tab the current `Arc<RenderImage>` and favicon.
- Sidebar and overlay pieces are render functions over that state. Only the text inputs are entities of their own.
- WebKit objects live on the engine thread and nowhere else.
- Flow: a listener produces an `Action`; `apply` returns effects; `app.rs` turns them into `EngineCommand`s or a session save. Engine events re-enter as `Action::PageChanged`.

**Session**

- File: `$XDG_STATE_HOME/browser/session.json`, falling back to `~/.local/state`.
- Shape: `{version, active_workspace, next_id, workspaces: [{id, name, color, active_tab, pinned: [Entry], tabs: [Entry]}]}`.
- Written to a temp file and renamed, one second after the last change and on quit.
- A corrupt or unknown-version file is renamed to `session.json.bad` and reported on stderr. It is never overwritten.
- On restart only the active tab gets a web view; others load when first shown.
- Restore covers URL, title and structure. It does not cover each tab's back and forward list.
- Cookies and cache go under `$XDG_DATA_HOME/browser` and `$XDG_CACHE_HOME/browser`.

**Theme**

- `design/export_tokens.py` reads `browser_design.py` with Python's `ast`, without running it.
- It writes `design/tokens.json`: both `Theme` blocks, `WORKSPACES`, `GROUP_COLORS`, `SCRIM`, and the module-level sizes `SIDEBAR_W` 264, `CARD_MARGIN` 8, `LINUX_STRIP_H` 34, window 1440x900.
- It writes one SVG per entry of `ICONS` into `assets/icons/`.
- Both outputs are committed, so builds need neither Python nor the generator.
- `theme.rs` parses the JSON with `include_str!` and serde_json into `gpui::Rgba` values.
- Sizes written inline in generator functions (tab row 34 high, radius 8, URL bar 36 high, radius 10, and so on) are copied by hand into named constants beside each component.
- `Window::appearance()` and `observe_window_appearance` pick the theme.
- On Linux that value comes only from the XDG portal and defaults to Light (`xdg_desktop_portal.rs`, read). `BROWSER_THEME=dark|light`, read in `main.rs`, overrides it for screenshots.
- Milestone 1 is Linux, so every screen uses the Linux variant: the 34 px strip with controls. Design screens 01, 03 and 04 are drawn with macOS traffic lights and will differ there.

## 4. Dependencies beyond the approved list

| Dependency | Reason | Without it |
|---|---|---|
| `gpui_platform` 0.3.0 | `gpui_platform::application()` is how a gpui 0.3.0 app starts. | No entry point. It is part of GPUI, but a separate crate name. |
| `image` 0.25 (already compiled by gpui) | `RenderImage::new` takes `image::Frame`. | Each frame is wrapped in a BMP header and decoded by `gpui::Image::from_bytes`: one more copy and a decode per frame. |
| `glib` 0.22 (already compiled by the WPE crates) | Main context and loop, `Bytes`, signal handler types. | Raw `glib-sys` calls. Probably covered by "bindings for WPE", named to be sure. |
| `futures` 0.3 (already compiled by gpui) | Channel from the engine thread that wakes GPUI. | About 40 lines of hand-written waker mailbox on std. Workable. |

- **Not needed:** `gpui-component`, `dirs` (XDG variables read by hand), `uuid` (counter ids), `base64`, any xkb crate, rust-overlay, crane.
- **Assets, not crates:** Inter font files (OFL), Lucide icon paths (ISC) taken from the generator.
- **Nix only:** the WPE WebKit derivation, glib-networking, cacert, mesa for the headless check.

## 5. Test plan

**Unit tests in `core`, no UI.** They run with `cargo test -p browser-core` in seconds.

- **State:**
  - open, close and activate tabs; closing the active tab picks a neighbour;
  - pin and unpin;
  - group create, rename, recolour, collapse, ungroup, close, move to workspace, new tab in group;
  - workspace switch keeps each workspace's active tab;
  - invariants (unique ids, active tab exists) checked after every action over long scripted sequences.
- **Address:** bare host, host with port, IP, full URL, `file:` and `about:`, text with spaces to search, whitespace, international names, the display form.
- **Session:** round trip, missing file, corrupt file kept as `.bad`, unknown version, atomic save in a temp folder, restored tabs unloaded.
- **Commands:** ranking for a query, empty query, completion text, the action behind each result.

**Unit tests in `shell`, still no window.**

- Key translation table.
- `tokens.json` parses with both themes complete.

**Engine probe, in the container without a compositor.**

- An example binary loads a fixture page on the headless display.
- It asserts the title, the frame size, a known pixel, and the effect of an injected click, key and scroll.
- This covers the page-input path even if headless sway delivers no pointer.

**By screenshot, sway headless at 1440x900, grim, compared by eye with `screen-{1..4}-{dark,light}.png`.**

- A fixture session mirrors the design's Personal and Work layouts, with `file://` fixture pages.
- Screens: 01 sidebar with a loaded page; 02 workspace switcher and Linux controls; 03 command bar with `serv` typed; 04 tab group menu. Each in dark and light.
- Restart: run, quit, run, same sidebar.
- A second shot at `output scale 2` for HiDPI.
- Overlays open by keyboard through `wtype`. If the spike shows pointer injection fails, the group menu needs a key binding or a debug start option.

**Not checkable on this VM.** Chris checks these on a desktop.

- GPU frame rate.
- Portal-driven theme change.
- Window move and resize.
- The WebKit sandbox.

`address.rs` and `session.rs` are the parsing surfaces for the rule check in Chris's process.

## 6. Build order

Each step is one agent. Steps in the same group share no files.

| Step | After | Owns |
|---|---|---|
| S. Spike | none | `flake.nix`, `flake.lock`, `nix/wpewebkit.nix`, `spike/**`, the container script |
| 0. Scaffold and data model | S | Root `Cargo.toml`, the three crate manifests with every dependency declared, every `lib.rs` / `main.rs` with all `mod` lines and stub files, `core/src/model.rs` |
| A1. Reducer | 0 | `core/src/state.rs` |
| A2. Address | 0 | `core/src/address.rs` |
| A3. Session | 0 | `core/src/session.rs` |
| A4. Commands and history | 0 | `core/src/commands.rs`, `core/src/history.rs` |
| A5. Engine | 0 | `crates/engine/**` |
| A6. Tokens and assets | 0 | `design/**`, `assets/**`, `shell/src/theme.rs`, `shell/src/assets.rs` |
| A7. Text input | 0 | `shell/src/text_input.rs` |
| A8. Key translation | 0 | `shell/src/key_translation.rs` |
| B1. Window spine | A1, A3, A5, A6, A8 | `shell/src/main.rs`, `app.rs`, `keymap.rs`, `web_view.rs`, `window_controls.rs` |
| C1. Toolbar and URL bar | B1, A2, A7 | `sidebar/toolbar.rs`, `sidebar/address_bar.rs` |
| C2. Tab list | B1 | `sidebar/tab_list.rs`, `tab_row.rs`, `group.rs`, `bottom_bar.rs` |
| C3. Workspace switcher | B1 | `overlays/popover.rs`, `overlays/workspace_switcher.rs` |
| C4. Command bar | B1, A4, A7 | `overlays/command_bar.rs` |
| C5. Group menu | B1, A7 | `overlays/group_menu.rs` |
| C6. Package and check script | B1 | `flake.nix` package output, `scripts/**`, `tests/fixtures/**` |
| D. Design pass | all C | Fixes across `sidebar/` and `overlays/`; removes `spike/` |
| E. Own WPE platform (see section 7, risk 6) | D | `crates/engine/src/platform.rs` |

- A1 to A8 run together. C1 to C6 run together.
- Step 0 fixes the `Action` and `Effect` names.
- B1 fixes the render-function signatures, the overlay enum and the key bindings, so C steps only fill in their own files.
- C3 owns `popover.rs`. C5 uses it and may need to start after C3 lands it.
- C6 wraps the binary with the GIO module path, the certificate bundle and a RUNPATH for the dlopened libraries, as the herdr package does.

## 7. Risks and unknowns, ranked

1. **WPE WebKit must be built in the flake.** It takes hours per build here. Every WebKit bump and every user without a binary cache repeats it. Overriding the GTK recipe for the WPE port is untried.
2. **Frame cost.** Each frame is copied and uploaded as a new atlas texture; GPUI has no external-texture path on Linux. On a GPU machine, WebKit's DMA-BUF is read back to CPU memory. Large or HiDPI windows may miss 60 frames per second, and this VM cannot measure it.
3. **GPUI under headless sway with software Vulkan is unreported.** gpui accepts CPU adapters at start (read). If it cannot present, nothing in the shell can be screenshotted here.
4. **WebKit's web process needs EGL even for SHM output.** WPE forces accelerated compositing on, so Mesa llvmpipe must work in the container. The sandbox is off in the container, so sandbox paths on NixOS stay untested.
5. **Keyboard fidelity.** Keys reach pages as keysyms rebuilt from GPUI keystrokes with a US keycode guess. Dead keys, compose and input methods do not reach pages in Milestone 1.
6. **The stock headless display's limits.** It gives no cursor shape (the callback is a vfunc with no signal, and the view type is final), no system clipboard, and a fixed 60 Hz acknowledgement timer. Step E fixes these with an own display subclass. The crate's `DisplayImpl` is shaped for kumo and always installs a DRM device, which needs overriding in `class_init`.
7. **Browser chores outside the stated scope.** Real pages will hit `<select>` menus (the embedder must draw them), script dialogs, file choosers, downloads, permission prompts and context menus (not in upstream WPE). Only `target=_blank` is planned.
8. **The WPE crates.** They have one author and about 100 downloads, and are generated against a fork. Gaps are filled with hand-written FFI; vendoring is allowed by the MIT/Apache licence.
9. **`gpui` 0.3.0 is one day old and pre-1.0.** The fallback is `gpui-pre =0.3.16` through a `package =` rename.
10. **WebKit off the main thread.** There is precedent, but one call from the wrong thread crashes.
11. **Pointer injection in headless sway may not work.** Pointer handling in the shell would then be checked only at engine level and by Chris.
12. **The research is corrected on three points.** The renderer is wgpu, as it said. `hardware-acceleration-policy` is GTK-only and cannot force SHM on WPE. The `cog` in nixpkgs is Grafana's tool, not the WPE launcher.

**Decisions for Chris**

- The four dependencies in section 4.
- The app name and id. `browser` is a placeholder.
- Whether the command bar's history results belong in Milestone 1.
- Whether workspaces share cookies. The plan uses one shared session.
- Whether step E belongs in Milestone 1.
- Whether the spike may also run in a throwaway Arch container. Arch ships `wpewebkit` 2.54.4 with the headless platform, so this would give the verdict in under an hour while the Nix build runs. It departs from Nix-only builds.