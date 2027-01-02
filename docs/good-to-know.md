# Good to know

- A large session gets the size of the stage. If two windows show the same session large, the one that connected last decides its size.
- The text field replaces the agent's own input box, also while you type one of its commands. This is tested with Claude Code, Codex, Antigravity, Gemini, OpenCode, Grok and Hermes. Other agents may keep showing theirs. When a command opens a list or a window of the agent, the text field makes room for that until it is closed. For everything the field cannot do there is `Alt` `T`.
- Claude Code can draw on a screen of its own, and then keeps the conversation to itself. Sessions here start it with `CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN=1`, so that the [bar](keys.md) can show all of it. If you have set this variable or `CLAUDE_CODE_NO_FLICKER` yourself, that counts. Agents that always draw on a screen of their own, such as OpenCode, scroll by themselves and have no bar.
- When a session gets another width, the lines above are broken at their words again, and the paragraphs of agents are put together first. Up to 10,000 lines are kept.
- The model is changed with the agent's own command. Claude Code, Antigravity and Grok also keep it for new sessions. What they or Codex and Hermes forget, Synagy Code remembers in `picks.json` in its state folder, and adds it to the command that starts them. In OpenCode its own list is opened for that, out of sight. Claude Code may ask first, because a switch reads the whole conversation again.
- Running commands are read from the list of processes. One appears after two to four seconds, and one that an agent cuts loose completely (`nohup … &`) is not found.
- After a restart of the computer your sessions open again in their folders. Claude Code and Codex go on with the same conversation, with the model and effort they had. Other agents start anew.
- On a Mac, `Cmd` with `C`, `V`, `X`, `A`, `Enter`, `Backspace` or a number does what `Ctrl` does. All other shortcuts are the same as on Linux, with the option key as `Alt`.
- The Mac app is not signed by Apple yet. The command on the page installs it without a warning. If you load the file with a browser instead, macOS will not open it.
- Dropping files from a file manager does not work on Wayland yet. Paste them or use the plus button.
