# Agents

## Your own agents

Under Agents, give it a name and the command that starts it. It then stands in the list for new sessions. If Synagy Code knows the program, it says what the agent does. If not, it goes by the screen: the agent works while its screen changes, and is ready when it rests for a moment. It cannot tell a question from an answer then, so there is no **?** for such an agent.

## An agent is missing

The list for new sessions has every agent whose command is found on this computer, and it is read again each time you open it. **Agent missing?** in that list shows which ones were not found, and the command that was looked for. A desktop app alone is not enough: OpenCode, for example, needs `opencode` in the terminal. On Windows, agents inside WSL are not found.

## Model and effort

Both stand in the text field of a session. Click them to pick another, always from what this agent offers. Pull the effort with the mouse or turn it with the wheel. This works with Claude Code, Codex, Antigravity, OpenCode and Hermes, and it is done with the agent's own command. What that means for each of them stands under [Good to know](good-to-know.md).

## Context

The ring in the head of a session shows how full its context is, for Claude Code and Codex. It turns red at 80 %. Rest the mouse on it for the number of tokens. The number comes from the files these agents write themselves, so nothing is asked and nothing is paid.

## Running commands

Every command an agent has running stands in its session with its time, also those in the background. Click it for the whole command.
