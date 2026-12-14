{
  description = "cyex deck, a light Twitch viewer (Linux, x86_64)";

  # L156 nixos-26.05: WebKitGTK 2.54 and GStreamer 1.26, so low latency stays on (L153 wants
  # at least 2.52 and 1.24).
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";

  outputs =
    { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        # A prebuilt binary without a published licence: allowed for this package only.
        config.allowUnfreePredicate = pkg: nixpkgs.lib.getName pkg == "cyex-deck";
      };
      cyex-deck = pkgs.callPackage ./nix/package.nix { };
    in
    {
      packages.${system} = {
        default = cyex-deck;
        inherit cyex-deck;
      };

      apps.${system}.default = {
        type = "app";
        program = nixpkgs.lib.getExe cyex-deck;
        meta.description = cyex-deck.meta.description;
      };

      # For NixOS and home-manager configs; they allow the unfree licence themselves.
      overlays.default = final: _prev: {
        cyex-deck = final.callPackage ./nix/package.nix { };
      };

      checks.${system} = {
        build = cyex-deck;
        # Every library resolves inside the store, and the wrapper turns self-updates off.
        closure = pkgs.runCommand "cyex-deck-closure-check" { nativeBuildInputs = [ pkgs.glibc.bin ]; } ''
          bin=${cyex-deck}/bin/.cyex-deck-wrapped
          missing=$(ldd "$bin" | grep -F 'not found' || true)
          if [ -n "$missing" ]; then echo "$missing"; exit 1; fi
          outside=$(ldd "$bin" | grep -F '=> /' | grep -vF '=> /nix/store/' || true)
          if [ -n "$outside" ]; then echo "$outside"; exit 1; fi
          grep -qF CYEX_NO_SELF_UPDATE ${cyex-deck}/bin/cyex-deck
          touch "$out"
        '';
      };
    };
}
