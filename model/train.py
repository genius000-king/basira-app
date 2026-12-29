"""Train the one network: python model/train.py BODY OUT [--steps 3000] [--batch 8] [--bank bank.json] [--minutes 600] [--on one.pt]     (torchrun for several cards)

BODY: the folder of an open System 1 model's body. It keeps what it knows; small additions (LoRA) teach it the new kind of input, and the handles and heads are learned from nothing."""
from __future__ import annotations

import argparse
import json
import math
import os
import random
import time

import torch
from torch import nn

from net import ACTS, MOVES, One, Shape, TwoWay, lay, loss
from goals import make


class Added(nn.Module):
    """A layer that stays as it is, and a small one beside it that learns."""
    def __init__(self, base, r=16, a=32):
        super().__init__(); self.base, self.k = base, a / r; self.down, self.up = nn.Parameter(torch.empty(r, base.in_features, dtype=torch.float32)), nn.Parameter(torch.zeros(base.out_features, r, dtype=torch.float32)); nn.init.kaiming_uniform_(self.down, a=math.sqrt(5))
    def forward(self, x): return self.base(x) + (x.to(self.down.dtype) @ self.down.T @ self.up.T * self.k).to(x.dtype)


class Aside(nn.Module):
    """A table that learns nothing and is only looked up stays in the computer's own memory; the card gets the rows it needs. Kept in a list, so that nobody moves it along."""
    def __init__(self, table): super().__init__(); self.kept = [table.cpu()]
    weight = property(lambda s: s.kept[0].weight)
    num_embeddings = property(lambda s: s.kept[0].num_embeddings)
    def forward(self, ids): return self.kept[0](ids.cpu()).to(ids.device)


def aside(body):
    """The table of words, and in the smaller Gemmas a second one for every layer: half of all they weigh."""
    n = 0
    for m in list(body.modules()):
        for k, c in list(m.named_children()):
            if k in ("embed_tokens", "embed_tokens_per_layer"): n += sum(q.numel() * q.element_size() for q in c.parameters()); setattr(m, k, Aside(c))
    return n


def add(body, r=16):
    for p in body.parameters(): p.requires_grad_(False)
    n = 0
    for m in list(body.modules()):
        for k, c in list(m.named_children()):
            if isinstance(c, nn.Linear) and c.in_features >= 256: setattr(m, k, Added(c, r)); n += 1
    return n


def truth(tok, screens, x):
    """The right decisions in the form of the heads. Letters of the goal become words of the goal."""
    B, N = x["at"].shape; y = {"act": torch.full((B, N), -100), "next": torch.full((B,), -100), "words": torch.full((B, N, 2), -100)}
    for b, s in enumerate(screens):
        n = len(s["elements"]); y["act"][b, :n] = torch.tensor([ACTS.index(a) for a in s["act"]]); y["next"][b] = s["next"] if isinstance(s["next"], int) else N + MOVES.index(s["next"])
        off = tok(s["goal"], add_special_tokens=False, return_offsets_mapping=True)["offset_mapping"]
        for i, w in enumerate(s["words"]):
            if w: k = [j for j, (p, q) in enumerate(off) if q > w[0] and p < w[1]]; y["words"][b, i] = torch.tensor([k[0], k[-1]])
    return y


def score(o, y, screens):
    """How many decisions, and how many whole screens, are right."""
    a, n, w = o["act"].argmax(-1).cpu(), o["next"].argmax(-1).cpu(), o["words"].argmax(-1).cpu(); R = []
    for b, s in enumerate(screens):
        k = len(s["elements"]); hit = a[b, :k] == y["act"][b, :k]; f = [i for i, x in enumerate(s["words"]) if x]; W = all((w[b, i] == y["words"][b, i]).all() for i in f)
        busy = (y["act"][b, :k] != 0) | (a[b, :k] != 0); R.append({"kind": s["kind"], "acts": (hit & busy).sum().item(), "of": busy.sum().item(), "next": bool(n[b] == y["next"][b]), "words": W, "all": bool(hit.all() and W and n[b] == y["next"][b])})
    return R


