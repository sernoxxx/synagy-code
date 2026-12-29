# Speaking instead of typing

Click the microphone, speak, and click it again (or press `Enter`). Your words land in the text field, so you can still change them before you send. `Esc` throws the recording away. Parakeet v3 transcribes continuously while you speak with no time limit; other local models and API providers stop at 10 minutes.

The first click asks how to turn speech into text. To change it later, right-click the microphone or use the slider button.

| With | Needs |
| --- | --- |
| A model on this computer | One click: it loads 330 to 605 MB, depending on your language, and needs up to 1.7 GB of free space while it installs, 0.4 to 1.1 GB afterwards. Free, your voice never leaves the computer, and Parakeet unloads from memory automatically when idle |
| OpenRouter, OpenAI, Groq, Deepgram | An API key. Copy it and click "Paste the copied key". Paid per minute, your recording is sent to the provider |

There are four local models, and the window offers the one that fits your language:

| Languages | Model | |
| --- | --- | --- |
| English, German, Spanish, French, Italian, Portuguese, Dutch, Czech, Danish, Finnish, Romanian, Hungarian, Ukrainian, Russian, and seven more that the window does not speak | NVIDIA's [Parakeet v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) | Fast. Finds out the language by itself, also when you change it |
| Hindi, Arabic | NVIDIA's [Nemotron 3.5 ASR](https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b) | Fast |
| Bengali | Meta's [Omnilingual ASR](https://github.com/facebookresearch/omnilingual-asr) | Fast, writes no punctuation |
| All others: Chinese, Japanese, Korean, Turkish, Vietnamese, Indonesian, Thai, Persian, Hebrew, Norwegian, Polish, Swedish, Greek | OpenAI's [Whisper Turbo](https://huggingface.co/openai/whisper-large-v3-turbo) | Slower, and surer when you choose your language |

All of them run on the processor through [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx). To remove them, delete `~/.local/share/synagy-code/voice`, on Windows `%LOCALAPPDATA%\synagy-code\data\voice`.

## Your language

Without a choice, the language is recognised by itself. If that goes wrong, choose yours under Voice in the settings. It is then told to the model or the service. Without a choice, the language of the window decides which local model is offered.

If you turn away from the microphone or get quieter, the recording is levelled before it is read, so quiet words are not taken for silence.

## How well it hears

Wrong, missing and additional words of eight sentences per language, read aloud by eight people ([FLEURS](https://huggingface.co/datasets/google/fleurs)). That is only a rough measure, and names and numbers in another spelling count as mistakes too. For Chinese, Japanese and Thai it counts characters.

| Under 7 % | Under 12 % | Up to 25 % |
| --- | --- | --- |
| German, Spanish, Italian, English, Russian, Portuguese, Ukrainian, Polish, Vietnamese, Japanese | Indonesian, Chinese, Dutch, Hindi, Czech, French, Turkish | Greek, Romanian, Swedish, Arabic, Thai, Hungarian, Korean, Persian |

In Bengali every third word has a mistake, often only in its spelling: a service hears it better. Danish, Finnish, Norwegian and Hebrew were not measured.

## Models and keys

Each service comes with a model that works. To use another one, type its ID into the field below the service, under Voice in the settings.

Keys are kept beside the [settings](settings.md), in files only you can read. `OPENROUTER_API_KEY`, `OPENAI_API_KEY`, `GROQ_API_KEY` and `DEEPGRAM_API_KEY` work as well. On Linux, recording needs `parec`, `pw-record` or `arecord`, and one of them is on almost every desktop.
