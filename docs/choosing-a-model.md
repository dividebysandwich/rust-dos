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
- Use a top reasoning model, such as Claude Fable, ChatGPT Astra,
  Carbon or Muse Wonder, for decisions and design ("Reviews and
  decisions" below). Switch to one when an investigation stalls and
  progress requires deeper static analysis or reverse engineering.

Keep the task in its current session while it can make progress.
When delegation helps, reuse a small pool of subagents and give each
one a distinct question or check. Reuse their context to limit token
spend. Start a fresh subagent if the work needs a capability the pool
lacks or the review rules call for independent context. When another
model takes over the same investigation, pass along the open question,
reproduction steps, evidence gathered and checks already run.

## Reviews and decisions

A code review and a decision are different work, and take different
models.

**A code review** checks a change line by line: whether it does what
its description says, breaks nothing and follows the rules, against
the code and the evidence. Run the full review of a pull request or a
branch on a coding model, such as ChatGPT Sol, Claude Opus or Claude
Sonnet, never on a top reasoning model, to limit token spend. Follow
[the pull request rules](pull-requests.md), including the review
command's reasoning setting and the requirement for a fresh reviewer
without authoring context. The evidence pass in
[real-behaviour.md](real-behaviour.md) is a code review too.

**A decision or a design** chooses what to build or how, where a wrong
choice is costly to undo:

- the design of a feature, a subsystem or a format;
- a choice between approaches that touch shared invariants or several
  subsystems;
- whether a draft's design still fits after main has moved, or whether
  to finish, rewrite or drop it;
- the next step when an investigation stalls;
- a technical call a coordinator would otherwise take to the
  maintainer only for want of confidence;
- a review of a solution's approach, before or after it is written,
  where it is complex, tricky or risky: what it changes, the
  alternatives and what could go wrong, at the level of the design
  rather than the lines.

Give these to a top reasoning model: Claude Fable, ChatGPT Astra, Carbon
or Muse Wonder. That is what those models are for, and using one for
such a call needs no approval. A decision that a rule gives to the
maintainer, such as an approval, still goes to the maintainer, with the
model's recommendation beside the question. Carbon isn't on the coding
list in AGENTS.md: it recommends, and an allowed model writes the code.
Brief it with the question, the options, the evidence and the rules that
apply, and ask for a recommendation with its reasons. The agent that
needs the decision asks for it; a worker that hits one tells its
coordinator, which asks the top reasoning model. Put the outcome in the
pull request or the issue, with the model that gave it.

Name the models that wrote, reviewed or decided for the pull request,
with their versions, by ID or by the name their tool shows.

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

For every follow-up probe, restate the game, reference system and scope.
Include any earlier result or blocker and the new observation the
worker needs to make.
