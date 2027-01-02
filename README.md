# Synagy Code

One native window for all your coding agents: Claude Code, Codex, OpenCode, Antigravity, Hermes, and any other that runs in a terminal. Free and open source, for macOS, Linux and Windows. See it move on [code.synagy.org](https://code.synagy.org).

https://github.com/user-attachments/assets/37e3ce82-38de-4678-b0e9-845b607f1752

<sub>The film does not play? Older iPhones and Macs need [this version](docs/film.md).</sub>

Claude Code, Codex and the others keep running in real terminals. Synagy Code is the window on top: one session large, the rest live beside it, one text field for all of them. Close it, and no agent stops.

## Install

macOS 11 or newer, and Linux (Wayland or X11):

```sh
curl -fsSL https://code.synagy.org/install.sh | sh
```

Windows, in PowerShell:

```powershell
irm https://code.synagy.org/install.ps1 | iex
```

That gets the finished program for your account. It needs no Rust and no administrator. Then start it from the app menu (on a Mac: Spotlight), or with `scode`.

<details>
<summary>Build it yourself</summary>

You need [Rust](https://rustup.rs).

```sh
git clone https://github.com/sernoxxx/synagy-code
cd synagy-code
./install.sh
```

On Windows, `cargo build --release` puts `scode.exe`, `syc.exe` and `synagy-talk.exe` into `target\release`.
</details>

`syc` works as well. `scode --session work` opens a second set of sessions, apart from the others, and `scode --stop` ends them all.

## Let the agents talk to each other

```sh
synagy-talk who                                  # all agents, with address and state
synagy-talk send codex "Is the login finished?"  # the message comes with an address for the answer
synagy-talk read codex 20                        # the last lines of its terminal
```

Tell your agents about it, for example in `CLAUDE.md` or `AGENTS.md`. More in [Agents that talk](docs/talk.md).

## Let programs ask you

```sh
scode ask "Deploy now?"                      # a card in the session, and the program goes on with your answer
scode secret OPENAI_API_KEY                  # you type it into the window, and not into the chat
scode vault run OPENAI_API_KEY -- ./draw.py  # it uses the key from the vault, and never has it
```

More in [Programs that ask](docs/ask.md) and [The vault](docs/vault.md).

## See who needs you

A spinning ring works, a glowing **?** asks, a white **1** is finished. A question comes with buttons, so you answer it from where you are, in the same way [for every agent](docs/agents.md#questions). Click a small session and it trades places with the large one, or drag it onto the stage to see both, beside or below each other.

![An agent asks, a click on Yes, and it goes on. Then two sessions trade places](docs/answer-and-swap.webp)

## Write the way you think

Prompt Boost has a small model rewrite a message before the agent gets it. It decides for itself which ones need that, and you can read the new version before it goes out. It is off until you switch it on, and it works with your Claude, Codex or Gemini plan or with an API key.

![A long, unclear message is typed and becomes three clear sentences](docs/prompt-boost.webp)

More in [Prompt Boost](docs/prompt-boost.md).

## Or say it

Click the microphone, speak, click again. Your words land in the text field, where you can still change them. A free model on your own computer does it, or a service with your API key. More in [Speaking](docs/speaking.md).

## Pick the model, pull the effort

Both stand in the text field, always with what this agent offers. The higher the effort, the stronger it glows. Claude Code, Codex, Antigravity, OpenCode, Grok and Hermes.

![The effort of an agent is pulled from low to max](docs/effort.webp)

## Look away

When an agent asks something or is done while you are in another window, your desktop tells you. A click opens that session.

## Your own buttons

Put the messages you send every day above the text field. One click sends them, or `Ctrl` `1` to `9`. Drag them into your order, let `{}` stand for what you have just written, and save any message as a new one. You find them under Quick commands, with a few to start from.

## Make it yours

Every light and surface, the text, all sixteen terminal colours and a colour for every agent. The glass, the motion and the sounds have pages of their own.

![The same window in red, teal, blue and other colours](docs/colours.webp)

## And also

- **Limits** of your plans at a glance: Claude, Codex, Gemini, Grok, Copilot, OpenRouter and [a dozen more](docs/limits.md), or whatever [a command of yours](docs/limits.md) prints.
- **Context.** Each Claude Code and Codex session shows how full its context is, and turns red before it gets tight.
- **Running commands** stand in the session with their time, also those in the background.
- **Pictures** show up beside the line that mentions them. Click one for large, drag it into the text field, or [make new ones](docs/pictures.md).
- **One text field** for every agent. It writes into the real agent, and `/` opens the agent's own commands.
- **34 agents it knows by itself**, and your own by [name and command](docs/agents.md).
- **31 languages.** The window speaks yours, from العربية to 中文, and you can [speak to it](docs/speaking.md) in all of them.
- **Sounds** when an agent is done, asks something, or runs into an error or a limit. [Each one can be switched](docs/settings.md#sounds).
- **A visual check.** Lay a screenshot or a video over the one it should look like. It marks what differs, finds stutter and flicker, and [hands it to the agent](docs/check.md).
- **A dopamine break.** While the agents work: YouTube Shorts, TikTok and Instagram [in a session of their own](docs/break.md), with sound and one click to mute.
- **Updates in place.** A button shows up, one click, and the window changes into the new version while the agents keep running.
- **One small program** in Rust with one OpenGL shader. No browser inside, and nothing else to install.

## Read more

| | |
| --- | --- |
| [Keys and mouse](docs/keys.md) | Every shortcut |
| [Settings](docs/settings.md) | The settings file and the sounds |
| [Agents](docs/agents.md) | Your own agents, model and effort, running commands |
| [Prompt Boost](docs/prompt-boost.md) | Which messages, rewritten by what, and how |
| [Speaking](docs/speaking.md) | The local model and the services |
| [Limits](docs/limits.md) | Which plans, and a command of your own |
| [The visual check](docs/check.md) | Comparing pictures and videos, and what it measures |
| [The dopamine break](docs/break.md) | Which sites, signing in, and how it works |
| [Making pictures](docs/pictures.md) | ChatGPT, Gemini or OpenRouter |
| [Updates](docs/updates.md) | How the window changes into a new version |
| [Good to know](docs/good-to-know.md) | What does not work yet, and what may surprise you |
| [How it is built](docs/how-it-is-built.md) | What is in which file |
| [Changelog](CHANGELOG.md) | What is new in each version |

Something is broken or missing? [Open an issue](https://github.com/sernoxxx/synagy-code/issues/new/choose). Want to change something yourself? Read [Contributing](CONTRIBUTING.md).

## License

MIT, see [LICENSE](LICENSE). The fonts Archivo and JetBrains Mono are under the SIL Open Font License, see [assets/fonts](assets/fonts). The sounds are made in code with [earshot](https://github.com/Leonxlnx/earshot) by Leon Lin (MIT). The speech model [TinyASR](https://github.com/dkaraush/tinyasr) is under the Apache License 2.0, see [vendor/tinyasr](vendor/tinyasr); its files are downloaded on request, together with Silero VAD (MIT). Music in the film: "Envision" by Kevin MacLeod ([incompetech.com](https://incompetech.com)), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), shortened. Its voice is made by a computer. The rules that tell what an agent is doing come from [herdr](https://herdr.dev) (Apache 2.0), see [assets/agents](assets/agents).

The logos belong to their owners. Synagy Code is an independent project and not affiliated with Anthropic, OpenAI or Google.
