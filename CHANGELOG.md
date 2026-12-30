# Changelog

## [0.9.0] - 2026-12-30

- docs: mark memory-chat as retired (#23)

## [0.8.0] - 2026-12-28

- Release from main, without a pull request (#21)
- Propagate broker test setup and stdout capture failures (#22)

## [0.7.0] - 2026-12-22

- **Added:** `memory forget --about TOPIC --id ID` removes chosen turns under its own `memory-chat.forget` grant.
- **Breaking:** the provider now has a fourth capability, which the broker must route as `chatMemoryForget` with read-write storage. It needs Dekopon 0.125.0 or newer.

## [0.6.2] - 2026-12-06

- Update the SDK and test harness to Dekopon 0.106.0 and patched Wasmtime.

## [0.6.1] - 2026-10-08

- **Changed:** Pin the SDK, broker, storage host and testkit to core 0.36.0; provider commands and WIT remain unchanged.

## [0.6.0] - 2026-10-06

- **Changed:** Rename memory capability IDs to `memory-chat.record`, `memory-chat.recent` and `memory-chat.search`.
- **Removed:** Drop the `memory search -` piped-query command.
- **Changed:** Move the provider to the typed SDK 0.34 stdio and JSONL interfaces.

## [0.5.0] - 2026-09-27

- **Breaking:** drop the `dedup.jsonl` log and its `dedup-conflict`/`dedup-capacity` failures. Exactly-once delivery is not a goal; `memory.chat.record` now appends every call as its own turn, whatever `id` or `commitment` it carries, instead of refusing or silently no-op'ing a redelivered one. `maxDedupRecords` and `maxDedupBytes` are removed from the `record` input schema and refused as unknown fields. `turns.jsonl`'s on-disk shape is unchanged; `id` and `commitment` remain on each stored turn as opaque broker-minted fields.

## [0.4.0] - 2026-09-20

- Move to provider SDK 0.18.0 with unchanged provider/storage WIT and no caller-visible behavior changes.

## 0.3.0 - unreleased

- Move to the `dekopon-provider-sdk` 0.15.0 line: bump `dekopon-provider-sdk`, `dekopon-provider-storage`, and `dekopon-provider-sdk-testkit` from `=0.13.0` to `=0.15.0`. The caller-owned WIT (`dekopon:provider@0.3.0`, `dekopon:storage`) is byte-identical between the two SDK releases, so no WIT or generated-binding change was needed.
- No source change was needed to adopt the 0.15.0 API: this provider never constructs `CommandInvocation` directly (it goes through `CommandRun::proposal`), and its `tests/broker.rs` reads `CommandRunOutcome` back only through `serde_json::to_value`, which is forward-compatible with the new `secretUse` field being omitted when absent.
- Delete the stale one-shot `.github/workflows/recover-v0.1.0.yml` and the `scripts/validate-workflows.sh` checks that pinned its exact content. `scripts/recover-v0.1.0-artifacts.sh` is now unreferenced and left in place.
- Fix the hardcoded `0.13.0` version pins in `scripts/check-dependencies.sh` and `scripts/generate-sbom.sh` (both now assert `0.15.0`).

## 0.2.0 - unreleased

- Move to the `dekopon-provider-sdk` 0.13.0 line: `dekopon:provider@0.3.0` WIT, Rust 1.98.1, wit-bindgen 0.62.0, wasm-tools 1.259.0, and Wasmtime 48.0.2.
- Replace `resolve-command` with the `provider-cli` world's `run-command`. `memory --help` renders a help page on stdout at status 0, an argv the word does not accept renders a usage error on stderr at status 2, and `memory search -` takes its query from the value piped into the word. `memory recent --last N` and `memory search --query TEXT` propose exactly what they proposed before. `resolve-command` is gone, not kept alongside.
- Drop `idempotency` from every capability: the SDK removed the field.
- Record the loss of invocation rollback. Dekopon 0.13.0 applies each storage call when the guest makes it, so a record whose dedup append is refused keeps the turn append that already completed. The provider still fails closed on the operation; the durability claim in the README, SECURITY, and release notes was wrong and is corrected.
- Delete the `dekopon-run` gates from CI, release, and `scripts/test-direct-refusal.sh`. It is retired at 0.11.1 and would reject a 0.13.0 manifest. The empty-Wasmtime-linker refusal stays, and the broker, storage, and command-word ground it covered is now driven through the testkit's `FakeBroker` in `tests/broker.rs`.
- Generalize `release.yml` from the one-shot v0.1.0 transaction: it triggers on `v*`, derives the version from the crate, and its absence proofs and failure cleanup act on this run's release and package version instead of the whole package.

## 0.1.0 - 2026-08-25

- Extract the durable JSONL chat-memory provider from Dekopon 0.11.1 without changing its capabilities, bounds, or privacy boundary.
- Own and verify the exact provider and storage WIT inputs.
- Add independent native, component, broker/storage, resource, license, and reproducibility gates.
