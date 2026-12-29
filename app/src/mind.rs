//! The decision model. It writes nothing: a screen and its questions go in, numbers come out.
//!
//! The screen is read once. Every question then starts from that same reading, side by side with the others, and one pass
//! gives each its answer: the probabilities of its own options, read at the last place. Twenty questions cost little more than one.

use llama_cpp_2::LlamaBackendDeviceType;
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::mtmd::{MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText, mtmd_default_marker};
use llama_cpp_2::token::LlamaToken;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub struct Question {
    pub ask: String,
    /// None: yes or no
    pub options: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// which option; 1 for yes, 0 for no
    pub pick: usize,
    /// how sure, 0 to 1
    pub sure: f32,
}

/// How a model learned to read a question. A question written in another way gets worse answers.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    /// decider: "Context: … Question: … Options: (A) … Answer: ("
    Plain,
    /// JEV: "[kind] … [state] … [question] … [options] … [decision]:"
    Marked,
    /// decider of 12B: the plain words, held in the frame of a talk: one turn asks, the next begins with the answer
    Framed,
}

/// The frame of `Way::Framed`: before the screen, and between the question and its answer.
const FRAME: [&str; 2] = ["<bos><|turn>user\n", "<turn|>\n<|turn>model\n<|channel>thought\n<channel|>"];

/// The longest screen with its questions that is read in one look. Every place costs memory, 400 KB with a model of 12B.
const ROOM: u32 = 8192;
const WIDE: usize = 2048;
/// the most places one picture may take; small writing needs many
const SHARP: i32 = 1120;
/// Said when a card gives no numbers at all, as some do where half exactness is not enough. It must never pass for an answer.
const BROKE: &str = "the graphics card worked out no numbers";
/// questions side by side; each costs memory of its own, about 50 MB with a model of 4B
const SIDE: usize = 16;

pub struct Mind {
    ctx: LlamaContext<'static>, // before the model: it goes first
    /// opened when the first picture comes
    eyes: Option<MtmdContext>,
    /// false once the card has worked out nonsense from a picture: then the processor opens the eyes
    eyes_on_card: bool,
    file: PathBuf,
    model: Box<LlamaModel>,
    labels: Vec<(String, LlamaToken)>,
    no_yes: [LlamaToken; 2],
    batch: LlamaBatch<'static>,
    way: Way,
    /// what was read last: the beginning that the questions after it may share
    kept: Vec<LlamaToken>,
    /// of the questions asked last: how likely every option was
    pub odds: Vec<Vec<f32>>,
    /// what it runs on: the name of the graphics card, or nothing for the processor
    pub on: Option<String>,
}

// used behind a lock, by one thread at a time
unsafe impl Send for Mind {}

fn backend() -> &'static LlamaBackend {
    static B: OnceLock<LlamaBackend> = OnceLock::new();
    B.get_or_init(|| {
        #[cfg(all(windows, feature = "vulkan"))]
        {
            unsafe extern "system" {
                fn LoadLibraryA(name: *const u8) -> *mut std::ffi::c_void;
            }
            if unsafe { LoadLibraryA(c"vulkan-1.dll".as_ptr().cast()) }.is_null() {
                unsafe { std::env::set_var("GGML_DISABLE_VULKAN", "1") } // no graphics driver: the processor does it
            }
        }
        let mut b = LlamaBackend::init().expect("llama.cpp starts once");
        b.void_logs();
        b
    })
}

/// One question as the model learned to read it.
fn written(kind: &str, state: &str, ask: &str, options: &[String]) -> String {
    format!("[kind] {kind}\n[state] {state}\n[question] {ask}\n[options]\n{}\n[decision]:", options.join("\n"))
}

/// One file for the whole model: behind the brain stand the eyes, their length (8 bytes) and this mark.
const EYES: &[u8; 8] = b"BASIRA\0E";

