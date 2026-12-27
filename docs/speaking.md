# Speaking instead of typing

Click the microphone, speak, and click it again (or press `Enter`). Your words land in the text field, so you can still change them before you send. `Esc` throws the recording away. One recording can be up to 10 minutes long.

The first click asks how to turn speech into text. To change it later, right-click the microphone or use the slider button.

| With | Needs |
| --- | --- |
| A model on this computer | One click: it loads 530 MB and needs 1.3 GB of free space while it installs, 700 MB afterwards. Free, and your voice never leaves the computer |
| OpenRouter, OpenAI, Groq, Deepgram | An API key. Copy it and click "Paste the copied key". Paid per minute, your recording is sent to the provider |

The local model is NVIDIA's [Parakeet v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3). It knows 25 European languages, English and German among them, and runs on the processor through [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx). To remove it, delete `~/.local/share/synagy-code/voice`, on Windows `%LOCALAPPDATA%\synagy-code\data\voice`.

Each service comes with a model that works. To use another one, type its ID into the field below the service, under Voice in the settings.

Keys are kept beside the [settings](settings.md), in files only you can read. `OPENROUTER_API_KEY`, `OPENAI_API_KEY`, `GROQ_API_KEY` and `DEEPGRAM_API_KEY` work as well. On Linux, recording needs `parec`, `pw-record` or `arecord`, and one of them is on almost every desktop.
