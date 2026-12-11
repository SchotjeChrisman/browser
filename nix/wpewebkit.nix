# WPE WebKit, which nixpkgs does not package. It is the source tree nixpkgs builds as
# webkitgtk_6_0, configured as the WPE port: the inputs below are that recipe's, less what only
# the GTK port and the features switched off here use, plus what gtk4 used to bring along.
{
  lib,
  clangStdenv,
  fetchurl,
  webkitgtk_6_0,

  bison,
  cmake,
  gettext,
  gperf,
  ninja,
  perl,
  pkg-config,
  python3,
  ruby,
  unifdef,

  at-spi2-core,
  bubblewrap,
  enchant,
  expat,
  flite,
  fontconfig,
  freetype,
  glib,
  gnutls,
  gst_all_1,
  harfbuzzFull,
  hyphen,
  icu,
  lcms2,
  libavif,
  libbacktrace,
  libdrm,
  libepoxy,
  libgbm,
  libgcrypt,
  libgpg-error,
  libGL,
  libintl,
  libjpeg,
  libjxl,
  libmanette,
  libpng,
  libpthread-stubs,
  libseccomp,
  libsoup_3,
  libsysprof-capture,
  libtasn1,
  libwebp,
  libxkbcommon,
  libxml2,
  libxslt,
  nettle,
  p11-kit,
  sqlite,
  systemdLibs,
  xdg-dbus-proxy,
  zlib,
}:

# Upstream recommends clang, and nixpkgs builds the GTK port with it.
clangStdenv.mkDerivation (finalAttrs: {
  pname = "wpewebkit";
  # The crates wpe-webkit and wpe-platform 2.54.3 ask pkg-config for 2.54 or newer.
  version = "2.54.4";

  src = fetchurl {
    url = "https://wpewebkit.org/releases/wpewebkit-${finalAttrs.version}.tar.xz";
    # As published in https://wpewebkit.org/releases/wpewebkit-2.54.4.tar.xz.sums
    sha256 = "1c26f099933666c14a87424907a67b0cb08263e8ea7c7065af644817c05051f7";
  };

  # The patches touch code both ports share. The one that matters lets the sandboxed helper
  # processes see the Nix store and the graphics drivers; without it no page loads. They are
  # written for the version nixpkgs has, so a nixpkgs update can stop them from applying here.
  inherit (webkitgtk_6_0) patches;

  postPatch = ''
    patchShebangs .
  '';

  nativeBuildInputs = [
    bison
    cmake
    gettext
    glib # gdbus-codegen
    gperf
    ninja
    perl
    perl.pkgs.FileCopyRecursive # copy-user-interface-resources.pl
    pkg-config
    python3
    ruby
    unifdef
  ];

  buildInputs = [
    at-spi2-core
    enchant
    expat
    flite
    fontconfig
    freetype
    glib
    gnutls
    gst_all_1.gst-plugins-bad
    gst_all_1.gst-plugins-base
    harfbuzzFull
    hyphen
    icu
    lcms2
    libavif
    libbacktrace
    libdrm
    libepoxy
    libgbm
    libgcrypt
    libgpg-error
    libGL
    libintl
    libjpeg
    libjxl
    libmanette
    libpng
    libpthread-stubs
    libseccomp
    libsysprof-capture
    libtasn1
    libwebp
    libxkbcommon
    libxml2
    libxslt
    nettle
    p11-kit
    sqlite
    systemdLibs
    zlib
  ];

  # wpe-webkit-2.0.pc requires libsoup-3.0, so whatever links WebKit needs it too.
  propagatedBuildInputs = [ libsoup_3 ];

  cmakeFlags = [
    (lib.cmakeFeature "PORT" "WPE")

    # The browser draws pages off screen and shows them in its own window, so of the displays
    # WPEPlatform can drive it needs the headless one only. The legacy API would need libwpe.
    (lib.cmakeBool "ENABLE_WPE_PLATFORM" true)
    (lib.cmakeBool "ENABLE_WPE_PLATFORM_HEADLESS" true)
    (lib.cmakeBool "ENABLE_WPE_PLATFORM_WAYLAND" false)
    (lib.cmakeBool "ENABLE_WPE_PLATFORM_DRM" false)
    (lib.cmakeBool "ENABLE_WPE_LEGACY_API" false)

    # The Rust crates carry their own bindings, and nothing drives the browser over WebDriver.
    (lib.cmakeBool "ENABLE_INTROSPECTION" false)
    (lib.cmakeBool "ENABLE_DOCUMENTATION" false)
    (lib.cmakeBool "ENABLE_MINIBROWSER" false)
    (lib.cmakeBool "ENABLE_WEBDRIVER" false)

    # WebKit starts these by the path it was built with, not through PATH.
    (lib.cmakeFeature "BWRAP_EXECUTABLE" (lib.getExe bubblewrap))
    (lib.cmakeFeature "DBUS_PROXY_EXECUTABLE" (lib.getExe xdg-dbus-proxy))
  ];

  meta = {
    description = "Web content engine for embedded devices, WPE port of WebKit";
    homepage = "https://wpewebkit.org/";
    license = lib.licenses.bsd2;
    platforms = lib.platforms.linux;
  };
})