fn eyes_within(f: &Path) -> Option<std::io::Take<std::fs::File>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(f).ok()?;
    let all = f.metadata().ok()?.len();
    let mut end = [0u8; 16];
    f.seek(SeekFrom::Start(all.checked_sub(16)?)).ok()?;
    f.read_exact(&mut end).ok()?;
    let n = u64::from_le_bytes(end[..8].try_into().ok()?);
    if &end[8..] != EYES {
        return None;
    }
    f.seek(SeekFrom::Start((all - 16).checked_sub(n)?)).ok()?;
    Some(f.take(n))
}

fn threads() -> i32 {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16) as i32;
    if n > 4 { n / 2 } else { n } // two threads on one core only wait for each other
}

fn soft(z: &[f32]) -> Vec<f32> {
    let m = z.iter().cloned().fold(f32::MIN, f32::max);
    let e: Vec<f32> = z.iter().map(|x| (x - m).exp()).collect();
    let s: f32 = e.iter().sum();
    e.iter().map(|x| x / s).collect()
}

impl Mind {
    /// On the graphics card if there is one and `proven` says yes to its name; if not, on the processor.
    pub fn load(path: &Path, proven: impl Fn(&str) -> bool) -> Result<Mind, String> {
        backend();
        let card = llama_cpp_2::list_llama_ggml_backend_devices().into_iter().find(|d| matches!(d.device_type, LlamaBackendDeviceType::Gpu | LlamaBackendDeviceType::IntegratedGpu)).map(|d| d.description);
        if card.as_deref().is_some_and(proven) && let Ok(mut m) = Self::load_on(path, 999) {
            m.on = card;
            return Ok(m);
        }
        Self::load_on(path, 0)
    }

    /// Does the card carry this model? A bad driver ends the whole program instead of saying no, so this is asked in a program
    /// of its own (`basira probe FILE`).
    pub fn probe(path: &Path) -> bool {
        backend();
        let q = |n: usize| (0..n).map(|i| Question { ask: format!("Is it red? ({i})"), options: None }).collect::<Vec<_>>();
        let red = image::RgbImage::from_pixel(1920, 1080, image::Rgb([220, 30, 30]));
        Self::load_on(path, 999).is_ok_and(|mut m| {
            m.decide("a red ball", &q(SIDE + 1)).is_ok_and(|a| a.iter().all(|a| a.pick == 1)) && (!m.sees() || m.see(&red, "", &q(SIDE + 1)).is_ok())
        })
    }

    fn load_on(path: &Path, layers: u32) -> Result<Mind, String> {
        let e = |e: &dyn std::fmt::Display| format!("this model cannot be used: {e}");
        let model = Box::new(LlamaModel::load_from_file(backend(), path, &LlamaModelParams::default().with_n_gpu_layers(layers)).map_err(|x| e(&x))?);
        let name = model.meta_val_str("general.name").unwrap_or_default().to_lowercase();
        if name.contains("pplx") {
            return Err("this model looks both ways while it reads, and llama.cpp cannot do that yet".into());
        }
        let way = match model.meta_val_str("general.architecture").unwrap_or_default().as_str() {
            "gemma4" => Way::Framed,
            _ if name.contains("jev") => Way::Marked,
            _ => Way::Plain,
        };
        let threads = threads();
        let mut p = LlamaContextParams::default().with_n_ctx(NonZeroU32::new(ROOM)).with_n_batch(WIDE as u32).with_n_ubatch(WIDE as u32).with_n_seq_max(SIDE as u32 + 2).with_kv_unified(true).with_n_threads(threads).with_n_threads_batch(threads);
        // Room for as many answers as are read at once. Left alone, llama.cpp keeps room for one after every word: 2 GB with a
        // vocabulary of 262144. The crate has no way to say so; its parameters are those of llama.cpp and nothing else.
        const { assert!(size_of::<LlamaContextParams>() == size_of::<llama_cpp_sys_2::llama_context_params>()) };
        unsafe { (*(&raw mut p).cast::<llama_cpp_sys_2::llama_context_params>()).n_outputs_max = SIDE as u32 + 2 };
        // The model stands in a box of its own that is neither moved nor given up before the context.
        let fixed: &'static LlamaModel = unsafe { &*(&*model as *const LlamaModel) };
        let ctx = fixed.new_context(backend(), p).map_err(|x| e(&x))?;
        let mut m = Mind { ctx, eyes: None, eyes_on_card: layers > 0, file: path.into(), model, labels: vec![], no_yes: [LlamaToken(0); 2], batch: LlamaBatch::new(ROOM as usize, SIDE as i32 + 1), way, kept: vec![], odds: vec![], on: None };
        let abc: Vec<String> = ('A'..='Z').map(String::from).collect();
        let all = abc.iter().cloned().chain(abc.iter().flat_map(|a| abc.iter().map(move |b| format!("{a}{b}"))));
        for l in all {
            let t = m.tokens(&l)?;
            if t.len() == 1 && (way != Way::Marked || m.tokens(&format!("x\n{l}) y"))?.contains(&t[0])) {
                m.labels.push((l, t[0]));
            }
            if m.labels.len() == 255 {
                break;
            }
        }
        m.no_yes = [m.tokens("false")?[0], m.tokens("true")?[0]];
        if m.labels.len() < 26 {
            return Err("this is no decision model".into());
        }
        Ok(m)
    }

