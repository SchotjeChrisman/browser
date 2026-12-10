Findings, ranked high/medium/low. I checked the plan's scratchpad sources (/home/claude/.cache/claude-1000/s/284452648681/scratchpad/plan). I ran nothing and built nothing.

HIGH
1. SUSPECTED. The hand-declared `wpe_display_headless_new` is said to live in `libWPEWebKit-2.0.so`, based only on an Arch file list.
   - The research's compiling.md lists a separate pkg-config module and header for it (`wpe-platform-headless-2.0`, `<wpe/headless/wpe-headless.h>`).
   - The `wpe-webkit-sys` and `wpe-platform-sys` crates link only `wpe-webkit-2.0` and `wpe-platform-2.0`.
   - The source is `WPEPlatform/wpe/headless/WPEDisplayHeadless.cpp:192`. I could not find which library it is compiled into.
   - If it is a separate library, the spike fails at link time on a hand-written symbol.
   - Change: after step 1's build, run `nm -D` on every `.so` to locate the symbol. Add `wpe-platform-headless-2.0` to the link line (`cargo:rustc-link-lib` from a `build.rs` using pkg-config) if it is separate. Make this the first check, before any Rust.

2. SUSPECTED. The WebKit build will probably exceed this VM's resources.
   - The VM has 6 cores, 30 GB RAM with about 9 GB available, and 59 GB of free disk at 80% used.
   - The draft's own estimate is "hours". WebKit's link steps need several GB each.
   - The GPUI spike compiling in the same container at the same time competes for the same cores and memory. A nix store plus build directory for WebKit can exceed 40 GB.
   - Change: check `df` and set `--cores 4` and `--max-jobs 1`. Run the GPUI compile only after the WebKit compile phase. Treat the Arch-container shortcut (the last decision in the draft) as the default way to get a fast verdict, not an optional extra. The time box counts failed attempts but not OOM or disk-full, so add those as stop conditions.

3. CONFIRMED. The step order is wrong for the dependency chain. Step 0 and everything after it depends on the spike, yet the spike fixes the engine API only on paper.
   - A5 (engine) can start from a spike that only passed step 3 (WPE alone).
   - Change: let A1 to A4, A6, A7 and A8 (none touch WPE) start after step 0 without waiting for step 4 (joined). Gate only A5 and B1 on the spike result.

MEDIUM
4. CONFIRMED. The `cmakeFlags` for the override are partly unchecked. `ENABLE_WPE_LEGACY_API` exists (OptionsWPE.cmake:109). `ENABLE_DOCUMENTATION`, `ENABLE_INTROSPECTION` and `ENABLE_MINIBROWSER` exist (lines 102, 103, 150), and `ENABLE_WEBDRIVER` is at line 55. The draft says these are "not read".
   - `ENABLE_DOCUMENTATION` depends on `ENABLE_INTROSPECTION` (line 133).
   - The wpe-webkit and wpe-platform Rust crates need GIR/typelib only at their own build time, not at runtime.
   - Do the sys crates need the legacy-API headers? I did not check.
   - Change: replace the "must be checked" note with these names, and run a configure-only pass (`cmake` with no compile) first to catch bad flags in minutes.

5. SUSPECTED. Dark mode via the `/wpe-platform/dark-mode` setting is not supported by anything I found.
   - It cites kumo, but kumo's `servo.rs` hits for dark mode are in the Servo engine (`misc/kumo/src/engine/servo.rs:316`).
   - Nothing in `wpe-platform-2.54.3/src` mentions dark mode.
   - Change: verify the key in `WPESettings` in the 2.54 source before relying on it. The fallback is to inject a `prefers-color-scheme` override, or accept pages not following the theme and say so.

6. CONFIRMED. The wrong-thread risk is not covered by any test. Every `View::event`, `resize` and `scale_changed` call must run on the engine thread.
   - The plan says `Toplevel::resize` and `scale_changed` are called from the shell (listed as input path and size).
   - Change: route all of them through `EngineCommand`, which the architecture already implies, and add a `debug_assert!` on the thread id inside `view.rs`.

7. SUSPECTED. The `Toplevel` for a headless view may not exist or may not be reachable via `view.toplevel()` at the time of the first resize.
   - The headless display does create one (`WPEDisplayHeadless.cpp:96-98`).
   - The view-to-toplevel assignment timing was not read.
   - Change: step 3 should log the `toplevel()` result and call `resize` only after it is `Some`.

8. SUSPECTED. HiDPI and the second-screenshot scale test go through `scale_changed`, whose effect on the headless view is unverified. The research found no setter, only `wpe_view_get_scale`. The `scale_changed` method does exist on `Toplevel` in the crate (`auto/toplevel.rs:204`).
   - Change: add to the step 3 probe a frame-size check after `scale_changed(2.0)`.

9. SUSPECTED. The test plan cannot catch these failure modes:
   - a frame arriving at the old size after a resize;
   - a buffer copied after release (the copy happens in the signal, so this is probably fine, but nothing asserts a damaged frame under rapid repaints);
   - a crashed web process (`Crashed(view)` has no test);
   - two tabs sharing one `NetworkSession`.
   - Change: add one probe case each: resize mid-load, kill the web process, two views.

LOW
10. CONFIRMED. The dependency list is mostly complete. These are used but not named:
    - `async-channel` or `futures` is covered.
    - `glib-sys` and `gio` come with the WPE crates.
    - `libc` or the `wpe-platform-sys` crate is needed for the hand-written `unsafe extern` block; it is already a dependency of the WPE crates but is not named.
    - `wtype`, `wlrctl` and `grim` are Nix packages, not crates, and need to be in the container.
    - Change: add `wpe-platform-sys` to section 4. The raw `unsafe extern` declaration uses its types.

11. CONFIRMED. The screens differ between design (macOS traffic lights on 01, 03 and 04) and Linux build (34 px strip). That makes the "compared by eye" check inexact. The plan acknowledges this but does not say what "same" means.
    - Change: list the expected differences once, so a reviewer does not flag them.

12. SUSPECTED. The Step E "Own WPE platform" subclass is the largest single item and is not required by any stated milestone decision (cursor shape, clipboard). It was already offered as a decision for Chris, so it does not need a plan change.

Verified true:
- `connect_buffer_rendered` exists (`wpe-platform .../auto/view.rs:314`).
- `Toplevel::resize` and `scale_changed` exist.
- The headless display creates a toplevel.
- `wpe_display_headless_new` exists in source (`WPEDisplayHeadless.cpp:192`).
- The ENABLE_WPE_PLATFORM, `_HEADLESS`, `_DRM`, `_WAYLAND` and `LEGACY_API` option names exist.
- gpui's `ScrollEvent` exists (`interactive.rs:522`).
- The nixpkgs webkitgtk_6_0 recipe uses `-DPORT=GTK` and `requiredSystemFeatures = big-parallel`.