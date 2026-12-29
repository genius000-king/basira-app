"""One network for using a computer: it sees, understands and decides in a single pass, and nothing is turned into sentences on the way.

What goes in is what the machine has. The goal in its own words, then the elements of the screen from top to bottom: each one is its name followed by one handle, a vector made of what the eye sees at
that place, of its kind (button, field, box to tick, entry of a list ...), its state and its position. There are no questions, no numbers, no brackets and no list of options to be read again for every question.

What comes out is what the hands need, for all elements at the same moment: leave it, switch it on, switch it off, write into it (and which words of the goal), and which one is to be pressed next, or that the
goal is reached, or that help is needed. It has no output for words: it cannot write a sentence, only decide.

    body    an open System 1 model with its reading of the world, its own output taken off
    meet    the body reads from front to back; two small layers let every element know what stands below it as well
    heads   act, next, words"""
from __future__ import annotations

from dataclasses import dataclass

import torch
import torch.nn.functional as F
from torch import nn

ROLES = ("text", "button", "link", "field", "checkbox", "radio", "option", "tab", "menu", "image", "document", "window", "other")
STATES = ("on", "disabled", "cursor", "filled", "secret", "below")                         # below: further down on the page, not on the screen now
ACTS = ("leave", "on", "off", "write")
MOVES = ("reached", "help", "save", "wait")                                                # what can come next besides pressing an element


@dataclass
class Shape:
    body: int                                                                              # width of the body's vectors
    eye: int = 256                                                                         # width of what the eye tells about a place; 0: no eye
    meet: int = 768
    heads: int = 12
    layers: int = 2


class TwoWay(nn.Module):
    """A Gemma body that reads the whole screen at once, in both directions, as the decision models built on it were trained to. A reader that goes from front to back has not seen the button when it meets the field."""
    def __init__(self, text): super().__init__(); self.text = text; self.config = text.config
    def forward(self, inputs_embeds, attention_mask, use_cache=False, ids=None):
        m = attention_mask[:, None, None].bool().expand(-1, 1, attention_mask.shape[1], -1); m = m | torch.eye(m.shape[-1], dtype=torch.bool, device=m.device)     # what is empty sees at least itself, or it becomes NaN
        each = self.text.get_per_layer_inputs(ids, None) if self.text.config.hidden_size_per_layer_input else None       # the smaller ones have a second table of words, read in every layer; a handle has no word in it
        return self.text(inputs_embeds=inputs_embeds, per_layer_inputs=each, attention_mask=dict.fromkeys(set(self.text.config.layer_types), m), use_cache=False)


def mlp(i, h, o): return nn.Sequential(nn.LayerNorm(i), nn.Linear(i, h), nn.GELU(), nn.Linear(h, o))


