# What is new

A change that people notice gets a file of its own here, named after what it is about, such as `update-command.toml`. Two pull requests then never write into the same place. [CHANGELOG.md](../CHANGELOG.md) is written when a version comes out: the lines from here go into it, and the files are gone.

```toml
[[change]]
en = "`scode update` installs the newest version without a window. Which one you have stands at the bottom left of the settings."
de = "`scode update` installiert die neueste Version ohne Fenster. Welche du hast, steht unten links in den Einstellungen."
```

- `en` is one line, in double quotes, in the words of someone who uses the program. The first sentence says what it is about.
- The other languages are the ones of `assets/lang`. One that is missing shows in English, so you need not translate it yourself. What stands in backticks is the same in each of them.
- More than one thing is new? Then the file has more than one `[[change]]`.
