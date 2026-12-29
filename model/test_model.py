"""The one network, with a tiny body: what goes in lands in its place, and it can learn to decide."""
import pytest

torch = pytest.importorskip("torch")
from types import SimpleNamespace as N

from net import ACTS, MOVES, One, Shape, decide, lay, loss, places


class Body(torch.nn.Module):
    def __init__(self, d=64): super().__init__(); self.l = torch.nn.TransformerEncoder(torch.nn.TransformerEncoderLayer(d, 4, 128, 0., batch_first=True), 2, enable_nested_tensor=False)
    def forward(self, inputs_embeds, attention_mask, use_cache=False): L = inputs_embeds.shape[1]; return N(last_hidden_state=self.l(inputs_embeds, mask=torch.triu(torch.full((L, L), float("-inf")), 1), src_key_padding_mask=attention_mask == 0))


def tok(t): return [1 + b for b in t.encode()]
def back(ids): return bytes(i - 1 for i in ids).decode()


def screen(goal, *es): return {"goal": goal, "elements": [{"name": n, "role": r, "box": [0, i / 9, 1, (i + 1) / 9], "state": []} for i, (n, r) in enumerate(es)]}


SCREENS = [screen("City: Riyadh", ("City", "field"), ("News", "checkbox"), ("Send", "button")), screen("tick News", ("City", "field"), ("News", "checkbox"), ("Send", "button"), ("Back", "button")), screen("done", ("Thank you", "text"))]
WANT = {"act": torch.tensor([[3, 0, 0, -100], [0, 1, 0, 0], [0, -100, -100, -100]]), "next": torch.tensor([2, 2, 4]), "words": torch.full((3, 4, 2), -100)}
WANT["words"][0, 0] = torch.tensor([6, 11])


def test_it_learns_to_decide_everything_of_a_screen_in_one_look():
    torch.manual_seed(0); m = One(Body(), torch.nn.Embedding(300, 64), Shape(64, 0, 48, 4, 1)); o = torch.optim.AdamW(m.parameters(), 3e-3); x = lay(tok, SCREENS)
    for _ in range(150): l, _ = loss(m(x), WANT); o.zero_grad(); l.backward(); o.step()
    a, b, c = (decide(m.eval(), tok, s, back=back) for s in SCREENS)
    assert [(i, w, t) for i, w, _, t in a["acts"]] == [(0, "write", "Riyadh")] and a["next"][0] == 2
    assert [(i, w) for i, w, _, _ in b["acts"]] == [(1, "on")] and b["next"][0] == 2 and not c["acts"] and c["next"][0] == "reached"


def test_a_screen_reads_the_same_alone_and_beside_a_longer_one():
    torch.manual_seed(1); m = One(Body(), torch.nn.Embedding(300, 64), Shape(64, 0, 48, 4, 1)).eval(); a, b = m(lay(tok, SCREENS)), m(lay(tok, SCREENS[:1]))
    assert torch.allclose(a["act"][0, :3], b["act"][0], atol=1e-4) and torch.allclose(a["next"][0, 4:], b["next"][0, 3:], atol=1e-4)


def test_what_the_eye_saw_at_a_place():
    d = torch.zeros(2, 4, 8); d[0, 1, 2:4] = 5
    assert places(d, [(16, 8, 32, 16), (0, 0, 64, 32), (63, 31, 64, 32)], (64, 32)).tolist() == [[5, 0], [pytest.approx(10 / 32), 0], [0, 0]]


def test_the_screens_to_learn_from_are_right():
    from goals import make
    bank = [(f"What is {a} + {b}?", [str(a + b), str(a + b + 1), str(a * b + 7)], 0) for a in range(2, 9) for b in range(2, 9)]; kinds = set()
    for i in range(600):
        s = make(i, bank); kinds.add(s["kind"]); n = len(s["elements"]); assert n == len(s["act"]) == len(s["words"]) and set(s["act"]) <= set(ACTS)
        assert s["next"] in MOVES or s["elements"][s["next"]]["role"] in ("button", "link", "tab")
        for a, w, e in zip(s["act"], s["words"], s["elements"]): assert (a == "write") == (w is not None) and (not w or s["goal"][w[0]:w[1]].strip()) and not (a == "on" and "on" in e["state"]) and not (a == "off" and "on" not in e["state"])
        if s["kind"] == "quiz": assert all(a == "leave" or eval(q["name"][8:-1]) == int(e["name"]) for a, e, q in ((a, e, next(x for x in reversed(s["elements"][:j]) if x["name"].startswith("What"))) for j, (a, e) in enumerate(zip(s["act"], s["elements"])) if a == "on"))
    assert len(kinds) == 11 and make(5, bank) == make(5, bank)


def test_what_was_done_already_is_not_asked_for_again():
    """Several jobs in one mailbox or behind several tabs: the end is called only when every job is among the things done, and a tab whose wishes are carried out is not the next one."""
    import random

    from goals import mail, tabs
    seen = set()
    for i in range(400):
        s = mail(random.Random(i)); past = s.get("past", ""); jobs = s["goal"].count("message about") + s["goal"].count("رسالة"); did = sum(past.count(f'pressed "{w}"') for w in ("Archive", "أرشفة", "Report spam", "إبلاغ عن بريد مزعج", "Star", "تمييز بنجمة", "Delete", "حذف", "Mark as unread", "تعليم كغير مقروء", "Send", "إرسال"))
        assert (s["next"] == "reached") == (did == jobs), s; seen.add(s["next"] == "reached")
        s = tabs(random.Random(i)); past = s.get("past", ""); e = s["elements"]
        if s["next"] != "reached": assert f'pressed "{e[s["next"]]["name"]}"' not in past, s
    assert seen == {True, False}


def test_a_value_ends_where_it_ends():
    from net import bare
    assert bare(' Yes, Thursday at eight is perfect.",') == "Yes, Thursday at eight is perfect." and bare("Omar Hassan,") == "Omar Hassan" and bare('"Ring twice"') == '"Ring twice"' and bare('He said "no"') == 'He said "no"' and bare("رسالة،") == "رسالة"


def test_what_is_told_in_sentences_is_found_in_them():
    import random
    from goals import cart, prose
    for i in range(3000):
        for s in (prose(random.Random(i)), cart(random.Random(i))):
            for w in s["words"]: assert w is None or s["goal"][w[0]:w[1]].strip() == s["goal"][w[0]:w[1]] != ""
            if "past" in s and isinstance(s["next"], int): assert not s["elements"][s["next"]]["name"].startswith(("Remove", "Delete", "حذف", "مسح"))
