//! Parametric alien languages that players decipher by listening.
//!
//! Each species gets a phonology (consonants, vowels, syllable shapes) and a
//! lexicon of [`Concept`]s. Every time a player hears a word, its exposure
//! grows; past [`UNDERSTOOD`] exposures the word is shown translated.

use universe_core::Seed;

/// Things aliens talk about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Concept {
    Greeting,
    Friend,
    Stranger,
    Danger,
    Water,
    Fire,
    Crystal,
    City,
    Star,
    Trade,
    Knowledge,
    Home,
    Go,
    Come,
    Not,
    Yes,
}

impl Concept {
    pub const ALL: [Concept; 16] = [
        Concept::Greeting,
        Concept::Friend,
        Concept::Stranger,
        Concept::Danger,
        Concept::Water,
        Concept::Fire,
        Concept::Crystal,
        Concept::City,
        Concept::Star,
        Concept::Trade,
        Concept::Knowledge,
        Concept::Home,
        Concept::Go,
        Concept::Come,
        Concept::Not,
        Concept::Yes,
    ];

    /// English gloss shown once understood.
    #[must_use]
    pub fn gloss(self) -> &'static str {
        match self {
            Concept::Greeting => "hello",
            Concept::Friend => "friend",
            Concept::Stranger => "stranger",
            Concept::Danger => "danger",
            Concept::Water => "water",
            Concept::Fire => "fire",
            Concept::Crystal => "crystal",
            Concept::City => "city",
            Concept::Star => "star",
            Concept::Trade => "trade",
            Concept::Knowledge => "knowledge",
            Concept::Home => "home",
            Concept::Go => "go",
            Concept::Come => "come",
            Concept::Not => "not",
            Concept::Yes => "yes",
        }
    }
}

/// Exposures after which a word is understood.
pub const UNDERSTOOD: u32 = 3;

/// A species' language.
#[derive(Debug, Clone, PartialEq)]
pub struct Language {
    words: Vec<String>,
}

impl Language {
    /// Generates a language: phonology first, then one word per concept.
    #[must_use]
    pub fn generate(seed: Seed) -> Self {
        const CONSONANTS: &[&str] = &[
            "p", "t", "k", "b", "d", "g", "m", "n", "s", "z", "l", "r", "v", "f", "h", "x", "q",
            "th", "sh", "kh", "zr", "tl",
        ];
        const VOWELS: &[&str] = &["a", "e", "i", "o", "u", "y", "aa", "ei", "ou"];
        let mut rng = seed.derive("language").rng();
        let mut pick = |from: &[&'static str], n: usize| -> Vec<&'static str> {
            let mut pool = from.to_vec();
            (0..n.min(pool.len()))
                .map(|_| pool.swap_remove((rng.next_u64() % pool.len() as u64) as usize))
                .collect()
        };
        // A shuffled inventory; each language keeps a seeded prefix of it.
        let consonants = pick(CONSONANTS, 12);
        let vowels = pick(VOWELS, 4);
        let mut rng = seed.derive("lexicon").rng();
        // Syllable shapes: open (CV), closed (CVC) or vowel-initial (V).
        let closed = rng.range_f32(0.0, 0.5);
        let glottal = rng.next_f32() < 0.4;
        let consonants = &consonants[..6 + (rng.next_u64() % 7) as usize];
        let vowels = &vowels[..2 + (rng.next_u64() % 3) as usize];
        let mut words: Vec<String> = Vec::new();
        while words.len() < Concept::ALL.len() {
            let syllables = 1 + (rng.next_u64() % 3) as usize;
            let mut w = String::new();
            for i in 0..syllables {
                if i > 0 && glottal && rng.next_f32() < 0.25 {
                    w.push('\'');
                }
                if i > 0 || rng.next_f32() < 0.85 {
                    w.push_str(consonants[(rng.next_u64() % consonants.len() as u64) as usize]);
                }
                w.push_str(vowels[(rng.next_u64() % vowels.len() as u64) as usize]);
                if rng.next_f32() < closed {
                    w.push_str(consonants[(rng.next_u64() % consonants.len() as u64) as usize]);
                }
            }
            let len = w.chars().count();
            if (2..=12).contains(&len) && !w.ends_with('\'') && !words.contains(&w) {
                words.push(w);
            }
        }
        Self { words }
    }

    /// The alien word for a concept.
    #[must_use]
    pub fn word(&self, concept: Concept) -> &str {
        &self.words[concept as usize]
    }

    /// A sentence the species says, picked by `roll`.
    #[must_use]
    pub fn utterance(roll: u64) -> &'static [Concept] {
        use Concept::{
            City, Come, Crystal, Danger, Fire, Friend, Go, Greeting, Home, Knowledge, Not, Star,
            Stranger, Trade, Water, Yes,
        };
        const SENTENCES: &[&[Concept]] = &[
            &[Greeting, Stranger],
            &[Greeting, Friend],
            &[Danger, Fire],
            &[Danger, Not, Go],
            &[Water, Home],
            &[Come, City],
            &[Go, Star],
            &[Trade, Crystal],
            &[Knowledge, Star],
            &[Yes, Trade],
            &[Not, Danger],
            &[Crystal, Knowledge],
            &[Friend, Come, Home],
            &[Stranger, Go],
            &[Water, Not, Fire],
            &[Greeting],
        ];
        SENTENCES[(roll % SENTENCES.len() as u64) as usize]
    }
}

