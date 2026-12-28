# Agents that talk

`synagy-talk` lets an agent see the others, give them a message and read what they do. It asks the server that they all live in, so it also works while the window is closed. `scode talk` is the same command.

| Command | What it does |
| --- | --- |
| `synagy-talk who` | lists all agents: address, state, agent, folder and title |
| `synagy-talk send <agent> <text>` | gives an agent a message, as if you had typed it, and adds the address for an answer |
| `synagy-talk read <agent> [lines]` | shows the last lines of its terminal, 40 if you say nothing |

`<agent>` is an address from `who`. The name of the agent (`codex`) or a part of the title will do if only one fits. If several fit, nothing is sent and you see their addresses.

- A message is a prompt: the other agent acts on it with the permissions it has.
- An agent that asks you something gets no message, because it would count as the answer. Plain shells get none either, they would run it.
- An agent only reaches the set of sessions it runs in. `synagy-talk --session work who` looks into another one.
- If you updated from inside a version before this command, `synagy-talk` itself only comes with the update after that. `scode talk` is there at once.
