//! The worker that owns the model: records, recognizes and types while you speak.

use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tinyasr::{Event, Models, Session, Word};

use crate::models::CATALOG;
use crate::os::system::{MIC_ALLOWED, REFUSED};
use crate::overlay::{self, Show};
use crate::{App, audio, keys};

pub enum Msg {
    /// `from_app`: the test button; the text goes to the window instead of being typed.
    Start { from_app: bool },
    Stop,
    Cancel,
    Audio(Vec<f32>),
    AudioFailed(String),
    /// Load the model of the language in the settings, if it is here.
    Load,
    /// Delete a downloaded model. Dropped without an answer while dictating.
    Delete { pack: usize, done: Sender<Result<(), String>> },
}

#[derive(Clone, Serialize)]
#[serde(tag = "phase", rename_all = "lowercase")]
pub enum Model {
    Missing { bytes: u64, error: Option<String> },
    Downloading { progress: f32 },
    Loading,
    Ready { load_ms: u64, disk: u64, threads: usize },
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Activity {
    Listening,
    Thinking,
    /// The text so far, for the test button.
    Partial { text: String },
    /// `wait_ms`: from letting go of the key to the final text.
    Done { text: String, from_app: bool, audio_s: f32, wait_ms: u64 },
    Cancelled,
    Failed { error: String },
}

/// Recording stops by itself after this long, in case the key's release was never seen.
const LONGEST: f32 = 600.0;
/// Kept after the key is released: people let go on the last syllable.
const TAIL: Duration = Duration::from_millis(150);

pub fn run(app: AppHandle, dir: PathBuf, tx: Sender<Msg>, rx: Receiver<Msg>) {
    let mut loaded: Option<(usize, Models, Model)> = None;
    for msg in &rx {
        match msg {
            Msg::Load => load(&app, &dir, &mut loaded),
            Msg::Delete { pack, done } => {
                loaded.take_if(|l| l.0 == pack); // first: it may be using the file
                let result = CATALOG.delete(&dir, pack);
                let lang = app.state::<App>().settings.lock().unwrap().language.clone();
                if CATALOG.language(&lang).is_some_and(|l| l.pack == pack) {
                    load(&app, &dir, &mut loaded); // says that it is missing now
                }
                let _ = done.send(result);
            }
            Msg::Start { from_app } => {
                let Some((_, models, _)) = loaded.as_ref().filter(|_| keys::READY.load(Relaxed)) else {
                    crate::open_window(&app); // it says what is missing
                    continue;
                };
                let out = dictate(&app, models, &tx, &rx, from_app);
                keys::RECORDING.store(false, Relaxed);
                overlay::show(Show::Hidden);
                if !from_app && matches!(out, Activity::Failed { .. }) {
                    crate::open_window(&app);
                }
                app.state::<App>().last.lock().unwrap().clone_from(&match &out {
                    Activity::Failed { error } => Some(error.clone()),
                    _ => None,
                });
                let _ = app.emit("activity", out);
            }
            _ => {} // left over from a recording that has ended
        }
    }
}

fn load(app: &AppHandle, dir: &std::path::Path, loaded: &mut Option<(usize, Models, Model)>) {
    let lang = app.state::<App>().settings.lock().unwrap().language.clone();
    let Some(pack) = CATALOG.language(&lang).map(|l| l.pack) else { return };
    if let Some((p, _, info)) = loaded.as_ref()
        && *p == pack
    {
        return crate::set_model(app, info.clone());
    }
    *loaded = None; // before loading the next: never two in memory
    let bytes = CATALOG.download_size(dir, pack);
    if bytes > 0 {
        return crate::set_model(app, Model::Missing { bytes, error: None });
    }
    crate::set_model(app, Model::Loading);
    let t = Instant::now();
    let [asr, vad] = CATALOG.paths(dir, pack);
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 8));
    match Models::load_file(&asr, &vad) {
        Ok(mut m) => {
            m.set_threads(threads);
            let disk = [&asr, &vad].iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum();
            let info = Model::Ready { load_ms: t.elapsed().as_millis() as u64, disk, threads };
            *loaded = Some((pack, m, info.clone()));
            crate::set_model(app, info);
        }
        Err(e) => {
            // as the library advises: a file it cannot read is downloaded again
            let _ = std::fs::remove_file(asr);
            let _ = std::fs::remove_file(vad);
            let bytes = CATALOG.download_size(dir, pack);
            crate::set_model(app, Model::Missing { bytes, error: Some(format!("The model file could not be read ({e}). Download it again.")) });
        }
    }
}

