{
  lib,
  rustPlatform,
  makeWrapper,
  pkg-config,
  wpewebkit,

  fontconfig,
  freetype,
  glib,
  libsoup_3,
  libxkbcommon,

  cacert,
  glib-networking,
  gst_all_1,
  libGL,
  vulkan-loader,
  wayland,
}:

let
  # gpui's Wayland backend and wgpu (Vulkan, with OpenGL as the fallback) load these with
  # dlopen, so the linker never sees them.
  dlopenedLibraries = [
    libGL
    vulkan-loader
    wayland
  ];

  # WebKit plays audio and video through these. Once the search path is set, GStreamer no longer
  # looks in its own folder, so core's elements (queues, capsfilter) must be named too; libav
  # decodes H.264 and AAC, which the other sets in nixpkgs leave out.
  gstreamerPlugins = [
    gst_all_1.gstreamer
    gst_all_1.gst-plugins-base
    gst_all_1.gst-plugins-good
    gst_all_1.gst-plugins-bad
    gst_all_1.gst-libav
  ];

  # Where the GnuTLS of nixpkgs looks for the system's certificate authorities.
  systemCertificates = "/etc/ssl/certs/ca-certificates.crt";
  bundledCertificates = "${cacert}/etc/ssl/certs/ca-bundle.crt";
in
rustPlatform.buildRustPackage {
  pname = "browser";
  inherit ((lib.importTOML ../crates/shell/Cargo.toml).package) version;

  # Only what the build reads, so that a change to the documents or scripts does not rebuild.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../assets
      ../packaging
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;

  nativeBuildInputs = [
    makeWrapper
    pkg-config
    rustPlatform.bindgenHook # xkbcommon-sys generates its bindings with libclang
  ];

  buildInputs = [
    fontconfig
    freetype
    glib
    libsoup_3
    libxkbcommon
    wpewebkit
  ];

  # The engine's tests start WebKit's helper processes and the shell's have not been tried
  # without a display; the build sandbox offers neither.
  cargoTestFlags = [
    "--package"
    "browser-core"
  ];

  postInstall = ''
    install -Dm644 packaging/io.github.SchotjeChrisman.Browser.desktop -t $out/share/applications
    install -Dm644 packaging/io.github.SchotjeChrisman.Browser.svg -t $out/share/icons/hicolor/scalable/apps
  '';

  # This runs after the fixup that drops every RUNPATH entry the binary does not link against.
  # RUNPATH instead of LD_LIBRARY_PATH because WebKit's helper processes and every program the
  # browser opens would inherit the variable.
  #
  # The wrapper's variables are meant to be inherited: WebKit's network process is the one that
  # loads the TLS backend from glib-networking and the certificate authorities. The system's
  # authorities win where there are any; NIX_SSL_CERT_FILE is the variable nixpkgs' GnuTLS reads.
  #
  # WebKit finds its helper processes, bubblewrap and xdg-dbus-proxy by the store paths it was
  # built with, so its sandbox needs nothing from here and stays on.
  postFixup = ''
    patchelf --add-rpath ${lib.makeLibraryPath dlopenedLibraries} $out/bin/browser

    wrapProgram $out/bin/browser \
      --prefix GIO_EXTRA_MODULES : ${glib-networking}/lib/gio/modules \
      --prefix GST_PLUGIN_SYSTEM_PATH_1_0 : ${lib.makeSearchPathOutput "lib" "lib/gstreamer-1.0" gstreamerPlugins} \
      --run '[ -e ${systemCertificates} ] || export NIX_SSL_CERT_FILE="''${NIX_SSL_CERT_FILE:-${bundledCertificates}}"'
  '';

  meta = {
    description = "Desktop web browser";
    mainProgram = "browser";
    platforms = [ "x86_64-linux" ];
  };
}
