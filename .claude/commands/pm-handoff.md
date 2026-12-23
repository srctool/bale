---
description: Hand a finished worktree to the project manager (commit, push, PR, CI)
argument-hint: "#issue path"
---

Hand over `$ARGUMENTS`: an issue and a worktree path, for example `#2 .worktree/m0-1-setup`.

1. If either is missing, or the path is not a git worktree, say so and stop.
2. In that worktree there must be changes to ship; if not, say so and stop.
3. Run the checks in `AGENTS.md` §5 and show their real output. If any fails, stop.
4. Run the `project-manager` subagent with the prompt `Ready for PM: $ARGUMENTS`.
5. Give the user its report unchanged. If it ends with a Question block, pass it through as the last thing you say and wait.
