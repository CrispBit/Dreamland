{
  description = "Dreamland, a 3D fighter";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
    # Puts the game's level parts on objects in Blender.
    skein = { url = "github:rust-adventure/skein/06467a790024ba3e3e6050f9ab2761944de4fb01"; flake = false; };
  };

  outputs = { self, nixpkgs, rust-overlay, skein }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; overlays = [ (import rust-overlay) ]; };
      inherit (pkgs) lib;

      toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
      rust = pkgs.makeRustPlatform { cargo = toolchain; rustc = toolchain; };

      # Bevy opens these at run time.
      runtime = with pkgs; [ alsa-lib udev vulkan-loader libxkbcommon wayland libx11 libxcursor libxi libxrandr ];

      source = lib.fileset.toSource {
        root = ./.;
        fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./.cargo ./rustfmt.toml ./crates ./web/agree.sh ./assets/levels ./assets/models/third.glb ./assets/fonts ./assets/music ];
      };

      # NVIDIA's, under their own licence, so it is fetched from them and never part of this repository. The version
      # has to be the one `dlss_wgpu` in Cargo.lock wants.
      dlss = pkgs.fetchgit {
        url = "https://github.com/NVIDIA/DLSS";
        rev = "refs/tags/v310.9.1";
        sparseCheckout = [ "include" "lib/Linux_x86_64" "lib/Windows_x86_64" ];
        hash = "sha256-Hluz30Wtaj7GNiVynz9JxEYVYTIpNkBckgMgpwjMkds=";
      };
      with-dlss = {
        DLSS_SDK = "${dlss}";
        VULKAN_SDK = "${pkgs.vulkan-headers}";
        LIBCLANG_PATH = "${lib.getLib pkgs.libclang}/lib";
      };

      buildTools = with pkgs; [ pkg-config clang mold ];
      crate = args: rust.buildRustPackage ({
        version = "0.1.0";
        src = source;
        cargoLock.lockFile = ./Cargo.lock;
        nativeBuildInputs = buildTools;
        buildInputs = runtime;
      } // args);

      dreamland = crate (with-dlss // {
        pname = "dreamland";
        cargoBuildFlags = [ "-p" "dreamland" ];
        buildFeatures = [ "dlss" ];
        nativeBuildInputs = buildTools ++ (with pkgs; [ makeWrapper copyDesktopItems removeReferencesTo rustPlatform.bindgenHook ]);
        CARGO_PROFILE_RELEASE_STRIP = "symbols";
        disallowedReferences = [ toolchain ];
        desktopItems = [
          (pkgs.makeDesktopItem {
            name = "dreamland";
            desktopName = "Dreamland";
            exec = "dreamland";
            icon = "dreamland";
            categories = [ "Game" "ActionGame" ];
          })
        ];
        doCheck = false; # `checks` runs the tests
        postInstall = ''
          mkdir -p $out/libexec/dreamland $out/share/{dreamland,doc/dreamland,icons/hicolor/256x256/apps}
          mv $out/bin/dreamland $out/libexec/dreamland/
          cp "$DLSS_SDK/LICENSE.txt" $out/share/doc/dreamland/NVIDIA-DLSS-LICENSE.txt
          cp ${./tools/dlss-notices.txt} $out/share/doc/dreamland/NVIDIA-DLSS-NOTICES.txt
          cp ${./LICENSE} $out/share/doc/dreamland/LICENSE
          cp ${./LICENSE-ASSETS.md} $out/share/doc/dreamland/LICENSE-ASSETS.md
          ln -s ${./assets} $out/share/dreamland/assets
          ${pkgs.librsvg}/bin/rsvg-convert -i mark -h 236 --page-width 256 --page-height 256 --left 22 --top 10 \
            ${./art/textures/crispbit.svg} -o $out/share/icons/hicolor/256x256/apps/dreamland.png
          makeWrapper $out/libexec/dreamland/dreamland $out/bin/dreamland \
            --set BEVY_ASSET_ROOT $out/share/dreamland \
            --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtime}:/run/opengl-driver/lib
        '';
        postFixup = ''
          remove-references-to -t ${toolchain} $out/libexec/dreamland/dreamland
          cp "$DLSS_SDK"/lib/Linux_x86_64/rel/libnvidia-ngx-dlss.so.* $out/libexec/dreamland/
        '';
        doInstallCheck = true;
        installCheckPhase = ''
          (cd "$TMPDIR" && $out/bin/dreamland --check-levels)
        '';
        meta.mainProgram = "dreamland";
      });

      # The novel and the storyboard as PDFs.
      story = pkgs.runCommand "dreamland-story" { nativeBuildInputs = [ pkgs.typst ]; } ''
        mkdir -p $out
        for f in dreamland storyboard; do
          typst compile --ignore-system-fonts --root ${storySource} ${storySource}/story/$f.typ $out/$f.pdf
        done
      '';

      # Blender and Skein, for `./level`. Our own add-on is used straight from tools/level.
      level-tools = pkgs.runCommand "dreamland-level-tools" { } ''
        mkdir -p $out/bin
        ln -s ${pkgs.blender}/bin/blender $out/bin/blender
        cp -r ${skein}/extension $out/skein
      '';
      storySource = lib.fileset.toSource { root = ./.; fileset = lib.fileset.unions [ ./story ./art/previews ]; };
    in {
      packages.${system} = { default = dreamland; inherit dreamland story level-tools; };

      checks.${system} = {
        # The fight rules, headless.
        fight = crate {
          pname = "dreamland-fight-tests";
          buildPhase = "cargo test --offline -p dreamland-fight --no-run";
          checkPhase = "cargo test --offline -p dreamland-fight";
          installPhase = "touch $out";
        };
        # Two players with a bad connection between them.
        net = crate {
          pname = "dreamland-net-tests";
          buildPhase = "cargo test --offline -p dreamland-net --no-run";
          checkPhase = "cargo test --offline -p dreamland-net";
          installPhase = "touch $out";
        };
        # The desktop and the web page play the same fight, to the last digit.
        agree = crate {
          pname = "dreamland-agree";
          nativeBuildInputs = with pkgs; [ clang mold nodejs ];
          buildPhase = "bash web/agree.sh";
          doCheck = false;
          installPhase = "touch $out";
        };
        # The engine, the game, and mistakes in any level.
        game = crate {
          pname = "dreamland-game-tests";
          buildPhase = "cargo test --offline -p dreamland-engine -p dreamland --no-run";
          checkPhase = "BEVY_ASSET_ROOT=$PWD cargo test --offline -p dreamland-engine -p dreamland";
          installPhase = "touch $out";
        };
        fmt = pkgs.runCommand "fmt" { nativeBuildInputs = [ toolchain ]; } ''
          cd ${source} && cargo fmt --all --check && touch $out
        '';
      };

      devShells.${system} = {
        default = pkgs.mkShell {
          nativeBuildInputs = with pkgs; [ toolchain pkg-config clang mold typst ];
          buildInputs = runtime;
          LD_LIBRARY_PATH = lib.makeLibraryPath runtime;
        };
        # The same with NVIDIA's DLSS: ./dev nix develop .#dlss -c cargo run --release --features dlss
        dlss = pkgs.mkShell ({
          nativeBuildInputs = with pkgs; [ toolchain pkg-config clang mold rustPlatform.bindgenHook ];
          buildInputs = runtime;
          # DLSS starts with a library of the driver's, which NixOS keeps here.
          LD_LIBRARY_PATH = "${lib.makeLibraryPath runtime}:/run/opengl-driver/lib";
        } // with-dlss);
        # For the web page: ./dev nix develop .#web -c web/build.sh
        # The version of wasm-bindgen has to be the one in crates/game/Cargo.toml.
        web = pkgs.mkShell {
          nativeBuildInputs = [ toolchain pkgs.pkg-config pkgs.clang pkgs.mold pkgs.wasm-bindgen-cli_0_2_130 pkgs.binaryen pkgs.nodejs (pkgs.python3.withPackages (p: [ p.pillow ])) ];
        };
        # For the downloads: ./dev nix develop .#release -c tools/release.sh
        # Zig links for any older Linux, and for Windows, from here. pkg-config finds only what Linux itself has to have.
        release = pkgs.mkShellNoCC ({
          nativeBuildInputs = with pkgs; [ toolchain pkg-config clang mold cargo-zigbuild zig pkgsCross.mingwW64.buildPackages.binutils zip jq patch rustPlatform.bindgenHook ];
          buildInputs = with pkgs; [ alsa-lib udev wayland ];
          # NVIDIA's library was made with this one, not with Zig's.
          STDCXX = "${lib.getLib pkgs.stdenv.cc.cc}/lib/libstdc++.so.6";
        } // with-dlss);
        # For remaking the sound effects: ./dev nix develop .#sound -c python art/sound/make.py
        sound = pkgs.mkShell {
          packages = [ (pkgs.python3.withPackages (p: [ p.numpy ])) pkgs.ffmpeg-headless ];
        };
      };
    };
}
