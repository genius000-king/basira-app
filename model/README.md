# The one network

Today the app runs an open decision model. This folder trains what is to take its place: one network that receives the goal and the elements of the screen and gives back, in a single pass, what the hands need. Leave it, switch it on, switch it off, write these words of the goal into it; what is pressed next; is the goal reached.

It is not finished, and no weights are published. The first rounds stood on a body of 2B. They showed that the way works: 89 % of 480 new practice screens right in every single point, 0.14 s each on two T4, and five pages in a real browser gone through to the end. They also showed the limit: 41 % of the quizzes, for want of knowledge, and the goal called reached where something was still wrong. That body is given up. The next round stands on 4B, the model of the app; one of 12B that already sees pictures is being tried against it.

| File | |
|---|---|
| `net.py` | the network |
| `goals.py` | screens with a goal and the right decisions, made in any number |
| `join.py` | brain and eyes of a model as one file |
| `train.py` | `python model/train.py BODY OUT --parts 4`; watch the first 50 steps |
