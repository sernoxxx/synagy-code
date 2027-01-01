# How it is built

| File | What is in it |
| --- | --- |
| `src/server.rs` | the server in the background: runs the terminals, keeps them, tells the window what happens |
| `src/host.rs` | the window's side of it: the socket and the terminal streams |
| `src/talk.rs` | `synagy-talk`: agents list, write to and read each other |
| `src/near.rs`, `src/syc.rs`, `src/synagy-talk.rs` | the short commands, which start the `scode` next to them |
| `src/agents.rs`, `assets/agents` | which agent runs, and whether it works, asks or is done, read from its screen |
| `src/procs.rs` | the list of processes |
| `src/term.rs` | reads the frames, finds new words and input boxes |
| `src/forms.rs`, `src/asking.rs` | reads what an agent asks, whatever its list looks like, and which keys give the answer. The card that shows it |
| `src/request.rs`, `src/secret.rs` | `scode ask` and `scode secret`: programs that ask, and keys that go into their file |
| `src/safe.rs`, `src/keeper.rs`, `assets/vault.html` | the [vault](vault.md) as the window shows it, and the process that holds it: only that one ever has the keys, and there is no way to ask it for one. It gives what is open to the one of the next version, and without a window it stays as long as the server runs. Whatever asks a service with a key gives curl `safe::way` first, or a key from the vault does not work there |
| `src/find.rs` | finds the keys that lie in files of the user, takes them out again, and tells which ones stood in a conversation. Runs only in the process of the vault |
| `src/known.rs` | which server a key is for, by its name, by itself, or by an address beside it |
| `src/guard.rs` | what each system does so that nobody but the window gets to that process |
| `src/vault.rs`, `src/ssh.rs`, `src/broker.rs` | the encrypted file, signing with SSH keys, and what puts the real key into a request on its way to the server |
| `src/parts.rs` | finds the questions and answers in what a terminal keeps, and lays out the bar that shows them |
| `src/wrap.rs` | breaks what a terminal keeps at its words again when it gets another width, and drops what an agent then writes a second time |
| `src/app.rs` | sessions, places, mouse and keys |
| `src/view.rs`, `src/light.rs` | drawing and light |
| `src/tools.rs` | the bar at the bottom right: its buttons, their order, and dragging them |
| `src/links.rs` | finds links in a terminal, also those broken over several lines, and opens them |
| `src/walls.rs` | the pictures behind the sessions |
| `src/models.rs` | what models and efforts an agent has, which one it uses, and how to change it |
| `src/last.rs` | what was picked last with an agent, and how a new session starts with it |
| `src/runs.rs` | finds the commands that agents have running |
| `src/settings.rs`, `src/theme.rs` | the settings window, colours |
| `src/limits.rs` | asks for the limits and reads the answers |
| `src/context.rs` | how full the context of a session is |
| `src/notify.rs` | notifications of the desktop |
| `src/os.rs` | what the systems do differently: folders, programs, shells |
| `src/update.rs` | finds and gets a new version, and changes into it |
| `src/changes.rs` | what is new after an update, read from `CHANGELOG.md` and [`changes`](../changes/README.md), and in the other languages from `assets/changes.toml` |
| `src/check.rs` | the visual check: its page, and what it hands to an agent |
| `src/measure.rs` | compares two pictures, finds what stands out in how a video moves |
| `src/film.rs` | reads videos picture by picture, with ffmpeg |
| `src/web.rs` | the browser behind the dopamine break: starts it, gets its pictures, passes on mouse and keys |
| `src/voice.rs` | the microphone and the providers |
| `src/tiny.rs`, `vendor/tinyasr` | TinyASR, the model on this computer: its languages, how they are loaded, and the thread that writes along |
| `src/sherpa.rs` | the models that were on a computer before TinyASR, for whoever keeps one |
| `src/speech.rs` | what is being said, in gray in the text field, and sending while somebody speaks |
| `src/boost.rs` | decides which messages are rewritten, and has it done |
| `src/sounds.rs` | the sounds, and finding errors and limits on the screen |
| `src/gfx.rs`, `src/text.rs` | the shader, glyphs and labels, also in writing that runs from right to left |
| `src/lang.rs`, `assets/lang` | every text of the window, in all its languages |

`cargo test` runs the tests. `cargo test every_word -- --ignored` lists the texts that a language still lacks, also those of the newest changes; the window shows them in English until then.

## Releases

`gh workflow run release.yml` starts [release.yml](../.github/workflows/release.yml). It publishes the version that stands in `Cargo.toml`: it tests and builds on Linux (x86_64 and aarch64), macOS (Apple silicon and Intel) and Windows, packs each with `scripts/package.sh`, and publishes them with the text from the [changelog](../CHANGELOG.md). If one of them fails, nothing comes out and there is no tag either.

## The page

`site/` holds [code.synagy.org](https://code.synagy.org) with the two install scripts. `npm install` and `node build.mjs --serve` show it on this computer.
