{
  inputs,
  pkgs,
  rustCargoLock,
  nickelCohort,
}:
let
  inherit (inputs) self nickel-export;
  system = pkgs.stdenv.hostPlatform.system;
  exactNickel = nickelCohort system;
  cairnPkg = self.packages.${system}.cairn;
in
{
  # r[verify cairn.gate_interchange.conformance]
  gate-contract = pkgs.rustPlatform.buildRustPackage {
    pname = "cairn-gate-contract-tests";
    version = "0.1.0";
    src = self;
    cargoLock = rustCargoLock;
    cargoBuildFlags = [
      "-p"
      "cairn-gate-contract"
      "--all-targets"
    ];
    cargoTestFlags = [
      "-p"
      "cairn-gate-contract"
      "--all-targets"
    ];
    postCheck = ''
      # r[verify cairn.gate_interchange.conformance.scenario.drift]
      cargo run --quiet -p cairn-gate-contract --example emit-fixtures \
        > "$TMPDIR/cairn-gate-fixtures-v1.json"
      cmp "$TMPDIR/cairn-gate-fixtures-v1.json" \
        fixtures/cairn-gate-contract/producer/fixtures-v1.json
    '';
    installPhase = ''
      runHook preInstall
      touch $out
      runHook postInstall
    '';
  };

  # r[verify cairn.gate_interchange.conformance]
  gate-contract-wasm = pkgs.rustPlatform.buildRustPackage {
    pname = "cairn-gate-contract-wasm";
    version = "0.1.0";
    src = self;
    cargoLock = rustCargoLock;
    cargoBuildFlags = [
      "-p"
      "cairn-gate-contract"
      "--lib"
      "--target"
      "wasm32-unknown-unknown"
    ];
    doCheck = false;
    installPhase = ''
      runHook preInstall
      touch $out
      runHook postInstall
    '';
  };

  # r[verify cairn.gate_interchange.conformance]
  gate-contract-nickel =
    pkgs.runCommand "cairn-gate-contract-nickel"
      {
        nativeBuildInputs = [ exactNickel ];
      }
      ''
        for fixture in ${self}/fixtures/cairn-gate-contract/positive/*.ncl; do
          nickel typecheck "$fixture"
          nickel export --format json "$fixture" > /dev/null
        done
        for fixture in ${self}/fixtures/cairn-gate-contract/negative/*.ncl; do
          if nickel export --format json "$fixture" >negative.out 2>negative.err; then
            echo "negative gate-contract fixture unexpectedly passed: $fixture" >&2
            exit 1
          fi
          test -s negative.err
        done
        touch $out
      '';

  rustfmt =
    pkgs.runCommand "cairn-rustfmt-check"
      {
        nativeBuildInputs = [
          pkgs.cargo
          pkgs.rustfmt
        ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        cargo fmt --check
        touch $out
      '';

  rust-fast = pkgs.rustPlatform.buildRustPackage {
    pname = "cairn-rust-fast";
    version = "0.1.0";
    src = self;
    cargoLock = rustCargoLock;
    buildPhase = ''
      runHook preBuild
      cargo check --workspace --all-targets --features redb-registry
      runHook postBuild
    '';
    checkPhase = ''
      runHook preCheck
      cargo test --workspace --lib --features redb-registry
      runHook postCheck
    '';
    doCheck = true;
    installPhase = ''
      runHook preInstall
      touch $out
      runHook postInstall
    '';
  };

  rust-tests = pkgs.rustPlatform.buildRustPackage {
    pname = "cairn-tests";
    version = "0.1.0";
    src = self;
    cargoLock = rustCargoLock;
    cargoBuildFlags = [
      "--workspace"
      "--all-targets"
      "--features"
      "redb-registry"
    ];
    cargoTestFlags = [
      "--workspace"
      "--features"
      "redb-registry"
    ];
    nativeCheckInputs = [
      pkgs.bash
      pkgs.git
      pkgs.nix
      pkgs.rustfmt
      exactNickel
      nickel-export.packages.${system}.nickel-export
    ];
    preCheck = ''
      ${cairnPkg}/bin/cairn policy export --check
    '';
  };

  # r[impl cairn.radicle_cob_only.dependencies]
  # r[verify cairn.radicle_cob_only.dependencies.excludes_runtime]
  # r[impl cairn.radicle_cob_only.validation]
  # r[impl cairn.radicle_two_peer_convergence.retired]
  # r[verify cairn.radicle_two_peer_convergence.retired.local_only]
  # r[verify cairn.radicle_cob_only.compatibility.git_refs]
  # r[verify cairn.radicle_cob_only.compatibility.signatures]
  # r[verify cairn.radicle_cob_only.compatibility.malformed]
  # r[impl cairn.cob_interop.boundary]
  # r[impl cairn.cob_interop.validation]
  # r[verify cairn.cob_interop.boundary.offline]
  # r[verify cairn.cob_interop.validation.release]
  radicle-cob-format-compatibility = pkgs.rustPlatform.buildRustPackage {
    pname = "cairn-radicle-cob-format-compatibility";
    version = "0.1.0";
    src = self;
    cargoLock = rustCargoLock;
    cargoBuildFlags = [
      "-p"
      "onix-cairn-radicle-cob"
      "--test"
      "cob_format_compatibility"
      "--test"
      "cob_interoperability"
    ];
    nativeCheckInputs = [
      pkgs.git
      exactNickel
      pkgs.rustfmt
    ];
    doCheck = true;
    checkPhase = ''
      runHook preCheck
      if cargo tree -p onix-cairn-radicle-cob --prefix none \
        | grep -Eq '^(radicle|radicle-node) v'; then
        echo "umbrella Radicle runtime dependency detected" >&2
        exit 1
      fi
      fixture_root=fixtures/radicle-cob-interoperability
      cargo fmt --manifest-path "$fixture_root/producer/Cargo.toml" -- --check
      nickel export --format json "$fixture_root/provenance.ncl" \
        > "$TMPDIR/cob-interoperability-provenance.json"
      cmp "$TMPDIR/cob-interoperability-provenance.json" \
        "$fixture_root/provenance.json"
      git init --bare "$TMPDIR/cob-bundle-verifier.git"
      git -C "$TMPDIR/cob-bundle-verifier.git" bundle verify \
        "$PWD/$fixture_root/external-cairn-cob.bundle"
      cargo test -p onix-cairn-radicle-cob \
        --test cob_format_compatibility \
        --test cob_interoperability
      runHook postCheck
    '';
    installPhase = ''
      runHook preInstall
      touch $out
      runHook postInstall
    '';
  };

  clippy = pkgs.rustPlatform.buildRustPackage {
    pname = "cairn-clippy";
    version = "0.1.0";
    src = self;
    cargoLock = rustCargoLock;
    nativeBuildInputs = [ pkgs.clippy ];
    buildPhase = ''
      runHook preBuild
      cargo clippy --workspace --lib --bins --features redb-registry -- -D warnings
      cargo clippy --workspace --all-targets --features redb-registry -- -A clippy::unwrap_used -A clippy::expect_used -A clippy::panic -D warnings
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      touch $out
      runHook postInstall
    '';
    doCheck = false;
  };

  # r[verify cairn.license_boundary.validation]
  license-boundary =
    pkgs.runCommand "cairn-license-boundary"
      {
        nativeBuildInputs = [ pkgs.rustc ];
      }
      ''
        rustc --edition 2021 -o "$TMPDIR/check-license-boundary" ${self}/tools/check-license-boundary.rs
        "$TMPDIR/check-license-boundary" ${self}
        touch $out
      '';

  lean-cli = pkgs.rustPlatform.buildRustPackage {
    pname = "cairn-lean-cli";
    version = "0.1.0";
    src = self;
    cargoLock = rustCargoLock;
    buildPhase = ''
      runHook preBuild
      cargo check --locked -p cairn-cli --no-default-features
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      touch $out
      runHook postInstall
    '';
    doCheck = false;
  };
}
