# Updates

A button next to the plus appears when there is a new version, on GitHub or because you ran `./install.sh` again. Click it: a version from GitHub is built first, which takes about a minute, and the button fills up meanwhile. Then the window changes into the new version as soon as you do not type for a second. Sessions, unsent texts and the place of the window stay as they are. If something goes wrong, the version you have keeps running.

It looks for a new version every half an hour by reading [Cargo.toml](../Cargo.toml) here on GitHub and comparing the version number. So whoever publishes one has to raise that number.

The agents run in the herdr server, which Synagy Code starts apart from itself and from the terminal it was started in. Closing either of them stops no agent. Ending `herdr` in a task manager does.
