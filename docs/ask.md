# Programs that ask

A script, a hook or an agent can ask you something, and the question comes up as a card in the session that it runs in. Only a click or a key in the window answers it. No agent can do that by itself.

## A question

```sh
scode ask "May it use the graphics card for 30 minutes?" --about "Training the small model" --yes Allow --no "Not now"
```

| Option | |
| --- | --- |
| `--about <text>` | what it is about. Can be there more than once |
| `--yes <text>`, `--no <text>` | the words on the buttons, instead of yes and no in the language of the window |
| `--pick <text>` | an answer to choose from, one for each. The chosen one is printed |
| `--text` | you write the answer, and it is printed |

It ends with `0` for yes or an answer, with `1` for no, and with `3` if nobody can answer, because no window shows this session or you do not want programs to ask. A script can then use what it had before:

```sh
scode ask "Deploy now?"
case $? in
  0) ./deploy.sh ;;
  3) read -p "Deploy now? " a; [ "$a" = y ] && ./deploy.sh ;;
esac
```

On Windows write `syc` instead of `scode`: PowerShell only waits for the answer with that one.

If the program is stopped before you answer, the card is gone too. In the settings under General you can switch these questions off.

## A key or a password

```sh
scode secret OPENAI_API_KEY --about "For the picture search"
```

You type or paste the value into the card, and only dots show there. If you are in the middle of a message when the card comes up, your keys go on into the message until you pause for a moment. The window writes it into `.env` in the folder of the program, or into the file behind `--env`, where only you can read it. The agent only hears that it is there. The card shows the file, so look at it before you type. If git does not ignore that file yet, it is added to `.gitignore`.

A key that the file has already is not asked for again, unless `--replace` is there. `scode secret list` shows the names in the file, without the values.

There is also [the vault](vault.md): a key in it stays encrypted, and a program can use it without ever having it.

This cannot be switched off, because otherwise a key would end up in the conversation. The file itself is not encrypted: an agent that may read your files can open this one too, so forbid it that if your agent has such a rule.

## Tell your agents

For example in `CLAUDE.md` or `AGENTS.md`:

> If you need a key or a password, never ask for it in the conversation. Run `scode secret NAME --about "what it is for"` and use it from the file. If a step needs my permission, ask with `scode ask "…"`.
