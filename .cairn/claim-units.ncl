# Cairn narrow claim-unit manifest (schema v1).
# Declares exclusive claim units, generated files (excluded from overlap),
# and shared-append files (multi-holder permitted).
{
  schema_version = 1,
  units = [
    "crates/*",
    "cairn-policy",
    "nix",
    "docs",
    "fixtures",
    "tools",
    ".cairn/changes/*",
    ".cairn/specs/*",
  ],
  generated = [
    "Cargo.lock",
    "flake.lock",
    "cairn-policy/generated/*.json",
  ],
  shared_append = [
    "Cargo.toml",
    "flake.nix",
    "crates/cairn-core/src/lib.rs",
    "crates/cairn-core/src/verified/mod.rs",
    "crates/cairn-cli/src/main.rs",
  ],
} | {
  schema_version | std.contract.from_predicate (fun value => value == 1),
  units | Array String,
  generated | Array String,
  shared_append | Array String,
}
