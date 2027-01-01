# Limits

Switch on the plans you have under Limits.

| Plan | How it is asked |
| --- | --- |
| Claude, Codex, Gemini | Through the agent's own program (`claude`, `codex`, `agy`), which has to be signed in. Your sign-in stays there, Synagy Code does not read it, and asking uses nothing of your plan |
| OpenRouter, z.ai, Kimi | With a key. If one is in the [vault](vault.md), its name stands there and a click on the tick is enough. Otherwise copy it and click "Paste the copied key", or set `OPENROUTER_API_KEY`, `Z_AI_API_KEY` or `KIMI_CODE_API_KEY` |

OpenRouter only tells the credit to a management key. With a normal one you see what is left of the limit of that key, or with a minus what it used this month.

z.ai and Kimi are built from public descriptions and not yet tested with a real plan. z.ai does not document its address, so it may stop working one day.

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
