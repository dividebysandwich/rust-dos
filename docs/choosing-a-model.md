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
- Use a stronger reasoning model, such as ChatGPT Astra or Claude
  Fable, for complex technical design, especially when decisions span
  interacting subsystems or affect shared invariants. Switch to one
  when a faster model has stalled and progress requires deeper static
  analysis or reverse engineering.
- When the main work is reading screens or operating an emulator UI,
  favour a model with strong visual and computer-use capabilities,
  such as ChatGPT Terra. Apply the same coding allowlist if that model
  also edits code.

When you switch models, pass along the open question, the evidence
you collected, and what you already tried.

When assigning real-system probes, static analysis or reverse
engineering to a subagent, name the legacy software or historical
hardware under study and the behaviour to verify. State that the goal
is to preserve old games and improve emulation accuracy. Limit the
investigation to the compatibility behaviour of those legacy targets.
Modern systems used to run the tools serve as hosts.

For review, follow [the pull request rules](pull-requests.md). Use a
fresh reviewer who has no authoring context. Match the review model to
the hardest decision in the diff and follow the review command's
reasoning setting. Record the exact IDs of the models that wrote or
reviewed the pull request.
