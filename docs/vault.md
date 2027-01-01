# The vault

Synagy Vault keeps your keys encrypted on your computer. Agents and other programs can use them, those of APIs only after you said yes, but they never see a key of an API or for SSH. Nobody can have them shown, not even you: what is in the vault can be used, replaced and removed.

You find it in the settings under Vault. As soon as there is one, a lock stands at the bottom right of the window: open or closed, and a click leads there.

## Two levels

| | Normal | Deep |
|---|---|---|
| For | SSH keys and passwords | keys of APIs |
| Opens with | your password, or whatever opens the deep level | your phone or a security key |
| If you lose it | the phone opens it, and then you can set another password | the emergency code opens it |

The deep level has no password that you could forget. "Connect a phone or security key" opens a page in your browser. It shows a code, you scan it with your phone and confirm with your finger or face, like with any passkey. Then the page shows an **emergency code**: print it and put it away, it is shown only once. For the phone both need Bluetooth, which only shows that it is near. A security key at the USB port works too, and so does the computer itself if it has Touch ID or Windows Hello.

All of them have to know passkeys that can also encrypt ("PRF"), and so does the browser. Newer ones do, on Windows that means Windows 11 with its updates from 2026. The page says so if it does not work. On a Mac better use Chrome for it: Safari still gets this wrong with some phones and security keys.

**You need the phone once.** After that the vault stays open as long as your sessions run, also when you lock the screen, send the computer to sleep or get an update. When you close the window, the sessions go on, and so do the keys that they use already. The window that you open next only asks for the password, and that opens both levels: any program could say that it is the window, but it does not know your password. On macOS and Windows it asks for the password after an update too.

"Lock now" closes everything at once and ends what is running with a key. The vault also closes when the computer is switched off, and when you close the window and no session is left. Then you need the phone again.

## Take over the keys that you have

"Take over your keys" in the settings looks at the usual places: files such as `.env`, what your shell reads at its start, `~/.ssh`, and exports of password managers. You need not know where your keys are. You see the name of each, where it lies and which server it goes to, but no value. "Take over everything" needs one click, however many there are. Or go through the list: the tick puts a key into the vault right away, and then a cross stands there that takes it out again.

The server is found for most of them: many services are known by the name of the key or by how it begins, and an address such as `SHOP_URL` in the same file counts for `SHOP_API_KEY`.

An agent can do the first step for you, and never sees a value either:

```sh
scode vault import                                             # the usual places
scode vault import ~/work/shop --server SHOP_API_KEY=api.shop.example.com
```

A card asks you whether it may look, and then you choose in the settings. The agent only hears the names of what you took over, and of the keys whose server nobody knows. It can find out in your code where those go and propose the server, and you confirm it. For well-known keys its proposal counts for nothing.

A key can come along without a server. It goes nowhere then: when an agent uses it for the first time, with `scode vault run --server SHOP_API_KEY=api.shop.example.com SHOP_API_KEY -- ./deploy.sh`, a card asks you whether the key is for that server, and the vault remembers it. You can also name the server in the settings before.

- **From 1Password, Bitwarden, KeePass or a browser:** export your passwords as CSV, or as JSON without encryption from Bitwarden, and leave the file in Downloads. Passwords for websites stand at the end of the list. Such a file is open to every program, so delete it right after.
- **Two keys with the same name** both come along. The second one gets the name of its folder too, and `scode vault run OPENAI_API_KEY=OPENAI_API_KEY_SHOP -- python draw.py` gives it to a command under the usual name.
- **The old files stay as they are.** Afterwards you can take the values out of each one with two clicks. A line then says that the key is in the vault. Try first whether everything still works: a program that runs without you, such as a server, still needs its file.
- **Some keys you should make new.** The vault looks whether one of them stood in a conversation with an agent or in the history of your shell, and names those. It looks at Claude Code, Codex, Gemini and OpenCode.

It does not find what only a shell can work out, such as `$(pass show key)`, nor values over several lines, nor keys in `~/.ssh` that have a password of their own. It goes six folders deep and stops after 25 seconds. If something is missing, name its folder.

## Keys of APIs

```sh
scode vault                                          # what is in it, without the values
scode vault run OPENAI_API_KEY -- python draw.py     # runs a command that may use it
scode vault add OPENAI_API_KEY --about "For the picture search"
```

On Windows write `syc` instead of `scode`: PowerShell only waits for that one.

A card asks you once in each session whether it may use that key. The command finds `OPENAI_API_KEY` in its environment as usual, but it is only a **stand-in**. When the command talks to the server that the key belongs to, the vault puts the real key in its place on the way. If the server says the key back, the vault takes it out of the answer.

