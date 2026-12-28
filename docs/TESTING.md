# Testing

This repo is qualified by a Rust contract model plus an Atto fixture, per
the mandatory language policy in README.md: Rust and Atto are the only
implementation and testing languages, negative cases are required, skipped
cases never count as passing, and runs record exact revisions and outcomes.

## How to run

```bash
cargo test --all-targets
```

The CI contract workflow (`.github/workflows/contract.yml`) runs the same
command on every push and pull request.

## Rust contract model — `tests/model.rs`

A std-only model of the conformance suite contract: tallying, evidence
provenance and the negative-case requirement. Each rule carries a
positive and a negative case:

- `skipped_never_counts_as_passing` — a skipped case is not a pass.
- `a_failure_blocks_the_suite_even_among_passes` — one failure blocks
  the whole suite.
- `evidence_requires_an_exact_revision` — evidence pins an exact
  revision; a run without one is not evidence.
- `suite_requires_a_negative_case` — every suite needs a negative case.
- `skips_carry_a_reason` — a skip without a reason is rejected.
- `seeded_manifests_always_tally_exactly` — seeded manifests always tally
  exactly (passed + failed + skipped = total).

Seeded tests use a deterministic LCG so a failure is replayable from the
same seed.

## Atto fixture — `atto/cluster_conformance.atto`

The same rules expressed in Atto. Marked NOT_EXECUTED: the Atto backend
for this repo is not yet verified, so the fixture is a written contract,
not a passing test, until a backend runs it. Outcomes will be recorded
here with the exact revision.

## Qualification areas

README.md names: exact revision provenance, negative cases and
reproducible results. All three are covered by the cases above; see also
docs/V0.1-ACCEPTANCE.md for the acceptance record format.
