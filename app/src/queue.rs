//! Calls run one after the other, in the order in which they came. One that is sent ahead ({"go": true}) is taken at once, so the AI
//! can think about the next while the hands still work. If one of them stops, those behind it are not begun: they were built on it.

use serde_json::Value;
use std::sync::{Condvar, Mutex};

#[derive(Default)]
struct State {
    next: u64,
    now: u64,
    /// goes up when a failure has been told: what was sent before that is over
    chain: u64,
    failed: Option<Value>,
    left: u32,
    went: Vec<Value>,
}

#[derive(Default)]
pub struct Queue(Mutex<State>, Condvar);

pub struct Ticket {
    n: u64,
    chain: u64,
    /// nothing else was under way: an older wish to stop is over
    pub fresh: bool,
}

/// What the ones sent ahead have come to.
pub enum Before {
    Well(Vec<Value>),
    /// the answer of the one that stopped, and how many behind it were not begun
    Stopped(Value, u32),
}

impl Queue {
    pub fn take(&self) -> Ticket {
        let mut s = self.0.lock().unwrap();
        s.next += 1;
        Ticket { n: s.next - 1, chain: s.chain, fresh: s.next - 1 == s.now }
    }

    fn wait(&self, t: &Ticket) -> std::sync::MutexGuard<'_, State> {
        self.1.wait_while(self.0.lock().unwrap(), |s| s.now != t.n).unwrap()
    }

    fn done(&self, mut s: std::sync::MutexGuard<'_, State>) {
        s.now += 1;
        drop(s);
        self.1.notify_all();
    }

    /// One that was sent ahead. `work` says whether it went well, and what is to be told of it.
    pub fn ahead(&self, t: Ticket, work: impl FnOnce() -> (bool, Value)) {
        let mut s = self.wait(&t);
        if s.failed.is_some() || s.chain != t.chain {
            s.left += (s.chain == t.chain) as u32;
            return self.done(s);
        }
        drop(s);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or((false, serde_json::json!({"error": "Basira stumbled over this"})));
        let mut s = self.0.lock().unwrap();
        if r.0 { s.went.push(r.1) } else { s.failed = Some(r.1) }
        self.done(s);
    }

    /// One whose answer is waited for: it hears first what has become of those before it.
    pub fn after<T>(&self, t: Ticket, work: impl FnOnce(Before) -> T) -> T {
        let mut s = self.wait(&t);
        let before = Self::told(&mut s);
        drop(s);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(before)));
        self.done(self.0.lock().unwrap());
        r.unwrap_or_else(|e| std::panic::resume_unwind(e))
    }

    fn told(s: &mut State) -> Before {
        let went = std::mem::take(&mut s.went);
        match s.failed.take() {
            None => Before::Well(went),
            Some(f) => {
                s.chain += 1;
                Before::Stopped(f, std::mem::take(&mut s.left))
            }
        }
    }

    /// Has one already stopped? Then the next is not taken but told so.
    pub fn stopped(&self) -> Option<(Value, u32)> {
        let mut s = self.0.lock().unwrap();
        s.failed.as_ref()?;
        s.went.clear();
        let waiting = (s.next - s.now) as u32; // they are of the old chain and will not be begun
        match Self::told(&mut s) {
            Before::Stopped(f, n) => Some((f, n + waiting)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;

    fn send(q: &Arc<Queue>, log: &Arc<Mutex<Vec<u32>>>, n: u32, well: bool) -> std::thread::JoinHandle<()> {
        let (t, q, log) = (q.take(), q.clone(), log.clone());
        std::thread::spawn(move || q.ahead(t, || { std::thread::sleep(std::time::Duration::from_millis(20)); log.lock().unwrap().push(n); (well, json!(n)) }))
    }

    #[test]
    fn in_order_and_told_at_the_end() {
        let (q, log) = (Arc::new(Queue::default()), Arc::new(Mutex::new(vec![])));
        for n in 0..5 {
            send(&q, &log, n, true);
        }
        let t = q.take();
        assert!(!t.fresh);
        q.after(t, |b| assert!(matches!(b, Before::Well(w) if w.len() == 5)));
        assert_eq!(*log.lock().unwrap(), [0, 1, 2, 3, 4]);
        assert!(q.take().fresh);
    }

    #[test]
    fn what_is_behind_a_failure_is_not_begun() {
        let (q, log) = (Arc::new(Queue::default()), Arc::new(Mutex::new(vec![])));
        let all: Vec<_> = [(0, true), (1, false), (2, true), (3, true)].iter().map(|(n, ok)| send(&q, &log, *n, *ok)).collect();
        let t = q.take();
        q.after(t, |b| assert!(matches!(b, Before::Stopped(v, 2) if v == 1)));
        all.into_iter().for_each(|h| h.join().unwrap());
        assert_eq!(*log.lock().unwrap(), [0, 1]);
        // it has been told: the next one runs
        send(&q, &log, 4, true).join().unwrap();
        assert_eq!(log.lock().unwrap().last(), Some(&4));
        assert!(q.stopped().is_none());
        // told to one that is sent ahead, while others still wait
        send(&q, &log, 5, false).join().unwrap();
        assert!(matches!(q.stopped(), Some((v, 0)) if v == 5));
        send(&q, &log, 6, true).join().unwrap();
        assert_eq!(*log.lock().unwrap(), [0, 1, 4, 5, 6]);
    }
}
