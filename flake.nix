{
  description = "Screenly CLI flake";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      supportedSystems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];

      forAllSystems = nixpkgs.lib.genAttrs supportedSystems;

      pkgsForSystem = system: (import nixpkgs {
        inherit system;
        overlays = [ self.overlays.default ];
      });
    in
    {
      overlays.default = final: _prev:
        let
          inherit ((builtins.fromTOML (builtins.readFile ./Cargo.toml)).package) version;
          inherit (final) openssl perl pkg-config lib;
          # Match rust-version in Cargo.toml; nixpkgs' default rustPlatform can lag behind.
          inherit (final.rustPackages_1_100) rustPlatform;
        in
        {
          screenly-cli = rustPlatform.buildRustPackage rec {
            inherit version;
            pname = "screenly-cli";

            src = lib.cleanSource ./.;

            cargoLock.lockFile = ./Cargo.lock;

            nativeBuildInputs = [
              pkg-config
              perl
            ];

            # The default Darwin SDK already provides the system frameworks;
            # the darwin.apple_sdk stubs have been removed from nixpkgs.
            buildInputs = [
              openssl
            ];

            meta = {
              description = "Command Line Interface (CLI) for Screenly.";
              homepage = "https://www.screenly.io/developers/cli/";
              license = lib.licenses.mit;
              mainProgram = "screenly";
              platforms = lib.platforms.unix;
              maintainers = with lib.maintainers; [ jnsgruk vpetersson ];
            };
          };
        };

      packages = forAllSystems (system: rec {
        inherit (pkgsForSystem system) screenly-cli;
        default = screenly-cli;
      });

      devShells = forAllSystems (system: {
        default = (pkgsForSystem system).mkShell {
          name = "screenly-cli";
          NIX_CONFIG = "experimental-features = nix-command flakes";
          inputsFrom = [ self.packages.${system}.screenly-cli ];
          shellHook = "exec $SHELL";
        };
      });
    };
}