fn dictate(app: &AppHandle, models: &Models, tx: &Sender<Msg>, rx: &Receiver<Msg>, from_app: bool) -> Activity {
    let (lang, mic, enter, ctrl) = {
        let s = app.state::<App>();
        let s = s.settings.lock().unwrap();
        (s.language.clone(), s.microphone.clone(), s.enter, s.ctrl_enter)
    };
    let failed = |error: String| Activity::Failed { error };
    let mut session = match Session::new(models, &lang, Default::default()) {
        Ok(t) => t,
        Err(e) => return failed(e),
    };
    let stream = match audio::record(&mic, tx.clone()) {
        Ok(s) => s,
        Err(e) => return failed(e),
    };
    keys::RECORDING.store(true, Relaxed);
    overlay::show(Show::Listening);
    let _ = app.emit("activity", Activity::Listening);

    let mut text = Text::default();
    let mut typer = (!from_app).then(keys::Typer::new);
    let (mut samples, mut peak) = (0usize, 0f32);
    let mut released: Option<Instant> = None;
    let mut reload = false;
    let mut finished = false; // by the person speaking, not by a limit or a change of language
    loop {
        let mut heard = Vec::new();
        let mut next = rx.recv_timeout(Duration::from_millis(20));
        loop {
            match next {
                Ok(Msg::Audio(a)) => {
                    samples += a.len();
                    peak = a.iter().fold(peak, |p, x| p.max(x.abs()));
                    heard.extend(a);
                }
                Ok(Msg::Stop) => {
                    finished |= released.is_none();
                    released.get_or_insert_with(Instant::now);
                }
                Ok(Msg::Cancel) => {
                    if let Some(t) = &mut typer {
                        t.set("", true);
                    }
                    return Activity::Cancelled;
                }
                Ok(Msg::AudioFailed(e)) => return failed(e),
                Ok(Msg::Load) => {
                    // the language was changed meanwhile: finish in this one first
                    reload = true;
                    released.get_or_insert_with(Instant::now);
                }
                Ok(Msg::Start { .. } | Msg::Delete { .. }) => {}
                Err(_) => break,
            }
            next = rx.try_recv().map_err(|_| RecvTimeoutError::Timeout);
        }
        if samples as f32 / tinyasr::SAMPLE_RATE as f32 > LONGEST {
            released.get_or_insert_with(Instant::now);
        }
        if text.add(session.push(&heard)) {
            let now = text.now();
            match &mut typer {
                Some(t) => {
                    if !t.set(&now, false) {
                        return failed(REFUSED.into());
                    }
                }
                None => drop(app.emit("activity", Activity::Partial { text: now })),
            }
        }
        if released.is_some_and(|t| t.elapsed() >= TAIL) {
            break;
        }
    }
    drop(stream);
    if reload {
        let _ = tx.send(Msg::Load); // the language was changed meanwhile: its turn comes after this
    }
    keys::RECORDING.store(false, Relaxed);
    overlay::show(Show::Thinking);
    let _ = app.emit("activity", Activity::Thinking);
    text.add(session.finish());
    let text = text.now();

    if text.is_empty() && samples > 0 && peak < 1e-4 {
        return failed(format!("The microphone is silent. Check that it isn't muted, and that {MIC_ALLOWED}."));
    }
    if let Some(t) = &mut typer {
        let enter = enter && finished;
        // ready for the next sentence, in scripts that put spaces between words
        let spaced = !enter && !text.is_empty() && !matches!(lang.split('-').next(), Some("zh" | "ja" | "yue" | "th" | "lo" | "km" | "my"));
        if !t.set(&if spaced { format!("{text} ") } else { text.clone() }, true) || enter && !t.enter(ctrl) {
            return failed(REFUSED.into());
        }
    }
    let wait_ms = released.map_or(0, |t| t.elapsed().as_millis() as u64);
    Activity::Done { text, from_app, audio_s: samples as f32 / tinyasr::SAMPLE_RATE as f32, wait_ms }
}

