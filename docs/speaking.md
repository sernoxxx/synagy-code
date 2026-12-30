# Speaking instead of typing

Click the microphone, speak, and click it again (or press `Enter`). Your words land in the text field at the caret, so you can still change them before you send. `Esc` throws the recording away.

To send right away, click the send button while you speak, or press `Enter` twice. The recording ends, and the message goes out as soon as it is written down. If nothing was understood, it stays where it is.

TinyASR, the model on your computer, writes along while you speak: every word shows in gray at the place where it is going to stand. It reads the sentence again as it goes on, so a word can still change until you are done. It has no time limit. API providers write everything down at the end, and stop at 10 minutes.

The first click asks how to turn speech into text. To change it later, right-click the microphone or use the slider button.

| With | Needs |
| --- | --- |
| TinyASR, on this computer | One click: it loads 35 to 40 MB for one language, or about 70 MB if it shall find out by itself whether you speak yours or English. Free, your voice never leaves the computer, and it leaves the memory by itself after five minutes |
| OpenRouter, OpenAI, Groq, Deepgram | An API key. Copy it and click "Paste the copied key". Paid per minute, your recording is sent to the provider |

[TinyASR](https://github.com/dkaraush/tinyasr) is made by Telegram and stands under the Apache License 2.0. It knows all languages of the window, runs on the processor, and needs about 120 MB of memory per language while you speak. The languages come from [Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR). To remove them, delete `~/.local/share/synagy-code/voice/tiny`, on Windows `%LOCALAPPDATA%\synagy-code\data\voice\tiny`.

## If you had another model before

Before TinyASR there was a larger model for each language: Parakeet v3, Nemotron 3.5, Omnilingual or Whisper Turbo. If you have one of them, the microphone asks once whether you want to switch. If not, everything stays as it was. Later you can switch back and forth under Voice in the settings, as long as the older model is still there. It is not loaded any more for anybody else.

It takes up to 1.1 GB in `~/.local/share/synagy-code/voice`, on Windows in `%LOCALAPPDATA%\synagy-code\data\voice`. Once you no longer need it, delete its folder there, such as `parakeet-v3`.

## Your language

Without a choice, the language is recognised by itself after about a second. TinyASR then has the language of the window, those your computer is set to, and English. If you speak another one, it is loaded once while you go on speaking, and what you said until then is read again in the right language.

If you always speak the same language, choose it under Voice in the settings. Then nothing has to be recognised, and only that one is loaded. A choice is told to the services as well.

If you turn away from the microphone or get quieter, the recording is levelled before it is read, so quiet words are not taken for silence.

## How well it hears

Wrong, missing and additional words when sentences are read aloud, [measured by the makers](https://github.com/dkaraush/tinyasr) with the [FLEURS](https://huggingface.co/datasets/google/fleurs) recordings. For Chinese, Japanese and Thai it counts characters. The older, much larger Parakeet v3 is a little more exact in some languages, among them English and German.

| Under 7 % | Under 10 % | Under 13 % | Up to 21 % |
| --- | --- | --- | --- |
| Italian, Arabic, Russian, Persian, Korean, Spanish, Indonesian, Portuguese, Ukrainian, Vietnamese, Polish | Czech, Turkish, German, Japanese, English, Thai, French, Finnish, Norwegian, Chinese | Hindi, Greek, Romanian, Dutch | Hungarian, Bengali, Swedish, Danish, Hebrew |

It also listens for words that are said to agents all day, such as Claude, Codex, commit or pull request.

## Models and keys

Each service comes with a model that works. To use another one, type its ID into the field below the service, under Voice in the settings.

Keys are kept beside the [settings](settings.md), in files only you can read. `OPENROUTER_API_KEY`, `OPENAI_API_KEY`, `GROQ_API_KEY` and `DEEPGRAM_API_KEY` work as well. On Linux, recording needs `parec`, `pw-record` or `arecord`, and one of them is on almost every desktop.
