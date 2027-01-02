<!-- Write nothing in here: a change gets a file of its own in changes/, and comes in here with the next version. The window shows these lines after an update, in its own language. -->

# Changelog

## 0.5.10

- Grok works like the other agents. You pick its model, effort and Fast in the text field, its questions come with buttons, and the background of your window shows behind it instead of a grey box.
- Every agent now has the model button in the text field, including Grok, Cursor and Kilo Code. Narrow Grok windows keep their input box hidden and show model and mode reliably.
- OpenRouter always stays at the far right of the limits bar, with your subscriptions to its left. You can choose whether the bar shows the highest limit, the 5h window, or the weekly window.
- You can now see the limits of Grok, Copilot, OpenCode, Hermes, Kilo, Amp, Auggie, Cline, Command Code, Droid, Kiro and Muse too. Switch them on in the settings under Limits.

## 0.5.9

- An agent uses SSH keys and passwords from Synagy Vault without asking. For an API key it asks once, and your yes counts for the whole session. You can turn on the question for SSH keys and passwords in the settings under Vault.
- You no longer have to type the keys that you have already: Synagy Vault finds them in files such as .env, in ~/.ssh and in exports of password managers. You choose what it takes over, and agents that help you with it only hear the names.
- Synagy Code uses the keys in Synagy Vault as well: turn on OpenRouter under Limits, for example, and the key that fits stands right below it. One click is enough. Agents such as OpenCode can start with one too.
- Synagy Vault only needs your phone once while your sessions run, no longer after each update or when the screen was locked. If you closed the window in between, your password is enough.
- Synagy Vault keeps your keys encrypted on your computer, and agents can use your API and SSH keys without ever seeing them. The window asks you first. The normal level for SSH keys and passwords opens with a password, the deep one for API keys only with your phone or a security key.

## 0.5.8

- What an agent or a program asks always stands above the text field now, never on top of it. A question that is too long for its session can be scrolled, and the buttons for the answers stay in sight. In a small card `+2` says that there are more answers.
- The settings are easier to look through. What belongs together stands behind one name that opens with a click: User experience, Agents and Features.
- You can arrange the bar at the bottom right now. Drag its buttons to sort them. A right click on it opens the settings, where you hide what you do not need.

## 0.5.7

- Ultracode can be turned on and off below the effort of Claude Code. In Codex the same place has Fast and Persistent, for the models that offer them. What is on stands beside the model in the text field.
- Hermes has the efforts Minimal and Ultra too.
- The limits look ahead. Below the bars stands whether you are too fast and until when it lasts, whether it is just enough, or how much will be left over when it starts again.
- Ten more agents stand in the list for new sessions as soon as they are installed: Aider, Auggie, CodeBuddy, Command Code, Continue, Crush, Goose, Junie, Mistral Vibe and OpenHands. Nearly every agent shows its own logo now.
- Mastra Code and Oh My Pi no longer look ready while they work.

## 0.5.6

- The bar beside a session stays out of sight until the mouse comes near it, and fills the whole part that you are reading in white. When you drag it or turn the wheel over it, the text glides along.
- What you say to the model on this computer shows in gray in the text field while you speak, also when something stands there already. It is at its place right away, so you can dictate into the middle of a message as well.
- The send button works while you speak. It ends the recording, and the message goes out as soon as it is written down.
- A second click on the model on this computer no longer stops its download. Stopping has a line of its own now.
- What you say is now written down by TinyASR on your own computer. It knows all 31 languages of the window, loads 35 to 75 MB instead of 500, and you see every word while you speak. Whoever has Parakeet or another model already is asked once at the microphone, and can keep it.

## 0.5.5

- How round the corners of the window are is up to you: "Round corners" in the settings under "Appearance", down to none at all.
- Put your own pictures behind the sessions. In the settings under Appearance you add as many as you like, and each one keeps its own size, position, opacity, blur, saturation and cover behind the text.
- On desktops without title bars, such as niri, Hyprland and Sway, the large sessions can be dragged by their whole upper line again. Since 0.5.3 only the name did that, and the rest of the line moved the window.
- Links in a session stand out now, and one click opens them. Under the mouse a link lights up and says where it leads. A long address that is broken over several lines works as a whole, links to files open too, and their colour is in the settings.
- The window starts with a new look: corners half as round, darker glass with more light behind it, and calmer, quicker motion. What you have set in the settings stays, and black and white stays the standard.
- Programs can ask you something right in their session: `scode ask` shows the question as a card, and the program goes on with your answer. You can switch it off in the settings.
- Give an agent a key without writing it into the chat: `scode secret` asks for it in the window. The value goes straight into the file.
- What an agent asks is now a card of the window, the same for every agent. It shows the command, each answer with its explanation, boxes to tick, and several questions side by side.
- Answer in your own words: type them into the text field. On a permission they mean no, and what to do instead.
- The text field is now a part of its session, and the text above it fades out softly. In the settings you choose how strong that transition is, or give the text field a frame of its own again.
- A message that you have begun fits its lines to the text field again when the width of the session changes.
- A message that waits until Claude Code is done stands above the text field. One click sends it now or brings it back, without a key combination.
- While a message waits, no stray letter lands in the text field any more

## 0.5.4

