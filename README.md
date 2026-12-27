# Synagy Code

One calm, native window for all your coding agents.

![Synagy Code: one large session, the others live beside it](docs/window.png)

Your agents keep running in real terminals inside [herdr](https://herdr.dev). Synagy Code puts a real interface on top: one session large on the stage, all others small and live beside it, one text field at the bottom. Close the window and nothing stops.

- **The stage.** Click a small session and it swaps places with the large one. Drag it onto the stage to see both, beside or below each other.
- **You see who needs you.** A spinning ring works, a blue **?** asks, a white **1** is finished. Questions come with buttons, so you can answer without switching.
- **One text field** for every agent. It writes into the real agent, `/` opens the agent's own commands.
- **Pictures** show up beside the line that mentions them. Click for large, drag into the text field, or make new ones with your ChatGPT or Gemini plan or OpenRouter.
- **Limits** of your plans at a glance.
- **Light.** One small program in Rust with one OpenGL shader. No browser inside, no background service.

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

## Keys

| Key | What it does |
| --- | --- |
| `Alt` `1` to `9` | Bring a session to the stage (hold `Alt` to see the numbers) |
| `Alt` arrows | Next or previous session |
| `Alt` `0` | All sessions, or only one again |
| `Alt` `N` | New session |
| `Alt` `T` | Type straight into the terminal, and back |
| `Tab` | Go to the next session that waits for you |
| `1` to `9` | Answer the question of the agent |
| `Enter`, `Shift` `Enter` | Send, new line |
| `Esc`, `Ctrl` `C` | Go to the agent, for example to interrupt it |
| `Ctrl` `V` | Paste text or a picture |

Drag with the left button by the name of a session, or anywhere with the right button. A plain right click opens the menu. Select text in a terminal with the mouse and copy it with `Ctrl` `C`.

## Settings

The slider button holds the everyday ones. All of them are in `~/.config/synagy-code/config.toml`:

```toml
language = ""          # "en", "de", or empty for the language of your system
glow = 1.0             # 0 off, 0.55 calm, 1 strong
words = true           # new text lights up for a moment
text = 14.0            # size of the terminal text
limits_command = ""    # see below
pictures = "chatgpt"   # "chatgpt", "gemini" or "openrouter"
openrouter_model = "google/gemini-nano-banana-3"
```

### Limits

Synagy Code does not read your accounts. You give it a command that prints one line per service, and it runs every 30 seconds:

```
Claude 5h 34% (2h10) · Week 21% (Sat 01:00)
Codex 5h 12% (4h02) · Week 46% (Mon 09:00)
OpenRouter $18.20
```

Every percentage becomes a bar, the text in brackets says when it starts again.

### Making pictures

| With | Needs |
| --- | --- |
| ChatGPT | the `codex` command, signed in |
| Gemini | the `agy` command (Antigravity), signed in |
| OpenRouter | `OPENROUTER_API_KEY`, or the key in `~/.config/synagy-code/openrouter.key`. Paid per picture |

Finished pictures are saved in `Synagy Code` inside your pictures folder.

## Good to know

- A large session gets the size of the stage. If the same session is open in the herdr terminal interface at the same time, the window that connected last decides its size.
- The text field replaces the agent's own input box while that is empty. This is tested with Claude Code and Codex. Other agents may keep showing theirs, OpenCode does on its start screen. For everything the field cannot do there is `Alt` `T`.
- Dropping files from a file manager does not work on Wayland yet. Paste them or use the plus button.

## How it is built

| File | What is in it |
| --- | --- |
| `src/herdr.rs` | herdr's socket and its terminal streams |
| `src/term.rs` | reads the frames, finds new words, questions and input boxes |
| `src/app.rs` | sessions, places, mouse and keys |
| `src/view.rs`, `src/light.rs` | drawing and light |
| `src/gfx.rs`, `src/text.rs` | the shader, glyphs and labels |

`cargo test` runs the tests.

## License

MIT, see [LICENSE](LICENSE). The fonts Archivo and JetBrains Mono are under the SIL Open Font License, see `assets/fonts`. The logos belong to their owners. Synagy Code is an independent project and not affiliated with herdr, Anthropic, OpenAI or Google.
