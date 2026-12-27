# Synagy Code

One calm, native window for all your coding agents.

![Synagy Code: one large session, the others live beside it](docs/window.png)

Your agents keep running in real terminals inside [herdr](https://herdr.dev). Synagy Code puts a real interface on top: one session large on the stage, all others small and live beside it, one text field at the bottom. Close the window and nothing stops.

- **The stage.** Click a small session and it swaps places with the large one. Drag it onto the stage to see both, beside or below each other.
- **You see who needs you.** A spinning ring works, a glowing **?** asks, a white **1** is finished. Questions come with buttons, so you can answer without switching.
- **You see what still runs.** Every command an agent has running stands there with its time, also those in the background. Click it for the whole command.
- **Model and effort** stand in the text field. Click them to pick another, always from what this agent offers. Pull the effort with the mouse or turn it with the wheel, and the higher it goes, the stronger it glows: Claude Code, Codex, Antigravity, OpenCode and Hermes.
- **One text field** for every agent. It writes into the real agent, `/` opens the agent's own commands.
- **Pictures** show up beside the line that mentions them. Click for large, drag into the text field, or make new ones with your ChatGPT or Gemini plan or OpenRouter.
- **Speak** instead of typing, with a free model on your own computer or with your API key and any model you like.
- **Prompt Boost.** A small model looks at every message and has it rewritten where that helps: dictated, long or unclear. With your plan or an API key, in the way you pick.
- **Sounds** for what matters: an agent is done, asks something, or runs into an error or a limit. Each one can be switched.
- **Limits** of your plans at a glance: Claude, Codex, Gemini, OpenRouter, z.ai, Kimi, or whatever a command of yours prints.
- **Your agents.** Every agent that herdr knows, and your own by name and command.
- **Your look.** Every light and surface, the text, all sixteen terminal colours and a colour for every agent, with a colour picker, plus speed and strength of all motion. Pull the gap beside the small sessions to give them more or less room.
- **Updates in place.** When there is a new version, a button shows up. One click, and the window changes into it while your agents keep running.
- **Light.** One small program in Rust with one OpenGL shader. No browser inside, no background service.

![Answer a question, swap two sessions, pull the gap, and have a message rewritten](docs/demo.webp)

![The colour picker in the settings](docs/colours.png)

## Install

You need Linux (Wayland or X11), [herdr](https://herdr.dev) 0.9.2 or newer and [Rust](https://rustup.rs).

```sh
git clone https://github.com/sernoxxx/synagy-code
cd synagy-code
./install.sh
```

Then start it:

```sh
scode      # or: syc
```

It shows your running herdr sessions, and starts the herdr server if there is none. `scode --session work` opens a named herdr session.

## Updates

A button next to the plus appears when there is a new version, on GitHub or because you ran `./install.sh` again. Click it: a version from GitHub is built first, which takes about a minute, and the button fills up meanwhile. Then the window changes into the new version as soon as you do not type for a second. Sessions, unsent texts and the place of the window stay as they are. If something goes wrong, the version you have keeps running.

It looks for a new version every half an hour by reading [Cargo.toml](Cargo.toml) here on GitHub and comparing the version number. So whoever publishes one has to raise that number.

The agents run in the herdr server, which Synagy Code starts apart from itself and from the terminal it was started in. Closing either of them stops no agent. Ending `herdr` in a task manager does.

## Keys

| Key | What it does |
| --- | --- |
| `Alt` `1` to `9` | Bring a session to the stage (hold `Alt` to see the numbers) |
| `Alt` arrows | Next or previous session |
| `Alt` `0` | All sessions, or only one again |
| `Alt` `N` | New session |
| `Alt` `V` | Speak, and press it again when you are done |
| `Alt` `T` | Type straight into the terminal, and back |
| `Tab` | Go to the next session that waits for you |
| `1` to `9` | Answer the question of the agent |
| `Enter`, `Shift` `Enter` | Send, new line |
| `Esc`, `Ctrl` `C` | Go to the agent, for example to interrupt it |
| `Ctrl` `V` | Paste text or a picture |

Pull the gap between the large and the small sessions to change their width, a double click sets it back. Drag with the left button by the name of a session, or anywhere with the right button. A plain right click opens the menu. Text that you select in a terminal with the mouse is copied right away. If you switch that off in the settings, `Ctrl` `C` copies it.

## Settings

The slider button opens them, and every change shows at once. They are kept in `~/.config/synagy-code/config.toml`:

```toml
language = "en"        # or "de" for German
glow = 1.0             # the light, 0 to 1
words = true           # new text lights up for a moment
text = 13.0            # size of the terminal text
copy_on_select = true  # text selected with the mouse is copied right away
subscriptions = ["claude", "codex"]  # limits to show, see below
limits_command = ""    # see below
pictures = "chatgpt"   # "chatgpt", "gemini" or "openrouter"
openrouter_model = "google/gemini-nano-banana-3"
voice = ""             # "local", "openrouter", "openai", "groq" or "deepgram", see below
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

[boost]                # Prompt Boost, see below
on = false

[[agents]]             # an agent of your own
name = "Aider"
command = "aider --model sonnet"
limits = ""            # "claude", "codex", "gemini", "openrouter", "zai", "kimi" or "command"
limits_command = ""    # for "command"
```

### Your own agents

Under Agents, give it a name and the command that starts it. It then stands in the list for new sessions. If herdr recognises the program, it says what the agent does. If not, Synagy Code goes by the screen: the agent works while its screen changes, and is ready when it rests for a moment. It cannot tell a question from an answer then, so there is no **?** for such an agent.

### Speaking

Click the microphone, speak, and click it again (or press `Enter`). Your words land in the text field, so you can still change them before you send. `Esc` throws the recording away. One recording can be up to 10 minutes long.

The first click asks how to turn speech into text. To change it later, right-click the microphone or use the slider button.

| With | Needs |
| --- | --- |
| A model on this computer | One click: it loads 530 MB and needs 1.3 GB of free space while it installs, 700 MB afterwards. Free, and your voice never leaves the computer |
| OpenRouter, OpenAI, Groq, Deepgram | An API key. Copy it and click "Paste the copied key". Paid per minute, your recording is sent to the provider |

The local model is NVIDIA's [Parakeet v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3). It knows 25 European languages, English and German among them, and runs on the processor through [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx). To remove it, delete `~/.local/share/synagy-code/voice`.

Each service comes with a model that works. To use another one, type its ID into the field below the service, under Voice in the settings.

Keys are kept in `~/.config/synagy-code/`, in files only you can read. `OPENROUTER_API_KEY`, `OPENAI_API_KEY`, `GROQ_API_KEY` and `DEEPGRAM_API_KEY` work as well. Recording needs `parec`, `pw-record` or `arecord`, and one of them is on almost every Linux desktop.

### Prompt Boost

Off until you switch it on. Then a small model looks at every message before it goes out. Is it clear, it is sent as it is. Is it dictated, long or hard to follow, a second model rewrites it first, and the agent gets the better version. Short words like "yes" and "go on", commands with `/` and answers to a question always stay as they are.

While it works, the send button spins. `Enter` sends your own words right away, `Esc` stops it. If something is truly unclear, or if you want to read every new version first, it waits in the text field, and one click brings your own words back. If the rewriting fails, your message is sent as you typed it.

| Setting | Choices |
| --- | --- |
| Which ones | A model decides (through OpenRouter's Decisions API, with a key), only long ones, or all |
| Rewrite with | Your plan, through `claude`, `codex` or `agy`, or an API key for OpenRouter, OpenAI or Anthropic. Any model ID, and the effort |
| How | Clear English, precise, a brief, spelled out, or only grammar, in English or in the language you typed, with wishes and names of your own |

Your message, and if you leave that on the last messages and the end of the screen, are sent to the service you pick. When a model decides, they also go to OpenRouter.

It came from [claude-prompt-boost](https://github.com/sernoxxx/claude-prompt-boost), a hook for Claude Code. If that hook is active, sessions of that agent are left to it, so nothing is rewritten twice.

### Sounds

On from the start: an agent is done, an agent asks, message sent, recording starts and stops, API error, limit reached. Off until you want them: picture finished, a session changes its place, menus, buttons, typing. They need `pw-play`, `paplay` or `aplay`, and one of them is on almost every Linux desktop.

### Limits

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

### Making pictures

| With | Needs |
| --- | --- |
| ChatGPT | the `codex` command, signed in |
| Gemini | the `agy` command (Antigravity), signed in |
| OpenRouter | The key in `~/.config/synagy-code/openrouter.key`, or `OPENROUTER_API_KEY`. Paid per picture |

Finished pictures are saved in `Synagy Code` inside your pictures folder.

## Good to know

- A large session gets the size of the stage. If the same session is open in the herdr terminal interface at the same time, the window that connected last decides its size.
- The text field replaces the agent's own input box while that is empty. This is tested with Claude Code and Codex. Other agents may keep showing theirs, OpenCode does on its start screen. For everything the field cannot do there is `Alt` `T`.
- The model is changed with the agent's own command. Claude Code and Antigravity also keep it for new sessions, Codex and Hermes only change the running one. In OpenCode its own list is opened for a moment. Claude Code may ask first, because a switch reads the whole conversation again.
- Running commands are read from the list of processes. One appears after two to four seconds, and one that an agent cuts loose completely (`nohup … &`) is not found.
- Dropping files from a file manager does not work on Wayland yet. Paste them or use the plus button.

## How it is built

| File | What is in it |
| --- | --- |
| `src/herdr.rs` | herdr's socket and its terminal streams |
| `src/term.rs` | reads the frames, finds new words, questions and input boxes |
| `src/app.rs` | sessions, places, mouse and keys |
| `src/view.rs`, `src/light.rs` | drawing and light |
| `src/models.rs` | what models and efforts an agent has, which one it uses, and how to change it |
| `src/runs.rs` | finds the commands that agents have running |
| `src/settings.rs`, `src/theme.rs` | the settings window, colours |
| `src/limits.rs` | asks for the limits and reads the answers |
| `src/update.rs` | finds and builds a new version, and changes into it |
| `src/voice.rs` | the microphone, the local speech model and the providers |
| `src/boost.rs` | decides which messages are rewritten, and has it done |
| `src/sounds.rs` | the sounds, and finding errors and limits on the screen |
| `src/gfx.rs`, `src/text.rs` | the shader, glyphs and labels |

`cargo test` runs the tests.

## License

MIT, see [LICENSE](LICENSE). The fonts Archivo and JetBrains Mono are under the SIL Open Font License, see `assets/fonts`. The local speech model is downloaded on request and has its own licenses: Parakeet v3 by NVIDIA (CC BY 4.0), sherpa-onnx (Apache 2.0), Silero VAD (MIT). The sounds are built from recordings by [Kenney](https://kenney.nl) (CC0). The logos belong to their owners. Synagy Code is an independent project and not affiliated with herdr, Anthropic, OpenAI or Google.
