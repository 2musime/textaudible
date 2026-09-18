//! Synthesis cache (SRS FR-2.5).
//!
//! Keyed on a hash of (text as it will be spoken, voice, speed). Re-rendering a
//! script after editing one line must not re-synthesise the other 199, and at
//! RTF 0.367 that is the difference between seconds and minutes.
//!
//! The key uses the text *after* lexicon and normalisation, so two inputs that
//! sound identical share an entry, and adding a lexicon entry correctly
//! invalidates every line it touches.
//!
//! In memory only. Persisting audio would put synthesised user content on disk
//! in files the user never asked for, which C5 forbids; the audio is also large
//! relative to the cost of regenerating it.

use crate::engine::Audio;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// Identifies one synthesis result.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey(u64);

impl CacheKey {
    /// `spoken` must be the final text handed to the engine.
    pub fn new(spoken: &str, voice: &str, speed: f32) -> Self {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        spoken.hash(&mut h);
        voice.hash(&mut h);
        // f32 is not Hash, and bit-equality is the right comparison here: two
        // speeds that differ in the last bit are different renders.
        speed.to_bits().hash(&mut h);
        Self(h.finish())
    }
}

/// Bounded cache with least-recently-used eviction.
///
/// Bounded because audio is large: a 200-line script at ~3 s per line is
/// roughly 29 MB of f32 samples, and a long session would otherwise grow
/// without limit (NFR-1.8 forbids monotonic growth).
pub struct SynthesisCache {
    entries: HashMap<CacheKey, (Audio, u64)>,
    /// Monotonic counter standing in for a clock; only ordering matters.
    tick: u64,
    max_entries: usize,
    hits: u64,
    misses: u64,
}

impl SynthesisCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            tick: 0,
            max_entries: max_entries.max(1),
            hits: 0,
            misses: 0,
        }
    }

    pub fn get(&mut self, key: &CacheKey) -> Option<Audio> {
        self.tick += 1;
        let tick = self.tick;
        match self.entries.get_mut(key) {
            Some((audio, last_used)) => {
                *last_used = tick;
                self.hits += 1;
                Some(audio.clone())
            }
            None => {
                self.misses += 1;
                None
            }
        }
    }

    pub fn insert(&mut self, key: CacheKey, audio: Audio) {
        self.tick += 1;
        if self.entries.len() >= self.max_entries && !self.entries.contains_key(&key) {
            self.evict_oldest();
        }
        self.entries.insert(key, (audio, self.tick));
    }

    fn evict_oldest(&mut self) {
        if let Some(oldest) = self
            .entries
            .iter()
            .min_by_key(|(_, (_, used))| *used)
            .map(|(k, _)| k.clone())
        {
            self.entries.remove(&oldest);
        }
    }

    /// Called when the lexicon changes: entries keyed on the old pronunciation
    /// would otherwise keep serving stale audio.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn stats(&self) -> (u64, u64) {
        (self.hits, self.misses)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audio(n: usize) -> Audio {
        Audio {
            samples: vec![0.5; n],
        }
    }

    #[test]
    fn identical_inputs_share_a_key() {
        assert_eq!(
            CacheKey::new("hello", "af_heart", 1.0),
            CacheKey::new("hello", "af_heart", 1.0)
        );
    }

    #[test]
    fn every_field_participates_in_the_key() {
        let base = CacheKey::new("hello", "af_heart", 1.0);
        assert_ne!(base, CacheKey::new("hellO", "af_heart", 1.0));
        assert_ne!(base, CacheKey::new("hello", "am_michael", 1.0));
        assert_ne!(base, CacheKey::new("hello", "af_heart", 1.25));
    }

    #[test]
    fn a_hit_returns_the_stored_audio() {
        let mut c = SynthesisCache::new(4);
        let k = CacheKey::new("x", "v", 1.0);
        assert!(c.get(&k).is_none());
        c.insert(k.clone(), audio(10));
        assert_eq!(c.get(&k).map(|a| a.samples.len()), Some(10));
        assert_eq!(c.stats(), (1, 1));
    }

    #[test]
    fn eviction_removes_the_least_recently_used() {
        let mut c = SynthesisCache::new(2);
        let (a, b, d) = (
            CacheKey::new("a", "v", 1.0),
            CacheKey::new("b", "v", 1.0),
            CacheKey::new("d", "v", 1.0),
        );
        c.insert(a.clone(), audio(1));
        c.insert(b.clone(), audio(1));
        // Touch `a` so `b` becomes the least recently used.
        let _ = c.get(&a);
        c.insert(d.clone(), audio(1));

        assert_eq!(c.len(), 2);
        assert!(c.get(&a).is_some(), "recently used entry was evicted");
        assert!(c.get(&d).is_some(), "newest entry missing");
        assert!(c.get(&b).is_none(), "least recently used should have gone");
    }

    #[test]
    fn reinserting_an_existing_key_does_not_evict() {
        let mut c = SynthesisCache::new(2);
        let a = CacheKey::new("a", "v", 1.0);
        let b = CacheKey::new("b", "v", 1.0);
        c.insert(a.clone(), audio(1));
        c.insert(b.clone(), audio(1));
        c.insert(a.clone(), audio(2));
        assert_eq!(c.len(), 2);
        assert!(
            c.get(&b).is_some(),
            "unrelated entry was evicted on overwrite"
        );
    }

    #[test]
    fn clear_drops_everything() {
        let mut c = SynthesisCache::new(4);
        c.insert(CacheKey::new("a", "v", 1.0), audio(1));
        c.clear();
        assert!(c.is_empty());
    }

    #[test]
    fn capacity_is_never_zero() {
        let mut c = SynthesisCache::new(0);
        let k = CacheKey::new("a", "v", 1.0);
        c.insert(k.clone(), audio(1));
        assert!(
            c.get(&k).is_some(),
            "a zero capacity must still hold one entry"
        );
    }

    #[test]
    fn memory_does_not_grow_without_bound() {
        // NFR-1.8: no monotonic growth across a long session.
        let mut c = SynthesisCache::new(8);
        for i in 0..500 {
            c.insert(CacheKey::new(&format!("line {i}"), "v", 1.0), audio(100));
        }
        assert_eq!(c.len(), 8);
    }
}
