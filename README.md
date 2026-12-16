# Dekopon memory-chat provider

A standalone broker-only WebAssembly component implementing hidden `memory-chat.record`, explicit `memory-chat.recent` and `memory-chat.search`, and the separately granted `memory-chat.forget`. The component imports `dekopon:storage/jsonl@0.1.1` and `dekopon:stdio/streams@0.1.0`; it has no HTTP, WASI, filesystem, environment, clock, random, subprocess, or other ambient authority.

## Authority and privacy boundary

The provider owns JSON encoding, bounded retrieval, literal Unicode-lowercase search, and compaction for the logical name `turns.jsonl`. It does **not** own authorization, authenticated chat identity, namespaces, grants, quotas, retention policy, or storage paths. Those remain broker/storage-host responsibilities.

`memory-chat.record` is intentionally absent from command resolution and its advertised schema requires the broker-curated record fields. Only the broker's hidden delivered-turn route may supply its curated record fields; a successful record writes no stdout. Retrieved text is untrusted content: it is never identity, policy input, or automatically replayed prompt context. Storage telemetry must not expose turn content or identifying namespace material.

The storage host must bind each invocation to a broker-authorized JSONL grant and opaque chat namespace. As of Dekopon 0.13.0 each guest `append` and `replace` is applied by the host when it is called; there is no invocation transaction and no rollback. Exactly-once delivery is not a goal: a redelivered record is appended as its own turn rather than deduplicated, and a compaction replace refused after its turn append already completed leaves that append in place; the provider reports the refusal rather than pretending the write did not happen.

## Exact capabilities

| Capability | Effect | Risk |
|---|---|---|
| `memory-chat.record` | local-write | Medium |
| `memory-chat.recent` | read-only | High |
| `memory-chat.search` | read-only | High |
| `memory-chat.forget` | local-write | High |

The only command word is `memory`. The typed SDK proposes from argv and `stdin_piped` without reading stdin; its stdio streams carry results and errors. `memory --help` renders a help page on standard output at status 0. `memory recent --last N` and `memory search --query TEXT` propose their capability; `memory search -` was removed in 0.6.0 and stdin is never read. `memory forget --about TOPIC --id ID [--id ID …]` proposes `memory-chat.forget`, which removes from `turns.jsonl` every turn whose `id` is one of the given ids, as `memory search` or `memory recent` returned them; `--about` is the topic as the person named it and is only echoed in the result. Forget does not match text itself: the caller picks which turns are about the topic. It needs its own grant; recent and search do not imply it. Invalid argv renders a usage error on standard error. Record never runs from a command.

## Durable format and bounds

`turns.jsonl` contains strict LF-terminated `{format:"dekopon.chat-memory.turn",version:1,id,commitment,user,assistant}` records. It compacts with hysteresis at `compactionThresholdBytes`, keeping the newest bounded lookback that fits `compactionTargetBytes`. There is no separate dedup log: `id` and `commitment` are stored on each turn as opaque broker-minted fields, not compared against earlier turns.

Unknown fields, wrong format/version, malformed JSON, and truncated final lines fail as `memory-corrupt`. A turn exceeding `maxTurnBytes` fails as `result-too-large`. Every record call appends a turn, whatever its `id` or `commitment`; a redelivered record is not deduplicated or refused. Recent and search return whole chronological turns within `maxResultBytes`, or `result-too-large`. Search is literal substring matching after Unicode lowercase conversion, not regex or semantic search.

Forget's input is the broker-curated `{operation:"forget",about,ids}`; any other `operation` fails as `invalid-input`. It rewrites `turns.jsonl` with a `replace` that carries the size it read, so a turn recorded in between makes the replace fail rather than be lost; forget then reads again and retries, up to three attempts, and otherwise fails as `storage-busy` with nothing removed. Surviving lines are kept byte-for-byte and filtered within the one buffer that was read, so a log up to the compaction threshold fits the guest's memory limit. Its one-line result is `{"about","removed","notFound","remaining"}`: the topic, the ids whose turns were removed, the ids no stored turn had (the others are still removed), and the number of turns left. An id names every stored turn carrying it.

All operational ceilings (`maxTurnBytes`, lookback/result limits, and compaction target/threshold) are broker-curated inputs, not model-selected controls. Storage reads use 256 KiB chunks. The broker must additionally enforce storage, call, memory, fuel, timeout, and output ceilings.

## Run and deployment

Nothing outside a broker can supply the JSONL import: an empty Wasmtime linker refuses to instantiate the component. Install it only in a Dekopon 0.125.0-or-newer broker with broker-owned JSONL storage, namespace derivation, and limits; that broker routes the fourth capability as `chatMemoryForget` with read-write storage, and refuses a memory provider whose capabilities are not all routed. Authority-bound continuity intentionally rotates when provider bytes or effective authority change; explicit stable continuity preserves addressing while each operation is still freshly authorized.

For a synthetic deployment check, Dekopon 0.35.0's console `--smoke-conversation` creates a dedicated `console-smoke` scope. After confirming that claim, `:smoke record '<synthetic marker>'` sends a delivered turn through the hidden broker route; `memory recent --last 1` and `memory search --query <marker>` can read it in that same session. This does not require reading or seeding a real chat, and an ordinary unscoped console session has no memory surface.

The shared release workflow publishes `memory-chat-provider.wasm`, its `.sha256`, and a CycloneDX SBOM. The Wasm is the sole `application/wasm` layer at `ghcr.io/dekopon-agents/provider-memory-chat:<version>`.

## Build and validation

Generated Wasm is ignored and must never be committed. Each checkout uses its ordinary `target/` and the machine's configured global compiler cache.

Build the component with the shared [`provider-workflows`](https://github.com/dekopon-agents/provider-workflows) build script, run from a sibling checkout:

```console
../provider-workflows/build.sh
```

Formatting, lints, `cargo deny`, the reproducible component build, and the test suite are all gated by the shared `ci / validate` workflow rather than local scripts. Tests that load the built component read its path from the `DEKOPON_PROVIDER_COMPONENT` environment variable.

See [SECURITY.md](SECURITY.md) and [RELEASE.md](RELEASE.md).

## License

Project-authored source is licensed under MIT OR Apache-2.0.
