# Choosing a model

Follow the coding allowlist in [AGENTS.md](../AGENTS.md). If the user
has named an allowed model, use it for the work they assigned to it.
Otherwise, choose an available model based on what can go wrong and
how easily the result can be checked.

- Start with a fast coding model, such as ChatGPT Sol, for initial
  reproduction and debugging through logs, traces or source code.
  Use it for straightforward fixes once you isolate the cause and
  have a focused way to check the change. It also suits routine merge
  conflicts and mechanical changes.
- Start with a model with strong visual and computer-use capabilities,
  such as ChatGPT Terra, when you first need to play through a game,
  operate the emulator UI or inspect what appears on screen. Record
  the reproduction steps and observations for debugging. Apply the
  coding allowlist if the visual model also edits code.
- Use a stronger reasoning model, such as ChatGPT Astra or Claude
  Fable, for complex technical design, especially when decisions span
  interacting subsystems or affect shared invariants. Switch to one
  when an investigation stalls and progress requires deeper static
  analysis or reverse engineering.

Keep the task in its current session while it can make progress.
When delegation helps, reuse a small pool of subagents and give each
one a distinct question or check. Reuse their context to limit token
spend. Start a fresh subagent if the work needs a capability the pool
lacks or the review rules call for independent context. When another
model takes over the same investigation, pass along the open question,
reproduction steps, evidence gathered and checks already run.

Use a fast coding model, such as ChatGPT Sol, for reviews to limit
token spend. Reserve ChatGPT Astra and Claude Fable for design and
investigation work. Follow [the pull request rules](pull-requests.md),
including the review command's reasoning setting and the requirement
for a fresh reviewer without authoring context. Name the models that
wrote or reviewed the pull request, with their versions, by ID or by
the name their tool shows.

## Briefing a probe subagent

Name the game or program, what the player saw and what the probe needs
to establish. Specify the original system and version, and the driver
and hardware when they affect the result. Describe the operation and
test inputs, how the worker should run it, and what to record. For static
analysis or decompilation of an old game, name the game and the
behaviour to explain.

State the security scope explicitly. This is a compatibility
investigation of historical software for game preservation and
emulation accuracy, with no vulnerability research, exploit
development or security testing. Modern systems serve only as hosts
for the tools.

For example, a DirectDraw probe can ask for ordinary and colour-keyed
blits of an authored colour pattern in a private Windows 98 SE 86Box
guest with the relevant Voodoo3 driver. Name the flags and inputs, and
ask the worker to record the return values and destination pixels.

Restate the game, reference system and scope when a review or an
evidence pass asks for a follow-up probe. Include the earlier result
and the new observation the worker needs to make.
