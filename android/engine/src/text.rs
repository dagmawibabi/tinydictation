//! Words from the recognizer to text. The same rules as the desktop app's (src-tauri/src/speech.rs): change both.

use tinyasr::{Event, Word};

/// The words so far: final ones, then those that may still change.
#[derive(Default)]
pub struct Text {
    done: Vec<Word>,
    open: Vec<Word>,
}

impl Text {
    /// True if the words changed.
    pub fn add(&mut self, events: Vec<Event>) -> bool {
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

    pub fn now(&self) -> String {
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
