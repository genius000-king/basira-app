# Changes

## 1.3.0

- **Decider 12B with eyes can be fetched in the app** (7.6 GB, about 12 GB of memory). It is the only one that finds things on a screen that names nothing, as in games and drawings. Decider 4B stays for smaller computers.

## 1.2.1

- Windows: the app brings the Microsoft libraries it needs. On a computer without them, no earlier version opened.
- What is new in Basira itself stands under [1.2.0](https://github.com/genius000-king/basira-app/releases/tag/v1.2.0).

## 1.2.0

**Draws, plays, fills in whole forms in one look, and works while your AI is still thinking.** The Decider 12B model with eyes, which some entries below speak of, can be fetched since 1.3.0.

- `draw`: draws in any paint program, with paths as SVG writes them. It finds the paper by itself. The colours of a palette are clicked by name ("orange", "#ff8000"), measured in the picture and without a model.
- `fill`: pours colours into the areas of a drawing and looks first whether each is shut: no colour runs over the whole sheet, and one area takes only one colour.
- `both` in `draw` and `fill`: what is alike on the left and the right is written once.
- `"go": true` with `do`: the call is taken at once and the hands work while the AI prepares the next one. If one stops, those behind it are not begun, and the next call says so.
- Large programs are much faster to work in. Krita needs 0.4 s to name its 273 parts, a picture of the screen 0.008 s: whether the screen rests is now seen in the picture, a key asks for the focus only if it matters, and a line slows down only where it turns. The same list, cat and sum: 25.5 s before, 16.5 s now, of which Krita needs 7.8 s to start.
- A program counts as open when it is ready: its processor time stands still and so does its picture. Before, a program as large as Krita could lose the first keys. A page of the browser that changes its title at that moment is no longer taken for the new program, and a page with the same title as an open one is found at once instead of after 20 s.
- `goal`: what was handed over under the very words of the form ("City": "Riyadh") is entered without the model, and so is "Continue" as long as something is left to enter. An application of three pages takes 6 looks instead of 14, 40 s instead of 105 s on a processor without a graphics card.
- A box that the goal orders to be ticked ("tick the box that the details are correct") is ticked, whatever words the form uses for it.
- The "Tip of the Day" of office programs is shut when something is to be typed under it.
- `all_done_before` tells what each goal sent ahead did.
- A form for which values were handed over is not sent while a field in it is empty and nobody said why: `goal` stops and names it in `needs`. Before, it went out without the phone number if the model thought that the field may stay empty. Fields for some only ("optional", "Cc", "Coupon") and those that the goal leaves empty do not count.
- `goal` in the settings of a program no longer stops at a setting that the goal does not speak of.
- `type` closes the last cell of a table or a formula with Enter; it stayed open and showed no result.
- The eyes look a second time at the best three things, each with what lies around it, and stop as soon as one clearly is it. Before, a screen with more than twenty things of one kind ended the search.
- "Del" in a key step is the same as "Delete" for the permissions.
- The entries of closed lists in Qt programs (Krita, KolourPaint) no longer count as things on the screen: they lay over the paper, and the screen as text was twice as long.
- `goal` with `"live":true`, for a screen that asks again at once, such as a game: read, decide, act, and no wait in between. On a page of the browser one reading takes about 10 ms and one click about 5 ms on the test computer; the rest is the model. The permissions hold there too.
- [bench/race.html](bench/race.html): a race without a single animation, 53 rounds and four levels, that measures nothing but reading, deciding, clicking and writing. A person can play it too.
- `live` does more than press: it drags, joins things with lines, chooses several, moves sliders, double-clicks, right-clicks, holds down and puts things in order. All that belongs to one screen is decided in one look and done in one go: twenty dots take one decision and about 0.12 s of pressing, one drag about 0.03 s. `race.html?level=2` measures it.
- `race.html` holds three times as many questions, and each seed picks others: one hard question no longer comes back in every round.
- Which of many numbers a screen asks for ("greater than 50", "the multiples of 5", "from 20 to 40") is one question to the model; going by it is arithmetic and done by the program. The 4B model judged every number by itself before and got a quarter of them wrong.
- A whole form is filled in one look and sent, and several sliders are set together. What stands on two sides, or is of two shapes such as files and folders, is asked about from one side only, which is a quarter of the reading.
- A screen that asks in the same manner as one before it ("Press Video", "Press Mail") is not asked again what kind of thing it wants.
- `live` no longer presses the same thing on and off until the time is over: what stays marked while the screen asks the same as before means that several are wanted.
- "Choose all the colours" is not taken for "press everything" when the single answers clearly say otherwise.
- An order that lies in the meaning (days, sizes) is put together from what comes first, what follows what, and every two compared. The things are no longer listed before the questions: the 4B model took the order of that list for the answer. 20 of 24 orders are right with it, 7 before.
- A value that was handed over word for word in `with` is written at a lower bar than one that was read out of the goal.
- Sliders are really moved: the handle is pulled to the value and the value is read back. Before, the number was typed at them and nothing happened.
- A page of the web is read as a whole, also what lies below the edge of the screen. It is used by its name, and Basira scrolls there by itself. Before, a goal gave up when the next thing was further down, whatever the model.
- The model can have eyes, and they are in its own file: one model is one file ([model/join.py](model/join.py)). A click on something that has no name in the system, as in a game or a drawing, then goes by its look: all that stands out in the window gets a number, which takes about 10 ms, and the model says which number is meant. What sends, buys or deletes is never clicked that way. Only with a model that has eyes, and only on a graphics card.
- Live play: many things onto a few are first dragged from the many; where nothing moved, it tries the other way round. Before, the 12B model hung there in 5 of 6 rounds.
- Eyes: on many graphics cards the first table of the eyes left the range of half exactness, and no answer about a picture was a number. `model/join.py` now keeps this table in full; if a card still gives no numbers, the processor opens the eyes, and such an answer never counts.
- The 12B model with its eyes needs 10.4 GB on a graphics card and no longer 17: room was kept for 2048 answers at once, of which 16 are ever read, and for a screen twice as long as any.
- What was done twice in vain is no longer done a third time: `live` then takes the screen for another kind of thing. Before, the 4B model pressed single buttons till the time was over where things were to be joined by lines.
- A question ("What is 7 + 5?") is no longer taken for "press all of it in order".
- A table on the screen reaches the model row by row. Before, what stood in it twice was told once.
- "The button below Mail": where things stand is reckoned and not guessed.
- What moves is pressed where it is. Chrome tells the place of a thing only twice a second; Basira now waits for the news and presses at that moment. 4 of 4 instead of 2 of 12.
- By eye: when a glance at the window is not enough, what is of the same kind is shown larger and side by side, with one question for each; if that does not settle it, the best three are looked at one by one. All looks count together, and at least 0.9 is asked of the glance. On 144 pictures of clocks, bars, dice, faces and sums that no rule was chosen on, the 12B model finds 128, takes 5 wrong ones and passes on 11; of 192 things that were not there it takes one. Live on the same kind of page: 48 of 54, 34 before, with one wrong click. Clocks stay its weak side: 6 of 16.
- By eye: which is the tallest, the second smallest, the largest green one is measured in the picture and told to the model, for plain shapes. It no longer has to judge that: 64 of 64 right on bars and discs, 18 of 32 before.
- By eye: up to 220 things in a window get a number, 160 before; what lay at the bottom of a full page was left out.
- By eye: it stops looking as soon as the answer is plain, or as soon as nothing comes near. On the answers of 192 pictures that gives the same clicks with 10 % fewer looks, and 44 % fewer where the thing is not there.
- By eye: a page that names nothing is known as such at once, also in a browser, whose own buttons have names. The eyes get to see it after 0.15 s, 1.4 s before.
- By eye: what the system knows by name gets no number. Around a page that is only drawn, the buttons of the browser were two thirds of what the model had to choose from.
- By eye: a card with many things on it can be picked as a whole, also one with soft corners.
- `race.html?level=4`: riddles, sums, tables, if and else, little programs, moving things; `blind.html?level=2`: clocks, bars, dice, sums, the odd one out. Every question is made anew from its seed.
- `type` without a field no longer types when the keyboard is on a button. The space in a text pressed it: a program that asked "Restore the lost work?" got an answer nobody had given. It now stops and says where the keyboard is.
- `type` without a field also tells when something else stands there than what was typed.
- macOS: quick drags one after the other all arrive.
- macOS: a small bubble over a window is no longer taken for the window itself.
- macOS: a menu of the menu bar can be clicked again; before, Basira held it for something out of view.
- [bench/race.py](bench/race.py): anyone can measure how fast and how right Basira is on their own computer, with one command.
- [bench/blind.html](bench/blind.html): a page that is only drawn, to measure this.
- A model can stand on the network in pieces; the app fetches them as one file and goes on where it stopped.

- Linux: a Chrome that was already open when Basira started showed nothing at all. It wants to be asked once before it tells its parts; now it is.
- Linux: programs made with GTK 4, which is most of what comes with GNOME, can be clicked by name. They say that everything stands at 0,0; Basira now asks them for the place in the window.
- A `wait` of up to 2 seconds ends as soon as the screen has come to rest. AIs add one after nearly every click: in one long task a third of the time went into it.
- A menu and a button of one name are told apart by the mark the screen shows: `≡ Player`.
- *Fast Forward* in a player no longer counts as sending something.
- `"number":2` picks the second of several things with the same name.
- Linux: lists on Arabic pages in Chrome take their entry. Chrome tells the entries of an open list a whole width too far to the left there, so the click went beside it.
- A goal no longer takes out of the basket what it has just put in.
- The model has more time to be tried on a slow graphics card.

## 1.1.0

**The work is divided anew: your AI understands and decides, the small model settles narrow questions, the hands do the rest.**

- A name that does not stand on the screen just so ("Arabic" where the list says "العربية") goes to the small model as one narrow question. It acts only when it is at least 90 % sure, never on sending, buying or deleting, and says what it took (`took`). Otherwise your AI gets the list of what is there (`maybe`).
- A goal can be a step among others: `{"do":"goal","goal":"…","with":{…}}`. The AI opens the window by an exact step, the small model carries out the piece in it, and the whole plan goes in one call.
- A goal is no longer called `done`, and nothing is saved or sent, while a value from `with` has not been entered. Before, it could save half of the settings and report success.
- What the goal says outright, such as "standard delivery" or "sound off", is chosen without asking the model, which got some of these wrong. If the goal says nothing about a question, the model now says so instead of guessing: 1 wrong of 24 instead of 3 ([the questions](app/tests/chosen.jsonl)).
- A goal that has closed its own window stops there and says `done`. Before, it went on in whatever window lay behind.
- A program that the goal names as the place ("In the Keyboard settings") is opened at once; an open web page called "Settings" is no longer taken for it.
- A field that counts takes its number.
- A list that did not take its entry is no longer reported as done.
- `goal` comes back sooner when it is not sure, says how slow it is on a computer without a graphics card, and is not offered when there is no model.
- `[Save]`, `unnamed field`, `*`, `×`, `=`: things can be named the way the screen is told. `~/Documents` and "keyboard settings" are understood.
- A line of a form that cannot be filled no longer keeps the others from it.
- What is not there is reported after 1.2 s instead of 3 when it is the first step.
- The answer comes as soon as the screen has come to rest. Before, the AI had to guess and added two seconds after nearly every step.
- `thinking` in the answer: how much of the time was the small model.

## 1.0.1

- Linux: long lists and rows of GTK programs are seen (file managers, settings, file dialogs). Before, they were left out.
- A row that is far down in a list is brought into view by itself, and never clicked while it is half hidden.
- Spreadsheets: cells have their names. `{"do":"type","target":"B12","text":"=SUM(B2:B9)","enter":true}` works, and empty cells are left out.
- Linux: letters that the keyboard does not have (Arabic on an English one) always arrive right. Before, some were wrong or missing when the keyboard had few keys to spare, and after a forced end the app could fail to start.
- LibreOffice is found by `open`; programs start in the person's own folder.
- `type` takes a place: `"at":[x,y]`.
- `goal`: finds the program that is named, opens folders, chooses from lists, and starts from what is already chosen.
- `goal` leaves alone what is set already, unless the goal speaks of it. Before, it could switch off options that nobody had mentioned.
- `goal` says when it is not sure what comes next, in place of guessing. When it looks finished but the screen does not show it, it does not say `done`.

## 1.0.0

The first version as an app, for Linux, Windows and macOS.

- Hands written anew in Rust, with the same steps on all three systems.
- Permissions, history, stop key, and a question to the person before sending.
- One switch to connect Claude, Claude Code, Codex, Cursor, Gemini CLI, VS Code and Windsurf.
- A place for one model, which follows a goal by itself; fetched, exchanged and deleted in the app.
- The model runs on the graphics card, of any make, or on the processor if there is none.
- The eye at the top of the screen while it works, and rings and arrows that point things out.

It replaces the earlier Python program, which ran on Linux only.
