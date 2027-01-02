# Settings

The slider button opens them, with a colour picker for every colour, and every change shows at once. They are kept in `~/.config/synagy-code/config.toml`, on Windows in `%APPDATA%\synagy-code\config.toml`:

```toml
language = ""          # of the window: "en", "de", "ja" …, empty for that of the computer
glow = 1.0             # the light, 0 to 1
corners = 0.5          # how round corners are, 0 for none, 1 for the most
words = true           # new text lights up for a moment
text = 13.0            # size of the terminal text
copy_on_select = true  # text selected with the mouse is copied right away
programs_ask = true    # programs may ask you something in their session, see ask.md
vault_auto = true      # sessions use SSH keys and passwords from the vault without asking, see vault.md
context = true         # how full the context of a session is, in its head
subscriptions = ["claude", "codex"]  # limits to show, see limits.md
limits_command = ""    # see limits.md
pictures = "chatgpt"   # "chatgpt", "gemini" or "openrouter"
openrouter_model = "google/gemini-nano-banana-3"
voice = ""             # "local", "older", "openrouter", "openai", "groq" or "deepgram", see speaking.md
spoken = ""            # the language you speak, empty to have it recognised
hidden_agents = []     # installed, but not offered for new sessions
wall = ""              # the file of the picture behind the sessions, one of [[walls]], empty for none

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
links = ""             # links in a session, empty for the blue of the terminal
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
tint = 0.5             # how dark it is
shine = 0.15           # the light on the edges that follows the mouse
backdrop = 1.0         # the light behind the glass
wander = true          # that light moves slowly

[[walls]]              # a picture for behind the sessions, one block for each
file = "/home/me/Pictures/forest.jpg"  # those added in the settings are copied, so the original may go
whole = false          # true shows all of it instead of filling the window
zoom = 1.0             # 1 to 4
x = 0.5                # which part is seen, 0 the left edge and 1 the right one
y = 0.5                # 0 the upper edge and 1 the lower one
opacity = 1.0
blur = 0.0             # 0 to 1
colour = 1.0           # 0 is grey, 2 twice as colourful
cover = 0.6            # how much the sessions cover, so that text can be read
light = 0.0            # how much of the light behind the glass lies over it

[field]                # the text field
frame = false          # true gives it a frame of its own, above the session
fade = 1.0             # without a frame: how clearly it stands apart, 0 to 2

[toolbar]              # the bar at the bottom right, see below
order = []             # from left to right: "limits", "size", "new"
hidden = []            # the same names

[motion]
speed = 1.4            # 0.5 to 2
strength = 0.25        # 0 nothing moves, 2 twice as much
windows = true         # sessions and cards glide to their place
field = true           # the light follows your typing
hover = true           # buttons light up softly
follow = true          # the light behind the glass moves with the mouse
sway = 0.8             # how far, 0 to 3
pace = 0.3             # how fast, 0.25 to 4

[sounds]
on = true
volume = 0.6

[sounds.each]          # what differs from the standard, see below
typing = true

[notify]               # notifications of the desktop, while another window is in front
asks = true
done = true

[[quick]]              # a quick command, one block for each
name = "Run the tests" # what the button says
text = "Run the tests that belong to this change and fix what fails."
send = true            # false only puts it into the text field; {} in text is what you have written

[boost]                # see prompt-boost.md
on = false

[[agents]]             # an agent of your own
name = "Aider"
command = "aider --model sonnet"
limits = ""            # one of those in limits.md, such as "claude", "grok" or "zai", or "command"
limits_command = ""    # for "command"
```

## Languages

The window speaks 31 languages. It starts in that of the computer, and General in the settings has the list:

English, Deutsch, Español, Français, Italiano, Português (Brasil), Nederlands, Polski, Čeština, Svenska, Dansk, Norsk bokmål, Suomi, Română, Magyar, Ελληνικά, Українська, Русский, Türkçe, العربية, فارسی, עברית, हिन्दी, বাংলা, ไทย, Tiếng Việt, Bahasa Indonesia, 日本語, 한국어, 简体中文 and 繁體中文.

![The settings in Arabic, Japanese, Hindi and Russian](languages.webp)

The letters come from the fonts of the computer. If it has none for a language, the window stays in English and says so. Found a wrong word? The texts are in [assets/lang](../assets/lang), one file per language.

The settings window also has pages for [your own agents](agents.md), [voice input](speaking.md), [Prompt Boost](prompt-boost.md), [limits](limits.md) and [the vault](vault.md).

## The bar at the bottom right

Drag its buttons to sort them. What stands left of the limits goes to the left end, the rest to the right one. A right click on the bar opens its page in the settings, where each button can be hidden. The one for the settings always stays at the right end.

Hidden buttons still have their [keys](keys.md), such as `Alt` `N` for a new session.

## Sounds

On from the start: what you would miss while you look away, so an agent is done, an agent asks, recording starts and stops, API error, limit reached. Off until you want them: message sent, picture finished, a session changes its place, menus, buttons, typing. On Linux they need `pw-play`, `paplay` or `aplay`, and one of them is on almost every desktop.

## Quick commands

Buttons above the text field with the messages you send again and again. Add them under Quick commands, from the list there or with your own words. Or write a message, press the plus and choose Save as quick command. The first nine also work with `Ctrl` `1` to `9`.

- Hover a button to see what it sends.
- `Shift` and a click puts the message into the text field, so you can change it first.
- A right click opens the page of the button.
- Drag a button to change the order.
- `{}` in a command stands for what you have written. With `Explain {} in simple words.` you type a topic and click the button. Without a text, the command waits in the text field for it.
- `Esc` takes a command back that the agent has only just begun.

## Notifications

They come only while the window is not in front, and disappear when you are back. On Linux your desktop needs a notification service, which almost every one has. On Windows, Do not disturb holds them back.
