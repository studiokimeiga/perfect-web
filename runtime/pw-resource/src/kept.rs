//! **The values a runtime keeps, and how many of them** (ADR-0460).
//!
//! One is kept for each key asked for, and a visitor chooses keys: a public
//! query's arguments come from an address. Past [`Most`] the least recently
//! used go. That loses nothing but time: the next reader's asks the origin.
//! What tells a reader of a change is by resource ([`crate::Resources::epoch`])
//! and never by what is here.

use std::collections::HashMap;

use crate::{Key, Millis, Privacy};

/// **How many values are kept, and how many bytes of them, at most.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Most {
    pub entries: usize,
    pub bytes: usize,
}

impl Most {
    pub const ANY: Most = Most {
        entries: usize::MAX,
        bytes: usize::MAX,
    };

    /// What is left once room is made: an eighth is free then, so that the
    /// next few thousand need not look again.
    fn with_room(self) -> Most {
        Most {
            entries: self.entries - self.entries / 8,
            bytes: self.bytes - self.bytes / 8,
        }
    }
}

/// What an entry takes beside its key and its value, near enough.
const BESIDE: usize = 128;

#[derive(Debug, Clone)]
pub(crate) struct Entry<V> {
    pub value: V,
    pub stored_at: Millis,
    pub privacy: Privacy,
    /// Past its freshness whatever the clock says, and kept (ADR-0177).
    pub expired: bool,
}

struct One<V> {
    entry: Entry<V>,
    bytes: usize,
    /// Its last use: which it was of all, and when.
    used: u64,
    used_at: Millis,
}

/// The values kept, each counted as it comes and goes.
pub(crate) struct Kept<V> {
    by: HashMap<Key, One<V>>,
    bytes: usize,
    uses: u64,
    most: Most,
    weigh: fn(&V) -> usize,
}

impl<V> Kept<V> {
    pub fn new(most: Most, weigh: fn(&V) -> usize) -> Kept<V> {
        Kept {
            by: HashMap::new(),
            bytes: 0,
            uses: 0,
            most,
            weigh,
        }
    }

    pub fn get(&self, key: &Key) -> Option<&Entry<V>> {
        self.by.get(key).map(|one| &one.entry)
    }

    /// `key`'s value was given to a reader, at `now`.
    pub fn used(&mut self, key: &Key, now: Millis) {
        self.uses += 1;
        if let Some(one) = self.by.get_mut(key) {
            one.used = self.uses;
            one.used_at = now;
        }
    }

    /// **`key`'s value kept, and room made for it** where more is kept than
    /// may be. One that `is_held` says is being read stays. A value that would
    /// alone take the room that is made is not kept, nor the one before it.
    pub fn insert(
        &mut self,
        key: Key,
        entry: Entry<V>,
        now: Millis,
        is_held: impl Fn(&Key) -> bool,
    ) {
        self.remove(&key);
        let texts = key.resource.len() + key.key.len();
        let bytes = BESIDE + texts + (self.weigh)(&entry.value);
        if bytes > self.most.bytes / 8 {
            return;
        }
        self.uses += 1;
        self.bytes += bytes;
        let one = One {
            entry,
            bytes,
            used: self.uses,
            used_at: now,
        };
        self.by.insert(key, one);
        if self.is_past(self.most) {
            self.make_room(is_held);
        }
    }

    fn is_past(&self, most: Most) -> bool {
        self.by.len() > most.entries || self.bytes > most.bytes
    }

    fn make_room(&mut self, is_held: impl Fn(&Key) -> bool) {
        let enough = self.most.with_room();
        let mut oldest: Vec<(u64, Key)> = (self.by.iter())
            .filter(|(key, one)| one.used != self.uses && !is_held(key))
            .map(|(key, one)| (one.used, key.clone()))
            .collect();
        oldest.sort_by_key(|(used, _)| *used);
        for (_, key) in oldest {
            if !self.is_past(enough) {
                break;
            }
            self.remove(&key);
        }
    }

    /// What `forget` names of what no one was given since `before`.
    pub fn forget_unused(&mut self, before: Millis, mut forget: impl FnMut(&Key) -> bool) {
        let unused: Vec<Key> = (self.by.iter())
            .filter(|(key, one)| one.used_at <= before && forget(key))
            .map(|(key, _)| key.clone())
            .collect();
        for key in &unused {
            self.remove(key);
        }
    }

    pub fn remove(&mut self, key: &Key) {
        if let Some(one) = self.by.remove(key) {
            self.bytes -= one.bytes;
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&Key, &Entry<V>) -> bool) {
        let mut bytes = self.bytes;
        self.by.retain(|key, one| {
            let is_kept = keep(key, &one.entry);
            if !is_kept {
                bytes -= one.bytes;
            }
            is_kept
        });
        self.bytes = bytes;
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Key, &Entry<V>)> {
        self.by.iter().map(|(key, one)| (key, &one.entry))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&Key, &mut Entry<V>)> {
        self.by.iter_mut().map(|(key, one)| (key, &mut one.entry))
    }

    pub fn keys(&self) -> impl Iterator<Item = &Key> {
        self.by.keys()
    }

    pub fn len(&self) -> usize {
        self.by.len()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}
