{
  description = "Universe - open source p2p parametric pixel-art 3D sandbox game";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];

      forEachSystem =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ (import rust-overlay) ];
            }
          )
        );

      toolchainFor = pkgs: pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

      rustPlatformFor =
        pkgs:
        let
          toolchain = toolchainFor pkgs;
        in
        pkgs.makeRustPlatform {
          cargo = toolchain;
          rustc = toolchain;
        };

      cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);

      # Build-time native dependencies of Bevy (windowing, input, audio, GPU).
      buildInputsFor =
        pkgs: with pkgs; [
          alsa-lib
          udev
          vulkan-loader
          libxkbcommon
          wayland
          libx11
          libxcursor
          libxi
          libxrandr
        ];

      # Libraries that winit/wgpu dlopen at runtime.
      runtimeLibsFor =
        pkgs: with pkgs; [
          vulkan-loader
          libxkbcommon
          wayland
          libx11
          libxcursor
          libxi
          libxrandr
          libGL
        ];

      sourceFor =
        pkgs:
        pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [
            ./Cargo.toml
            ./Cargo.lock
            ./rust-toolchain.toml
            ./rustfmt.toml
            ./crates
          ];
        };

      commonArgs = pkgs: {
        pname = "universe";
        version = cargoToml.workspace.package.version;
        src = sourceFor pkgs;
        cargoLock.lockFile = ./Cargo.lock;
        nativeBuildInputs = [ pkgs.pkg-config ];
        buildInputs = buildInputsFor pkgs;
        # nixpkgs' cargo hook forces aws-lc-sys (libp2p QUIC -> rustls) to use a
        # system AWS-LC that is not an input; build the vendored copy instead.
        preBuild = "unset AWS_LC_SYS_USE_SYSTEM";
      };
    in
    {
      packages = forEachSystem (pkgs: rec {
        universe = (rustPlatformFor pkgs).buildRustPackage (
          (commonArgs pkgs)
          // {
            nativeBuildInputs = [
              pkgs.pkg-config
              pkgs.makeWrapper
            ];
            cargoBuildFlags = [
              "-p"
              "universe-client"
            ];
            postFixup = ''
              wrapProgram $out/bin/universe \
                --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath (runtimeLibsFor pkgs)}
            '';
            meta = {
              description = cargoToml.workspace.package.description;
              license = with pkgs.lib.licenses; [
                mit
                asl20
              ];
              mainProgram = "universe";
            };
          }
        );
        default = universe;
      });

      apps = forEachSystem (pkgs: rec {
        universe = {
          type = "app";
          program = "${self.packages.${pkgs.system}.universe}/bin/universe";
        };
        # `nix run .#forge`: rebuild the survivor from its spec with the
        # pinned Blender, from the repository root.
        forge = {
          type = "app";
          program = "${pkgs.writeShellScript "forge" ''
            set -euo pipefail
            ${pkgs.blender}/bin/blender -b --factory-startup --python-exit-code 1 \
              -P tools/blender/forge/build.py -- \
              --spec "''${1:-assets/specs/survivor.toml}" --out "''${2:-assets/models/survivor.glb}"
            ${pkgs.python3}/bin/python3 tools/blender/forge/contentid.py "''${2:-assets/models/survivor.glb}" \
              | cut -d' ' -f1 > "''${2:-assets/models/survivor.glb}.contentid"
          ''}";
        };
        default = universe;
      });

      devShells = forEachSystem (pkgs: {
        default = pkgs.mkShell {
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = buildInputsFor pkgs;
          packages = [
            (toolchainFor pkgs)
            pkgs.cargo-nextest
            pkgs.cargo-deny
            pkgs.taplo
            pkgs.typos
            pkgs.git
            pkgs.mold
            pkgs.clang
          ];

          env = {
            RUST_BACKTRACE = "1";
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (runtimeLibsFor pkgs);
          };
        };
        # `nix develop .#art`: the default shell plus Blender, for the
        # tools/blender add-on (a large download, so kept out of the default).
        art = pkgs.mkShell {
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = buildInputsFor pkgs;
          packages = [
            (toolchainFor pkgs)
            pkgs.blender
          ];
          env.LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (runtimeLibsFor pkgs);
        };
      });

      checks = forEachSystem (
        pkgs:
        let
          toolchain = toolchainFor pkgs;
        in
        {
          build = self.packages.${pkgs.system}.universe;

          clippy = (rustPlatformFor pkgs).buildRustPackage (
            (commonArgs pkgs)
            // {
              pname = "universe-clippy";
              nativeBuildInputs = [
                pkgs.pkg-config
                toolchain
              ];
              buildPhase = ''
                runHook preBuild
                cargo clippy --workspace --all-targets -- -D warnings
                runHook postBuild
              '';
              doCheck = false;
              installPhase = "touch $out";
            }
          );

          fmt =
            pkgs.runCommand "universe-fmt-check"
              {
                nativeBuildInputs = [ toolchain ];
                src = sourceFor pkgs;
              }
              ''
                cd $src
                cargo fmt --all --check
                touch $out
              '';
        }
      );

      formatter = forEachSystem (pkgs: pkgs.nixfmt-rfc-style);
    };
}
