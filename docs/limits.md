# Limits

Switch on the plans you have under Limits.

| Plan | How it is asked |
| --- | --- |
| Claude, Codex, Gemini | Through the agent's own program (`claude`, `codex`, `agy`), which has to be signed in. Your sign-in stays there, Synagy Code does not read it, and asking uses nothing of your plan |
| OpenRouter, z.ai, Kimi | With a key. Copy it and click "Paste the copied key", or set `OPENROUTER_API_KEY`, `Z_AI_API_KEY` or `KIMI_CODE_API_KEY` |

z.ai and Kimi are built from public descriptions and not yet tested with a real plan. z.ai does not document its address, so it may stop working one day.

For anything else, `limits_command` runs every 30 seconds and prints one line per service. What it prints wins over the plans above:

```
Claude 5h 34% (2h10) · Week 21% (Sat 01:00)
Codex 5h 12% (4h02) · Week 46% (Mon 09:00)
OpenRouter $18.20
```

Every percentage becomes a bar, the text in brackets says when it starts again. An agent of your own can have such a command for itself. There the name can be left out, and sentences like `Week: 80% left` work as well.