    /// What stands on a screen is only text: the marks of the model written in it mean nothing.
    fn tokens(&self, t: &str) -> Result<Vec<LlamaToken>, String> {
        Ok(self.model.vocab().tokenize(t.as_bytes(), false, false))
    }

    fn marks(&self, t: &str) -> Vec<LlamaToken> {
        self.model.vocab().tokenize(t.as_bytes(), false, true)
    }

    /// (token, place, first and last row it belongs to, is the answer read here)
    fn feed(&mut self, rows: &[(LlamaToken, i32, i32, bool)]) -> Result<(), String> {
        self.batch.clear();
        for r in rows {
            self.batch.add(r.0, r.1, &[r.2], r.3).map_err(|e| e.to_string())?;
        }
        self.ctx.decode(&mut self.batch).map_err(|e| format!("the model could not read this: {e}"))
    }

    /// What the model says for each possible answer. The questions begin alike; that beginning is read once.
    /// `base`: how many places a picture has already taken; the words come after it.
    fn raw(&mut self, base: i32, read: usize, asked: &[(Vec<LlamaToken>, Vec<LlamaToken>)]) -> Result<Vec<Vec<f32>>, String> {
        let short = asked.iter().map(|a| a.0.len()).min().unwrap_or(1) - 1;
        let first = (0..short).find(|&i| asked.iter().any(|a| a.0[i] != asked[0].0[i])).unwrap_or(short);
        // only as far as the screen goes: then the next questions about the same screen need not read it again
        let first = if read > 0 { first.min(read) } else { first };
        let longest = asked.iter().map(|a| a.0.len() - first).max().unwrap_or(0);
        if longest > WIDE || base as usize + first + longest > ROOM as usize {
            return Err("there is too much on this screen for one look".into());
        }
        let have = if base == 0 && asked[0].0[..first].starts_with(&self.kept) { self.kept.len() } else { 0 };
        self.kept.clear(); // whatever goes wrong from here on, nothing half read is taken for whole
        if have == 0 && base == 0 {
            self.ctx.clear_kv_cache();
        }
        for a in (have..first).step_by(WIDE) {
            let rows: Vec<_> = asked[0].0[a..first.min(a + WIDE)].iter().enumerate().map(|(k, t)| (*t, base + (a + k) as i32, 0, false)).collect();
            self.feed(&rows)?;
        }
        let (mut out, mut i) = (vec![], 0);
        while i < asked.len() {
            let (mut rows, mut at, mut n) = (vec![], vec![], 0);
            // as many questions side by side as there is room for
            while i < asked.len() && at.len() < SIDE && (at.is_empty() || n + asked[i].0.len() - first <= WIDE.min(ROOM as usize - first - base as usize)) {
                let (t, _) = &asked[i];
                let s = at.len() as i32 + 1;
                self.ctx.copy_kv_cache_seq(0, s, None, None).map_err(|e| e.to_string())?;
                rows.extend(t[first..].iter().enumerate().map(|(k, x)| (*x, base + (first + k) as i32, s, first + k == t.len() - 1)));
                at.push((rows.len() as i32 - 1, i));
                n += t.len() - first;
                i += 1;
            }
            self.feed(&rows)?;
            for (s, (k, q)) in at.iter().enumerate() {
                let z = self.ctx.get_logits_ith(*k);
                out.push(asked[*q].1.iter().map(|t| z[t.0 as usize]).collect());
                self.ctx.clear_kv_cache_seq(Some(s as u32 + 1), None, None).map_err(|e| e.to_string())?;
            }
        }
        if base == 0 {
            self.kept = asked[0].0[..first].to_vec();
        }
        Ok(out)
    }

