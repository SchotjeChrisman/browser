# Custom browser shell: herdr-desktop customization model and browser distribution

Research date: 2026-12-10. Read-only. Web facts come from scraper subagents. Each fact gives its URL and a verbatim quote. P means primary (vendor docs, source code or packaging manifests). S means secondary.
Local facts come from this machine: the herdr binaries and a nixpkgs 26.11 source snapshot in a podman volume, at
`~/.local/share/containers/storage/volumes/nixos-panel-nix/_data/store/zgkk0imi2fznmsxxj9y9rhhjsf1fy2b6-source`. That snapshot is called `<nixpkgs>` below. The matching upstream path is github.com/NixOS/nixpkgs/blob/master/<same path>.

---

## 1. herdr-desktop: how users customize the shell

### 1.1 What is installed on this machine

- herdr-desktop itself (the `herdr-app` binary) is **not installed here**. Installed are the terminal app `herdr` 0.9.0 (`~/.local/bin/herdr`, static ELF) and `hc` 0.1.23, a symlink to `~/.local/bin/herdr-core`. `~/.config/herdr/config.toml` belongs to the terminal app, not to the desktop app.
- herdr-desktop is the GitHub repo herdrdev/herdr-app. Local nixpkgs `<nixpkgs>/pkgs/by-name/he/herdr-desktop/package.nix`: `homepage = "https://github.com/herdrdev/herdr-app";`, `description = "Desktop app for persistent terminals and coding agents";`, `mainProgram = "herdr-app";`, `platforms = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ];` (P, local).
- Stack: Rust, GPUI and Ghostty's VT library, with QuickJS embedded. Same file: `rustPlatform.buildRustPackage`, `# wgpu (Vulkan, with OpenGL as fallback) and the Wayland backend load these with dlopen.`, and `# The binary also includes libghostty-vt, QuickJS, fonts and icons under other free licenses` (P, local).
- The shell's own frame ships as JS mods. Same file: `substituteInPlace defaults/frame/settings/main.js` (P, local).
- How the package bundles for macOS. Same file: `# The app bundle scripts/install-macos builds, without its ad-hoc signature.` It builds `app=$out/Applications/Herdr.app` with `Contents/MacOS/Herdr`, `Contents/Resources/Herdr.icns` and an Info.plist (P, local). Upstream therefore ships an ad-hoc-signed bundle from a script. Whether a Developer ID or notarized build exists was not confirmed.

### 1.2 The desktop app's customization model (repo herdrdev/herdr-app)

Source for 1-11: https://raw.githubusercontent.com/herdrdev/herdr-app/master/defaults/AGENTS.md (P).