- The window speaks 31 languages, also those that run from right to left. It starts in the language of the computer. General in the settings has the list.
- Speaking works in all of them. For languages that the local model does not know, such as Chinese, Japanese, Hindi, Arabic and Turkish, there is now another one to load.
- You can choose the language you speak. Then nothing has to be guessed, neither on this computer nor by a service.
- Quiet words are no longer lost, and a short pause no longer cuts a sentence in two.
- The agent's own input box is gone from the window for good, also in OpenCode and Gemini. When you type `/`, the text field stays, and the agent's commands are listed above it.
- The mode of the agent stands beside the model: Auto, Plan, Accept edits, Build. A click changes it.
- OpenCode 2: the list of models no longer says "Loading" forever, and the effort can be changed.
- Each timed limit bar now has a small mark showing how far the window has already run, so you can see at a glance whether you are ahead of or behind pace.
- After an update a small window says what is new, right away or the next time you open Synagy Code. A click on the version at the bottom left of the settings shows it again.
- When an agent begins a new conversation, for example with `/clear`, the pictures of the old one go away too. Until now they stayed beside the session.
- Local voice input with Parakeet v3 writes along while you speak. It no longer stops after 10 minutes, the text is there right after you finish, and the model frees its memory when you do not need it.
- The end of what you say is no longer cut off. A short dropout of the microphone no longer ends the recording.

## 0.5.3

- New sounds. All of them are notes of one soft kalimba in one key: two rising notes when an agent is done, three open ones when it asks, two low ones for an error, three falling ones for a limit. The old ones were knocks and thuds, most of them below what a laptop can play.
- "Message sent" makes no sound any more, unless you switch it on.
- A bar beside large sessions, cut into your questions and the answers: click a part to go there, or drag it to scroll.
- `synagy-talk`: the agents talk to each other. `who` lists them, `send` gives one a message with the address for an answer, `read` shows the end of its terminal. `scode talk` does the same.
- `scode update` installs the newest version without a window. Which one you have stands at the bottom left of the settings.
- On desktops without title bars, such as niri, Hyprland and Sway, the top of the window moves it, and a double click there or the button beside the plus maximizes it. It opens again the way it was closed.

## 0.5.2

This version also has everything from 0.5.1, which was never published.

- On Windows, agents that were installed with npm start too when the computer does not allow scripts, OpenCode for example.
- An agent that you install while Synagy Code runs is in the list the next time you open it.
- "Agent missing?" in that list shows which agents were not found, and why.
- New sessions start with the effort you picked last, also with Max and Ultracode, which Claude Code forgets by itself. Codex and Hermes start with the last model and effort.
- After a restart of the computer each session has its own model and effort again.
- Hermes is recognised again. Its newer versions start in another way.
- A new Claude Code session shows the effort it was started with, before its first answer.

## 0.5.0

- Synagy Code runs on macOS, on Apple silicon and Intel.
- It stands on its own: the sessions run in a server that is part of the program, and herdr is no longer needed. Sessions that are open in herdr stay there.
- After a restart of the computer the sessions open again. Claude Code and Codex go on with the same conversation.
- The dopamine break: YouTube Shorts, YouTube, TikTok and Instagram in a session of their own, with sound, mute and scrolling. It uses the browser that is installed, without a window and with a profile of its own.
- The visual check: a picture or a video against the one it should look like. Slider, overlay, side by side and difference, with the places that differ, frozen, doubled and flashing pictures, and one click to hand it all to the agent.
- `scode --stop` ends all sessions and the server.
- The limits speak the language of the window, also when a command of your own prints them in another one.

## 0.4.1

- The agent's own input box stays out of sight. An agent that is interrupted puts the message back there: it now comes back into the text field, and is no longer sent along with the next message.
- Quick commands: hover shows what a button sends, `Shift` and a click puts it into the text field, a right click changes it, and dragging sorts them.
- `{}` in a quick command stands for what you have written.
- Save the message you are writing as a quick command, from the plus. Four more to start from.
- A double click sends a quick command only once.

## 0.4.0

- Synagy Code runs on Windows.
- One command installs it on Linux and Windows, as a finished program and without Rust. Updates get the finished program too, so they take seconds.
- Notifications of your desktop when an agent asks something or is done while another window is in front. A click opens the session.
- Each Claude Code and Codex session shows how full its context is.
- Quick commands: your own buttons above the text field, by click or with `Ctrl` `1` to `9`.
- A page with everything in motion: [code.synagy.org](https://code.synagy.org).

## 0.3.0

- Prompt Boost: a model decides which messages need it, and a second one rewrites them, through a plan or an API key, with any model, effort and style.
- Sounds for what matters: an agent is done, asks something, or runs into an error or a limit. Each one can be switched.
- A colour picker, and own colours for each light, quiet text and all sixteen terminal colours.
- The light of the text field stays with the text until it is sent or deleted.
- The light behind the glass follows the mouse, as far and as fast as you like.
- Pull the gap beside the small sessions to change their width.
- Any model ID for each speech service.
- A calmer look as the standard.

## 0.2.0

- Updates from inside the window, while the agents keep running. The herdr server starts in a scope of its own, so it no longer ends together with the terminal or the window.
- The effort of an agent is a lever: pull it, click a level or turn the wheel.
- Every surface is liquid glass that bends and blurs what lies behind it. A settings page turns it off or changes it.

## 0.1.0

The first version.

- One session large on the stage, all others small and live beside it, one text field for all of them.
- Speech input with a model on this computer, or with a key for OpenRouter, OpenAI, Groq or Deepgram.
- Pick the model and the effort of an agent from the text field.
- The commands an agent has running, and since when.
- A settings window: colours, motion, own agents by name and command, and the limits of Claude, Codex, Gemini, OpenRouter, z.ai and Kimi.
- Text selected in a terminal is copied right away.
- Fixed: a crash when the session changed while a message was being written.
