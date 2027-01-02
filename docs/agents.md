# Agents

## Your own agents

Under Agents, give it a name and the command that starts it. It then stands in the list for new sessions. If Synagy Code knows the program, it says what the agent does. If not, it goes by the screen: the agent works while its screen changes, and is ready when it rests for a moment. It cannot tell a question from an answer then, so there is no **?** for such an agent.

## Questions

What an agent asks stands in a card above the text field, the same for every agent: the command or the folder it is about, the answers with their explanations, and boxes where you can tick more than one. If it asks several things at once, they stand side by side, and at the end you see all your answers before they go out.

- Click an answer or press its number. Where you can tick several, **Next** or `Enter` goes on.
- Type into the text field to answer in your own words. On a permission that means no, and what to do instead.
- The x, or `Esc`, leaves the question without an answer.

A long file or a long change stays in the terminal above the card, so you can read all of it before you say yes.

A message that you send while Claude Code works waits until it has time. It stands above the text field then: **Send now** has it read at once, **Edit** brings it back to you. The other agents take such a message up by themselves.

## Which agents it knows

Claude Code, Codex, Antigravity, Gemini, OpenCode, Cursor, Copilot, Aider, Amp, Auggie, Cline, CodeBuddy, Command Code, Continue, Crush, Devin, Droid, Goose, Grok, Hermes, Junie, Kilo Code, Kimi, Kiro, Letta Code, Maki, Mastra Code, Mistral Vibe, Muse, Oh My Pi, OpenHands, Pi, Qoder and Qwen Code.

For Aider, Auggie, CodeBuddy, Command Code, Continue, Crush, Goose, Junie, Mastra Code, Mistral Vibe, Oh My Pi and OpenHands it goes by the screen, as with your own agents: they work while it changes, and there is no **?** when they ask.

## An agent is missing

The list for new sessions has every agent whose command is found on this computer, and it is read again each time you open it. **Agent missing?** in that list shows which ones were not found, and the command that was looked for. A desktop app alone is not enough: OpenCode, for example, needs `opencode` in the terminal. Take its version 2 (`npm install -g @opencode/cli`): the older `opencode-ai` stops with "Database is not empty and has no session table" once a newer OpenCode was used on the same computer. On Windows, agents inside WSL are not found.

## Model and effort

Both stand in the text field of a session. Click them to pick another, always from what this agent offers. Pull the effort with the mouse or turn it with the wheel. This works with Claude Code, Codex, Antigravity, OpenCode, Kilo Code, Grok, Cursor and Hermes, and it is done with the agent's own command. Other agents show the same model button and open their own `/model` picker on click. What that means for each of them stands under [Good to know](good-to-know.md).

What an agent has beside its levels stands below them as a switch: **Ultracode** in Claude Code, **Fast** and **Persistent** in Codex, for the models that offer them. Ultracode and Fast use more of your limit. Fast and Persistent only count for the session you turn them on in.

What you pick last is what new sessions start with, for each agent by itself. It does not matter whether you pick it here or with the agent's own command. In Claude Code, an effort that you pick for one session only stays in that session, except for Max and Ultracode, which it never saves. Your own agents start with exactly the command you gave them.

## Mode

Beside the model stands the mode the agent works in, in its own words: Auto, Plan, Accept edits, or the agent of OpenCode. A click or `Shift` `Tab` goes on to the next one. It is read from the line below the agent's own input box, which stays out of sight. Claude Code, Codex, Antigravity, Gemini, OpenCode and Kilo Code show one.

![A command of OpenCode in the text field, its list above, and the mode beside the model](mode.webp)

## Context

The ring in the head of a session shows how full its context is, for Claude Code and Codex. It turns red at 80 %. Rest the mouse on it for the number of tokens. The number comes from the files these agents write themselves, so nothing is asked and nothing is paid.

## Running commands

Every command an agent has running stands in its session with its time, also those in the background. Click it for the whole command.