/// What a player has heard of each concept, per language.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Knowledge {
    exposures: std::collections::HashMap<(u64, Concept), u32>,
}

impl Knowledge {
    /// Hears a sentence; returns it as the player reads it now, with
    /// understood words translated and the rest in the alien tongue.
    pub fn hear(&mut self, language: u64, lang: &Language, sentence: &[Concept]) -> String {
        sentence
            .iter()
            .map(|&c| {
                let heard = self.exposures.entry((language, c)).or_insert(0);
                *heard += 1;
                if *heard >= UNDERSTOOD {
                    c.gloss()
                } else {
                    lang.word(c)
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Every `(language, concept index, times heard)`, sorted, for saving.
    #[must_use]
    pub fn entries(&self) -> Vec<(u64, u8, u32)> {
        let mut out: Vec<_> = self
            .exposures
            .iter()
            .filter_map(|(&(lang, concept), &n)| {
                let i = Concept::ALL.iter().position(|&c| c == concept)?;
                Some((lang, u8::try_from(i).ok()?, n))
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// Rebuilds from [`Knowledge::entries`]; unknown concepts are skipped.
    #[must_use]
    pub fn from_entries(entries: &[(u64, u8, u32)]) -> Self {
        let exposures = entries
            .iter()
            .filter_map(|&(lang, i, n)| Some(((lang, *Concept::ALL.get(usize::from(i))?), n)))
            .collect();
        Self { exposures }
    }

    /// Fraction of a language's concepts understood, in `[0, 1]`.
    #[must_use]
    pub fn progress(&self, language: u64) -> f32 {
        let known = Concept::ALL
            .iter()
            .filter(|&&c| {
                self.exposures
                    .get(&(language, c))
                    .is_some_and(|&n| n >= UNDERSTOOD)
            })
            .count();
        known as f32 / Concept::ALL.len() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn words_are_pronounceable_and_distinct() {
        for s in 0..30 {
            let lang = Language::generate(Seed(s));
            let words: HashSet<&str> = Concept::ALL.iter().map(|&c| lang.word(c)).collect();
            assert_eq!(words.len(), Concept::ALL.len(), "seed {s}: homonyms");
            for w in &words {
                assert!((2..=12).contains(&w.chars().count()), "seed {s}: {w}");
                assert!(
                    w.chars().all(|c| c.is_ascii_lowercase() || c == '\''),
                    "{w}"
                );
            }
        }
    }

    #[test]
    fn languages_sound_different() {
        let a = Language::generate(Seed(1));
        let b = Language::generate(Seed(2));
        assert_ne!(a.word(Concept::Greeting), b.word(Concept::Greeting));
        assert_eq!(a, Language::generate(Seed(1)));
    }

    #[test]
    fn listening_deciphers_words() {
        let lang = Language::generate(Seed(5));
        let mut k = Knowledge::default();
        let sentence = [Concept::Greeting, Concept::Stranger];
        let first = k.hear(5, &lang, &sentence);
        assert_eq!(
            first,
            format!(
                "{} {}",
                lang.word(Concept::Greeting),
                lang.word(Concept::Stranger)
            )
        );
        k.hear(5, &lang, &sentence);
        let third = k.hear(5, &lang, &sentence);
        assert_eq!(third, "hello stranger");
        assert!((k.progress(5) - 2.0 / 16.0).abs() < 1e-6);
        assert!(
            k.progress(6).abs() < 1e-6,
            "other languages are still unknown"
        );
    }

    #[test]
    fn utterances_cover_the_lexicon() {
        let used: HashSet<Concept> = (0..64)
            .flat_map(|r| Language::utterance(r).iter().copied())
            .collect();
        assert!(used.len() >= 12, "only {} concepts ever spoken", used.len());
        assert!((0..64).all(|r| !Language::utterance(r).is_empty()));
    }

    #[test]
    fn knowledge_round_trips_through_entries() {
        let lang = Language::generate(Seed(9));
        let mut k = Knowledge::default();
        k.hear(9, &lang, &[Concept::Greeting, Concept::Water]);
        k.hear(9, &lang, &[Concept::Greeting]);
        let entries = k.entries();
        assert_eq!(entries, vec![(9, 0, 2), (9, 4, 1)]);
        let back = Knowledge::from_entries(&entries);
        assert_eq!(back.entries(), entries);
        assert!((back.progress(9) - k.progress(9)).abs() < f32::EPSILON);
        assert!(Knowledge::from_entries(&[(9, 200, 5)]).entries().is_empty());
    }
}
