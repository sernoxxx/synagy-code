# Updates

A button next to the plus appears when there is a new version, on GitHub or because you ran `./install.sh` again. Click it: the finished program is loaded from GitHub, compared with its checksum and started once as a test, and the button fills up meanwhile. Where it does not run, and Rust is installed, it is built instead, which takes about a minute. Then the window changes into the new version as soon as you do not type for a second. Sessions, unsent texts and the place of the window stay as they are. If something goes wrong, the version you have keeps running.

It looks for a new version every half an hour by reading the version number of the [latest release](https://github.com/sernoxxx/synagy-code/releases/latest).

On Windows the window closes and the new version opens in the same place.

The agents run in the herdr server, which Synagy Code starts apart from itself and from the terminal it was started in. Closing either of them stops no agent. Ending `herdr` in a task manager does.
