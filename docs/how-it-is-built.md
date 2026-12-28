# How it is built

| File | What is in it |
| --- | --- |
| `src/server.rs` | the server in the background: runs the terminals, keeps them, tells the window what happens |
| `src/host.rs` | the window's side of it: the socket and the terminal streams |
| `src/talk.rs` | `synagy-talk`: agents list, write to and read each other |
| `src/near.rs`, `src/syc.rs`, `src/synagy-talk.rs` | the short commands, which start the `scode` next to them |
| `src/agents.rs`, `assets/agents` | which agent runs, and whether it works, asks or is done, read from its screen |
| `src/procs.rs` | the list of processes |
| `src/term.rs` | reads the frames, finds new words, questions and input boxes |
| `src/parts.rs` | finds the questions and answers in what a terminal keeps, and lays out the bar that shows them |
| `src/wrap.rs` | breaks what a terminal keeps at its words again when it gets another width, and drops what an agent then writes a second time |
| `src/app.rs` | sessions, places, mouse and keys |
| `src/view.rs`, `src/light.rs` | drawing and light |
| `src/models.rs` | what models and efforts an agent has, which one it uses, and how to change it |
| `src/last.rs` | what was picked last with an agent, and how a new session starts with it |
| `src/runs.rs` | finds the commands that agents have running |
| `src/settings.rs`, `src/theme.rs` | the settings window, colours |
| `src/limits.rs` | asks for the limits and reads the answers |
| `src/context.rs` | how full the context of a session is |
| `src/notify.rs` | notifications of the desktop |
| `src/os.rs` | what the systems do differently: folders, programs, shells |
| `src/update.rs` | finds and gets a new version, and changes into it |
| `src/check.rs` | the visual check: its page, and what it hands to an agent |
| `src/measure.rs` | compares two pictures, finds what stands out in how a video moves |
| `src/film.rs` | reads videos picture by picture, with ffmpeg |
| `src/web.rs` | the browser behind the dopamine break: starts it, gets its pictures, passes on mouse and keys |
| `src/voice.rs` | the microphone, the local speech model and the providers |
| `src/boost.rs` | decides which messages are rewritten, and has it done |
| `src/sounds.rs` | the sounds, and finding errors and limits on the screen |
| `src/gfx.rs`, `src/text.rs` | the shader, glyphs and labels |

`cargo test` runs the tests.

## Releases

Every evening, [release.yml](../.github/workflows/release.yml) looks whether the program in `main` has changed since the last version, and if so publishes a small one: 0.5.2 becomes 0.5.3. `gh workflow run release.yml` does that right away, and with `-f kind=big` 0.5.2 becomes 0.6.0. It tests and builds on Linux (x86_64 and aarch64), macOS (Apple silicon and Intel) and Windows, packs each with `scripts/package.sh`, and publishes them with the text from the [changelog](../CHANGELOG.md). If one of them fails, nothing comes out, and the next evening tries again. The version is not in `Cargo.toml` but comes from the last tag, see `scripts/release.py`. A tag like `v0.4.0` that is pushed by hand works too.

What shall not go out yet is merged into the branch `internal`. After each change to `main` or `internal`, [internal.yml](../.github/workflows/internal.yml) puts the two together, builds them for Linux and Windows and replaces the files of the pre-release [Internal](https://github.com/sernoxxx/synagy-code/releases/tag/internal). The computers of the team get their updates from there, see [Updates](updates.md). When a change goes where stands in [AGENTS.md](../AGENTS.md).

## The page

`site/` holds [code.synagy.org](https://code.synagy.org) with the two install scripts. `npm install` and `node build.mjs --serve` show it on this computer.
