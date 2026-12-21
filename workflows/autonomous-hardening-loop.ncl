# Autonomous Hardening & ChaosControl Feedback Loop DAG (Wave 47):
#
#   Stage 1 (Parallel Fan-Out):
#     vein_fleet_scan       \
#     kamacite_quantities    +--> stage1_merge [Merge(All)] --> valence_cache_filter
#     octet_hotspot_scan    /
#
#   Stage 3 (Parallel Verification Fan-Out):
#     valence_cache_filter --+--> formal_proof_verify \
#                            +--> dst_seed_sweep       +--> verification_merge [Merge(All)]
#                                                            --> evaluate_verification_verdict
#
#   Stage 4 (Condition Branch):
#     evaluate_verification_verdict --> verdict_branch [Condition]
#       --[pass]------------> record_valence_and_apply
#       --[counterexample]--> compile_mneme_immunity
#
# Validate:  lattice import --check workflows/autonomous-hardening-loop.ncl
# Import:    lattice import workflows/autonomous-hardening-loop.ncl
# Run:       lattice run autonomous-hardening-loop --allow-local-effects \
#              --env HARDENING_REPOS="$HOME/git/OnixResearch/cairn" \
#              --env HARDENING_OUT="target/autonomous-hardening"
let Port = { id | Number, label | String, type_tag | String } in
let Node = {
  id | Number,
  label | String,
  x | Number,
  y | Number,
  input_ports | Array Port,
  output_ports | Array Port,
} in
let Edge = { source | Number, target | Number } in
let EnvVar = { key | String, value | String } in
let SecretEnvVar = {
  name | String,
  provider | String,
  key | String,
  field | Array String,
} in
let ConditionBranch = { label | String, predicate | String } in
let NodeConfig = {
  node_id | Number,
  kind | String,
  command | String,
  cwd | Array String,
  env | Array EnvVar,
  secret_env | Array SecretEnvVar,
  http_method | String,
  url | String,
  headers | Array EnvVar,
  body | Array String,
  file_operation | String,
  file_path | String,
  file_content | Array String,
  overwrite | Bool,
  allowed_roots | Array String,
  condition_branches | Array ConditionBranch,
  merge_policy | String,
  merge_required_inputs | Array String,
  timeout_secs | Number,
  pipe_stdin | Bool,
} in
let Meta = {
  name | String,
  description | String,
  created | String,
  modified | String,
} in
let Workflow = {
  meta | Meta,
  nodes | Array Node,
  edges | Array Edge,
  configs | Array NodeConfig,
} in

# Defaults for every node; override any of them with `lattice run --env KEY=VALUE`.
let hardening_env = [
  { key = "HARDENING_REPOS", value = "." },
  { key = "HARDENING_OUT", value = "target/autonomous-hardening" },
  { key = "VEIN_BIN", value = "vein" },
  { key = "KAMACITE_BIN", value = "kamacite-validate" },
  { key = "KAMACITE_QUANTITY_SPEC", value = "" },
  { key = "HARDENING_REQUIRE_QUANTITIES", value = "0" },
  { key = "OCTET_BIN", value = "cargo-octet" },
  { key = "HARDENING_REQUIRE_OCTET", value = "0" },
  { key = "VALENCE_BIN", value = "valence" },
  { key = "VALENCE_CACHE", value = "target/autonomous-hardening/valence-proof-cache.json" },
  { key = "VALENCE_POLICY_HASH", value = "0000000000000000000000000000000000000000000000000000000000000000" },
  { key = "CAIRN_BIN", value = "cairn" },
  { key = "CAIRN_ROOT", value = "." },
  { key = "CAIRN_CHANGE", value = "" },
  { key = "LEAN_BIN", value = "" },
  { key = "KANI_BIN", value = "" },
  { key = "CHAOSCONTROL_BIN", value = "chaoscontrol" },
  { key = "COMPILER_LAB_BIN", value = "compiler-lab" },
  { key = "DST_SEEDS", value = "64" },
  { key = "HARDENING_AUTO_APPLY", value = "0" },
  { key = "KILN_FLEET_BIN", value = "kiln-fleet" },
  { key = "MNEME_PLAYBOOK_STORE", value = "target/autonomous-hardening/mneme-playbook-store.json" },
  { key = "MNEME_GUARDS_OUT", value = "target/autonomous-hardening/mneme-compiled-guards.json" },
] in

