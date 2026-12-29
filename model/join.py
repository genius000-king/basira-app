"""join.py BRAIN.gguf EYES.gguf ONE.gguf: the whole model as one file. Needs `pip install gguf`.

llama.cpp reads the brain from the beginning and does not mind what stands behind it. The app finds the eyes by the last
16 bytes: their length and a mark.

The first table of the eyes of Gemma 4 makes numbers up to 180,000. Many graphics cards multiply a table kept in half exactness
(F16) in half exactness too, which ends at 65,504, and then nothing they say is a number. So this table is kept in full.
"""
import os, shutil, struct, sys
import numpy as np
from gguf import GGUFReader, GGUFValueType, GGUFWriter

FULL = {"v.patch_embd.weight"}
brain, eyes, one = sys.argv[1:4]

r, full = GGUFReader(eyes), one + ".eyes"
w = GGUFWriter(full, r.fields["general.architecture"].contents())
for f in r.fields.values():
    if not f.name.startswith("GGUF.") and f.name != "general.architecture":
        w.add_key_value(f.name, f.contents(), f.types[0], f.types[-1] if f.types[0] == GGUFValueType.ARRAY else None)
for t in r.tensors:
    a = np.array(t.data)
    w.add_tensor(t.name, a.astype(np.float32) if t.name in FULL and a.dtype == np.float16 else a, raw_dtype=None if a.dtype != np.uint8 else t.tensor_type)
w.write_header_to_file()
w.write_kv_data_to_file()
w.write_tensors_to_file()
w.close()

with open(one, "wb") as o:
    for f in (brain, full):
        with open(f, "rb") as i:
            shutil.copyfileobj(i, o, 1 << 24)
    o.write(struct.pack("<Q", os.path.getsize(full)) + b"BASIRA\0E")
os.remove(full)
