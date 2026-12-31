{
  inputs,
  pkgs,
  nickelCohort,
}:
let
  inherit (inputs) self nickel-1-17-0 nickel-export;
  system = pkgs.stdenv.hostPlatform.system;
  exactNickel = nickelCohort system;
  cairnPkg = self.packages.${system}.cairn;
in
{
  # r[impl cairn.nickel_toolchain.cohort]
  # r[verify cairn.nickel_toolchain.cohort]
  nickel-cohort-exact =
    pkgs.runCommand "cairn-nickel-cohort-exact"
      {
        nativeBuildInputs = [ exactNickel ];
      }
      ''
        test '${nickel-1-17-0.rev}' = '1320a983e6c3d1e2fb53dd2464b084b4903b1426'
        test "$(command -v nickel)" = '${exactNickel}/bin/nickel'
        test "$(nickel --version)" = 'nickel-lang-cli nickel 1.17.0 (rev 1320a98)'
        if grep -q 'pkgs\.nickel' ${self}/flake.nix || grep -rq 'pkgs\.nickel' ${self}/nix; then
          echo 'older, floating, ambient, or mixed Nickel evaluator reference found' >&2
          exit 1
        fi
        touch $out
      '';

  # r[impl cairn.nickel_toolchain.compatibility]
  # r[verify cairn.nickel_toolchain.compatibility]
  nickel-toolchain-fixtures =
    pkgs.runCommand "cairn-nickel-toolchain-fixtures"
      {
        nativeBuildInputs = [ exactNickel ];
      }
      ''
        fixtures=${self}/fixtures/nickel-toolchain
        for fixture in "$fixtures"/positive/*.ncl; do
          nickel typecheck "$fixture"
          nickel export --format json "$fixture" > /dev/null
        done

        for fixture in \
          "$fixtures"/negative/malformed.ncl \
          "$fixtures"/negative/unknown-field.ncl \
          "$fixtures"/negative/missing-import.ncl \
          "$fixtures"/negative/contract-violation.ncl \
          "$fixtures"/negative/type-mismatch.ncl
        do
          if nickel eval "$fixture" >negative.out 2>negative.err; then
            echo "negative Nickel fixture unexpectedly passed: $fixture" >&2
            exit 1
          fi
          test -s negative.err
        done

        nickel export --format json "$fixtures"/negative/stale.ncl > stale.json
        if cmp -s stale.json "$fixtures"/negative/stale.expected.json; then
          echo 'stale Nickel fixture unexpectedly matched current cohort output' >&2
          exit 1
        fi
        touch $out
      '';

  nickel-export-cutover =
    pkgs.runCommand "cairn-nickel-export-cutover"
      {
        nativeBuildInputs = [
          exactNickel
          nickel-export.packages.${system}.nickel-export
        ];
      }
      ''
        cp -r ${self} source
        chmod -R u+w source
        cd source
        # r[verify cairn.nickel_export_cutover.source]
        grep -q '257fafc1c746f1faf156207043a4c826bfb16d49' Cargo.lock
        grep -q '257fafc1c746f1faf156207043a4c826bfb16d49' flake.lock
        command -v nickel-export >/dev/null
        # r[verify cairn.nickel_export_cutover.dual_run]
        ${cairnPkg}/bin/cairn policy export --check
        ${cairnPkg}/bin/cairn lifecycle check \
          --source fixtures/structured-lifecycle/positive-bundle.ncl > lifecycle-check.json
        grep -q '"verdict": "PASS"' lifecycle-check.json
        touch $out
      '';
}
