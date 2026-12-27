# Good to know

- A large session gets the size of the stage. If the same session is open in the herdr terminal interface at the same time, the window that connected last decides its size.
- The text field replaces the agent's own input box while that is empty. This is tested with Claude Code and Codex. Other agents may keep showing theirs, OpenCode does on its start screen. For everything the field cannot do there is `Alt` `T`.
- The model is changed with the agent's own command. Claude Code and Antigravity also keep it for new sessions, Codex and Hermes only change the running one. In OpenCode its own list is opened for a moment. Claude Code may ask first, because a switch reads the whole conversation again.
- Running commands are read from the list of processes. One appears after two to four seconds, and one that an agent cuts loose completely (`nohup … &`) is not found.
- Dropping files from a file manager does not work on Wayland yet. Paste them or use the plus button.
