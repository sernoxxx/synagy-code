# How it is built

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
