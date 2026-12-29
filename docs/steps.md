# Steps

What an AI sends to `do`: a list, carried out in order, up to the first step that fails. The answer says what was done, why one failed, and what is on the screen now.

```json
[{"do":"open","app":"notepad"}, {"do":"type","text":"hello"}, {"do":"key","keys":"ctrl+s"}]
```

| Step | Example |
|---|---|
| Open | `{"do":"open","app":"calculator"}`, `{"do":"open","file":"report.pdf"}`, `{"do":"open","file":"https://…"}` |
| Click | `{"do":"click","target":"Save"}`; also `double_click`, `triple_click`, `right_click`, `middle_click`, `hover` |
| Type | `{"do":"type","text":"Sara","target":"Name","clear":true,"enter":true}`; only `text` is needed |
| Fill in a form | `{"do":"answer","answers":{"Name":"Sara","City":"Riyadh","I agree":true,"Size":"Large","Volume":70}}` |
| Keys | `{"do":"key","keys":"ctrl+a"}`, `{"do":"key","keys":"Tab Tab Enter"}`; `cmd+…` on macOS |
| Scroll | `{"do":"scroll","until":"Terms"}`, `{"do":"scroll","direction":"down","amount":5}` |
| Drag | `{"do":"drag","target":"a.txt","to":"Documents"}` |
| Draw | `{"do":"draw","paths":["M20 80 L50 20 L80 80 Z"]}` in a paint program |
| Fill | `{"do":"fill","with":{"orange":[[50,60]]}}` after `draw`, with the fill tool of the program |
| Window | `{"do":"window","title":"part of its title"}` |
| Wait | `{"do":"wait","for":"Done"}`, `{"do":"wait","seconds":5}`; up to 2 seconds end as soon as the screen rests |
| Read | `{"do":"read"}`, `{"do":"read","target":"Total"}` |
| Point something out | `{"do":"show","target":"Chart","text":"Press this one","number":1}`; draws on the screen and touches nothing |

**Naming things.** As they are written on the screen, in any language: `Save`, `the Save button`, `2nd Open link`. A place works too: `"at":[x,y]`. A cell of a spreadsheet is called by its place: `B12`.

**Further down in a page.** What is scrolled out of view in a page of the web is listed too (`further down in the page`). Use it by its name; there is no need to scroll.

**Drawing.** `draw` takes paths as SVG writes them and draws them with the tool that is chosen in the paint program. The paper is always 100 wide and 100 high, whatever its real size; Basira finds it by itself: the largest empty place in the window. A path of one point, such as `"M50 60"`, is a click there. A colour of the palette is chosen by its name or its number, without a model: `{"do":"click","target":"orange"}`, `"#ff8000"`. `fill` pours colours into the areas around the given points. It looks first: an area that is open to the edge of the paper is left out and told in `left_out`, so no colour runs over the drawing, and a point that lies on a line goes to the shut area beside it, unless another colour is meant for that. What is alike on the left and the right is written once: `"both":["M50 20 C30 20 20 40 20 60"]` is drawn as it is and mirrored at x = 50, and `"both":true` does the same for the points of `fill`.

**Sending ahead.** With `"go": true` beside `steps` the call of `do` comes back at once, and the hands work while the AI thinks about the next one. The calls run in the order in which they came. The last one goes without `go`: it waits for all, lists them in `all_done_before` and shows the screen. If one stops, those behind it are not begun, and the next call says why in `stopped_before`.

**When the name does not fit.** If nothing on the screen has just this name, the model in Basira may find what is meant, such as `العربية` for "Arabic". It acts only when it is at least 90 % sure, and never on sending, buying or deleting. The answer then says `"took": ["Arabic -> العربية"]`: check it. Otherwise `maybe` lists what there is, and the decision is yours.

**Waiting.** The answer comes as soon as the screen has come to rest, and between steps Basira waits for what the next one names. A `wait` at the end only costs time.

**In any step.** `"in":"part of a window title"` says where. `"within":10` says how many seconds to wait for the target.

## A whole task

`goal` takes what is wanted and everything that has to be written, each under the label it has in the form:

```json
{"goal":"Apply for the job as gardener, part time.", "with":{"Full name":"Omar Hassan","E-mail":"omar@example.com"}}
```

It is for long routine pieces in which everything is decided already, on a computer with a graphics card. It cannot calculate, write or judge, and without a graphics card `do` is faster.

It can also be a step among others, so that a whole plan goes in one call. Open the window by a step of its own: that is quicker and surer than letting the model choose.

```json
[{"do":"open","app":"Keyboard"}, {"do":"goal","goal":"Switch off the key repeat and close the window"},
 {"do":"open","app":"calculator"}, {"do":"type","text":"6*7="}]
```

It comes back once: `done`, what it `did`, and the screen; or `needs`, a list of what only you can know. Call it again with the answers in `with`. When it stops halfway, `why` says what it is unsure of; `perhaps_open` lists the parts of the goal that the screen does not show as done. Go on from there with `do`.

With `"live":true` it stays on a screen that asks again at once, such as a game, a quiz or a test: read, decide, act, and nothing in between.

```json
{"goal":"Start, then do each time what the screen asks", "live":true, "seconds":60}
```

It presses, writes, drags, joins with lines, chooses several, sets sliders, fills in a form, double-clicks, right-clicks, holds down, and puts numbers and words in order. What belongs to one screen is decided in one look and done in one go. It ends when nothing is left to press or to write in, or when the `seconds` are over. It is quick rather than thoughtful: an order that only the meaning gives (the days of the week, the steps of a recipe) and games that need planning are better given to you, step by step.