class One(nn.Module):
    """body: any model that takes inputs_embeds and gives last_hidden_state. words: its table of word vectors."""
    def __init__(self, body: nn.Module, words: nn.Module, shape: Shape):
        super().__init__(); self.body, self.words, self.shape = body, words, shape; b, m = shape.body, shape.meet
        self.role, self.state, self.place = nn.Embedding(len(ROLES), b), nn.Linear(len(STATES), b), mlp(8, m, b); self.seen = mlp(shape.eye, m, b) if shape.eye else None
        self.moves = nn.Parameter(torch.zeros(len(MOVES), b)); self.loud = nn.Parameter(torch.tensor(-3.))       # the handles begin as quiet as a word is: the body has never met them
        self.into = nn.Linear(b, m); self.kind = nn.Embedding(3, m)                         # goal, element, move
        self.meet = nn.TransformerEncoder(nn.TransformerEncoderLayer(m, shape.heads, m * 3, 0., "gelu", batch_first=True, norm_first=True), shape.layers, nn.LayerNorm(m), enable_nested_tensor=False)
        self.act, self.next = nn.Linear(m, len(ACTS)), nn.Linear(m, 1); self.ask, self.told = nn.Linear(m, 2 * m), nn.Linear(m, 2 * m)
        self.register_buffer("size", words(torch.arange(min(8192, words.num_embeddings), device=words.weight.device)).detach().float().norm(dim=-1).mean())         # how loud a word is
        for x in (self.role.weight, self.moves): nn.init.normal_(x, std=.02)

    def handles(self, e):
        """e: role (B, N), state (B, N, S), box (B, N, 4) in parts of the window, see (B, N, eye) or None"""
        x = e["box"].to(self.moves.dtype); wide = torch.cat([x, (x[..., 2:] - x[..., :2]), (x[..., :2] + x[..., 2:]) / 2], -1)
        v = self.role(e["role"]) + self.state(e["state"].to(wide.dtype)) + self.place(wide)
        if self.seen is not None and e.get("see") is not None: v = v + self.seen(e["see"].to(wide.dtype))
        return v

    def forward(self, x):
        """x: ids (B, L) the goal and the names in one row; handle (B, L): which element's handle stands here, -1 none, -2 - k: move k; mask (B, L); goal (B, G): where the goal's words stand, -1 none;
        at (B, N): where each element's handle stands, -1 none; and what handles() takes -> act (B, N, 4), next (B, N + moves), words (B, N, 2, G)"""
        B, L = x["ids"].shape; w = self.words(x["ids"].clamp(min=0)); h = self.handles(x).float(); scale = self.size * (self.loud.exp() * 20).clamp(max=2)
        bank = torch.cat([F.normalize(h, dim=-1), F.normalize(self.moves.float(), dim=-1).expand(B, -1, -1)], 1) * scale; N = h.shape[1]
        k = torch.where(x["handle"] >= 0, x["handle"], N - 2 - x["handle"]); k = torch.where(x["handle"] == -1, 0, k)
        v = torch.where((x["handle"] == -1)[..., None], w.float(), bank.gather(1, k[..., None].expand(-1, -1, bank.shape[-1])))
        y = self.body(inputs_embeds=v.to(w.dtype), attention_mask=x["mask"], use_cache=False, **({"ids": x["ids"]} if isinstance(self.body, TwoWay) else {})).last_hidden_state.to(self.moves.dtype)
        here = torch.cat([x["goal"], x["at"], torch.stack([(x["handle"] == -2 - j).float().argmax(1) for j in range(len(MOVES))], 1)], 1); G = x["goal"].shape[1]
        kind = torch.cat([torch.zeros(G), torch.ones(N), torch.full((len(MOVES),), 2.)]).long().to(y.device)
        z = self.into(y.gather(1, here.clamp(min=0)[..., None].expand(-1, -1, y.shape[-1]))) + self.kind(kind); none = here < 0
        z = self.meet(z, src_key_padding_mask=none); g, e, m = z.split([G, N, len(MOVES)], 1)
        nxt = self.next(torch.cat([e, m], 1))[..., 0].float().masked_fill(none[:, G:], -1e4)
        words = torch.einsum("bnkd,bgkd->bnkg", self.ask(e).unflatten(-1, (2, -1)), self.told(g).unflatten(-1, (2, -1))).float() / self.shape.meet ** .5
        return {"act": self.act(e).float(), "next": nxt, "words": words.masked_fill(none[:, None, None, :G], -1e4)}


def loss(o, y):
    """y: act (B, N) -100 where nobody knows, next (B,) -100, words (B, N, 2) -100. Each is the average over what is known."""
    f = lambda a, b: F.cross_entropy(a, b, ignore_index=-100) if (b != -100).any() else a.sum() * 0
    L = {"act": f(o["act"].flatten(0, 1), y["act"].flatten()), "next": f(o["next"], y["next"]), "words": f(o["words"].flatten(0, 2), y["words"].flatten())}
    return sum(L.values()), L


