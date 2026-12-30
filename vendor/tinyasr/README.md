# TinyASR

The recogniser of [TinyASR](https://github.com/dkaraush/tinyasr) by Telegram, under the [Apache License 2.0](LICENSE). This is `src` of commit `c2e03f26442ab2e4b9e14c3919a85eede2f86d84` from 29 December 2026.

It is not taken from crates.io, because version 0.1.0 there is older than the change of its licence and cannot be given a list of words. As a git dependency it would bring two gigabytes of models along.

Changed here:

- `src/session.rs`: `REFRESH` is 0.16 s and not 0.32 s, so that words show sooner. It still waits twice as long after each look as the look took.
- `src/session.rs`: `finish` does not read the end once more if nobody spoke since the last sentence. The Japanese model writes 「はい。」 on silence.
- `Cargo.toml`: only what is needed to build it as a part of this program.

The models are not in here. The program loads them from [Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR) when somebody wants them, see `src/tiny.rs`.
