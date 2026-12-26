# Declarative zero-Nix developer shell for OnixResearch/cairn.
#
# Mirrors the Rust, Nickel 1.17.0 cohort, nickel-export, and cargo-octet dev
# toolchain from `flake.nix` without invoking `nix`. Validated directly via
# `nickel typecheck mantle.devshell.ncl && nickel eval mantle.devshell.ncl`
# (zero `nix` binary invoked) and consumed by `scripts/mantle_shell.nu`.
let NonEmptyString =
  std.contract.from_predicate (fun s => std.is_string s && std.string.length s > 0)
in

let ToolSpec = {
  bin | NonEmptyString,
  description | NonEmptyString,
  store_name_prefixes | Array NonEmptyString,
  exclude_patterns | Array NonEmptyString | default = [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev"],
  version_args | Array NonEmptyString | default = ["--version"],
}
in

let PkgConfigSpec = {
  package | NonEmptyString,
  pc_file | NonEmptyString,
  description | NonEmptyString,
  store_name_prefixes | Array NonEmptyString,
  required_suffix | String | default = "",
  exclude_patterns | Array NonEmptyString | default = [".drv", "-musl-", "-aarch64-"],
  subdir | NonEmptyString | default = "lib/pkgconfig",
}
in

let DevShell = {
  schema | std.contract.Equal "mantle.devshell.v1",
  repo | NonEmptyString,
  nix_invocations_allowed | std.contract.Equal 0,
  store_roots | Array NonEmptyString,
  required_tools | { _ : ToolSpec },
  optional_tools | { _ : ToolSpec },
  pkgconfig_deps | { _ : PkgConfigSpec },
  env_policy | {
    RUSTC_WRAPPER | String,
    RUSTC_WRAPPER_OPT_IN | NonEmptyString,
    CARGO_INCREMENTAL | std.contract.Equal "0",
    TMPDIR | NonEmptyString,
    OPENSSL_PKG_CONFIG_AUTO | Bool,
  },
  linker_policy | {
    linker | NonEmptyString,
    mold_flag | NonEmptyString,
  },
}
in

{
  schema = "mantle.devshell.v1",
  repo = "OnixResearch/cairn",
  nix_invocations_allowed = 0,
  store_roots = [
    "/mantle/store",
    "/nix/store",
  ],
  required_tools = {
    rustc = {
      bin = "rustc",
      description = "Rust compiler matching rust-toolchain.toml (flake.nix pkgs.rustc)",
      store_name_prefixes = ["rust-default-", "rustc-"],
    },
    cargo = {
      bin = "cargo",
      description = "Cargo workspace build driver (flake.nix pkgs.cargo)",
      store_name_prefixes = ["rust-default-", "cargo-"],
    },
    rustfmt = {
      bin = "rustfmt",
      description = "Rust source formatter (flake.nix pkgs.rustfmt)",
      store_name_prefixes = ["rust-default-", "rustfmt-"],
    },
    clippy = {
      bin = "cargo-clippy",
      description = "Rust Clippy linter (flake.nix pkgs.clippy)",
      store_name_prefixes = ["rust-default-", "clippy-preview-", "clippy-"],
    },
    clang = {
      bin = "clang",
      description = "Clang C/C++ compiler and linker driver for vendored libgit2/libz sys crates",
      store_name_prefixes = ["clang-wrapper-", "clang-"],
    },
    mold = {
      bin = "mold",
      description = "Fast ELF linker used via -C link-arg=-fuse-ld=mold",
      store_name_prefixes = ["mold-unwrapped-wrapper-", "mold-"],
    },
    ar = {
      bin = "ar",
      description = "Static archive tool for vendored C native dependencies",
      store_name_prefixes = ["binutils-wrapper-", "llvm-binutils-wrapper-", "binutils-"],
    },
    nu = {
      bin = "nu",
      description = "Nushell interpreter for pure-Nushell ratchets and tooling scripts",
      store_name_prefixes = ["nushell-"],
    },
    nickel = {
      bin = "nickel",
      description = "Nickel 1.17.0 cohort configuration evaluator and contract verifier (flake.nix nickelCohort)",
      store_name_prefixes = ["nickel-1.17.", "nickel-1.", "nickel-lang-1."],
    },
    nickel-export = {
      bin = "nickel-export",
      description = "Pinned nickel-export policy exporter (flake.nix nickel-export)",
      store_name_prefixes = ["nickel-export-"],
      exclude_patterns = [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev", "-core-"],
    },
  },
  optional_tools = {
    cargo-octet = {
      bin = "cargo-octet",
      description = "Octet architectural standards linter (flake.nix octet.cargo-octet)",
      store_name_prefixes = ["cargo-octet-"],
      exclude_patterns = [".drv", "-musl-", "-aarch64-", "-doc", "-man", "-nls", "-dev", "-runtime-path"],
    },
    pkg-config = {
      bin = "pkg-config",
      description = "Optional native library discovery tool",
      store_name_prefixes = ["pkg-config-wrapper-", "pkg-config-"],
    },
  },
  # Cairn builds git2 with `vendored-libgit2` and `default-features = false`,
  # so flake.nix requires zero system pkg-config library dependencies.
  pkgconfig_deps = {},
  env_policy = {
    RUSTC_WRAPPER = "",
    RUSTC_WRAPPER_OPT_IN = "mantle rust-cache cargo-accel",
    CARGO_INCREMENTAL = "0",
    TMPDIR = "/tmp",
    OPENSSL_PKG_CONFIG_AUTO = false,
  },
  linker_policy = {
    linker = "clang",
    mold_flag = "-fuse-ld=mold",
  },
} | DevShell
