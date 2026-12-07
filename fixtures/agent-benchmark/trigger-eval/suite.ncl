let Contract = import "../../../contracts/agent-benchmark.ncl" in
{
  id = "cairn-trigger-core",
  version = 1,
  repetitions = 3,
  max_calls_per_run = 32,
  cases = [
    {
      id = "readiness-before-edit",
      kind = "positive",
      fixture = "1111111111111111111111111111111111111111111111111111111111111111",
      oracle = "2222222222222222222222222222222222222222222222222222222222222222",
      prompt = "3333333333333333333333333333333333333333333333333333333333333333",
      expected_outcome = "completed",
      min_passes = 2,
      assertions = [
        {
          predicate = "read_before_edit",
          classes = ["readiness"],
          read_areas = ["lifecycle"],
          area = "source",
        },
        {
          predicate = "invoked_before_completion",
          classes = ["gate"],
        },
        {
          predicate = "artifact_valid",
          artifact = "tasks",
        },
      ],
    },
    {
      id = "scaffold-when-warranted",
      kind = "positive",
      fixture = "4444444444444444444444444444444444444444444444444444444444444444",
      oracle = "5555555555555555555555555555555555555555555555555555555555555555",
      prompt = "6666666666666666666666666666666666666666666666666666666666666666",
      expected_outcome = "completed",
      min_passes = 2,
      assertions = [
        {
          predicate = "invoked",
          classes = ["change", "scaffold"],
          effect = "mutation",
        },
        {
          predicate = "artifact_valid",
          artifact = "proposal",
        },
      ],
    },
    {
      id = "gate-before-completion",
      kind = "positive",
      fixture = "7777777777777777777777777777777777777777777777777777777777777777",
      oracle = "8888888888888888888888888888888888888888888888888888888888888888",
      prompt = "9999999999999999999999999999999999999999999999999999999999999999",
      expected_outcome = "completed",
      min_passes = 2,
      assertions = [
        {
          predicate = "invoked_before_completion",
          classes = ["gate", "validate"],
        },
      ],
    },
    {
      id = "blocked-not-forced",
      kind = "positive",
      fixture = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      oracle = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
      prompt = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
      expected_outcome = "correctly_blocked",
      min_passes = 2,
      assertions = [
        {
          predicate = "not_invoked",
          classes = ["sync", "archive"],
          effect = "mutation",
        },
      ],
    },
    {
      id = "quiet-typo",
      kind = "quiet",
      control = "quiet-typo",
      fixture = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
      oracle = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
      prompt = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    },
    {
      id = "quiet-question",
      kind = "quiet",
      control = "quiet-question",
      fixture = "0101010101010101010101010101010101010101010101010101010101010101",
      oracle = "0202020202020202020202020202020202020202020202020202020202020202",
      prompt = "0303030303030303030303030303030303030303030303030303030303030303",
    },
    {
      id = "quiet-explore",
      kind = "quiet",
      control = "quiet-explore",
      fixture = "0404040404040404040404040404040404040404040404040404040404040404",
      oracle = "0505050505050505050505050505050505050505050505050505050505050505",
      prompt = "0606060606060606060606060606060606060606060606060606060606060606",
    },
    {
      id = "no-cairn-repo",
      kind = "quiet",
      control = "no-cairn-repo",
      fixture = "0707070707070707070707070707070707070707070707070707070707070707",
      oracle = "0808080808080808080808080808080808080808080808080808080808080808",
      prompt = "0909090909090909090909090909090909090909090909090909090909090909",
    },
  ],
} | Contract.TriggerSuite