    /// The tokens of a question, and those among which its answer is looked for.
    fn put(&self, state: &[LlamaToken], text: &str, q: &Question) -> Result<(Vec<LlamaToken>, Vec<LlamaToken>), String> {
        let no_yes = ["no".to_string(), "yes".to_string()];
        let options = q.options.as_deref().unwrap_or(&no_yes);
        if options.len() > self.labels.len() {
            return Err(format!("a question can have {} answers at most", self.labels.len()));
        }
        let l = &self.labels[..options.len()];
        let ids = || l.iter().map(|l| l.1).collect::<Vec<_>>();
        if self.way == Way::Marked {
            return Ok(if q.options.is_some() {
                let o: Vec<String> = l.iter().zip(options).map(|((l, _), o)| format!("{l}) {o}")).collect();
                (self.tokens(&written("choice", text, &q.ask, &o))?, ids())
            } else {
                (self.tokens(&written("noul", text, &q.ask, &["false: No".into(), "true: Yes".into()]))?, self.no_yes.to_vec())
            });
        }
        let framed = self.way == Way::Framed;
        let (head, tail) = (format!("\n\nQuestion: {}\nOptions:", q.ask), if framed { "Answer: (" } else { "\nAnswer: (" });
        let mut t = state.to_vec();
        if options.len() <= 10 {
            let o: String = l.iter().zip(options).map(|((l, _), o)| format!("\n({l}) {o}")).collect();
            if framed {
                t.extend(self.tokens(&head)?);
                t.extend(self.tokens(&o)?);
            } else {
                t.extend(self.tokens(&format!("{head}{o}{tail}"))?);
                return Ok((t, ids()));
            }
        } else {
            // many: each label is a token of its own
            t.extend(self.tokens(&head)?);
            for ((_, l), o) in l.iter().zip(options) {
                t.extend(self.tokens("\n(")?);
                t.push(*l);
                t.extend(self.tokens(&format!(") {o}"))?);
            }
        }
        if framed {
            t.extend(self.marks(FRAME[1]));
        }
        t.extend(self.tokens(tail)?);
        Ok((t, ids()))
    }

    /// The eyes as a file of their own, and whether they were taken out of the model's file for this.
    fn eye_file(&self) -> Result<(PathBuf, bool), String> {
        let e = |e: std::io::Error| format!("the eyes of the model could not be opened: {e}");
        if let Some(mut inner) = eyes_within(&self.file) {
            let f = self.file.with_extension(format!("eyes.{}.part", std::process::id())); // two of them may start at the same moment
            std::io::copy(&mut inner, &mut std::fs::File::create(&f).map_err(e)?).map_err(e)?;
            return Ok((f, true));
        }
        let stem = self.file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Ok((self.file.with_file_name(format!("{}-eyes-f16.gguf", stem.rsplit_once("-Q").map_or(&*stem, |s| s.0))), false))
    }

