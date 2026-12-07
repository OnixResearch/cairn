{
  description = "Rust/Nickel Cairn lifecycle engine";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  inputs.artifact = {
    url = "git+https://github.com/OnixResearch/onix-artifact.git?rev=e41340bec587b6d049b5cc518ec7db925dde84be";
    flake = false;
  };
  inputs.nickel-export = {
    url = "github:OnixResearch/nickel-export/257fafc1c746f1faf156207043a4c826bfb16d49";
    inputs.nixpkgs.follows = "nixpkgs";
  };
  # Exact stack Nickel 1.17.0 cohort, pinned to the reviewed upstream commit.
  # r[impl cairn.nickel_toolchain.cohort] r[impl cairn.nickel_toolchain.lockfile]
  inputs.nickel-1-17-0.url = "github:nickel-lang/nickel/1320a983e6c3d1e2fb53dd2464b084b4903b1426";
  # Keep the existing producer revision while using its canonical repository.
  # r[impl cairn.octet_integration.canonical] r[impl cairn.octet_integration.evidence]
  inputs.octet.url = "github:OnixResearch/octet/2f8213a88781d9d38bb81319d06a50805d48ccd3";
  inputs.kiln-core = {
    url = "git+https://github.com/OnixResearch/kiln.git?rev=5d99f4e9bb954743443e340baece31256b4c53f1";
    flake = false;
  };
  inputs.mantle-build-contract = {
    url = "git+https://github.com/OnixResearch/mantle.git?rev=0bbab77e23ab95caa4e4184b9945cfaa5c8040e2";
    flake = false;
  };
  inputs.bounded-exec = {
    url = "git+https://github.com/OnixResearch/bounded-exec.git?rev=29dac88ecded94457572db3fdfaaaab95fa91525";
    flake = false;
  };
  inputs.cap-root = {
    url = "git+https://github.com/OnixResearch/cap-root.git?rev=b1911e42295887c399e17cad29ce298c2847f59d";
    flake = false;
  };
  inputs.durable-file-publication = {
    url = "git+https://github.com/OnixResearch/durable-file-publication.git?rev=6d5510ddb33860bf47a49b63085105c7ff88f4d5";
    flake = false;
  };

  outputs =
    inputs@{
      self,
      nixpkgs,
      nickel-export,
      nickel-1-17-0,
      octet,
      cap-root,
      durable-file-publication,
      ...
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      eachSystem = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      nickelCohort = system: nickel-1-17-0.packages.${system}.default;
      rustCargoLock = {
        lockFile = ./Cargo.lock;
        allowBuiltinFetchGit = true;
        outputHashes = {
          "cap-root-core-0.1.0" = "sha256-2eiyxmhW8/qj30ALccgkt5hatRMk2OcazmU3SCI/Opo=";
          "durable-file-publication-0.1.0" = "sha256-fKxZ+3rzWzVuawILnmpiYCCe8PT/z6usopFMbr2KFbI=";
          # Both packages share this immutable Git checkout.
          "english-0.1.0" = "sha256-lXxYc0tnfhnrowgxWIiPosC3E5Qrq07onDu9G4See1A=";
          "englishc-0.1.0" = "sha256-lXxYc0tnfhnrowgxWIiPosC3E5Qrq07onDu9G4See1A=";
          "nickel-export-core-0.1.0" = "sha256-dV4+/jghpJ89F5DHprdjxyru8kllMAurS2DsBGn/ibA=";
          "rat-canvas-0.1.0" = "sha256-WHMtm38pQirmjZ/5Ua0unGhj4pIDaEixXG1pBUYWmTQ=";
          "rat-nodegraph-0.1.0" = "sha256-WHMtm38pQirmjZ/5Ua0unGhj4pIDaEixXG1pBUYWmTQ=";
        };
      };
    in
    {
      packages = eachSystem (pkgs: {
        nickel-1-17-0 = nickelCohort pkgs.stdenv.hostPlatform.system;
        cairn = pkgs.rustPlatform.buildRustPackage {
          pname = "cairn";
          version = "0.2.1";
          src = self;
          cargoLock = rustCargoLock;
          cargoBuildFlags = [
            "-p"
            "cairn-cli"
            "--features"
            "redb-registry"
          ];
          nativeBuildInputs = [ pkgs.makeWrapper ];
          postInstall = ''
            install -Dm644 ${cap-root}/LICENSE $out/share/licenses/cairn/cap-root-LICENSE
            install -Dm644 ${durable-file-publication}/LICENSE-MIT $out/share/licenses/cairn/durable-file-publication-MIT
            install -Dm644 ${durable-file-publication}/LICENSE-APACHE $out/share/licenses/cairn/durable-file-publication-APACHE
            install -Dm644 ${durable-file-publication}/NOTICE $out/share/licenses/cairn/durable-file-publication/NOTICE
            install -Dm644 ${durable-file-publication}/provenance/SOURCE.md $out/share/licenses/cairn/durable-file-publication/provenance/SOURCE.md
            install -Dm644 ${durable-file-publication}/provenance/source.ncl $out/share/licenses/cairn/durable-file-publication/provenance/source.ncl
            install -Dm644 ${durable-file-publication}/provenance/source.json $out/share/licenses/cairn/durable-file-publication/provenance/source.json
            install -Dm644 ${self}/LICENSES/english-rs-LICENSE $out/share/licenses/cairn/english-rs-LICENSE
            install -Dm644 ${self}/cairn-policy/generated/cairn-policy.json $out/share/cairn/cairn-policy.json
            # r[impl cairn.supersede.policy_export_packaged_runtime.wrapper]
            wrapProgram $out/bin/cairn \
              --set-default CAIRN_POLICY $out/share/cairn/cairn-policy.json \
              --prefix PATH : ${
                pkgs.lib.makeBinPath [
                  (nickelCohort pkgs.stdenv.hostPlatform.system)
                  nickel-export.packages.${pkgs.stdenv.hostPlatform.system}.nickel-export
                ]
              }
            wrapProgram $out/bin/ironspec \
              --set-default CAIRN_POLICY $out/share/cairn/cairn-policy.json \
              --prefix PATH : ${
                pkgs.lib.makeBinPath [
                  (nickelCohort pkgs.stdenv.hostPlatform.system)
                  nickel-export.packages.${pkgs.stdenv.hostPlatform.system}.nickel-export
                ]
              }
          '';
          doCheck = false;
          meta = {
            description = "Deterministic lifecycle gates for repository work";
            homepage = "https://github.com/OnixResearch/cairn";
            license = pkgs.lib.licenses.agpl3Plus;
            mainProgram = "cairn";
          };
        };
        ironspec = self.packages.${pkgs.stdenv.hostPlatform.system}.cairn;
        default = self.packages.${pkgs.stdenv.hostPlatform.system}.cairn;
      });

      apps = eachSystem (pkgs: {
        cairn = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.cairn}/bin/cairn";
          meta.description = "Run the cairn CLI";
        };
        ironspec = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.cairn}/bin/ironspec";
          meta.description = "Run the legacy ironspec compatibility alias for Cairn";
        };
        default = self.apps.${pkgs.stdenv.hostPlatform.system}.cairn;
      });

      checks = eachSystem (
        pkgs:
        import ./nix/checks {
          inherit
            inputs
            pkgs
            rustCargoLock
            nickelCohort
            ;
        }
      );

      devShells = eachSystem (pkgs: {
        default = pkgs.mkShell {
          packages = [
            pkgs.cargo
            pkgs.rustc
            pkgs.rustfmt
            pkgs.clippy
            (nickelCohort pkgs.stdenv.hostPlatform.system)
            nickel-export.packages.${pkgs.stdenv.hostPlatform.system}.nickel-export
            octet.packages.${pkgs.stdenv.hostPlatform.system}.cargo-octet
          ];
        };
      });
    };
}
