//! Small fixed-capacity LRU cache backed by a flat `Vec` (zero external dependencies).
//!
//! Designed for small GPU bind-group caches (typically capacity `4..=32`) where linear
//! scan outperforms hashing and preserves deterministic eviction order: index `0` is the
//! least recently used entry and the last element is the most recently used entry.

/// Fixed-capacity least-recently-used cache storing entries from LRU (front) to MRU (back).
#[derive(Clone, Debug)]
pub struct LruCache<K, V> {
    entries: Vec<(K, V)>,
    capacity: usize,
}

impl<K, V> LruCache<K, V> {
    /// Creates an empty cache with capacity clamped to at least `1`.
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Vec::new(),
            capacity: capacity.max(1),
        }
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[inline]
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Iterates entries from least recently used to most recently used.
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = &(K, V)> {
        self.entries.iter()
    }

    /// Looks up an entry by key, promoting it to most recently used on hit.
    pub fn get(&mut self, key: &K) -> Option<&V>
    where
        K: PartialEq,
    {
        self.get_by(|k| k == key)
    }

    /// Looks up an entry by predicate without cloning a key, promoting it to MRU on hit.
    pub fn get_by(&mut self, mut predicate: impl FnMut(&K) -> bool) -> Option<&V> {
        let pos = self.entries.iter().position(|(k, _)| predicate(k))?;
        self.entries[pos..].rotate_left(1);
        self.entries.last().map(|(_, v)| v)
    }

    /// Looks up an entry by key without updating recency.
    pub fn peek(&self, key: &K) -> Option<&V>
    where
        K: PartialEq,
    {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn contains_key(&self, key: &K) -> bool
    where
        K: PartialEq,
    {
        self.entries.iter().any(|(k, _)| k == key)
    }

    /// Inserts or replaces `key`, promoting it to MRU and evicting the LRU entry if full.
    pub fn insert(&mut self, key: K, value: V)
    where
        K: PartialEq,
    {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries[pos].1 = value;
            self.entries[pos..].rotate_left(1);
            return;
        }
        if self.entries.len() >= self.capacity {
            self.entries.remove(0);
        }
        self.entries.push((key, value));
    }

    /// Removes and returns the value associated with `key`, if present.
    pub fn remove(&mut self, key: &K) -> Option<V>
    where
        K: PartialEq,
    {
        let pos = self.entries.iter().position(|(k, _)| k == key)?;
        Some(self.entries.remove(pos).1)
    }

    /// Returns a reference to the value for `key`, inserting `build()` on miss and evicting LRU if full.
    pub fn get_or_insert_with(&mut self, key: K, build: impl FnOnce() -> V) -> &V
    where
        K: PartialEq,
    {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries[pos..].rotate_left(1);
        } else {
            let value = build();
            if self.entries.len() >= self.capacity {
                self.entries.remove(0);
            }
            self.entries.push((key, value));
        }
        &self.entries.last().expect("LruCache capacity >= 1").1
    }

    /// Predicate-based `get_or_insert` that avoids cloning or constructing keys on cache hits.
    pub fn get_or_insert_by(
        &mut self,
        mut predicate: impl FnMut(&K) -> bool,
        build: impl FnOnce() -> (K, V),
    ) -> &V {
        if let Some(pos) = self.entries.iter().position(|(k, _)| predicate(k)) {
            self.entries[pos..].rotate_left(1);
        } else {
            let entry = build();
            if self.entries.len() >= self.capacity {
                self.entries.remove(0);
            }
            self.entries.push(entry);
        }
        &self.entries.last().expect("LruCache capacity >= 1").1
    }
}

#[cfg(test)]
mod tests {
    use super::LruCache;

    #[test]
    fn lru_eviction_mru_touch_and_clear() {
        let mut cache = LruCache::new(3);
        assert!(cache.is_empty());
        assert_eq!(cache.capacity(), 3);

        cache.insert("a", 1);
        cache.insert("b", 2);
        cache.insert("c", 3);
        assert_eq!(cache.len(), 3);

        // Touch "a" so order becomes ["b", "c", "a"].
        assert_eq!(cache.get(&"a"), Some(&1));
        assert_eq!(cache.peek(&"b"), Some(&2));
        // Inserting "d" must evict "b" (the LRU), not "a".
        cache.insert("d", 4);
        assert!(!cache.contains_key(&"b"));
        assert_eq!(cache.len(), 3);
        let keys: Vec<_> = cache.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, ["c", "a", "d"]);

        // Re-inserting existing key updates value and promotes to MRU.
        cache.insert("c", 30);
        let keys: Vec<_> = cache.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, ["a", "d", "c"]);
        assert_eq!(cache.peek(&"c"), Some(&30));

        // get_or_insert_by hits without invoking builder.
        let mut built = 0;
        let val = *cache.get_or_insert_by(|k| *k == "a", || {
            built += 1;
            ("a", 99)
        });
        assert_eq!(val, 1);
        assert_eq!(built, 0);
        let keys: Vec<_> = cache.iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, ["d", "c", "a"]);

        // Miss evicts "d".
        let val = *cache.get_or_insert_by(|k| *k == "e", || {
            built += 1;
            ("e", 5)
        });
        assert_eq!(val, 5);
        assert_eq!(built, 1);
        assert!(!cache.contains_key(&"d"));

        assert_eq!(cache.remove(&"c"), Some(30));
        assert_eq!(cache.len(), 2);

        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn lru_capacity_one_and_zero_clamp() {
        let mut cache = LruCache::new(1);
        assert_eq!(cache.capacity(), 1);
        assert_eq!(*cache.get_or_insert_with(10, || "ten"), "ten");
        let mut called = false;
        assert_eq!(
            *cache.get_or_insert_with(10, || {
                called = true;
                "wrong"
            }),
            "ten"
        );
        assert!(!called);
        assert_eq!(*cache.get_or_insert_with(20, || "twenty"), "twenty");
        assert!(!cache.contains_key(&10));
        assert_eq!(cache.len(), 1);

        let clamped: LruCache<u32, u32> = LruCache::new(0);
        assert_eq!(clamped.capacity(), 1);
    }
}