def table(R):
    out = {}
    for k in sorted({r["kind"] for r in R}) + ["all"]:
        q = [r for r in R if k in ("all", r["kind"])]; out[k] = {"n": len(q), "acts": round(sum(r["acts"] for r in q) / max(1, sum(r["of"] for r in q)), 3), "next": round(sum(r["next"] for r in q) / len(q), 3), "words": round(sum(r["words"] for r in q) / len(q), 3), "screen": round(sum(r["all"] for r in q) / len(q), 3)}
    return out


def main():
    p = argparse.ArgumentParser(); p.add_argument("body"); p.add_argument("out"); p.add_argument("--steps", type=int, default=3000); p.add_argument("--batch", type=int, default=8); p.add_argument("--bank"); p.add_argument("--on", help="the one.pt of an earlier round: go on from it, on screens it has not seen"); p.add_argument("--minutes", type=float, default=600); p.add_argument("--rank", type=int, default=16); p.add_argument("--parts", type=int, default=1, help="a step in this many parts, one after the other: less memory"); p.add_argument("--lr", type=float, default=2e-4); p.add_argument("--test", type=int, default=400); p.add_argument("--every", type=int, default=500); p.add_argument("--half", choices=["fp16", "bf16"], help="how numbers are kept; none: what the card is made for"); a = p.parse_args()
    from transformers import AutoModel, AutoTokenizer
    me, many = int(os.environ.get("LOCAL_RANK", 0)), int(os.environ.get("WORLD_SIZE", 1)); gpu = torch.cuda.is_available(); dev = f"cuda:{me}" if gpu else "cpu"
    if many > 1: torch.distributed.init_process_group("nccl" if gpu else "gloo")
    T = AutoTokenizer.from_pretrained(a.body); half = {"fp16": torch.float16, "bf16": torch.bfloat16}[a.half] if a.half else torch.float16 if gpu and not torch.cuda.is_bf16_supported(including_emulation=False) else torch.bfloat16
    body = AutoModel.from_pretrained(a.body, dtype=half); body = getattr(body, "language_model", body); n = add(body, a.rank); spared = aside(body) if gpu else 0; body.gradient_checkpointing_enable({"use_reentrant": False}); d = body.config.hidden_size; words = body.get_input_embeddings(); body = TwoWay(body) if "gemma4" in body.config.model_type else body
    M = One(body, words, Shape(d, 0)).to(dev); learn = [q for q in M.parameters() if q.requires_grad]
    for q in learn: q.data = q.data.float()
    first = 0
    if a.on:
        e = torch.load(a.on, map_location="cpu", weights_only=True); mine = {k: q for k, q in M.named_parameters() if q.requires_grad}; assert e["rank"] == a.rank and mine.keys() == e["learned"].keys(), "these weights belong to another body or rank"
        for k, q in mine.items(): q.data.copy_(e["learned"][k])
        first = e.get("screens", 0)
    N = nn.parallel.DistributedDataParallel(M, [me] if gpu else None, find_unused_parameters=True) if many > 1 else M
    fresh = [q for k, q in M.named_parameters() if q.requires_grad and not k.startswith("body.")]; old = [q for k, q in M.named_parameters() if q.requires_grad and k.startswith("body.")]
    opt = torch.optim.AdamW([{"params": old, "lr": a.lr}, {"params": fresh, "lr": a.lr * 3}], weight_decay=.01); S = torch.amp.GradScaler(init_scale=64., enabled=gpu and half == torch.float16); lost = 0; rate = [g["lr"] for g in opt.param_groups]
    bank = json.load(open(a.bank)) if a.bank else {"train": [], "test": []}; tok = lambda t: T(t, add_special_tokens=False)["input_ids"]; t0 = time.time(); seen = 0; log = []
    if not me: print(f"{n} layers added to, {sum(q.numel() for q in old) / 1e6:.1f}M + {sum(q.numel() for q in fresh) / 1e6:.1f}M to learn, {half}, {spared / 1e9:.1f} GB kept off the card" + (f", {torch.cuda.memory_allocated() / 1e9:.1f} GB on it" if gpu else ""), flush=True)

    def test(k):
        M.eval(); R, ms = [], []
        with torch.no_grad(), torch.autocast(dev.split(":")[0], half):
            for i in range(0, k, a.batch):
                s = [make(10 ** 9 + i + j, bank["test"]) for j in range(a.batch)]; x = lay(tok, s, dev); o = M(x); R += score(o, truth(T, s, x), s)
            for j in range(min(20, k)):                                                    # one screen at a time, as in use
                x = lay(tok, [make(2 * 10 ** 9 + j, bank["test"])], dev); gpu and torch.cuda.synchronize(); t = time.time(); M(x)["next"].argmax().item(); ms.append((time.time() - t) * 1000)
        M.train(); return {**table(R), "ms": round(sorted(ms)[len(ms) // 2], 1)}

    def save():
        os.makedirs(a.out, exist_ok=True); torch.save({"half": str(half), "learned": {k: q.detach().cpu() for k, q in M.named_parameters() if q.requires_grad}, "shape": vars(M.shape), "rank": a.rank, "screens": first + seen}, os.path.join(a.out, "one.pt")); json.dump(log, open(os.path.join(a.out, "log.json"), "w"), indent=1)

    for step in range(a.steps):
        w = min(1, (step + 1) / 100) * (.5 + .5 * math.cos(math.pi * step / a.steps))
        for g, r in zip(opt.param_groups, rate): g["lr"] = r * w
        opt.zero_grad(set_to_none=True); k = max(1, a.batch // a.parts); whole = [make(first + (step * many + me) * a.batch + j, bank["train"]) for j in range(a.batch)]; cut = [whole[i:i + k] for i in range(0, a.batch, k)]
        for s in cut:
            x = lay(tok, s, dev); y = {k: v.to(dev) for k, v in truth(T, s, x).items()}
            with torch.autocast(dev.split(":")[0], half): o = N(x)
            l, parts = loss(o, y); S.scale(l * len(s) / a.batch).backward()
        S.unscale_(opt); g = nn.utils.clip_grad_norm_(learn, 1.); S.step(opt); S.update(); seen += a.batch * many; lost = 0 if torch.isfinite(g) else lost + 1
        if lost > 20: raise SystemExit(f"step {step}: no usable gradient for {lost} steps, so nothing is being learned. Try another --half")
        if not me and (step < 5 or step % 25 == 0): r = table(score(o, {k: v.cpu() for k, v in y.items()}, s))["all"]; print(f"{step:5d} loss {l.item():.3f} " + " ".join(f"{k} {v.item():.3f}" for k, v in parts.items()) + f" | acts {r['acts']} next {r['next']} screen {r['screen']} | len {x['ids'].shape[1]} | grad {float(g):.2f} | {(time.time() - t0) / (step + 1):.2f} s/step" + (f" | {torch.cuda.max_memory_allocated() / 1e9:.1f} GB" if gpu else ""), flush=True)
        late = torch.tensor(float((time.time() - t0) / 60 > a.minutes), device=dev)
        if many > 1: torch.distributed.broadcast(late, 0)
        if (step + 1) % a.every == 0 or step + 1 == a.steps or late:
            if not me: r = test(a.test); log.append({"step": step + 1, "minutes": round((time.time() - t0) / 60, 1), **r}); print("TEST", step + 1, json.dumps(r), flush=True); save()
            if many > 1: torch.distributed.barrier()
        if late: break


if __name__ == "__main__": main()