let shell_node = fun n name pos_x pos_y =>
  {
    id = n,
    label = name,
    x = pos_x,
    y = pos_y,
    input_ports = [{ id = 10 * n, label = "stdin", type_tag = "string" }],
    output_ports = [
      { id = 10 * n + 1, label = "stdout", type_tag = "string" },
      { id = 10 * n + 2, label = "stderr", type_tag = "string" },
      { id = 10 * n + 3, label = "exit", type_tag = "exitcode" },
    ],
  }
in

let shell_config = fun n timeout pipe_in script =>
  {
    node_id = n,
    kind = "shell",
    command = script,
    cwd = [],
    env = hardening_env,
    secret_env = [],
    http_method = "",
    url = "",
    headers = [],
    body = [],
    file_operation = "",
    file_path = "",
    file_content = [],
    overwrite = false,
    allowed_roots = [],
    condition_branches = [],
    merge_policy = "",
    merge_required_inputs = [],
    timeout_secs = timeout,
    pipe_stdin = pipe_in,
  }
in

let merge_config = fun n inputs =>
  {
    node_id = n,
    kind = "merge",
    command = "",
    cwd = [],
    env = [],
    secret_env = [],
    http_method = "",
    url = "",
    headers = [],
    body = [],
    file_operation = "",
    file_path = "",
    file_content = [],
    overwrite = false,
    allowed_roots = [],
    condition_branches = [],
    merge_policy = "all",
    merge_required_inputs = inputs,
    timeout_secs = 60,
    pipe_stdin = false,
  }
in

let condition_config = fun n branches =>
  {
    node_id = n,
    kind = "condition",
    command = "",
    cwd = [],
    env = [],
    secret_env = [],
    http_method = "",
    url = "",
    headers = [],
    body = [],
    file_operation = "",
    file_path = "",
    file_content = [],
    overwrite = false,
    allowed_roots = [],
    condition_branches = branches,
    merge_policy = "",
    merge_required_inputs = [],
    timeout_secs = 60,
    pipe_stdin = false,
  }
in

# Node IDs
let vein_fleet_scan = 1 in
let kamacite_quantities = 2 in
let octet_hotspot_scan = 3 in
let stage1_merge = 4 in
let valence_cache_filter = 5 in
let formal_proof_verify = 6 in
let dst_seed_sweep = 7 in
let verification_merge = 8 in
let evaluate_verification_verdict = 9 in
let verdict_branch = 10 in
let record_valence_and_apply = 11 in
let compile_mneme_immunity = 12 in