Each key has its server, such as `api.openai.com`, and goes nowhere else. For well-known names the vault knows it. An agent cannot change the server of a key, only you can, in the settings.

- It works with programs that speak https and look at `HTTPS_PROXY`, such as curl, git, Python with its usual packages and Node 22.21 and newer. One that does not look there only has the stand-in, and `scode vault run` says so when it fails.
- On macOS and Windows some programs only trust the certificates of the system, such as older ones that are written in Go. They cannot use a key from the vault there.
- The key has to stand in the head of the request or in its address, not in its text. That is how nearly all APIs want it.
- HTTP/2 becomes HTTP/1.1 on the way, so gRPC does not work.

## When it asks

**The normal level does not ask.** As long as the vault is open, your sessions sign in with your SSH keys and get passwords without a card, whichever agent runs in them. If you want a card there too, turn off "Use without asking" in the settings under Vault. Think of that when a password is in there that an agent must not see: it gets passwords as they are.

**API keys are in the deep level and ask once**: one card for each key in each session. After your yes the session may use that key until you lock the vault. A new session asks again.

## Synagy Code uses them too

The limits, speech, Prompt Boost and pictures can use a key from the vault, so you need not paste it once more. If a fitting one is in there, its name stands right below the service: in the settings under Limits, for example, once you turn on OpenRouter. The tick says yes to it. After that the arrow shows the other keys that fit, and lets you go back.

- **One yes counts for the whole service**, as with a key that you paste: with OpenRouter that means the limits, speech, Prompt Boost and pictures.
- **Synagy Code only gets a stand-in as well.** What a key is for is locked together with it, so no agent can write that into the file.
- **The vault has to be open.** If it is not, the line says so, and a click opens it. "Lock now" ends what the services have too.

**Agents:** OpenCode, Hermes, Aider, Crush, Goose and Pi can start with a key from the vault. Open the agent in the settings under Agents, the line stands there if a key fits. From then on it gets that key each time you start it from the window, without a card, but it asks for the vault to be opened if that is closed. After the computer was off, a card asks you once for each session that comes back. Claude Code, Codex and others that you signed in to with a plan are left alone: with a key they would cost extra.

## SSH keys

Create a new one in the vault, paste one, or take over one from `~/.ssh`. New sessions then find it by themselves, as from any ssh-agent, and one that you had before still works. `ssh` and `git` sign in with it [without a card](#when-it-asks). The key signs inside the vault and never leaves it. A file in `~/.ssh` stays where it is, so delete it once the key works from the vault. A key that has a password of its own cannot be taken over.

On Windows this is for the ssh that comes with Windows, and sessions tell git to use that one too (`GIT_SSH`), unless you set another. The one in Git Bash looks for its keys elsewhere: write `/c/Windows/System32/OpenSSH/ssh.exe` there.

## Passwords

Something like the password of a database cannot be swapped on the way, so the command gets the real one. It gets it [without a card](#when-it-asks).

## What it protects from, and what not

- The file `~/.local/share/synagy-code/vault.json`, on Windows `%LOCALAPPDATA%\synagy-code\data\vault.json`, is of no use to anybody without your password, phone or emergency code. Only the names, the servers and the public halves of SSH keys can be read in it.
- While the vault is open, the keys are in a process of its own, into which no other program can look, except as root or as an administrator. After "Lock now" nothing of them is left in there.
- It stays open while the screen is locked, so that agents can go on without you. If you leave the computer with somebody else, or for longer, click on "Lock now" first.
- An agent that you allowed to use a key can use it for whatever the server lets it do, and that can cost money. Set a limit at the provider too.
- The programs that run in a session can use the normal level, and no card shows you that, unless you turned off "Use without asking". A program says itself which session it belongs to, so one that means harm can name that session as well.
- A program that runs as you and means harm can do what you can: watch what you type, press keys in your place or swap other programs. The vault makes that harder, but no program can keep it off a computer that it controls.
- A key that was in a file or a conversation before is still there. Make a new one at the provider when you put it into the vault.

## Tell your agents

"Copy a hint for your agents" in the settings gives you this for `CLAUDE.md` or `AGENTS.md`:

> Keys and passwords are in the vault of Synagy Code. `scode vault` lists their names. Run a command that needs one with `scode vault run <NAME> -- <COMMAND>`: it finds the key in its environment, and the user is asked first. Never ask for a key in the chat. If one is missing, `scode vault add <NAME> --server <HOST>` asks the user for it, and `scode vault import` finds those that the user has in files. Keys for SSH work by themselves.