def lay(tok, screens, device="cpu", room=48):
    """screens: [{"goal": text, "elements": [{"name", "role", "state": [...], "box": [4 parts of the window], "see": vector or None}], optional "past": text}] -> what One takes. tok(text) -> ids."""
    rows = []
    for s in screens:
        g = tok(s["goal"]); ids, handle, at = list(g), [-1] * len(g), []
        if s.get("past"): p = tok("\n" + s["past"]); ids += p; handle += [-1] * len(p)
        for i, e in enumerate(s["elements"]): n = tok(" " + e["name"])[:room] if e["name"] else []; ids += n + [0]; handle += [-1] * len(n) + [i]; at.append(len(ids) - 1)
        for j in range(len(MOVES)): ids.append(0); handle.append(-2 - j)
        rows.append((ids, handle, at, len(g)))
    B, L, N, G = len(rows), max(len(r[0]) for r in rows), max(1, max(len(r[2]) for r in rows)), max(r[3] for r in rows)
    x = {"ids": torch.zeros(B, L, dtype=torch.long), "handle": torch.full((B, L), -1), "mask": torch.zeros(B, L, dtype=torch.long), "goal": torch.full((B, G), -1), "at": torch.full((B, N), -1), "role": torch.zeros(B, N, dtype=torch.long), "state": torch.zeros(B, N, len(STATES)), "box": torch.zeros(B, N, 4)}
    see = next((e["see"] for s in screens for e in s["elements"] if e.get("see") is not None), None)
    if see is not None: x["see"] = torch.zeros(B, N, len(see))
    for b, (s, (ids, handle, at, g)) in enumerate(zip(screens, rows)):
        n = len(ids); x["ids"][b, :n], x["handle"][b, :n], x["mask"][b, :n], x["goal"][b, :g] = torch.tensor(ids), torch.tensor(handle), 1, torch.arange(g)
        for i, e in enumerate(s["elements"]):
            x["at"][b, i] = at[i]; x["role"][b, i] = ROLES.index(e["role"]) if e["role"] in ROLES else len(ROLES) - 1; x["box"][b, i] = torch.tensor(e["box"], dtype=torch.float)
            for k in e.get("state", ()): x["state"][b, i, STATES.index(k)] = 1
            if e.get("see") is not None: x["see"][b, i] = torch.as_tensor(e["see"])
    return {k: v.to(device) for k, v in x.items()}


def places(dense, boxes, size):
    """What the eye saw at each element: the average of its cells. dense (e, h, w), boxes [(x0, y0, x1, y1)] in pixels, size (W, H) -> (N, e). One step for all of them."""
    e, h, w = dense.shape; s = F.pad(dense.double().cumsum(1).cumsum(2), (1, 0, 1, 0)); b = torch.as_tensor(boxes, dtype=torch.double, device=dense.device).reshape(-1, 4) / torch.tensor([size[0] / w, size[1] / h] * 2, dtype=torch.double, device=dense.device)
    x0, y0 = b[:, 0].floor().long().clamp(0, w - 1), b[:, 1].floor().long().clamp(0, h - 1); x1, y1 = torch.maximum(b[:, 2].ceil().long().clamp(max=w), x0 + 1), torch.maximum(b[:, 3].ceil().long().clamp(max=h), y0 + 1)
    return ((s[:, y1, x1] - s[:, y0, x1] - s[:, y1, x0] + s[:, y0, x0]) / ((x1 - x0) * (y1 - y0))).T.float()


def bare(t):
    """A piece of the goal without the marks that hang on it: the body's words do not end where the value ends (`eight.",` is one)."""
    t = t.strip()
    while t and (t[-1] in ",;،؛" or t[-1] in '"”»' and t.count(t[-1]) % 2 == 1 and t[0] not in '"“«'): t = t[:-1].rstrip()
    return t.lstrip('"“«') if t.count('"') % 2 or t[:1] in "“«" else t


@torch.no_grad()
def decide(model, tok, screen, device="cpu", back=None) -> dict:
    """One look at one screen -> {"acts": [(element, act, how sure, words or None)], "next": (element or move, how sure)}. back(ids) -> text."""
    x = lay(tok, [screen], device); o = model(x); p = o["act"][0].softmax(-1); g = x["ids"][0][x["goal"][0].clamp(min=0)]; acts = []
    for i, _ in enumerate(screen["elements"]):
        c = int(p[i].argmax())
        if not c: continue
        words = None; sure = float(p[i, c])
        if ACTS[c] == "write":
            a, b = o["words"][0, i].softmax(-1); q = torch.triu(a[:, None] * b[None]); k = int(q.argmax()); s, e = divmod(k, q.shape[1]); words = bare(back(g[s:e + 1].tolist())) if back else (s, e); sure *= float(q.max())
        acts.append((i, ACTS[c], sure, words))
    N = len(screen["elements"]); still = [i for i, e in enumerate(screen["elements"]) if e["role"] in ("text", "image") or "disabled" in e["state"]]
    z = o["next"][0].clone(); z[still] = -1e4; n = z.softmax(-1); k = int(n.argmax())     # what cannot be pressed is not proposed
    return {"acts": acts, "next": (k if k < N else MOVES[k - N], float(n[k]))}