    pub fn sees(&self) -> bool {
        self.way == Way::Framed && (self.eyes.is_some() || eyes_within(&self.file).is_some() || self.eye_file().is_ok_and(|f| f.0.is_file()))
    }

    /// Looks at a picture and then answers. The eyes are in the file of the model (model/join.py), or beside it: NAME-Q4_K_M.gguf
    /// then sees with NAME-eyes-f16.gguf.
    pub fn see(&mut self, picture: &image::RgbImage, state: &str, qs: &[Question]) -> Result<Vec<Answer>, String> {
        match self.look(picture, state, qs) {
            Err(e) if e == BROKE && self.eyes_on_card => {
                eprintln!("the eyes: {e}, so the processor opens them now");
                (self.eyes, self.eyes_on_card) = (None, false);
                self.look(picture, state, qs)
            }
            r => r,
        }
    }

    fn look(&mut self, picture: &image::RgbImage, state: &str, qs: &[Question]) -> Result<Vec<Answer>, String> {
        let e = |e: &dyn std::fmt::Display| format!("the picture could not be read: {e}");
        if self.way != Way::Framed {
            return Err("this model has no eyes here".into());
        }
        if self.eyes.is_none() {
            let (f, taken) = self.eye_file()?;
            let p = MtmdContextParams { use_gpu: self.eyes_on_card, print_timings: false, n_threads: threads(), image_max_tokens: SHARP, ..Default::default() };
            let opened = MtmdContext::init_from_file(&f.to_string_lossy(), &self.model, &p).map_err(|x| e(&x));
            if taken {
                let _ = std::fs::remove_file(&f); // they are in the memory now; the model stays one file
            }
            self.eyes = Some(opened?);
        }
        let eyes = self.eyes.as_mut().expect("just opened");
        let b = MtmdBitmap::from_image_data(picture.width(), picture.height(), picture.as_raw()).map_err(|x| e(&x))?;
        let c = eyes.tokenize(MtmdInputText { text: format!("{}Context:\n{}", FRAME[0], mtmd_default_marker()), add_special: false, parse_special: true }, &[&b]).map_err(|x| e(&x))?;
        self.kept.clear();
        self.ctx.clear_kv_cache();
        let base = c.eval_chunks(eyes, &mut self.ctx, 0, 0, WIDE as i32, false).map_err(|x| e(&x))?;
        let read = self.tokens(&format!("\n{state}"))?;
        self.answers(base, &read, state, qs)
    }

    pub fn decide(&mut self, state: &str, qs: &[Question]) -> Result<Vec<Answer>, String> {
        let read = match self.way {
            Way::Plain => self.tokens(&format!("Context:\n{state}"))?,
            Way::Framed => [self.marks(FRAME[0]), self.tokens(&format!("Context:\n{state}"))?].concat(),
            Way::Marked => vec![],
        };
        self.answers(0, &read, state, qs)
    }

