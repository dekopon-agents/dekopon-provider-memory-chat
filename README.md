# Chat memory for Dekopon (retired)

**Today's Dekopon refuses this plugin, so don't install it.** It kept the turns of a chat for the broker,
and let an agent search and forget them. Dekopon 0.125.0 to 0.131.0 can run it. Later versions have no
broker chat memory.

Use these instead:

- The gateway keeps the conversations itself, in its
  [journal](https://github.com/dekopon-agents/dekopon/blob/main/docs/memory.md), once `sessions.memory.path`
  and `sessions.assets.path` are set.
- The [memory](https://github.com/dekopon-agents/dekopon-provider-memory) plugin keeps notes from one
  conversation to the next.

If you ran it, the broker's `storage.rootPath` may still hold conversations in plain text.
File names there are scrambled, so looking for `turns.jsonl` finds nothing. If no other plugin kept
anything there, delete the whole directory while the broker is stopped.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you choose.

Report a security hole
[privately, in the main repository](https://github.com/dekopon-agents/dekopon/security/advisories/new),
not in a public issue.
