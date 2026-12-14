# L156 cyex deck for Nix: the released .deb, patched to run on nixpkgs' libraries.
# `node tools/nix-bump.mjs <deb>` rewrites version and hash for each release.
{
  lib,
  stdenv,
  fetchurl,
  dpkg,
  autoPatchelfHook,
  wrapGAppsHook3,
  glib,
  glib-networking,
  gtk3,
  cairo,
  gdk-pixbuf,
  librsvg,
  dbus,
  openssl,
  libsoup_3,
  webkitgtk_4_1,
  libayatana-appindicator,
  gsettings-desktop-schemas,
  gst_all_1,
}:

let
  # What WebKit plays Twitch with: HLS demux, MPEG-TS and fMP4, H.264/AAC (libav), sound out
  # (pulse in -good), and the VA-API decoders (`va` in -bad) for hardware decode.
  gstPlugins = with gst_all_1; [
    gstreamer
    gst-plugins-base
    gst-plugins-good
    gst-plugins-bad
    gst-plugins-ugly
    gst-libav
  ];
in
stdenv.mkDerivation (finalAttrs: {
  pname = "cyex-deck";
  version = "0.1.14";

  src = fetchurl {
    url = "https://github.com/cyex-app/cyex-deck/releases/download/v${finalAttrs.version}/cyex-deck_${finalAttrs.version}_amd64.deb";
    hash = "sha256-KZ7cfSi9UeXSp4XZ9a5Un0B8yhK8BPnL6u+8Oxm+XxI=";
  };

  nativeBuildInputs = [
    dpkg
    autoPatchelfHook
    wrapGAppsHook3
  ];

  # The binary's NEEDED libraries, plus what the wrapper puts on the search paths (TLS for
  # WebKit's network process, SVG icons, GSettings schemas).
  buildInputs = [
    stdenv.cc.cc.lib
    glib
    glib-networking
    gtk3
    cairo
    gdk-pixbuf
    librsvg
    dbus
    openssl
    libsoup_3
    webkitgtk_4_1
    gsettings-desktop-schemas
  ];

  # dlopened by name, so autoPatchelf can't see them: the tray (L136) and GStreamer's version
  # check (L153).
  runtimeDependencies = [
    libayatana-appindicator
    gst_all_1.gstreamer
  ];

  unpackPhase = ''
    runHook preUnpack
    dpkg-deb -x "$src" .
    runHook postUnpack
  '';

  dontConfigure = true;
  dontBuild = true;

  # Tauri's hidden entry (`cyex deck.desktop`) stays out: app.cyex.deck.desktop is the one (L71).
  installPhase = ''
    runHook preInstall
    install -Dm755 usr/bin/cyex-deck "$out/bin/cyex-deck"
    install -Dm644 usr/share/applications/app.cyex.deck.desktop "$out/share/applications/app.cyex.deck.desktop"
    cp -r usr/share/icons "$out/share/icons"
    runHook postInstall
  '';

  # Nix owns the files: the app never downloads or replaces itself (L156; 0.1.14 has no AppImage
  # to replace either). The app sets its own WebKit and GStreamer switches at start (L81, L123,
  # L137), as on any Linux, so none are set here.
  preFixup = ''
    gappsWrapperArgs+=(
      --set CYEX_NO_SELF_UPDATE 1
      --unset APPIMAGE
      --prefix GST_PLUGIN_SYSTEM_PATH_1_0 : "${lib.makeSearchPathOutput "lib" "lib/gstreamer-1.0" gstPlugins}"
    )
  '';

  passthru = { inherit gstPlugins; };

  meta = {
    description = "Light Twitch viewer: streams, chat and clips in one small native window";
    homepage = "https://github.com/cyex-app/cyex-deck";
    downloadPage = "https://github.com/cyex-app/cyex-deck/releases";
    # No licence is published with the source: all rights reserved.
    license = lib.licenses.unfree;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    platforms = [ "x86_64-linux" ];
    mainProgram = "cyex-deck";
  };
})
