{
  stdenv,
  rustPlatform,
  lib,
  pkg-config,
  nodejs_24,
  libX11,
  webkitgtk_4_1,
  libayatana-appindicator,
  libXtst,
  libxkbcommon,
  libpulseaudio,
  wrapGAppsHook3,
  librsvg,
  git,
}:
let
  cargoToml = fromTOML (builtins.readFile ../Cargo.toml);
  pname = cargoToml.package.name;
  version = cargoToml.package.version;
in
rustPlatform.buildRustPackage {
  inherit pname;
  inherit version;

  nativeBuildInputs = [
    pkg-config
    nodejs_24
    wrapGAppsHook3
    git
  ];

  buildInputs = [
    librsvg
  ]
  ++ lib.optionals stdenv.hostPlatform.isLinux [
    libX11
    libXtst
    libxkbcommon
    libpulseaudio
    webkitgtk_4_1
    libayatana-appindicator
  ];

  src = builtins.path {
    name = pname;
    path = lib.cleanSource ../.;
  };

  cargoLock.lockFile = ../Cargo.lock;

  preBuild = ''
    npm ci --prefix ui
    npm --prefix ui run build
  '';

  # Set Environment Variables
  RUST_BACKTRACE = "full";

  postInstall = ''
    install -Dm444 *.desktop -t $out/share/applications
    install -Dm444 icons/lan-mouse.svg $out/share/icons/hicolor/scalable/apps/de.feschber.LanMouse.svg
  '';

  meta = with lib; {
    description = "Lan Mouse is a mouse and keyboard sharing software";
    longDescription = ''
      Lan Mouse is a mouse and keyboard sharing software similar to universal-control on Apple devices. It allows for using multiple pcs with a single set of mouse and keyboard. This is also known as a Software KVM switch.
      The primary target is Wayland on Linux but Windows and MacOS and Linux on Xorg have partial support as well (see below for more details).
    '';
    mainProgram = pname;
    platforms = platforms.all;
  };
}