/// The words so far: final ones, then those that may still change.
#[derive(Default)]
struct Text {
    done: Vec<Word>,
    open: Vec<Word>,
}

impl Text {
    /// True if the words changed.
    fn add(&mut self, events: Vec<Event>) -> bool {
        let mut changed = false;
        for e in events {
            match e {
                Event::Commit(w) => {
                    self.done.extend(w);
                    self.open.clear();
                }
                Event::Replace(w) => (self.done, self.open) = (w, Vec::new()),
                Event::Partial { open, tail } => self.open = [open, tail].concat(),
                Event::Eou { .. } => continue,
            }
            changed = true;
        }
        changed
    }

    fn now(&self) -> String {
        join(self.done.iter().chain(&self.open))
    }
}

/// A word as it should be typed. The library marks pauses with "...", which nobody dictating asked for, and puts a
/// Latin full stop after scripts whose own its model files don't name, such as Amharic.
fn tidy(w: &str) -> String {
    let bare = w.trim_end_matches('.');
    let stops = w.len() - bare.len();
    let last = bare.chars().next_back();
    if stops >= 2 || last.is_some_and(|c| "።፧፨।॥۔။។៕։".contains(c)) {
        bare.into()
    } else if stops == 1 && !bare.contains('.') && last.is_some_and(|c| ('\u{1200}'..='\u{135A}').contains(&c)) {
        format!("{bare}።")
    } else {
        w.into()
    }
}

fn join<'a>(words: impl IntoIterator<Item = &'a Word>) -> String {
    let mut s = String::new();
    for w in words {
        let text = tidy(&w.text);
        if !s.is_empty() && !text.is_empty() && !w.join {
            s.push(' ');
        }
        s += &text;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_words() {
        let w = |t: &str, join| Word { text: t.into(), start: 0.0, end: 0.0, join };
        assert_eq!(join(&[w("Hello", false), w("there.", false)]), "Hello there.");
        assert_eq!(join(&[w("你", false), w("好", true)]), "你好");
        assert_eq!(join(&[]), "");
    }

    #[test]
    fn tidies_sentence_ends() {
        for (from, to) in [("ነው።.", "ነው።"), ("ነው.", "ነው።"), ("ነው...", "ነው"), ("ዓ.ም.", "ዓ.ም."), ("dog.", "dog."), ("dog...", "dog"), ("है।.", "है।"), ("3.5", "3.5"), ("U.S.", "U.S.")] {
            assert_eq!(tidy(from), to);
        }
    }

    #[test]
    fn open_words_are_replaced_and_final_ones_stay() {
        let w = |t: &str| vec![Word { text: t.into(), start: 0.0, end: 0.0, join: false }];
        let mut t = Text::default();
        assert!(t.add(vec![Event::Partial { open: w("I"), tail: w("sea") }]));
        assert_eq!(t.now(), "I sea");
        t.add(vec![Event::Partial { open: w("I see."), tail: vec![] }]);
        assert!(!t.add(vec![Event::Eou { at: 1.0, p: 0.9 }]));
        t.add(vec![Event::Commit(w("I see.")), Event::Partial { open: vec![], tail: w("And") }]);
        assert_eq!(t.now(), "I see. And");
    }
}
