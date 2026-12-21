{
  inputs,
  pkgs,
  rustCargoLock,
  nickelCohort,
}:
let
  sourcePins = import ./source-pins.nix {
    inherit inputs pkgs rustCargoLock;
  };
  nickelToolchain = import ./nickel-toolchain.nix {
    inherit inputs pkgs nickelCohort;
  };
  policyContracts = import ./policy-contracts.nix {
    inherit inputs pkgs nickelCohort;
  };
  runtimeLifecycle = import ./runtime-lifecycle.nix {
    inherit
      inputs
      pkgs
      rustCargoLock
      nickelCohort
      ;
  };
  rustAndGate = import ./rust-and-gate.nix {
    inherit
      inputs
      pkgs
      rustCargoLock
      nickelCohort
      ;
  };
  octetChecks = import ./octet.nix {
    inherit inputs pkgs;
  };

  baseChecks =
    sourcePins
    // nickelToolchain
    // policyContracts
    // runtimeLifecycle
    // rustAndGate
    // octetChecks;

  mkAggregateCheck =
    name: deps:
    pkgs.runCommand name { } ''
      ${pkgs.lib.concatMapStringsSep "\n" (dep: "test -e ${dep}") deps}
      touch "$out"
    '';
in
baseChecks
// {
  fast = mkAggregateCheck "cairn-checks-fast" [
    baseChecks.rustfmt
    baseChecks.rust-fast
    baseChecks.license-boundary
    baseChecks.policy-fresh
    baseChecks.cairn-validate
    baseChecks.claim-units
  ];

  # `octet-integration` remains a top-level check and is excluded from the
  # `full` aggregate derivation so `nix flake show` evaluates `full` without IFD.
  full = mkAggregateCheck "cairn-checks-full" (
    builtins.attrValues (removeAttrs baseChecks [ "octet-integration" ])
  );
}
