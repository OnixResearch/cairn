{
  inputs,
  pkgs,
  rustCargoLock,
}:
let
  inherit (inputs)
    self
    artifact
    cap-root
    durable-file-publication
    octet
    ;
  lib = pkgs.lib;

  artifactAuthSourcePin = import ../artifact-auth-source-pin.nix { inherit lib; };
  artifactAuthSourceHashes = {
    core = "839ea3e35429e2a1252020dd779b46ebd185b6911674036820da118d487d1d21";
    ed25519 = "7fd3987fe3ddc6d30efca37878952135f19905a00b52f349db237054be6b3633";
  };
  artifactAuthSourcePinInput = {
    cargoWorkspace = builtins.fromTOML (builtins.readFile "${self}/Cargo.toml");
    coreManifest = builtins.fromTOML (builtins.readFile "${self}/crates/cairn-core/Cargo.toml");
    cliManifest = builtins.fromTOML (builtins.readFile "${self}/crates/cairn-cli/Cargo.toml");
    cargoLock = builtins.fromTOML (builtins.readFile "${self}/Cargo.lock");
    flakeLock = builtins.fromJSON (builtins.readFile "${self}/flake.lock");
    releaseProfile = builtins.fromJSON (builtins.readFile "${artifact}/release/profile.json");
    standaloneWorkspaceManifest = builtins.fromTOML (builtins.readFile "${artifact}/Cargo.toml");
    standaloneCoreManifest = builtins.fromTOML (
      builtins.readFile "${artifact}/crates/artifact-auth-core/Cargo.toml"
    );
    standaloneEd25519Manifest = builtins.fromTOML (
      builtins.readFile "${artifact}/crates/artifact-auth-ed25519/Cargo.toml"
    );
    resolvedNixRevision = artifact.rev or null;
    resolvedNixNarHash = artifact.narHash or null;
  };
in
{
  check-producer-source-pins =
    let
      checker = import ../check-producer-source-pins.nix { inherit lib; };
      facts = {
        workspace = builtins.fromTOML (builtins.readFile "${self}/Cargo.toml");
        lock = builtins.fromTOML (builtins.readFile "${self}/Cargo.lock");
        inputs = self.inputs;
      };
      changed = facts // {
        inputs = facts.inputs // {
          bounded-exec = {
            rev = "substituted";
          };
        };
      };
      mantle = self.inputs.mantle-build-contract;
      packaging = {
        workspace = builtins.fromTOML (builtins.readFile "${mantle}/Cargo.toml");
        manifest = builtins.fromTOML (
          builtins.readFile "${mantle}/crates/mantle-build-contract/Cargo.toml"
        );
      };
      kiln = self.inputs.kiln-core;
      kilnSourceFacts = {
        revision = kiln.rev;
        narHash = kiln.narHash;
        packages = builtins.filter (package: package.name == "kiln-core") facts.lock.package;
      };
      kilnPackaging = {
        workspace = builtins.fromTOML (builtins.readFile "${kiln}/Cargo.toml");
        manifest = builtins.fromTOML (builtins.readFile "${kiln}/crates/kiln-core/Cargo.toml");
        notices = builtins.mapAttrs (
          name: _: builtins.hashFile "sha256" "${kiln}/${name}"
        ) checker.kilnNotices;
      };
      vendor = import ../producer-cargo-vendor.nix {
        inherit pkgs;
        crane = octet.inputs.crane;
        mantleSource = mantle;
        kilnSource = kiln;
        cargoLock = "${self}/Cargo.lock";
      };
    in
    assert checker.validate facts;
    assert checker.kilnSelfTest kilnSourceFacts kilnPackaging;
    assert !(checker.validate changed);
    assert
      !(checker.validate (
        facts
        // {
          inputs = facts.inputs // {
            mantle-build-contract = {
              rev = "substituted";
            };
          };
        }
      ));
    assert checker.validateMantlePackaging packaging;
    assert
      !(checker.validateMantlePackaging (
        packaging
        // {
          workspace.workspace.package = packaging.workspace.workspace.package // {
            license = "substituted";
          };
        }
      ));
    pkgs.runCommand "cairn-check-producer-source-pins" { } ''
      test -f ${vendor}/config.toml
      touch "$out"
    '';

  # r[verify cairn.consumer_bootstrap.boundary]
  bootstrap-source-pin =
    let
      contract = import ../bootstrap-source-pin.nix { inherit lib; };
      input = {
        workspace = builtins.fromTOML (builtins.readFile "${self}/Cargo.toml");
        cli = builtins.fromTOML (builtins.readFile "${self}/crates/cairn-cli/Cargo.toml");
        cargoLock = builtins.fromTOML (builtins.readFile "${self}/Cargo.lock");
        flakeLock = builtins.fromJSON (builtins.readFile "${self}/flake.lock");
        resolved = { inherit cap-root durable-file-publication; };
        outputHashes = rustCargoLock.outputHashes;
      };
      issues = contract.validate input ++ contract.selfTest input;
    in
    if issues != [ ] then
      throw "bootstrap source admission failed: ${lib.concatStringsSep ", " issues}"
    else
      pkgs.runCommand "cairn-bootstrap-source-pin" { } ''
        test -s ${cap-root}/LICENSE
        test -s ${durable-file-publication}/LICENSE-MIT
        test -s ${durable-file-publication}/LICENSE-APACHE
        test -s ${durable-file-publication}/NOTICE
        test -s ${durable-file-publication}/provenance/SOURCE.md
        touch $out
      '';

  artifact-auth-source-pin =
    let
      validation = artifactAuthSourcePin.validate artifactAuthSourcePinInput;
      selfTestIssues = artifactAuthSourcePin.selfTest artifactAuthSourcePinInput;
      issues = validation.issues ++ selfTestIssues;
    in
    if issues != [ ] then
      throw "artifact-auth source pin invalid:\n${lib.concatStringsSep "\n" issues}"
    else
      pkgs.runCommand "cairn-artifact-auth-source-pin"
        {
          nativeBuildInputs = [ pkgs.b3sum ];
        }
        ''
          # r[verify cairn.artifact_auth.repository_extraction.cutover]
          core_hash="$(b3sum ${artifact}/crates/artifact-auth-core/src/lib.rs | cut -d ' ' -f 1)"
          ed25519_hash="$(b3sum ${artifact}/crates/artifact-auth-ed25519/src/lib.rs | cut -d ' ' -f 1)"
          test "$core_hash" = '${artifactAuthSourceHashes.core}'
          test "$ed25519_hash" = '${artifactAuthSourceHashes.ed25519}'

          cp ${artifact}/crates/artifact-auth-core/src/lib.rs "$TMPDIR/core.rs"
          chmod u+w "$TMPDIR/core.rs"
          printf '\n' >> "$TMPDIR/core.rs"
          mutated_core_hash="$(b3sum "$TMPDIR/core.rs" | cut -d ' ' -f 1)"
          test "$mutated_core_hash" != '${artifactAuthSourceHashes.core}'

          printf '%s\n' '${validation.revision}' > "$out"
        '';
}