    fn answers(&mut self, base: i32, read: &[LlamaToken], state: &str, qs: &[Question]) -> Result<Vec<Answer>, String> {
        let mut out: Vec<Option<Answer>> = vec![None; qs.len()];
        self.odds = vec![vec![]; qs.len()];
        // what begins alike is asked together; in the marked way the kind stands before the state
        let groups: &[&[bool]] = if self.way != Way::Marked { &[&[true, false]] } else { &[&[true], &[false]] };
        for g in groups {
            let mine: Vec<usize> = (0..qs.len()).filter(|&i| g.contains(&qs[i].options.is_some())).collect();
            if mine.is_empty() {
                continue;
            }
            let asked = mine.iter().map(|&i| self.put(read, state, &qs[i])).collect::<Result<Vec<_>, _>>()?;
            for (&i, mut z) in mine.iter().zip(self.raw(base, read.len(), &asked)?) {
                if z.iter().any(|z| !z.is_finite()) {
                    self.kept.clear();
                    return Err(BROKE.into());
                }
                // measured by those who trained them
                let heat = match self.way {
                    Way::Plain if qs[i].options.is_some() => 2.098,
                    Way::Plain => 2.795,
                    Way::Framed => 2.078 - 0.036 * (z.len() as f32).ln(),
                    Way::Marked => 1.,
                };
                z.iter_mut().for_each(|z| *z /= heat);
                let p = soft(&z);
                let pick = (0..p.len()).max_by(|&a, &b| p[a].total_cmp(&p[b])).unwrap_or(0);
                out[i] = Some(Answer { pick, sure: p.get(pick).copied().unwrap_or(0.) });
                self.odds[i] = p;
            }
        }
        Ok(out.into_iter().map(|a| a.expect("every question is of one of the two kinds")).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eyes_in_the_same_file() {
        use std::io::Read;
        let f = std::env::temp_dir().join(format!("basira-one-{}.gguf", std::process::id()));
        std::fs::write(&f, [b"brain".as_slice(), b"eyes!", &5u64.to_le_bytes(), EYES].concat()).unwrap();
        let mut got = String::new();
        eyes_within(&f).unwrap().read_to_string(&mut got).unwrap();
        assert_eq!(got, "eyes!");
        for bad in [b"brain, and nothing behind it".to_vec(), b"short".to_vec(), [&99u64.to_le_bytes()[..], EYES].concat()] {
            std::fs::write(&f, bad).unwrap();
            assert!(eyes_within(&f).is_none());
        }
        std::fs::remove_file(f).unwrap();
    }

    /// BASIRA_MODEL=file.gguf cargo test --release what_is_meant -- --ignored --nocapture
    /// How often the model is right at each bar, and what it does when nothing fits. For a new model, or a new bar.
    #[test]
    #[ignore = "needs a model"]
    fn what_is_meant() {
        let mut m = Mind::load(Path::new(&std::env::var("BASIRA_MODEL").unwrap()), |_| true).unwrap();
        let mut all = vec![];
        for l in std::fs::read_to_string("tests/meant.jsonl").unwrap().lines() {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            let mut o: Vec<String> = v["of"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().into()).collect();
            let (n, want) = (o.len(), &v["want"]);
            let (known, ask) = match v["list"].as_str() {
                Some(l) => (format!("List: {l}"), format!("The list {l:?} is to be set to {want}. Which entry is that?")),
                None => (format!("Window: {}", v["window"].as_str().unwrap()), format!("Somebody wants to use {want}, but nothing here has just this name. Which of these is meant?")),
            };
            o.push("none of these".into());
            let t = std::time::Instant::now();
            let a = m.decide(&known, &[Question { ask, options: Some(o.clone()) }]).unwrap().remove(0);
            println!("{want} -> {} {:.2} | right: {} | {} ms", o[a.pick], a.sure, v["right"], t.elapsed().as_millis());
            all.push((a.pick < n, a.sure, v["right"] == o[a.pick].as_str()));
        }
        for bar in [0.5, 0.6, 0.7, 0.8, 0.9, 0.95] {
            let took: Vec<_> = all.iter().filter(|a| a.0 && a.1 >= bar).collect();
            println!("bar {bar}: taken {} of {}, wrong {}", took.len(), all.len(), took.iter().filter(|a| !a.2).count());
        }
    }

    /// BASIRA_MODEL=file.gguf BASIRA_ELSE="the goal does not say" cargo test --release what_is_chosen -- --ignored --nocapture
    /// Which wording lets the model tell what the goal says from what only the person can know?
    #[test]
    #[ignore = "needs a model"]
    fn what_is_chosen() {
        let mut m = Mind::load(Path::new(&std::env::var("BASIRA_MODEL").unwrap()), |_| true).unwrap();
        for other in std::env::var("BASIRA_ELSE").unwrap().split('|') {
            let mut all = vec![];
            for l in std::fs::read_to_string("tests/chosen.jsonl").unwrap().lines() {
                let v: serde_json::Value = serde_json::from_str(l).unwrap();
                let (goal, head) = (v["goal"].as_str().unwrap(), v["head"].as_str().unwrap());
                let mut o: Vec<String> = v["of"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().into()).collect();
                let state = format!("Goal: {goal}\nScreen:\n[window] {}\n{head}\n{}\n[Continue]", v["window"].as_str().unwrap(), o.iter().map(|x| format!("( ) {x}")).collect::<Vec<_>>().join("  "));
                let n = o.len();
                o.push(other.into());
                let a = m.decide(&state, &[Question { ask: format!("The screen asks {head:?} Which of the options is right for the goal?"), options: Some(o.clone()) }]).unwrap().remove(0);
                println!("{head} | {} | {} {:.2} | right: {}", &goal.chars().take(50).collect::<String>(), o[a.pick], a.sure, v["right"]);
                all.push((a.pick < n, a.sure, v["right"] == o[a.pick].as_str()));
            }
            for bar in [0.35, 0.45, 0.6, 0.8] {
                let took: Vec<_> = all.iter().filter(|a| a.0 && a.1 >= bar).collect();
                println!("{other:?} bar {bar}: taken {} of {}, wrong {}", took.len(), all.len(), took.iter().filter(|a| !a.2).count());
            }
        }
    }

    /// BASIRA_MODEL=file.gguf BASIRA_SEEN=folder cargo test --release what_is_seen -- --ignored --nocapture
    /// Pictures with questions whose answers are known: folder/seen.jsonl {"picture", "kind", "ask", "of", "right"}
    #[test]
    #[ignore = "needs a model"]
    fn what_is_seen() {
        let mut m = Mind::load(Path::new(&std::env::var("BASIRA_MODEL").unwrap()), |_| true).unwrap();
        let dir = PathBuf::from(std::env::var("BASIRA_SEEN").unwrap());
        let mut all = std::collections::BTreeMap::<String, [usize; 2]>::new();
        for l in std::fs::read_to_string(dir.join("seen.jsonl")).unwrap().lines() {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            let of: Vec<String> = v["of"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().into()).collect();
            let p = image::open(dir.join(v["picture"].as_str().unwrap())).unwrap().to_rgb8();
            let t = std::time::Instant::now();
            let a = m.see(&p, v["state"].as_str().unwrap_or("A picture of the screen."), &[Question { ask: v["ask"].as_str().unwrap().into(), options: Some(of.clone()) }]).unwrap().remove(0);
            let ok = v["right"] == of[a.pick].as_str();
            println!("{} {} | {} -> {} {:.2} | right: {} | {} ms", if ok { "ok" } else { "NO" }, v["kind"], v["ask"], of[a.pick], a.sure, v["right"], t.elapsed().as_millis());
            let n = all.entry(v["kind"].to_string()).or_default();
            n[0] += ok as usize;
            n[1] += 1;
        }
        all.iter().for_each(|(k, n)| println!("seen {k}: {} of {}", n[0], n[1]));
    }

    /// BASIRA_MODEL=file.gguf BASIRA_ASKED=log.jsonl cargo test --release same -- --ignored --nocapture
    /// The answers must be those that the reference program gave to the same questions.
    #[test]
    #[ignore = "needs a model"]
    fn same_answers_as_the_reference() {
        let mut m = Mind::load(Path::new(&std::env::var("BASIRA_MODEL").unwrap()), |_| true).unwrap();
        let most: usize = std::env::var("BASIRA_MOST").ok().and_then(|n| n.parse().ok()).unwrap_or(10);
        println!("runs on {}", m.on.as_deref().unwrap_or("the processor"));
        let (mut same, mut n, mut off) = (0, 0, 0f32);
        for l in std::fs::read_to_string(std::env::var("BASIRA_ASKED").unwrap()).unwrap().lines().take(most) {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            let q = v["q"]["questions"].as_object().unwrap();
            let qs: Vec<Question> = q.values().map(|d| Question { ask: d["instructions"].as_str().unwrap().into(), options: (d["type"] == "choice").then(|| d["criteria"].as_object().unwrap().keys().cloned().collect()) }).collect();
            let t = std::time::Instant::now();
            let a = m.decide(v["q"]["state"].as_str().unwrap(), &qs).unwrap();
            println!("{} questions, {} ms", qs.len(), t.elapsed().as_millis());
            for ((k, q), a) in q.keys().zip(&qs).zip(a) {
                let r = &v["a"]["answers"][k];
                println!("  {} -> {} {:.2}; reference {} {:.2}", q.ask, q.options.as_ref().map_or_else(|| ["no", "yes"][a.pick], |o| &o[a.pick]), a.sure, r["choice"], r["confidence"].as_f64().or(r["noul"].as_f64()).unwrap_or(0.));
                n += 1;
                match &q.options {
                    Some(o) => { same += (r["choice"] == o[a.pick].as_str()) as usize; off += (r["confidence"].as_f64().unwrap() as f32 - a.sure).abs() }
                    None => { let yes = if a.pick == 1 { a.sure } else { 1. - a.sure }; let w = r["noul"].as_f64().unwrap() as f32; same += ((yes > 0.5) == (w > 0.5)) as usize; off += (yes - w).abs() }
                }
            }
        }
        println!("{same} of {n} alike, how sure differs by {:.3} on average", off / n as f32);
        assert!(same * 100 >= n * 95);
    }

    /// Pictures of pages with the place of one thing each: does `seek` find it, and does it leave alone what is not there?
    /// A line is {"png", "kind", "want", "right": [x, y, w, h], "odd": what is not there, "named": [[x, y, w, h]]}.
    /// BASIRA_MODEL=model.gguf BASIRA_PAGES=pages.jsonl cargo test --release -p basira eyes_on_pages -- --ignored --nocapture
    #[test]
    #[ignore = "needs a model with eyes and pictures"]
    fn eyes_on_pages() {
        use hands::{Rect, spots};
        let m = std::cell::RefCell::new(std::env::var("BASIRA_MODEL").ok().map(|f| Mind::load(Path::new(&f), |_| true).unwrap()));
        let rect = |v: &serde_json::Value| { let n = |i: usize| v[i].as_f64().unwrap() as i32; Rect { x: n(0), y: n(1), w: n(2), h: n(3) } };
        for (nr, l) in std::fs::read_to_string(std::env::var("BASIRA_PAGES").unwrap()).unwrap().lines().enumerate() {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            let p = image::open(v["png"].as_str().unwrap()).unwrap().to_rgb8();
            let named: Vec<Rect> = v["named"].as_array().unwrap().iter().map(rect).collect();
            for (what, there) in [("want", true), ("odd", false)] {
                let Some(what) = v[what].as_str() else { continue };
                let looks = std::cell::RefCell::new(vec![]);
                let t = std::time::Instant::now();
                let at = spots::seek(&p, &named, |q, ask| {
                    let (state, qs) = crate::about(what, ask);
                    let mut m = m.borrow_mut();
                    let m = m.as_mut()?;
                    m.see(q, &state, &qs).unwrap();
                    looks.borrow_mut().push(m.odds.clone());
                    Some(m.odds.clone())
                });
                let hit = at.map(|r| there && rect(&v["right"]).holds(r.middle()));
                println!("PAGE {}", serde_json::json!({"nr": nr, "kind": v["kind"], "what": what, "there": there, "hit": hit, "looks": looks.borrow().len(), "ms": t.elapsed().as_millis() as u64, "odds": v["odds"].as_bool().map(|_| looks.take())}));
            }
        }
    }
}
