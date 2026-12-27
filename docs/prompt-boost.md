# Prompt Boost

Off until you switch it on. Then a small model looks at every message before it goes out. Is it clear, it is sent as it is. Is it dictated, long or hard to follow, a second model rewrites it first, and the agent gets the better version. Short words like "yes" and "go on", commands with `/` and answers to a question always stay as they are.

While it works, the send button spins. `Enter` sends your own words right away, `Esc` stops it. If something is truly unclear, or if you want to read every new version first, it waits in the text field, and one click brings your own words back. If the rewriting fails, your message is sent as you typed it.

| Setting | Choices |
| --- | --- |
| Which ones | A model decides (through OpenRouter's Decisions API, with a key), only long ones, or all |
| Rewrite with | Your plan, through `claude`, `codex` or `agy`, or an API key for OpenRouter, OpenAI or Anthropic. Any model ID, and the effort |
| How | Clear English, precise, a brief, spelled out, or only grammar, in English or in the language you typed, with wishes and names of your own |

Your message, and if you leave that on the last messages and the end of the screen, are sent to the service you pick. When a model decides, they also go to OpenRouter.

It came from [claude-prompt-boost](https://github.com/sernoxxx/claude-prompt-boost), a hook for Claude Code. If that hook is active, sessions of that agent are left to it, so nothing is rewritten twice.