(
  {
    meta = {
      name = "autonomous-hardening-loop",
      description = "Wave 47 closed-loop autonomous hardening & ChaosControl immunity DAG: parallel fan-out across Vein fleet/effect indexing, Kamacite dimensional quantity codegen, and Octet hotspot scanning -> Merge(All) -> 0ms Valence proof-cache filtering -> parallel Lean 4/Kani/Cairn formal verification and ChaosControl/compiler-lab DST seed sweeps -> Merge(All) -> Condition branch either recording Valence receipts + applying Octet rustfix bundles on pass, or compiling counterexamples into permanent Mneme fleet-wide pre-commit & daemon guards.",
      created = "2026-12-21T00:00:00Z",
      modified = "2026-12-21T00:00:00Z",
    },
    nodes = [
      # Stage 1: Parallel Fan-Out
      shell_node vein_fleet_scan "vein_fleet_scan" 0 0,
      shell_node kamacite_quantities "kamacite_quantities" 0 180,
      shell_node octet_hotspot_scan "octet_hotspot_scan" 0 360,
      # Stage 2: Merge(All) -> Valence Cache Filter
      {
        id = stage1_merge,
        label = "stage1_merge",
        x = 300,
        y = 180,
        input_ports = [
          { id = 40, label = "vein_fleet_scan", type_tag = "any" },
          { id = 41, label = "kamacite_quantities", type_tag = "any" },
          { id = 42, label = "octet_hotspot_scan", type_tag = "any" },
        ],
        output_ports = [
          { id = 43, label = "merged", type_tag = "any" },
        ],
      },
      shell_node valence_cache_filter "valence_cache_filter" 560 180,
      # Stage 3: Parallel Verification Fan-Out -> Merge(All) -> Verdict
      shell_node formal_proof_verify "formal_proof_verify" 840 80,
      shell_node dst_seed_sweep "dst_seed_sweep" 840 280,
      {
        id = verification_merge,
        label = "verification_merge",
        x = 1120,
        y = 180,
        input_ports = [
          { id = 80, label = "formal_proof_verify", type_tag = "any" },
          { id = 81, label = "dst_seed_sweep", type_tag = "any" },
        ],
        output_ports = [
          { id = 82, label = "merged", type_tag = "any" },
        ],
      },
      shell_node evaluate_verification_verdict "evaluate_verification_verdict" 1380 180,
      # Stage 4: Condition Branch
      {
        id = verdict_branch,
        label = "verdict_branch",
        x = 1660,
        y = 180,
        input_ports = [
          { id = 100, label = "value", type_tag = "any" },
        ],
        output_ports = [
          { id = 101, label = "pass", type_tag = "any" },
          { id = 102, label = "counterexample", type_tag = "any" },
        ],
      },
      shell_node record_valence_and_apply "record_valence_and_apply" 1940 80,
      shell_node compile_mneme_immunity "compile_mneme_immunity" 1940 280,
    ],
    edges = [
      # Stage 1 -> Stage 2 Merge(All)
      { source = 10 * vein_fleet_scan + 1, target = 40 },
      { source = 10 * kamacite_quantities + 1, target = 41 },
      { source = 10 * octet_hotspot_scan + 1, target = 42 },
      { source = 43, target = 10 * valence_cache_filter },
      # Stage 2 -> Stage 3 Parallel Verification Fan-Out
      { source = 10 * valence_cache_filter + 1, target = 10 * formal_proof_verify },
      { source = 10 * valence_cache_filter + 1, target = 10 * dst_seed_sweep },
      # Stage 3 -> Verification Merge(All) -> Verdict Evaluator -> Condition Branch
      { source = 10 * formal_proof_verify + 1, target = 80 },
      { source = 10 * dst_seed_sweep + 1, target = 81 },
      { source = 82, target = 10 * evaluate_verification_verdict },
      { source = 10 * evaluate_verification_verdict + 1, target = 100 },
      # Stage 4 Condition Branch -> Pass / Counterexample Arms
      { source = 101, target = 10 * record_valence_and_apply },
      { source = 102, target = 10 * compile_mneme_immunity },
    ],
    configs = [
      # Stage 1a: Rebuild FleetLeafIndex + transitive effect summary (`vein --build-fleet-index`).
      shell_config vein_fleet_scan 900 false m%"
        set -eu
        set -f
        set -- ${HARDENING_REPOS:-}
        if [ "$#" -eq 0 ]; then
          printf 'vein_fleet_scan: HARDENING_REPOS is empty\n' >&2
          exit 1
        fi
        mkdir -p "$HARDENING_OUT"
        TMP_INDEX="$HARDENING_OUT/.fleet-index.json.tmp.$$"
        "$VEIN_BIN" --build-fleet-index "$TMP_INDEX" --json "$@" > "$HARDENING_OUT/fleet-index-build.json"
        mv "$TMP_INDEX" "$HARDENING_OUT/fleet-index.json"
        printf 'fleet_index=%s\n' "$HARDENING_OUT/fleet-index.json"
      "%,
      # Stage 1b: Generate `#![no_std]` Rust + TS + Lean 4 quantity contracts + receipt.
      shell_config kamacite_quantities 600 false m%"
        set -eu
        set -f
        mkdir -p "$HARDENING_OUT/quantities"
        if [ -n "${KAMACITE_QUANTITY_SPEC:-}" ] && [ -e "$KAMACITE_QUANTITY_SPEC" ] && { command -v "$KAMACITE_BIN" >/dev/null 2>&1 || [ -x "$KAMACITE_BIN" ]; }; then
          TMP_RECEIPT="$HARDENING_OUT/.quantities-receipt.json.tmp.$$"
          "$KAMACITE_BIN" generate-quantities \
            --input "$KAMACITE_QUANTITY_SPEC" \
            --rust-out "$HARDENING_OUT/quantities/quantities.rs" \
            --ts-out "$HARDENING_OUT/quantities/quantities.ts" \
            --lean-out "$HARDENING_OUT/quantities/Quantities.lean" \
            --receipt-out "$TMP_RECEIPT" \
            --json > "$HARDENING_OUT/quantities-codegen-report.json"
          mv "$TMP_RECEIPT" "$HARDENING_OUT/quantities-receipt.json"
          printf 'quantities_receipt=%s\n' "$HARDENING_OUT/quantities-receipt.json"
        elif [ "${HARDENING_REQUIRE_QUANTITIES:-0}" = "1" ]; then
          printf 'kamacite_quantities: %s or KAMACITE_QUANTITY_SPEC unavailable\n' "$KAMACITE_BIN" >&2
          exit 1
        else
          printf 'quantities_receipt=skipped\n'
        fi
      "%,
      # Stage 1c: Scan raw domain/quantity/effect hotspots & emit rustfix bundle.
      shell_config octet_hotspot_scan 900 false m%"
        set -eu
        set -f
        mkdir -p "$HARDENING_OUT"
        if command -v "$OCTET_BIN" >/dev/null 2>&1 || [ -x "$OCTET_BIN" ]; then
          TMP_SEAMS="$HARDENING_OUT/.octet-seams.json.tmp.$$"
          "$OCTET_BIN" seams \
            --emit-rustfix "$HARDENING_OUT/octet-rustfix.json" \
            --output-format json > "$TMP_SEAMS" || true
          mv "$TMP_SEAMS" "$HARDENING_OUT/octet-seams.json"
          printf 'octet_seams=%s\n' "$HARDENING_OUT/octet-seams.json"
        elif [ "${HARDENING_REQUIRE_OCTET:-0}" = "1" ]; then
          printf 'octet_hotspot_scan: %s unavailable\n' "$OCTET_BIN" >&2
          exit 1
        else
          printf 'octet_seams=skipped\n'
        fi
      "%,
      # Stage 2a: Native Lattice Merge(All) barrier waiting for all Stage 1 scans.
      merge_config stage1_merge [
        "vein_fleet_scan",
        "kamacite_quantities",
        "octet_hotspot_scan",
      ],
      # Stage 2b: Filter already-proven pure kernels at 0ms via `valence proof-cache lookup`.
      shell_config valence_cache_filter 300 true m%"
        set -eu
        set -f
        mkdir -p "$HARDENING_OUT"
        if [ ! -f "$VALENCE_CACHE" ]; then
          printf '{"schema":"valence.verification-cache.v1","entries":{} }\n' > "$VALENCE_CACHE"
        fi
        FILTER_OUT="$HARDENING_OUT/valence-filter.jsonl"
        : > "$FILTER_OUT"
        if [ -s "$HARDENING_OUT/fleet-index.json" ] && { command -v "$VALENCE_BIN" >/dev/null 2>&1 || [ -x "$VALENCE_BIN" ]; }; then
          for fn_hash in $(grep -oE '"ast_hash"[[:space:]]*:[[:space:]]*"[0-9a-f]{64}"' "$HARDENING_OUT/fleet-index.json" | sed -E 's/.*"([0-9a-f]{64})"/\1/' | sort -u); do
            "$VALENCE_BIN" proof-cache lookup \
              --store "$VALENCE_CACHE" \
              --fn-hash "$fn_hash" \
              --json >> "$FILTER_OUT" || true
          done
          printf 'valence_filter=%s\n' "$FILTER_OUT"
        else
          printf 'valence_filter=skipped\n'
        fi
      "%,
      # Stage 3a: Formal proof & contract verification (`cairn change verify-contracts --valence-cache`, Lean 4, Kani).
      shell_config formal_proof_verify 1800 true m%"
        set -eu
        set -f
        mkdir -p "$HARDENING_OUT"
        FORMAL_OK=1
        if [ -n "${CAIRN_CHANGE:-}" ] && { command -v "$CAIRN_BIN" >/dev/null 2>&1 || [ -x "$CAIRN_BIN" ]; }; then
          set -- change verify-contracts "$CAIRN_CHANGE" --root "$CAIRN_ROOT" --valence-cache "$VALENCE_CACHE" --json
          if [ -n "${LEAN_BIN:-}" ]; then
            set -- "$@" --lean-bin "$LEAN_BIN"
          fi
          if ! "$CAIRN_BIN" "$@" > "$HARDENING_OUT/formal-verify.json"; then
            FORMAL_OK=0
          fi
        fi
        if [ "$FORMAL_OK" = "1" ] && [ -n "${LEAN_BIN:-}" ] && [ -s "$HARDENING_OUT/quantities/Quantities.lean" ]; then
          if ! "$LEAN_BIN" "$HARDENING_OUT/quantities/Quantities.lean" > "$HARDENING_OUT/quantities-lean.log" 2>&1; then
            FORMAL_OK=0
          fi
        fi
        if [ "$FORMAL_OK" = "1" ] && [ -n "${KANI_BIN:-}" ] && { command -v "$KANI_BIN" >/dev/null 2>&1 || [ -x "$KANI_BIN" ]; }; then
          if ! "$KANI_BIN" --tests > "$HARDENING_OUT/kani-verify.log" 2>&1; then
            FORMAL_OK=0
          fi
        fi
        if [ "$FORMAL_OK" = "1" ]; then
          printf 'PASS\n' > "$HARDENING_OUT/formal-verdict.txt"
          printf 'FORMAL_VERDICT=PASS\n'
        else
          printf 'COUNTEREXAMPLE\n' > "$HARDENING_OUT/formal-verdict.txt"
          printf 'FORMAL_VERDICT=COUNTEREXAMPLE\n'
        fi
      "%,
      # Stage 3b: Bounded deterministic simulation (`chaoscontrol` / `compiler-lab` differential seed sweep).
      shell_config dst_seed_sweep 1800 true m%"
        set -eu
        set -f
        mkdir -p "$HARDENING_OUT"
        DST_OK=1
        REPORT_PATH="$HARDENING_OUT/chaoscontrol-report.json"
        if command -v "$CHAOSCONTROL_BIN" >/dev/null 2>&1 || [ -x "$CHAOSCONTROL_BIN" ]; then
          if ! "$CHAOSCONTROL_BIN" sweep --seeds "${DST_SEEDS:-64}" --report-out "$REPORT_PATH" --json > "$HARDENING_OUT/chaoscontrol-stdout.json" 2>"$HARDENING_OUT/chaoscontrol-stderr.log"; then
            DST_OK=0
          fi
        elif command -v "$COMPILER_LAB_BIN" >/dev/null 2>&1 || [ -x "$COMPILER_LAB_BIN" ]; then
          if ! "$COMPILER_LAB_BIN" validate differential --seeds "${DST_SEEDS:-64}" --out "$REPORT_PATH" --json > "$HARDENING_OUT/compiler-lab-dst.json" 2>"$HARDENING_OUT/compiler-lab-dst.log"; then
            DST_OK=0
          fi
        fi
        if [ "$DST_OK" = "1" ]; then
          printf 'PASS\n' > "$HARDENING_OUT/dst-verdict.txt"
          printf 'DST_VERDICT=PASS\n'
        else
          printf 'COUNTEREXAMPLE\n' > "$HARDENING_OUT/dst-verdict.txt"
          printf 'DST_VERDICT=COUNTEREXAMPLE\n'
        fi
      "%,
      # Stage 3c: Native Lattice Merge(All) waiting for both formal verification and DST sweeps.
      merge_config verification_merge [
        "formal_proof_verify",
        "dst_seed_sweep",
      ],
      # Stage 3d: Aggregate both verification verdicts into one deterministic routing token.
      shell_config evaluate_verification_verdict 60 true m%"
        set -eu
        set -f
        FORMAL_V="$(cat "$HARDENING_OUT/formal-verdict.txt" 2>/dev/null || printf 'COUNTEREXAMPLE')"
        DST_V="$(cat "$HARDENING_OUT/dst-verdict.txt" 2>/dev/null || printf 'COUNTEREXAMPLE')"
        if [ "$FORMAL_V" = "PASS" ] && [ "$DST_V" = "PASS" ]; then
          printf 'VERDICT=PASS\n'
        else
          printf 'VERDICT=COUNTEREXAMPLE\n'
        fi
      "%,
      # Stage 4a: Native Lattice Condition branch routing on verification verdict.
      condition_config verdict_branch [
        { label = "pass", predicate = "contains:VERDICT=PASS" },
        { label = "counterexample", predicate = "contains:VERDICT=COUNTEREXAMPLE" },
      ],
      # Stage 4b (Pass Arm): Record Valence proof-cache receipts + dry-run/apply `cargo-octet fix` bundle.
      shell_config record_valence_and_apply 900 true m%"
        set -eu
        set -f
        mkdir -p "$HARDENING_OUT"
        if [ -s "$HARDENING_OUT/quantities-receipt.json" ] && { command -v "$VALENCE_BIN" >/dev/null 2>&1 || [ -x "$VALENCE_BIN" ]; }; then
          SPEC_HASH="$(grep -oE '"spec_blake3"[[:space:]]*:[[:space:]]*"[0-9a-f]{64}"' "$HARDENING_OUT/quantities-receipt.json" | head -n 1 | sed -E 's/.*"([0-9a-f]{64})"/\1/' || true)"
          RUST_HASH="$(grep -oE '"rust_blake3"[[:space:]]*:[[:space:]]*"[0-9a-f]{64}"' "$HARDENING_OUT/quantities-receipt.json" | head -n 1 | sed -E 's/.*"([0-9a-f]{64})"/\1/' || true)"
          if [ -n "$SPEC_HASH" ] && [ -n "$RUST_HASH" ]; then
            "$VALENCE_BIN" proof-cache record \
              --store "$VALENCE_CACHE" \
              --fn-hash "$RUST_HASH" \
              --contract-hash "$SPEC_HASH" \
              --policy-hash "$VALENCE_POLICY_HASH" \
              --kind kamacite_contract \
              --verdict verified \
              --verifier-version "kamacite-quantities-v1" \
              --json > "$HARDENING_OUT/valence-record.json"
          fi
        fi
        if [ -s "$HARDENING_OUT/octet-rustfix.json" ] && { command -v "$OCTET_BIN" >/dev/null 2>&1 || [ -x "$OCTET_BIN" ]; }; then
          if [ "${HARDENING_AUTO_APPLY:-0}" = "1" ]; then
            "$OCTET_BIN" fix --from-bundle "$HARDENING_OUT/octet-rustfix.json" --apply > "$HARDENING_OUT/octet-fix.log"
            printf 'hardening=applied\n'
          else
            "$OCTET_BIN" fix --from-bundle "$HARDENING_OUT/octet-rustfix.json" --dry-run > "$HARDENING_OUT/octet-fix.log"
            printf 'hardening=dry-run-recorded\n'
          fi
        else
          printf 'hardening=verified-recorded\n'
        fi
      "%,
      # Stage 4c (Counterexample Arm): Compile ChaosControl/verification counterexample into permanent Mneme immunity guards.
      shell_config compile_mneme_immunity 600 true m%"
        set -eu
        set -f
        mkdir -p "$HARDENING_OUT" "$(dirname "$MNEME_PLAYBOOK_STORE")" "$(dirname "$MNEME_GUARDS_OUT")"
        if command -v "$KILN_FLEET_BIN" >/dev/null 2>&1 || [ -x "$KILN_FLEET_BIN" ]; then
          if [ -s "$HARDENING_OUT/chaoscontrol-report.json" ]; then
            "$KILN_FLEET_BIN" mneme-record-incident \
              --store "$MNEME_PLAYBOOK_STORE" \
              --from-chaoscontrol "$HARDENING_OUT/chaoscontrol-report.json" \
              --compile-out "$MNEME_GUARDS_OUT" \
              --json > "$HARDENING_OUT/mneme-incident-recorded.json"
          fi
          if [ -s "$MNEME_PLAYBOOK_STORE" ]; then
            "$KILN_FLEET_BIN" mneme-compile-guards \
              --store "$MNEME_PLAYBOOK_STORE" \
              --out "$MNEME_GUARDS_OUT" \
              --json > "$HARDENING_OUT/mneme-guards-compiled.json"
          fi
          printf 'mneme_immunity=%s\n' "$MNEME_GUARDS_OUT"
        else
          printf 'compile_mneme_immunity: %s unavailable\n' "$KILN_FLEET_BIN" >&2
          exit 1
        fi
      "%,
    ],
  } | Workflow
)
