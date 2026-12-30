<p align="center"><img src="docs/img/icon.png" width="112" alt=""></p>
<h1 align="center">Basira</h1>
<p align="center">An app that gives your AI hands on your computer.<br>Linux · Windows · macOS</p>
<p align="center">Founded by <b>Abdullah Aldhubaibi</b></p>
<p align="center"><b>English</b> · <a href="README.ar.md">العربية</a></p>

<p align="center"><img src="docs/img/film-en.webp" width="860" alt="Seven tasks in a row at their real speed: a sum, a keyboard setting, a table with formulas, an order in a shop, nine settings, a mailbox and a letter in Arabic. A strip below shows who is at work: Haiku, the model of Basira or the hands"></p>
<p align="center"><sub>Seven tasks in one take, not cut and not sped up: 122 s on 4 processor cores without a graphics card. Haiku thinks 60 % of the time, the hands act 37 %, the model of Basira picks 3 %.</sub></p>

You talk to Claude, Codex, Cursor or any other program that speaks MCP. It uses Basira to open programs, click, type, fill in forms and read what is on the screen. There is no chat in Basira itself.

## Install

| System | File |
|---|---|
| Windows 10, 11 | the file ending in `-setup.exe` |
| macOS 11 and later, Apple silicon | `.dmg` |
| Linux with X11 | `.deb` or `.AppImage` |

Take it from [Releases](../../releases), or from the newest green run under [Actions](../../actions/workflows/app.yml). The files are not signed yet, so Windows and macOS ask once whether you trust them. macOS also asks you to allow Basira under *Accessibility*.

Then open **Connect**, switch your AI program on, and start that program again.

<p align="center"><img src="docs/img/connect-en.png" width="860" alt="Connect: one switch for each AI program"></p>

## What you decide

<p align="center"><img src="docs/img/permissions-en.png" width="860" alt="Permissions: allow, ask me or never, for six kinds of deed"></p>

Deleting, passwords, payment and system commands are off when you install it. Sending asks you first. Moving the mouse stops everything, and so does <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>B</kbd>. [How safe is it?](SECURITY.md)

## How it works

```mermaid
flowchart LR
  A["Your AI<br>Claude, Codex, …"] -- "MCP: do · look · goal" --> R
  subgraph B["Basira"]
    R["Rules"] --> H["Hands"]
    M["Model"] --> R
  end
  H --> S["Windows, buttons, fields"]
  S -- "screen as text" --> A
```

Each part does what it is good at:

| Who | Does | Does not |
|---|---|---|
| **Your AI** | understands, plans, writes, calculates, judges | look at pictures of the screen to find a button |
| **The model in Basira** | settles one narrow question at a time: the list has no "Arabic", is "العربية" meant? | act when it is less than 90 % sure, or guess at all when it comes to sending, buying and deleting |
| **The hands** | find, click, type, wait until the screen rests, check that it worked | think |

- **`do`** carries out many steps in one call and answers with the screen as text, so the AI needs no picture and no second question.
- **`look`** gives the screen as text, with a picture if asked for.
- **`goal`** hands a whole routine piece to the model in Basira, for example a long form. As soon as it is not sure it hands back. It is made for computers with a graphics card; without one, `do` is faster.

The model is optional and is fetched in the app. It does not write: it picks between what is on the screen and says how sure it is.

| Model | File | Memory | Eyes |
|---|---|---|---|
| **Decider 12B** | 7.6 GB | about 12 GB | yes, in the same file: finds things that have no name in the system |
| Decider 4B | 2.7 GB | about 6 GB | no, reads names only |

Both come from [Mapika](https://huggingface.co/Mapika); Basira joined brain and eyes of the 12B into one file.

<p align="center"><img src="docs/img/model-en.png" width="860" alt="Model: choose one, fetch it, delete it, or take your own file"></p>

[All steps](docs/steps.md) · [For AIs that install it](AGENTS.md)

## What has been tried

<p align="center"><img src="docs/img/windows.png" width="720" alt="On Windows: Notepad with the text Basira wrote, and the eye at the top of the screen while it works"></p>

| | Result |
|---|---|
| Open an editor, type, read it back | Linux 1.1 s · Windows 3.1 s · macOS 1.9 s. Tried on each system at every change of the code |
| Delete something while it is forbidden | refused on all three |

**How much should the small model do?** The same eight tasks (calculator, new folder, three settings programs, a shop, settings on four pages, a mailbox), divided in three ways, on 4 processor cores without a graphics card:

| | Right | Time for all |
|---|---|---|
| The small model does everything alone (1.0.1) | 7 of 8 | about 18 min |
| Haiku decides everything (1.0.1) | 7 of 8 | 176 s |
| **Haiku decides, the small model settles narrow questions, the hands wait and check by themselves (1.1.0)** | **8 of 8** | **141 s** |

One run each, and the time varies from run to run. The tasks were also used to improve the program, so this shows what works and is no benchmark.

**And whole pieces for the small model?** Seven tasks in a row, planned by Haiku in three calls, with four of them left to the small model: Haiku was called on 3 times instead of 30, but without a graphics card it took 11 min instead of 2. It also showed a fault: half of the settings were saved and reported as done. That is repaired, and the settings (9 of 9) and the order in the shop came out right afterwards. On a processor this division does not pay; whether it does on a graphics card is still to be measured.

**Why 90 % sure?** Of 69 narrow questions ([the list](app/tests/meant.jsonl)) the model settles 33 at that bar, none of them wrong. At 80 % it would be 41, two of them wrong. It needs 2 to 5 s for one on the processor. It has not been timed on a graphics card yet, and JEV 35B has not been tried in the app.

## What it cannot do yet

- See programs that do not name their parts, such as games and some drawing programs, without the Decider 12B. The AI can ask for a picture there and click by place.
- Work under Wayland.
- `goal` without a graphics card is slow: 1 to 4 minutes for a task that `do` finishes in 5 to 40 seconds. It cannot calculate either.

## Build it

```bash
cd app && cargo test && npx @tauri-apps/cli@2 build
```

Founder: **Abdullah Aldhubaibi** · [Contribute](CONTRIBUTING.md) · [What changed](CHANGELOG.md) · Apache-2.0 · [Notices](NOTICE)
