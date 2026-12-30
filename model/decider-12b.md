The model **Decider 12B** as Basira uses it: brain and eyes in one file. **Do not fetch it by hand:** press *Download* under *Model* in the app, which puts the pieces together and checks the fingerprint.

| | |
|---|---|
| Size | 7.6 GB, in 8 pieces |
| Memory | about 12 GB |
| Fingerprint of the whole file (SHA-256) | `3b8f903b4c11fe1fa6c119ac83452f5f8daea203603143dd966d165c41be5125` |

By hand: `cat basira-12b.gguf.? > basira-12b.gguf`

**Who made it.** [decider-12b-vision](https://huggingface.co/Mapika/decider-12b-vision) by Mapika, built on [Gemma 4 12B](https://huggingface.co/google/gemma-4-12B-it) by Google, both Apache-2.0. Basira changed the form, not what it learned: the brain is quantized to Q4_K_M, the eyes are kept in F16 with their first table in full exactness, and both stand in one file ([join.py](https://github.com/genius000-king/basira-app/blob/main/model/join.py)). Apache-2.0.
