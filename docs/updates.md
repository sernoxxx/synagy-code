# Updates

A button next to the plus appears when there is a new version, on GitHub or because you ran `./install.sh` again. Click it: the finished program is loaded from GitHub, compared with its checksum and started once as a test, and the button fills up meanwhile. Where it does not run, and Rust is installed, it is built instead, which takes about a minute. Then the window changes into the new version as soon as you do not type for a second. Sessions, unsent texts and the place of the window stay as they are. If something goes wrong, the version you have keeps running.

It looks for a new version every half an hour by reading the version number of the [latest release](https://github.com/sernoxxx/synagy-code/releases/latest). If something changed, a small version comes out in the evening. Big ones come when they are done.

`scode update` does the same without a window, for example over SSH or in a script. It says which version it has installed, or that you have the newest one, and ends with 1 if something went wrong. A window that is open shows the button afterwards.

After an update, a small window says in your language what is new since the version you had: right away if you updated with the button, and the next time you open Synagy Code after `scode update` or `./install.sh`. You can go on typing while it is open. `Esc`, or a click beside it, closes it.

![The window that says what is new](whats-new.webp)

Which version you have stands at the bottom left of the settings, and `scode --version` prints it. A click on it there shows again what is new.

On macOS and Windows the window closes and the new version opens in the same place.

The agents run in a server of their own, `scode server`, which Synagy Code starts apart from itself and from the terminal it was started in. Closing either of them stops no agent. `scode --stop` does, and so does ending `scode server` in a task manager. The server stays on the version it was started with until all sessions are closed.
