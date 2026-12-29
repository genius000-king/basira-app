# Contributing

```
app/src/         the app: windows, rules, MCP, connecting programs, the model
app/hands/       seeing and acting; desk/ has one file each for Linux, Windows and macOS
app/ui/          what the person sees: plain HTML, CSS and JavaScript
model/           the one network and its training
```

```bash
cd app && cargo test                       # the app and the hands
cd app && cargo run -p hands --example hands -- look       # what is on your screen, in text
cd app && npx @tauri-apps/cli@2 dev        # the app
pytest model                               # the network, with a tiny body; needs torch
```

The workflow *app* builds the installers on all three systems, starts the finished program and has it write into an editor.

- No language model inside Basira. It picks and acts; it does not write.
- A fix brings a test that fails without it.
- Report results as they are, first tries included.
- No private data, no tokens, and no output of closed models in training data.

The best help is a failure: the steps, what `look` printed, and what happened.
