# Contributing

Bug reports, ideas and pull requests are welcome.

## Report a bug

[Open an issue](https://github.com/sernoxxx/synagy-code/issues/new/choose) with your system (on Linux the distribution, and Wayland or X11), the graphics card, the version of herdr and the agent it happened with. Take keys and private paths out of pictures and logs first.

## Build and test

```sh
cargo build --release
cargo test
```

`target/release/scode` is the window. It needs a running [herdr](https://herdr.dev), and starts the server if there is none. What is in which file stands in [How it is built](docs/how-it-is-built.md).

## Send a change

- One change per pull request, and as small as it can be.
- Say what was wrong or missing, and how you checked the change. For anything you can see, add a picture.
- For a larger change, open an issue first, so nobody works for nothing.
- New dependencies need a good reason. The program should stay small.
- Texts in the window are in `src/lang.rs`, in English and German.

Your change is published under the [MIT license](LICENSE) of this project.
