## Why

The README repeats setup instructions and mixes first use with detailed operator
contracts. Several maintained guides describe retired layouts, old command
behavior, or evidence claims that current code does not make. Readers need a
short, accurate path from installation to a change they can inspect.

## What Changes

- Rewrite the README around use cases, installation, a native change walkthrough,
  and the distinction between planning gates and completed implementation.
- Trim maintained guides, correct source mismatches, and add before/after examples.
- Move detailed README material into linked reference pages and add a docs index.
- Keep stable receipt assertions intact while pointing their test at the new
  compatibility reference.

## Impact

Documentation and one documentation-location test change. Runtime source,
accepted specifications, generated policy, dependency pins, fixtures, licensing
grants, and historical evidence remain unchanged. This package records local
acceptance and the checks actually performed.
