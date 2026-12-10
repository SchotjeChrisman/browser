GPUI research, as of 2026-12-10. Read-only; no project files written. Most facts come from crate tarballs and crates.io API JSON, not Context7 (no library-doc lookup was needed for Rust API signatures).

1. Dependency
- crates.io `gpui` max 0.3.0, created 2026-12-09, license Apache-2.0 (crates.io API, https://crates.io/api/v1/crates/gpui, primary). Its Cargo.toml: `default = ["font-kit", "wayland", "x11", "windows-manifest"]`, `wayland = []`, `x11 = ["scap?/x11"]` (https://static.crates.io/crates/gpui/gpui-0.3.0.crate, primary).
- Linux backend crates: `gpui_platform` 0.3.0 (2026-12-09) has `wayland = ["gpui_platform_linux/wayland"]`, `x11 = ["gpui_platform_linux/x11"]`, and on Linux `gpui_renderer_wgpu` (`"gpui_renderer_wgpu" ... optional = true`) (primary, crate tarball). `gpui_renderer_wgpu` 0.3.0 uses `wgpu` 31.0.1 on Linux with `backends: wgpu::Backends::VULKAN | wgpu::Backends::GL` (src/wgpu_context.rs, primary). So the renderer is wgpu, not blade. No blade string found in gpui 0.3.0.
- herdr-app pins the `gpui-pre` fork, which has newer releases: 0.3.13 (2026-11-16) to 0.3.16 (2026-12-07), Apache-2.0 (https://crates.io/api/v1/crates/gpui-pre, primary).
- Software Vulkan/GL (lavapipe, llvmpipe): not confirmed. No lavapipe or llvmpipe string in the crates. `force_fallback_adapter: false` in the atlas and renderer code. A `reject_software` flag exists in `new_with_options` and `new_rejecting_software` (gpui_renderer_wgpu src/wgpu_context.rs), but no caller was found in gpui_platform_linux.
- System libraries: not confirmed from a primary source. The Cargo.toml lists the deps (`xkbcommon/wayland`, `wayland-client`, `x11rb`, `ashpd`, `calloop-wayland-source`), but not the apt/nix packages. The herdr nixpkgs package lists `libxcb`, `libxkbcommon`, `fontconfig`, `freetype`, `zstd`, and `dlopenLibs = [ libGL vulkan-loader wayland ]` (https://raw.githubusercontent.com/NixOS/nixpkgs/master/pkgs/by-name/he/herdr-desktop/package.nix, primary).

2. herdr-app
- Root Cargo.toml on `master` (https://raw.githubusercontent.com/herdrdev/herdr-app/master/Cargo.toml, primary, version 0.1.21): `gpui = { package = "gpui-pre", version = "=0.3.14", features = ["render-to-image"] }`, `gpui_platform = { package = "gpui-pre-platform", version = "=0.3.14", features = ["font-kit", "x11", "wayland", "runtime_shaders"] }`, and `gpui_linux = { package = "gpui-pre-linux", version = "=0.3.14", features = ["render-to-image"] }` under `[target.'cfg(target_os = "linux")'.dependencies]`.
- Workspace: `members = ["crates/ghostty-sys", "crates/herdr-shell"]`, `exclude` lists `vendor/gpui-pre-linux` and others. `[patch.crates-io]` points `gpui-pre-linux` at `vendor/gpui-pre-linux`, with the comment "Our copy: snapping a maximized window to a half kept its old size (HERDR:)."
- Packaging: the herdr-app repo has no flake.nix. The nixpkgs package.nix is the packaging. It contains `patchelf --add-rpath ${lib.makeLibraryPath dlopenLibs} $out/bin/herdr-app` with the comment "A RUNPATH entry rather than LD_LIBRARY_PATH" (primary). Its `version = "0.1.21"`, `license = [ asl20 ofl mit ]`, and `doCheck = false`.
- Note: `gpui-pre` 0.3.14 is the lockfile's version (https://raw.githubusercontent.com/herdrdev/herdr-app/master/Cargo.lock).

3. Frame drawing (gpui 0.3.0 src, primary)
- `pub fn paint_image(&mut self, bounds: Bounds<Pixels>, image_bounds: Bounds<Pixels>, corner_radii: Corners<Pixels>, data: Arc<RenderImage>, frame_index: usize, grayscale: bool) -> Result<()>` (src/window.rs:5917)
- `pub fn drop_image(&mut self, data: Arc<RenderImage>) -> Result<()>` (src/window.rs:6055). Doc: "Removes an image from the sprite atlas."
- `App::drop_image(&mut self, image: Arc<RenderImage>, current_window: Option<&mut Window>)` (src/app.rs:3495).
- `RenderImage::new(data: impl Into<SmallVec<[Frame; 1]>>) -> Self` (src/assets.rs:61).
- `ImageSource::Render(Arc<RenderImage>)` (src/elements/img.rs:57).
- `pub fn paint_surface(&mut self, bounds: Bounds<Pixels>, image_buffer: CFRetained<CVPixelBuffer>)` (src/window.rs:6035) is gated to macOS/iOS. `surface()` is `#[cfg(any(target_os = "macos", target_os = "ios"))]`. No Linux DMA-BUF surface path found.
- `pub fn canvas<T>(prepaint: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> T, paint: impl FnOnce(Bounds<Pixels>, T, &mut Window, &mut App)) -> Canvas<T>` (src/elements/canvas.rs:10).

4. Input (src/elements/div.rs, src/input.rs)
- `pub fn on_mouse_down(&mut self, button: MouseButton, listener: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static)` (div.rs:125). Likewise `on_mouse_up`, `on_mouse_move`, `on_scroll_wheel(listener: impl Fn(&ScrollEvent, ...))` (div.rs:400), `on_key_down` (div.rs:519), `on_key_up` (div.rs:551).
- `fn track_focus(mut self, focus_handle: &FocusHandle) -> Self` (div.rs:811).
- `pub trait EntityInputHandler: 'static + Sized` with `text_for_range`, `selected_text_range`, `marked_text_range`, `unmark_text`, `paste` (src/input.rs:26). `Window::handle_input(&mut self, focus_handle: &FocusHandle, input_handler: impl InputHandler, cx: &App)` (src/window.rs:6380).
- Cursor: `pub fn set_cursor_style(&mut self, style: CursorStyle, hitbox: &Hitbox)` (src/window.rs:4936).
- Bounds and scale: `pub fn bounds(&self) -> Bounds<Pixels>` (src/window.rs:3541), `pub fn scale_factor(&self) -> f32` (src/window.rs:3818). Element bounds are the `bounds` argument to `canvas` paint, and `Interactivity` exposes `pub fn bounds` (div.rs:4440).
- Not confirmed: an element-level `bounds` accessor on a user element beyond the canvas closure.

5. Windows on Wayland (src/platform.rs, src/window.rs)
- `pub fn start_window_move(&self)` (window.rs:3696), `pub fn start_window_resize(&self, edge: ResizeEdge)` (window.rs:3164), `pub fn set_client_inset(&mut self, inset: Pixels)` (window.rs:3701), `pub fn window_decorations(&self) -> Decorations` (window.rs:3717).
- `pub enum WindowDecorations { Server, Client }` and `pub enum Decorations { Server, Client { tiling: Tiling } }` (platform.rs:871, 881). `ResizeEdge` has eight variants from `Top` to `TopLeft` (platform.rs:850).
- `TitlebarOptions { title, appears_transparent, traffic_light_position }`, with the comment "Refer to [`WindowOptions::window_decorations`] on Linux" (platform.rs:3053).
- Appearance: `pub enum WindowAppearance { Light, VibrantLight, Dark, VibrantDark }` (platform.rs:3101). `pub fn observe_window_appearance(&self, callback: impl FnMut(&mut Window, &mut App) + 'static) -> Subscription` (window.rs:2977). Also `App::window_appearance(&self)` (app.rs:2059).
- Window controls buttons: `WindowControls { fullscreen, maximize, minimize, window_menu }` (platform.rs:894). Not confirmed how to draw them without a source read.

6. Overlays: `pub fn anchored() -> Anchored` (src/elements/anchored.rs:39), `pub fn deferred(child: impl IntoElement) -> Deferred` (src/elements/deferred.rs:7). `Window::with_content_mask` exists (window.rs:4972).

7. gpui-component 0.13.0 (2026-12-07), Apache-2.0, https://static.crates.io/crates/gpui-component/gpui-component-0.13.0.crate (primary). Depends on `gpui = { package = "gpui-pre", version = "=0.3.16" }`. It has `src/input/input.rs` with `pub struct Input` (line 224), multi-line mode via `is_multi_line` (line 54). Single-line input is the default; not confirmed by a doc page.

8. Testing: `TestAppContext` (src/app/test_context.rs:35), `pub fn run_test` (src/test.rs:95), `#[gpui::test]` in examples/testing.rs (line 233), and `default` features plus `test-support = [..., "wayland", "x11", ...]`. Headless: `GPUI_HEADLESS` env var (gpui_platform_linux src/linux.rs:41, `if headless || std::env::var_os("GPUI_HEADLESS").is_some()`). Not found: any report of a GPUI app running under a headless Wayland compositor with software Vulkan.

Conflicts: gpui 0.3.0 (crates.io) vs herdr's `gpui-pre` 0.3.14 to 0.3.16 (the fork). Both are current, but they are different crate names and the fork is what herdr uses.

Not found / unconfirmed: system apt/nix packages needed for gpui 0.3.0 on Linux (only the herdr nix list was found, and it's a proxy); software Vulkan support; Wayland headless compositor reports; WindowControl button drawing API; gpui-component single-line input doc page.

Fetched: about 16 network fetches (crates.io API x10, crate tarballs x5, GitHub raw x4), 0 failed except the 404s noted (zed crates/gpui/README.md, herdr main branch Cargo.toml, gpui_linux and gpui_wgpu crates). Context7 was not used. Sources are primary (crate source, nixpkgs, herdr-app repo) apart from crates.io JSON metadata.