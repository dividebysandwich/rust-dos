# Choosing a model

Follow the coding allowlist in [AGENTS.md](../AGENTS.md). If the user
has named an allowed model, use it for the work they assigned to it.
Otherwise, choose an available model based on what can go wrong and
how easily the result can be checked.

- Use a fast coding model, such as ChatGPT Sol, for a well-understood
  fix with a focused check, a routine merge conflict, or a mechanical
  change. A save-state version collision can be routine when the
  [documented renumbering steps](merging-main.md#save-state-versions)
  resolve it and the layout check passes.
- Use a stronger reasoning model, such as ChatGPT Astra, when the
  cause is unclear or a wrong decision can affect many callers.
  Examples include a CPU or timing change, a save-state migration
  with competing layouts, and emulated behaviour where traces and
  documentation seem to disagree.
- When the main work is reading screens or operating an emulator UI,
  favour a model with strong visual and computer-use capabilities,
  such as ChatGPT Terra. Apply the same coding allowlist if that model
  also edits code.

Start with the model that fits the evidence you have. Switch if a
routine task exposes a disputed invariant, repeated failed checks, or
a tradeoff that affects callers outside the original scope. Give the
next model the open question and the evidence already collected.

For review, follow [the pull request rules](pull-requests.md). Use a
fresh reviewer who has no authoring context. Match the review model to
the hardest decision in the diff and follow the review command's
reasoning setting. Record the exact IDs of the models that wrote or
reviewed the pull request.
