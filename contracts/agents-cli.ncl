# Typed authoring contract for the standalone self-describing `cairn agents` projection.
# Rust admission (`cairn_core::verified::agents_cli`) repeats all ceilings and owns
# registry admission, frontmatter checks, and identity hashing.

let OneOf = fun alternatives => std.contract.from_predicate (fun value =>
  std.is_string value && std.array.any (fun alternative => alternative == value) alternatives
) in

let Bounded = fun min max => std.contract.from_predicate (fun value =>
  std.is_number value && value == std.number.floor value && value >= min && value <= max
) in

let NonEmptyString = std.contract.from_predicate (fun value =>
  std.is_string value && std.string.length value > 0
) in

let TopicName = std.contract.from_predicate (fun value =>
  std.is_string value && std.string.is_match "^[a-z][a-z0-9-]{0,31}$" value
) in

let RelativePath = std.contract.from_predicate (fun value =>
  std.is_string value
  && std.string.length value > 0
  && !(std.string.is_match "^/" value)
  && !(std.string.is_match "(^|/)\\.\\.(/|$)" value)
  && !(std.string.is_match "^~" value)
) in

{
  Bounds = {
    max_topics | Bounded 1 32,
    max_orientation_bytes | Bounded 1024 16384,
    max_page_bytes | Bounded 1024 16384,
    max_summary_bytes | Bounded 16 256,
    max_sees_also | Bounded 0 8,
    max_examples_per_page | Bounded 1 16,
    max_echo_bytes | Bounded 16 256,
  },

  Pointer = {
    line | NonEmptyString,
    marker | NonEmptyString,
    candidates | Array RelativePath,
    max_targets | Bounded 1 32,
    max_target_bytes | Bounded 1024 1048576,
  },

  Policy = {
    schema | OneOf ["cairn.agents-cli.policy.v1"],
    convention | OneOf ["agents-cli/0.1"],
    required_topics | Array TopicName,
    required_orientation_sections | Array NonEmptyString,
    bounds | Bounds,
    pointer | Pointer,
    non_claims | Array NonEmptyString,
  },
}
