# Updates

A button next to the plus appears when there is a new version, on GitHub or because you ran `./install.sh` again. Click it: the finished program is loaded from GitHub, compared with its checksum and started once as a test, and the button fills up meanwhile. Where it does not run, and Rust is installed, it is built instead, which takes about a minute. Then the window changes into the new version as soon as you do not type for a second. Sessions, unsent texts and the place of the window stay as they are. If something goes wrong, the version you have keeps running.

It looks for a new version every half an hour by reading the version number of the [latest release](https://github.com/sernoxxx/synagy-code/releases/latest). If something changed, a small version comes out in the evening. Big ones come when they are done.

`scode update` does the same without a window, for example over SSH or in a script. It says which version it has installed, or that you have the newest one, and ends with 1 if something went wrong. A window that is open shows the button afterwards.

If you build Synagy Code yourself, for several computers for example, `scode update from <owner/repository>` gets it from the release called `internal-build` there: the package as `scripts/package.sh` makes it, its checksum, and a file with the version, like `synagy-code-linux-x86_64.tar.gz.version`. It uses `gh`, so the repository may be private, and looks every five minutes. `scode update stable` goes back to the published versions.

Which version you have stands at the bottom left of the settings, and `scode --version` prints it.

On macOS and Windows the window closes and the new version opens in the same place.

The agents run in a server of their own, `scode server`, which Synagy Code starts apart from itself and from the terminal it was started in. Closing either of them stops no agent. `scode --stop` does, and so does ending `scode server` in a task manager. The server stays on the version it was started with until all sessions are closed.
