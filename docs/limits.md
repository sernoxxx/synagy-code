# Limits

Switch on the plans you have under Limits. You can also choose whether the bar at the bottom right shows the highest limit, the 5h window, or the weekly window. Subscriptions always appear on the left and OpenRouter at the far right.

| Plan | How it is asked |
| --- | --- |
| Claude, Codex, Gemini, Grok, Hermes, Kilo, Amp, Auggie, Kiro, Muse | Through the agent's own program (`claude`, `codex`, `agy`, `grok`, `hermes`, `kilo`, `amp`, `auggie`, `kiro-cli`, `muse`), which has to be signed in. Your sign-in stays there, Synagy Code does not read it, and asking uses nothing of your plan |
| Copilot | Through GitHub's own program `gh`, signed in with the account that has Copilot |
| OpenRouter, z.ai, Kimi, OpenCode, Cline, Command Code, Droid | With a key. If one is in the [vault](vault.md), its name stands there and a click on the tick is enough. Otherwise copy it and click "Paste the copied key", or set `OPENROUTER_API_KEY`, `Z_AI_API_KEY`, `KIMI_CODE_API_KEY`, `OPENCODE_API_KEY`, `CLINE_API_KEY`, `COMMAND_CODE_API_KEY` or `FACTORY_API_KEY` |

OpenRouter only tells the credit to a management key. With a normal one you see what is left of the limit of that key, or with a minus what it used this month.

Grok also stands for Cursor, whose program has become that of Grok. OpenCode shows the plan OpenCode Go. Hermes shows the limits of the service that it works with.

All of them except Claude, Codex, Gemini, OpenRouter, Grok and Copilot are built from public descriptions and not yet tested with a real plan. z.ai and Copilot do not document where they are asked, so that may stop working one day.

Agents that are not in this table, such as Aider, Goose or Pi, work with a key of another service and have no limits of their own, or tell them only on their website.

For anything else, `limits_command` runs every 30 seconds and prints one line per service. What it prints wins over the plans above:

```
Claude 5h 34% (2h10) · Week 21% (Sat 01:00)
Codex 5h 12% (4h02) · Week 46% (Mon 09:00)
OpenRouter $18.20
```

Every percentage becomes a bar, the text in brackets says when it starts again. From how much of the time is over comes the line below the bars, see [Looking ahead](#looking-ahead). An agent of your own can have such a command for itself. There the name can be left out, and sentences like `Week: 80% left` work as well.

## Looking ahead

Below the bars of each plan stands what becomes of it if you go on as you did since the window began:

| It says | That means |
| --- | --- |
| Too fast, lasts only until 16:40 | At this pace it is used up before it starts again |
| At this pace it lasts just right | Less than a tenth will be left over |
| Room to spare, about 40 % will be left | You could use more of it |

If a plan has several limits, the line is about the one that is used up first, or else about the one that runs longest. It shows once a tenth of the time is over, because before that nobody can tell. It is a calculation, and a large task can change it.