1. **The whole UI is files.** "This folder is **the Herdr app's whole interface, as files**." File table: "`layouts/<name>.json` | the window and its whole look", "`keys.json` | what every key does", "`settings.json` | the person", "`mods/<name>/` | panels: small JavaScript programs", "`programs.json`".
2. **Location.** "The default app home is `~/.config/herdr-app`". `HERDR_APP_HOME` overrides it and `XDG_CONFIG_HOME` moves the root (https://raw.githubusercontent.com/herdrdev/herdr-app/master/docs/security.md, P).
3. **Hot reload with a last-good fallback.** "Edits apply at once. If a file is invalid, the app keeps the last good version and writes why to `<name>.error`". Also: "Saving any file reloads every copy in place".
4. **No web technology.** "You can't: use HTML, CSS, a web view, Node APIs or `setTimeout`". Mods are "JavaScript that describes **GPUI** elements ... There's no DOM: the script describes, Rust draws".
5. **Layouts** are a node tree: "Four types: `block`, `row` / `column`, `stack`", plus floating nodes. "Add an `options` object at the root of the layout" makes user-facing switch or choice options.
6. **Themes** are set per node: "`theme`: `graphite`, `ink`, `moss` (dark), `paper` (light), or the name of a file in `themes/`". Format: "`themes/<name>.json`: `{ "background", "foreground", "selection", "cursor"?, "ansi": [16 colors], "colors"?: {...} }`, all `#rrggbb`".
7. **Keys** have "Sections: `global`, `layout:<name>`, `terminal`, `mod:<name>`." An action may be "`<mod>.<command>` (delivered to that mod's `nextCommand()`)".
8. **settings.json** holds "What's about the user, never a look: { "zoom": 1, "sounds": { "enabled": true } }".
9. **Mods.** The manifest is `mod.json`: "{ "place": "right" | "left" | "top" | "bottom" | "none", "size": 320 }". Further fields are `focusable`, `palette`, `link_handlers` and `overlay`. Shipped example: `defaults/frame/palette/mod.json` = `{ "place": "none", "title": "Command palette" }` (P). Code shape: `export default class X extends View` with `init(props, cx)` and `render(cx)`. API: "The `herdr` module. All of it is in `herdr.d.ts`". The type files are `api/herdr.d.ts` and `api/gpui-kit.d.ts` (P).
10. **One command bus.** "The one way to change anything; keys, mods (`run(name, args)`), menus and you use the same list". Shipped layouts and mods are read-only; users clone them: `herdr-app do layout.clone '{"name":"main","as":"my-layout"}'`, `herdr-app do mod.clone '{"name":"files","as":"my-files"}'`.
11. **CLI and sharing.** `herdr-app check <mod folder>`, `herdr-app status`, `herdr-app commands`, `herdr-app shot`, `herdr-app --skill` (also in the repo README, "For agents"). "People share layouts at herdr.dev/layouts and mods at herdr.dev/mods", each with RECIPE.md and preview.png.
12. **Control socket.** "The app exposes a local control socket in its home so agents can inspect and drive the window." (docs/security.md, P)
13. **Trust model.** "A mod is trusted JavaScript running inside Herdr." and "There is no permission prompt for each program or network request." (docs/security.md, P)
14. **A capability-based embedder layer exists beneath this.** `crates/herdr-shell/src/plugin.rs`: "why the manifest has seven recognized fields: `id`, `name`, `version`, `shell-version`, `entry`, `dependencies`, and `capabilities`". `capability.rs`: "The default set is empty: a script gets no file, process, network, storage or clipboard access until the host grants it." `lib.rs`: "scripting interfaces, Standard Runtime compatibility, capability semantics and module behavior may change between minor releases" (all https://raw.githubusercontent.com/herdrdev/herdr-app/master/crates/herdr-shell/src/…, P). Not confirmed whether user mods go through this manifest.
15. Latest changelog entry seen: "## [0.1.21] - 2026-12-08" (https://raw.githubusercontent.com/herdrdev/herdr-app/master/CHANGELOG.md, P). The local nixpkgs snapshot packages 0.1.13.

### 1.3 The terminal app herdr and herdr-core (installed, read locally)

- `herdr --default-config` prints a fully commented TOML. "Place this file at ~/.config/herdr/config.toml". Sections: `[theme]` (built-ins "catppuccin, terminal, tokyo-night, dracula, nord, gruvbox, one-dark, solarized, kanagawa, rose-pine, vesper"; `auto_switch`, `dark_name`, `light_name`; `[theme.custom]` token overrides, plus `[theme.custom.light]` and `[theme.custom.dark]`), `[terminal]`, `[update]`, `[keys]` (prefix mode, every action rebindable, `[[keys.command]]` custom commands of type shell, pane or popup), `[server]`, `[ui]` (sidebar widths and collapse mode, borders, gaps, tab bar position, `tab_bar_right` status entries, `window_title` template, and `[ui.sidebar.agents]` / `[ui.sidebar.spaces]` rows built from tokens with inline `{ token, fg, bold, dim }` styles), `[ui.toast]`, `[ui.sound]`, `[session]`, `[remote]`, `[experimental]`, `[advanced]` (local, P).
- Chris's own config uses `name = "catppuccin-latte"` with a full `[theme.custom]` token set. That shows the pattern: a base theme plus token overrides.
- `herdr config check` "Validate config.toml and print diagnostics"; `herdr server reload-config` "Reload config.toml in the running server"; `herdr api schema` "Print or write the bundled API schema"; `herdr api snapshot` "Print the live session snapshot" (local help, P).
- `hc schema` prints "the API as JSON Schema, for app builders". The output is OpenRPC 1.3.2: "Terminal runtime for coding agents. JSON-RPC 2.0, one message per line on the hc socket (or framed after `hello`). Protocol generation 1. Errors carry a stable `data.kind`." It has 36 methods (terminal.*, machine.*, file.*, doc.get/set, events.subscribe, rpc.discover). Settings: "~/.config/herdr-core/config.toml" (local, P).

### 1.4 What "customizable like herdr-desktop" means in practice

Read from the facts above. This is a summary, not new research. The pattern has six parts:
- a native renderer with no DOM in the shell;
- a declarative layout tree (JSON) with per-node themes;
- JSON themes made of color tokens;
- a JSON keymap with scoped sections and actions routed to mods;
- sandboxed-in-design but trusted-in-practice JS mods (QuickJS) that describe native elements;
- one command bus shared by keys, menus, mods and a local control socket.

Edits hot-reload and fall back to the last good version. Shipped defaults are read-only and the user clones them to change them.

---

## 2. Distribution of a browser that bundles its own engine and sandboxed child processes

### 2.1 Cross-cutting: user namespaces

- Chromium: "Our primary sandbox no longer works on developer builds on some Linux distributions, namely Ubuntu, due to a security feature that restricts access to a powerful kernel feature, user namespaces." "Ubuntu ships with an AppArmor profile that applies to Chrome stable binaries installed at `/opt/google/chrome/chrome`". "You will need to run developer builds with the `--no-sandbox` command line flag, but be aware that this disables critical security features of Chromium and should never be used when browsing the open web." (https://chromium.googlesource.com/chromium/src/+/main/docs/security/apparmor-userns-restrictions.md, P)
- Ubuntu: "Ubuntu 23.10 and 24.04 LTS introduced new AppArmor-based features to reduce the attack surface presented by unprivileged user namespaces in the Linux kernel." "By making sure the `kernel.apparmor_restrict_unprivileged_unconfined` sysctl setting is enabled, a process that is unprivileged and unconfined cannot leverage `aa-exec` to change to a more favourable profile." "Please note that, if installed, LXD will completely disable the user namespace restriction feature when running, effectively making this sysctl irrelevant." (https://discourse.ubuntu.com/t/understanding-apparmor-user-namespace-restriction/58007, S: Ubuntu forum post dated 2025-03-27)
- electron-builder: "Ubuntu 24.04 introduced mandatory AppArmor profiles for application sandboxing. Specify a custom profile:" and "Without a profile, the app may be restricted by Ubuntu's default profile." (https://www.electron.build/docs/linux, P)

### 2.2 AppImage

- Runtime: "The runtime is the executable part of every AppImage. It mounts the payload via FUSE and executes the entrypoint." "Since the runtime is linked statically, libfuse2 is no longer required on the target system." (https://raw.githubusercontent.com/AppImage/type2-runtime/main/README.md, P)
- FUSE: "AppImages require a Linux technology called *Filesystem in Userspace* (or short *FUSE*)." "In Ubuntu 24.04, the libfuse2 package was renamed to libfuse2t64." Fallback: "./my.AppImage --appimage-extract-and-run" and "export APPIMAGE_EXTRACT_AND_RUN=1" (https://raw.githubusercontent.com/AppImage/docs.appimage.org/master/source/user-guide/troubleshooting/fuse.rst, P)
- "`--appimage-extract` extracts the contents from the embedded filesystem image, then exits. This is useful if you are using an AppImage on a system on which FUSE is not available." (https://raw.githubusercontent.com/AppImage/AppImageKit/master/README.md, P)
- Sandbox: there is no AppImage-level sandbox. The engine's own sandbox depends on host userns (2.1). AppImage-specific evidence is secondary only: a forum report says the FUSE mount is nosuid, so a setuid chrome-sandbox cannot work (https://forum.cursor.com/t/appimage-run-fails-without-no-sandbox-on-linux/168960, S, not read in full).
- Updates: "Use :code:`appimagetool -u` to embed update information (as specified in the AppImageSpec) and generate the corresponding :code:`.zsync` file you can upload to the place mentioned in the update information." (https://raw.githubusercontent.com/AppImage/docs.appimage.org/master/source/packaging-guide/optional/updates.rst, P). Spec example: "gh-releases-zsync|probono|AppImages|latest|Subsurface-*x86_64.AppImage.zsync" (https://raw.githubusercontent.com/AppImage/AppImageSpec/master/draft.md, P). "Since AppImageKit uses delta updates, the downloads are very small and efficient." (https://raw.githubusercontent.com/AppImage/AppImageUpdate/master/README.md, P). On electron-builder: "AppImages generated by :code:`electron-builder` cannot be updated using the usual tools." (updates.rst, P)
- Desktop integration is not automatic; a third-party tool does it. "`appimaged` is an optional daemon that watches locations like `~/bin` and `~/Downloads` for AppImages and if it detects some, registers them with the system" (https://raw.githubusercontent.com/AppImage/appimaged/master/README.md, P). AppImageLauncher: "On their first execution ... it displays a dialog prompting the user whether to run the AppImage once, or move it to a predefined location and adding it to the application menus" (https://raw.githubusercontent.com/TheAssassin/AppImageLauncher/master/README.md, P). Gear Lever: "Integrate AppImages into your app menu with **just one click**" (https://raw.githubusercontent.com/mijorus/gearlever/master/README.md, P).
- GPU and Wayland: do not bundle host graphics libraries. The excludelist lists libGL.so.1, libEGL.so.1, libdrm.so.2 and libwayland-client.so.0. libEGL: "Known to cause issues if it's bundled." libwayland-client: "New version of Mesa has some dependency issues with libwayland-client if it is bundled" (https://raw.githubusercontent.com/AppImageCommunity/pkg2appimage/master/excludelist, P).
- Codecs: no AppImage rule. The app bundles whatever it ships.
- Real browsers' AppImages: not confirmed.

### 2.3 Flatpak and Flathub

Policy (https://docs.flathub.org/docs/for-app-authors/requirements, P):
- "Static permissions must be kept to an absolute minimum. Applications should rely on XDG Portals..." and "When a suitable XDG portal exists, is supported across the ecosystem, and covers the application's use case... using the portal becomes mandatory instead of static permissions."
- "There is no network access during the build process."
- "Nightly releases, development snapshots, or any software requiring daily updates must not be published to either repo."
- "Simple web wrapper applications that embed local or remote content in a web engine without providing significant polish, functionality, or meaningful desktop integration will not be accepted."
- "If an application is provided by the upstream author or developers as a Flatpak outside of Flathub, third party submissions of it to Flathub will be rejected."
- Verification "may require placing a token under https://{domain name}/.well-known/org.flathub.VerifiedApps.txt".
- Linter (https://raw.githubusercontent.com/flathub-infra/documentation/main/docs/02-for-app-authors/12-linter.md, P): "Exceptions on Flathub are granted on a case-by-case basis." Apps "can apply for an exception by submitting a pull request to ... flatpak-builder-lint ... exceptions.json." "Please do not use LLMs in any way to handle exceptions PRs. The exception can be permanently denied in that case." `--socket=session-bus` and `--socket=system-bus`: "This exception is never granted."
- Updates (…/06-maintenance.md, P): "Flathub builds and publishes app updates after a change is made to an app's manifest." "Flathub runs a global External Data Checker action ... for all repositories in the GitHub organisation every two hours." A rule on in-app self-updaters was not found.

Nested sandbox:
- Flatpak forbids user namespaces inside the sandbox through seccomp. `common/flatpak-run.c` has "/* Don't allow subnamespace setups: */" with unshare, setns, mount and pivot_root, and clone with `CLONE_NEWUSER`, all returning EPERM. Also: "Disable recursive userns for all flatpak processes, as we need this to guarantee that the sandbox can't restructure the filesystem." (https://raw.githubusercontent.com/flatpak/flatpak/main/common/flatpak-run.c, P)
- Instead: "flatpak-spawn ... uses the Flatpak portal to create a copy of the sandbox it was called from, optionally using tighter permissions" (https://raw.githubusercontent.com/flatpak/flatpak/main/doc/flatpak-spawn.xml, P). `--sandbox` means "dropping all the extra permissions it would otherwise have, as well as access to the session/system/a11y buses and document portal." (flatpak-run.xml, P)
- zypak: "Allows you to run Chromium based applications that require a sandbox in a Flatpak environment, by using LD_PRELOAD magic and a redirection system that redirects Chromium's sandbox to use the Flatpak sandbox." It has a `ZYPAK_CEF_LIBRARY_PATH` option for CEF (https://raw.githubusercontent.com/refi64/zypak/master/README.md, P).
- Chromium's Flathub build patches the engine instead. `patches/chromium` holds "flatpak-Add-initial-sandbox-support.patch", "flatpak-Adjust-paths-for-the-sandbox.patch" and "flatpak-Expose-Widevine-into-the-sandbox.patch" (https://api.github.com/repos/flathub/org.chromium.Chromium/contents/patches/chromium, P, file names only). Cobalt README: "Chromium Flatpaks that don't use Zypak, like Chromium itself and Ungoogled Chromium, generally require this ['expose-pids'] and won't start without it. The feature also depends on unprivileged user namespaces being enabled on the host system." (https://raw.githubusercontent.com/refi64/cobalt/main/README.md, P)

Real manifests (finish-args, P):
- org.chromium.Chromium (https://raw.githubusercontent.com/flathub/org.chromium.Chromium/master/org.chromium.Chromium.yaml): `base: org.chromium.Chromium.BaseApp`, "--device=all", "--share=network", "--socket=wayland", "--socket=x11", "--filesystem=home", "--talk-name=org.freedesktop.FileManager1", "--talk-name=org.freedesktop.secrets". Codecs come from its own extension "org.chromium.Chromium.Codecs" with "directory: chromium/nonfree-codecs".
- com.brave.Browser (https://raw.githubusercontent.com/flathub/com.brave.Browser/master/com.brave.Browser.yaml): "--device=all", "--filesystem=host-etc", "--filesystem=home/.local/share/applications:create", "--filesystem=xdg-run/pipewire-0", "--allow=bluetooth".
- io.gitlab.librewolf-community (Gecko) (https://raw.githubusercontent.com/flathub/io.gitlab.librewolf-community/master/io.gitlab.librewolf-community.json): "--share=network", "--socket=wayland", "--socket=fallback-x11", "--socket=pulseaudio", "--socket=pcsc", "--socket=cups", "--filesystem=xdg-download:rw", "--device=dri", "--talk-name=org.freedesktop.FileManager1", "--talk-name=org.a11y.Bus".
- org.gnome.Epiphany (WebKitGTK) (https://raw.githubusercontent.com/flathub/org.gnome.Epiphany/master/org.gnome.Epiphany.json): "--device=dri", "--socket=wayland", "--socket=fallback-x11", "--share=network".

Wayland and GPU: "dri: Direct Rendering Interface. Necessary for GL." "--device=all can be used to access devices like webcams" (https://docs.flatpak.org/en/latest/sandbox-permissions.html, P). GL drivers come as runtime extensions: "An example of an extension point defined in runtime is the GL extension point used in Freedesktop SDK." (https://docs.flatpak.org/en/latest/extension.html, P)

Codecs: "org.freedesktop.Platform.ffmpeg-full is built as part of the Freedesktop SDK". It is declared with `add-extensions: org.freedesktop.Platform.ffmpeg-full: version: '24.08' ... directory: lib/ffmpeg; add-ld-path: .`. "the extension version must match the base runtime version." (https://docs.flatpak.org/en/latest/extension.html, P). A real use is Clapper's `"org.freedesktop.Platform.ffmpeg-full": { "version": "24.08", "directory": "lib/ffmpeg", "add-ld-path": "." ...}` (https://raw.githubusercontent.com/flathub/com.github.rafostar.Clapper/master/com.github.rafostar.Clapper.json, P).

Portals (https://raw.githubusercontent.com/flatpak/xdg-desktop-portal/main/data/org.freedesktop.portal.<Name>.xml, P):
- OpenURI: "Asks to open a URI." "``file://`` URIs are explicitly not supported by this method."
- FileChooser: "Asks to open one or more files."
- Settings: "``org.freedesktop.appearance`` ``color-scheme`` (``u``) Indicates the system's preferred color scheme." 0 means no preference, 1 dark, 2 light.
- Camera: "Request to gain access to the camera."
- ScreenCast: "Create a screen cast session."
- GlobalShortcuts: "Creates a global shortcuts session."
- Notification: "Sends a notification."

Default-browser registration: no portal method for it was found. Brave grants itself `--filesystem=home/.local/share/applications:create` (above). Its purpose is not stated in the manifest.

### 2.4 Snap

- Sandbox interface (https://snapcraft.io/docs/reference/interfaces/browser-support-interface/, P, page updated Jan 21, 2026): "allow-sandbox: true|false (defaults to false ) ... The allow-sandbox attribute may be used to give the necessary access to use the browser's sandbox functionality." "Auto-connect : no when allow-sandbox: true , yes otherwise". "A browser's internal sandbox requires numerous privileged security policy rules to work and is typically considered trusted outside of snapd . For this reason, --allow-sandbox=true is limited to trusted publishers only." "When --no-sandbox is used, the snap is confined regardless of the --allow-sandbox attribute". It is "intended to be used when using an embedded Chromium Content API or using the sandboxes in major browsers".
- userns: "The userns interface permits a snap to create new user namespaces . This is a system-level interface, and is not designed to be used with higher level snap applications." (https://snapcraft.io/docs/reference/interfaces/userns-interface/, P)
- Auto-connection: auto-connects exist "when: Store-set policy applies to let a given snap use an interface that would not be generally auto-connected." "a manual 'snap disconnect' of an auto-connection will inhibit a subsequent refresh from re-establishing the auto-connection" (https://snapcraft.io/docs/explanation/interfaces/interface-auto-connection/, P). The request process is on the forum at https://forum.snapcraft.io/t/process-for-aliases-auto-connections-and-tracks/455 (not read).
- Classic confinement: "being known to require classic confinement alone does not justify granting classic confinement." (https://snapcraft.io/docs/reference/administration/reviewing-classic-confinement-snaps/, P)
- Display, GPU and media interfaces (https://snapcraft.io/docs/reference/interfaces/<name>-interface/, P):
  - wayland: "allows access to compositors supporting Wayland protocol." Auto-connects "yes, except on Ubuntu Core".
  - opengl: "allows access to the OpenGL stack". Auto-connects "yes".
  - desktop: auto-connects "yes".
  - desktop-legacy: covers input methods ("ibus/fcitx"). Auto-connects "yes".
  - x11: auto-connects "yes".
  - audio-playback: auto-connects "yes". audio-record "is not enabled (auto-connected) by default".
  - camera: "allows access to all cameras". Auto-connects "no".
  - screen-inhibit-control: auto-connects "yes".
- Firefox snap (https://raw.githubusercontent.com/canonical/firefox-snap/stable/snapcraft.yaml, P): "confinement: strict"; plug `browser-sandbox: interface: browser-support allow-sandbox: true`; app plugs include audio-playback, audio-record, camera and opengl; `desktop: firefox.desktop`. Codecs are bundled as stage-packages: "# Not using the ffmpeg snap (which might provide a more recent version)".
- Updates, channels and default-browser registration from a snap: not confirmed (see section 4).

### 2.5 nixpkgs and flake builds on NixOS

Local `<nixpkgs>` (26.11), P:
- Chromium wrapper (`pkgs/applications/networking/browsers/chromium/default.nix`): `proprietaryCodecs ? true,`, `enableWideVine ? false,`, `commandLineArgs ? "",`. Wayland goes through `--add-flags "\''${NIXOS_OZONE_WL:+\''${WAYLAND_DISPLAY:+--ozone-platform-hint=auto --enable-features=WaylandWindowDecorations --enable-wayland-ime=true}}"`. The sandbox is chosen at run time: `if [ -x "/run/wrappers/bin/${sandboxExecutableName}" ] then export CHROME_DEVEL_SANDBOX=...`. It has a separate output: `outputs = [ "out" "sandbox" ];`. Runtime libraries: `libva pipewire wayland gtk3 gtk4 libkrb5` on `LD_LIBRARY_PATH`. Comment: `# libredirect causes chromium to deadlock on startup`.
- GN args (`chromium/common.nix`): `proprietary_codecs = true;`, `ffmpeg_branding = "Chrome";`, `use_vaapi = false;`, `use_pulseaudio = true;`, `use_qt5 = false;`, `use_qt6 = false;`.
- SUID sandbox module (`nixos/modules/security/chromium-suid-sandbox.nix`): `options.security.chromiumSuidSandbox.enable` with `default = false;`, "Whether to install the Chromium SUID sandbox which is an executable that Chromium may use in order to achieve sandboxing." It installs a `security.wrappers` entry with `setuid = true; owner = "root";`.
- Userns switch: `nixos/modules/security/misc.nix` sets `boot.kernel.sysctl."user.max_user_namespaces" = 0;` when its option is enabled (the option is about "the sysctl "user.max_user_namespaces"").
- Brave (`brave/make-brave.nix`) repackages upstream binaries with `src = fetchurl { inherit (archive) url hash; };`. It swaps in Nix's Vulkan: `ln -s ${lib.getLib vulkan-loader}/lib/libvulkan.so.1`, with the comment `# Chromium and Dawn dlopen libvulkan.so.1 by name.`. It applies the same `NIXOS_OZONE_WL` flags, uses `passthru.updateScript = ./update.py;` and `license = lib.licenses.mpl20;`.
- Firefox wrapper (`firefox/wrapper.nix`): "Firefox dlopens libavcodec by hardcoded soname, so each ffmpeg major needs explicit browser support". Options include `nativeMessagingHosts ? [ ]` and `extraPolicies ? { }`. `withPipewire` and `withFFmpeg` add pipewire and ffmpeg.
- herdr-desktop itself (1.1) is a working model for a Rust and GPU app. `dlopenLibs = [ libGL vulkan-loader wayland ]` is added with `patchelf --add-rpath` "rather than LD_LIBRARY_PATH: the app starts herdr-core, which passes its environment on to every terminal". It uses `passthru.updateScript = nix-update-script` and `copyDesktopItems` / `makeDesktopItem`.
- Review process (`CONTRIBUTING.md`): `nixpkgs-review pr 12345` for testing dependents. Auto-merge conditions: "the PR author should be @r-ryantm or a Nixpkgs committer; the invoker should be among the package maintainers on the targeted branch; the package should reside in `pkgs/by-name`." Exempt automation: "the @r-ryantm update bot, other maintainer‐approved bots that run update scripts".
- Default browser: `xdg.mime.defaultApplications` (example `{ "application/pdf" = "firefox.desktop";`) writes `environment.etc."xdg/mimeapps.list"` (https://raw.githubusercontent.com/NixOS/nixpkgs/master/nixos/modules/config/xdg/mime.nix, P).
- GPU: `hardware.graphics.enable` is "Whether to enable hardware accelerated graphics drivers." The module links "/run/opengl-driver" (https://raw.githubusercontent.com/NixOS/nixpkgs/master/nixos/modules/hardware/graphics.nix, P). Off NixOS: "Using Nix on non-NixOS distros, it's common to see GL application errors:" and nixGL is the fix (https://raw.githubusercontent.com/nix-community/nixGL/main/README.md, P).

Flakes:
- "The value returned by the outputs function must be an attribute set." "(e.g. packages.x86_64-linux must be an attribute set of derivations built for the x86_64-linux platform)". "inputs.nixpkgs.follows = "dwarffs/nixpkgs";". "Most flakes provide their functionality through Nixpkgs overlays or NixOS modules" (https://nix.dev/manual/nix/latest/command-ref/new-cli/nix3-flake.html, P)
- Output schema: `packages."<system>".default = derivation;` (with "# Executed by `nix build .`"), `apps."<system>".default = { type = "app"; ...`, `overlays.default = final: prev: { };`, `nixosModules.default = { config, ... }: { options = {}; config = {}; };`, `devShells."<system>".default`, `formatter."<system>"` (https://wiki.nixos.org/wiki/Flakes, S)
- Rust: "Rust applications are packaged by using the `buildRustPackage` helper from `rustPlatform`". "`buildRustPackage` requires a `cargoHash` attribute". `cargoLock` can vendor "directly from a `Cargo.lock` file" (https://raw.githubusercontent.com/NixOS/nixpkgs/master/doc/languages-frameworks/rust.section.md, P). The alternatives crane ("A [Nix] library for building [cargo] projects.") and naersk are documented in their READMEs (P).
- Nix-built AppImage: `nix bundle --bundler github:ralismark/nix-appimage`. "OpenGL apps not being able to run on non-NixOS systems is a **known problem**". "This requires Linux User Namespaces" (https://raw.githubusercontent.com/ralismark/nix-appimage/master/README.md, P)

### 2.6 macOS

- Bundle layout (CEF): "The application (app bundle) layout on MacOS is mandated by the Chromium implementation and consequently is not very flexible." "The "cefclient Helper" app is used for executing separate processes (renderer, plugin, etc) with different characteristics. It needs to have a separate app bundle and Info.plist file so that, among other things, it doesn't show dock icons." The tree is `cefclient.app/Contents/Frameworks/cefclient Helper.app/...` plus "Chromium Embedded Framework.framework" (https://raw.githubusercontent.com/chromiumembedded/cef/master/docs/general_usage.md, P). "Each code location must contain a flat list of code content." (https://developer.apple.com/tutorials/data/documentation/bundleresources/placing-content-in-a-bundle.json, P). LSUIElement: "A Boolean value indicating whether the app is an agent app that runs in the background and doesn't appear in the Dock." (…/information-property-list/lsuielement.json, P)
- Signing (https://developer.apple.com/tutorials/data/documentation/xcode/creating-distribution-signed-code-for-the-mac.json, P):
  - "Sign code from the inside out."
  - "Don't pass the --deep option to codesign when you sign code." The page gives the reason: "codesign --deep applies the same entitlements to both".
  - "add the --timestamp option" and "add the -o runtime option to enable the Hardened Runtime."
  - "Don't apply entitlements to library code." "You apply entitlements to a main executable."
- Notarization (https://developer.apple.com/tutorials/data/documentation/security/notarizing-macos-software-before-distribution.json, P):
  - Use a "Developer ID" certificate.
  - "Enable the Hardened Runtime capability".
  - "Include a secure timestamp".
  - "Don't include the com.apple.security.get-task-allow entitlement with the value set to any variation of true."
  - "Plug-ins don't declare their own entitlements. Instead, they inherit the entitlements of the host process."
  - Commands: `xcrun notarytool submit ... --keychain-profile "notarytool-password" --wait` and `xcrun stapler staple`. Stapling works for "bundle, disk image, or flat installer package". "While you can notarize a ZIP archive, you can't staple to it directly." (…/customizing-the-notarization-workflow.json, P)
- Entitlements (…/bundleresources/entitlements/<key>.json, P):
  - allow-jit: "You can create memory that's both writable and executable by passing the MAP_JIT flag ... The Hardened Runtime disallows this by default".
  - allow-unsigned-executable-memory: "exposes your app to common vulnerabilities in memory-unsafe code languages".
  - disable-library-validation: the default validation "prevents a program from loading frameworks, plug-ins, or libraries unless they're either signed by Apple or signed with the same Team ID".
  - device.camera and device.audio-input.
  - "Shared libraries, frameworks, and in-process plug-ins inherit the entitlements of their host executable." (…/security/hardened-runtime.json)
- Chromium per-helper entitlements (https://chromium.googlesource.com/chromium/src/+/main/chrome/app/<file>?format=TEXT, P):
  - app-entitlements.plist: device.audio-input, device.camera, device.bluetooth, device.print, device.usb, personal-information.location, personal-information.photos-library.
  - helper-renderer-entitlements.plist and helper-gpu-entitlements.plist: `com.apple.security.cs.allow-jit` true.
- Electron defaults (https://raw.githubusercontent.com/electron/osx-sign/main/entitlements/default.darwin.plist, P): allow-jit plus the same device and personal-information keys. It has no allow-unsigned-executable-memory or disable-library-validation key.
- App Store: "Apps that browse the web must use the appropriate WebKit framework and WebKit JavaScript. You may apply for an entitlement to use an alternative web browser engine in your app." (https://developer.apple.com/app-store/review/guidelines/ 2.5.6, P). The alternative-engine page is scoped to "iOS and iPadOS" (https://developer.apple.com/support/alternative-browser-engines/, P). So a non-WebKit browser goes outside the Mac App Store, with Developer ID and notarization.
- Universal binaries: "merge the resulting executable files into a single executable binary using the lipo tool." The Makefile uses `-target x86_64-apple-macos10.12`, `-target arm64-apple-macos11` and `lipo -create -output` (https://developer.apple.com/tutorials/data/documentation/apple-silicon/building-a-universal-macos-binary.json, P).
- Updates, Sparkle 2 (https://sparkle-project.org/documentation/, /publishing/, /sandboxing/, P):
  - "An appcast is an RSS feed".
  - "Add the `SUPublicEDKey` key to the Info.plist".
  - "Signatures are automatically generated when you make an appcast using generate_appcast tool." `./bin/sign_update`. "The generate_appcast tool automatically generates delta updates."
  - "changing your EdDSA keys can only be done if the update archive is a Developer ID code signed disk image (dmg)."
  - "The Installer XPC Service is required for Sandboxed applications."
  - "Sparkle distributions include XPC Services and helper tools that are signed with an ad-hoc signature and Hardened Runtime enabled". Those must be re-signed with the app's identity; the exact quote is fragmentary.
- Electron alternative: "Your application must be signed for automatic updates on macOS. This is a requirement of Squirrel.Mac." (https://raw.githubusercontent.com/electron/electron/main/docs/api/auto-updater.md, P)
- Default browser:
  - CFBundleURLTypes is "A list of URL schemes (http, ftp, and so on) supported by the app." (…/cfbundleurltypes.json, P)
  - `NSWorkspace.setDefaultApplication(at:toOpenURLsWithScheme:completion:)` is available from macOS "12.0". "If a change requires user consent, the system asks the for consent asynchronously before invoking the completion handler." The missing word is Apple's (…/appkit/nsworkspace/setdefaultapplication(at:toopenurlswithscheme:completion:).json, P).
  - `LSSetDefaultHandlerForURLScheme` has "deprecatedAt": "12.0" (…/coreservices/1447760-lssetdefaulthandlerforurlscheme.json, P).

---

## 3. Per-format checklist

**AppImage**
- [ ] Build on the oldest glibc the build targets (not confirmed; see section 4). Use the static type-2 runtime so the host needs no libfuse2.
- [ ] Leave GL, EGL, drm and wayland-client libraries out of the bundle (excludelist).
- [ ] Handle the engine sandbox: setuid helpers cannot work from the FUSE mount. Unprivileged userns can be blocked on Ubuntu 24.04+ by AppArmor. Ship an AppArmor profile or tell users how to add one. Never default to `--no-sandbox`.
- [ ] Embed update info (`appimagetool -u`, `gh-releases-zsync|…`) and publish the `.zsync` file.
- [ ] Desktop and default-browser integration comes from appimaged, AppImageLauncher or Gear Lever, or from a first-run "install .desktop" action in the app.
- [ ] Bundle codecs inside the image.

**Flatpak / Flathub**
- [ ] Choose the sandbox route: patch the engine to spawn children through the Flatpak sandbox (Chromium's patches), or use zypak (Chromium, Electron, CEF). Userns inside Flatpak is blocked by seccomp.
- [ ] Use finish-args as tight as Epiphany and LibreWolf: wayland, fallback-x11, dri, network, pulseaudio, plus portals. `--device=all` and `--filesystem=home` need a linter exception granted case by case.
- [ ] Use portals for files, URIs, camera, screencast (PipeWire), settings (color-scheme), notifications and global shortcuts.
- [ ] Codecs: the `org.freedesktop.Platform.ffmpeg-full` extension, version matched to the runtime, or an app-specific codecs extension.
- [ ] Flathub: no network during build (vendor all sources), stable releases only, verified domain token, upstream submits it themselves. Updates go through manifest PRs and the External Data Checker. Not a "simple web wrapper".
- [ ] Default-browser registration: no portal found. Unresolved.

**Snap**
- [ ] Use `confinement: strict` and plug `browser-support` with `allow-sandbox: true`. This is limited to trusted publishers and does not auto-connect, so it needs a store request on the forum.
- [ ] Plug wayland, x11, opengl, desktop, desktop-legacy, audio-playback, audio-record (manual), camera (manual) and screen-inhibit-control.
- [ ] Bundle codecs as stage-packages (Firefox's approach).
- [ ] Channels, refresh and default browser: confirm before committing (section 4).

**nixpkgs / NixOS flake**
- [ ] Ship `packages.<system>.default` (built with `rustPlatform.buildRustPackage` and `cargoHash`/`cargoLock`, or with crane), plus `overlays.default` and optionally `nixosModules.default`, and have users set `inputs.nixpkgs.follows`.
- [ ] Add GL, Vulkan and Wayland as `dlopen` libraries to RUNPATH (herdr-desktop's `patchelf --add-rpath`), not through LD_LIBRARY_PATH, if child processes inherit the environment.
- [ ] Sandbox: userns works on default NixOS. A setuid fallback needs a NixOS module that installs `security.wrappers`, like `security.chromiumSuidSandbox`. Pick it up through an env var such as `CHROME_DEVEL_SANDBOX`.
- [ ] Wayland on by default, or gated like nixpkgs' `NIXOS_OZONE_WL`. Expose `commandLineArgs`.
- [ ] Desktop item via `makeDesktopItem`. Default browser via `xdg.mime.defaultApplications`.
- [ ] For nixpkgs: place the package in `pkgs/by-name`, set `passthru.updateScript` (nix-update-script, so r-ryantm can update it), test with `nixpkgs-review`, set `meta.license`, mark unfree parts as unfree.

**macOS**
- [ ] Bundle: main .app, helper .app bundles in `Contents/Frameworks` (LSUIElement, own Info.plist), engine framework in `Contents/Frameworks`, a flat list of code per location.
- [ ] Sign inside out, without `--deep`, with `--timestamp -o runtime`, using a Developer ID Application certificate.
- [ ] Per-executable entitlements: allow-jit on renderer and GPU helpers. Device and personal-information keys on the main app. Add disable-library-validation or allow-unsigned-executable-memory only if the engine needs them. No get-task-allow.
- [ ] Build a universal binary with `lipo -create` (arm64 + x86_64) for every executable.
- [ ] `notarytool submit --wait`, then `stapler staple` the .app and the .dmg.
- [ ] Updates: Sparkle 2 with an EdDSA `SUPublicEDKey`, `generate_appcast`, its XPC services re-signed, and a Developer ID DMG.
- [ ] Default browser: CFBundleURLTypes for http and https, CFBundleDocumentTypes for HTML (not confirmed), and `NSWorkspace.setDefaultApplication(at:toOpenURLsWithScheme:)`. The system asks the user to consent.
- [ ] No Mac App Store for a non-WebKit engine (2.5.6; the alternative-engine entitlement is iOS/iPadOS).

---

## 4. What could not be confirmed

herdr
- herdr-desktop is not installed on this machine, so its local config could not be read. Its model comes from the herdrdev/herdr-app repo docs only.
- Whether user mods use the capability manifest of `crates/herdr-shell` or run fully trusted. security.md says trusted.
- `docs/commands.md`, `api/herdr.d.ts` contents, and the herdr TUI's plugin and socket API docs were not read.
- Whether upstream ships a Developer ID-signed or notarized macOS build (nixpkgs notes an ad-hoc signature).

AppImage
- The exact sysctl name `kernel.apparmor_restrict_unprivileged_userns`. The fetched Ubuntu post names only `kernel.apparmor_restrict_unprivileged_unconfined`.
- Whether the type-2 runtime still needs `fusermount` or fuse3 on the host.
- The nosuid-mount explanation (secondary only) and docs.appimage.org's Electron sandboxing page.
- How real browsers ship AppImages (Ungoogled-Chromium, Floorp, Zen, LibreWolf, Thorium).
- glibc baseline advice, linuxdeploy, and AppImageLauncher's maintenance status.

Flatpak / Flathub
- The Firefox Flathub manifest (`flathub/org.mozilla.firefox` returned 404) and how Firefox's content sandbox works inside Flatpak.
- Default-browser registration from inside a Flatpak. No portal was found; Brave's `home/.local/share/applications:create` is suggestive only.
- Flathub's policy on in-app self-updaters, and the exception criteria for `--device=all`.
- Whether the Chromium BaseApp's flextop and cobalt modules fully replace zypak. The BaseApp branch (26.08) differs from the version Chromium pins (25.08).

Snap
- The Chromium and Brave snap manifests: the Launchpad URLs failed.
- The store's auto-connection request process, quoted verbatim.
- Refresh and update behaviour: timers, hold, refresh-app-awareness and channels.
- Default-browser registration from a snap (snapd userd / xdg-settings).
- Portal use inside snaps.

nixpkgs
- The NixOS manual's own flake-consumption example (`environment.systemPackages = [ inputs.x.packages.${pkgs.system}.default ]`) and the flake output schema from the Nix manual. The schema here is from the wiki (S).
- How nixpkgs treats Widevine as unfree beyond the `enableWideVine ? false` default.

macOS
- Chromium's helper naming (Helper, Helper (GPU), Helper (Renderer), Helper (Plugin)) and its helper-Info.plist keys.
- helper-plugin-entitlements.plist decoded empty.
- How osx-sign assigns entitlements per helper.
- CFBundleDocumentTypes, public.html and LSHandlerRank text.
- `hdiutil create` flags.
- Chromium's updater design (the doc fetch came back empty).
- The exact wording of the macOS default-browser consent prompt.
- Whether any App Store alternative-engine entitlement applies to macOS. Only an iOS/iPadOS scope was found.

Housekeeping note: the scraper subagents went over their shared memory index cap. One of them removed two pointer lines ("Music", "WebKit-engine") from `~/.claude/agent-memory/scraper/MEMORY.md`. The topic files are still on disk.
