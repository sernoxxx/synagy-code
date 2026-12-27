# Settings

The slider button opens them, with a colour picker for every colour, and every change shows at once. They are kept in `~/.config/synagy-code/config.toml`:

```toml
language = "en"        # or "de" for German
glow = 1.0             # the light, 0 to 1
words = true           # new text lights up for a moment
text = 13.0            # size of the terminal text
copy_on_select = true  # text selected with the mouse is copied right away
subscriptions = ["claude", "codex"]  # limits to show, see limits.md
limits_command = ""    # see limits.md
pictures = "chatgpt"   # "chatgpt", "gemini" or "openrouter"
openrouter_model = "google/gemini-nano-banana-3"
voice = ""             # "local", "openrouter", "openai", "groq" or "deepgram", see speaking.md
hidden_agents = []     # installed, but not offered for new sessions

[voice_models]         # model ids of your own, by service
openrouter = "openai/gpt-transcribe"

[colors]               # "#rrggbb", empty for the standard
accent = ""            # buttons, rings, and all light that has no colour of its own
light = ""             # the light of the text field
backdrop = ""          # the light behind the glass
asks = ""              # an agent that asks something
background = ""        # a light one gets dark writing by itself
cards = ""
text = ""
quiet = ""             # small and secondary text
terminal = "Synagy"    # or Catppuccin, Dracula, Gruvbox, Nord, Solarized, Tokyo Night
agents = true          # a colour for every agent

[colors.agent]
claude = "#d97757"

[colors.sixteen]       # single terminal colours on top of the set, "black" to "white" and "bright_black" to "bright_white"
red = "#ff6b6b"

[glass]                # liquid glass, all values 0 to 1
on = true              # off gives plain black surfaces
bend = 1.0             # how far the edges bend what lies behind them
blur = 0.0
tint = 0.0             # how dark it is
shine = 0.1            # the light on the edges that follows the mouse
backdrop = 0.45        # the light behind the glass
wander = true          # that light moves slowly

[motion]
speed = 1.0            # 0.5 to 2
strength = 1.0         # 0 nothing moves, 2 twice as much
windows = true         # sessions and cards glide to their place
field = true           # the light follows your typing
hover = true           # buttons light up softly
follow = true          # the light behind the glass moves with the mouse
sway = 1.0             # how far, 0 to 3
pace = 1.0             # how fast, 0.25 to 4

[sounds]
on = true
volume = 0.6

[sounds.each]          # what differs from the standard, see below
typing = true

[boost]                # see prompt-boost.md
on = false

[[agents]]             # an agent of your own
name = "Aider"
command = "aider --model sonnet"
limits = ""            # "claude", "codex", "gemini", "openrouter", "zai", "kimi" or "command"
limits_command = ""    # for "command"
```

The settings window also has pages for [your own agents](agents.md), [voice input](speaking.md), [Prompt Boost](prompt-boost.md) and [limits](limits.md).

## Sounds

On from the start: an agent is done, an agent asks, message sent, recording starts and stops, API error, limit reached. Off until you want them: picture finished, a session changes its place, menus, buttons, typing. They need `pw-play`, `paplay` or `aplay`, and one of them is on almost every Linux desktop.
