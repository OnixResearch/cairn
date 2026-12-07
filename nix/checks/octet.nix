{
  inputs,
  pkgs,
}:
let
  inherit (inputs) self octet;
  system = pkgs.stdenv.hostPlatform.system;
in
{
  octet =
    let
      vendor = import ../producer-cargo-vendor.nix {
        inherit pkgs;
        crane = octet.inputs.crane;
        mantleSource = self.inputs.mantle-build-contract;
        kilnSource = self.inputs.kiln-core;
        cargoLock = "${self}/Cargo.lock";
      };
      consumer = octet.lib.mkConsumerCheck {
        inherit system;
        src = self;
        # Supply the same locked dependencies through our packaging adapter.
        # The upstream consumer command and full check scope stay unchanged.
        cargoExtraArgs = "--all-targets --features redb-registry";
        nativeBuildInputs = [ pkgs.stdenv.cc ];
      };
    in
    consumer.overrideAttrs (old: {
      # Package-scoped evidence helpers must use the same admitted vendor.
      passthru = (old.passthru or { }) // {
        cargoVendorDir = vendor;
      };
      buildCommand = ''
        export CARGO_HOME="$TMPDIR/cairn-cargo-home"
        mkdir -p "$CARGO_HOME"
        cp ${vendor}/config.toml "$CARGO_HOME/config.toml"
      ''
      + old.buildCommand;
    });

  octet-integration =
    let
      report = import ../octet-integration.nix {
        inherit inputs system;
        root = self;
        checks = self.checks.${system};
        devShell = self.devShells.${system}.default;
      };
    in
    assert report.valid;
    pkgs.runCommand "cairn-octet-integration" { } ''
      mkdir -p "$out"
      cp ${pkgs.writeText "cairn-octet-integration.json" (builtins.toJSON report)} "$out/report.json"
    '';
}
