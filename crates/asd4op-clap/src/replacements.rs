//! Keeps the audio thread from playing a mixture of two sounds while one replaces the other,
//! value by value, on another thread. No one ever waits.

use std::sync::atomic::{AtomicU32, Ordering, fence};

/// How often the whole sound was replaced.
#[derive(Default)]
pub(crate) struct Replacements {
    begun: AtomicU32,
    ended: AtomicU32,
}

impl Replacements {
    pub(crate) fn replace(&self, replace: impl FnOnce()) {
        self.begun.fetch_add(1, Ordering::Relaxed);
        // Whoever sees one of the new values also sees that this has begun.
        fence(Ordering::Release);
        replace();
        self.ended.fetch_add(1, Ordering::Release);
    }

    /// What `read` gives, or `None` if a replacement was under way at any time meanwhile.
    pub(crate) fn read<T>(&self, read: impl FnOnce() -> T) -> Option<T> {
        let ended = self.ended.load(Ordering::Acquire);
        let result = read();
        fence(Ordering::Acquire);
        (self.begun.load(Ordering::Relaxed) == ended).then_some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_read_while_a_replacement_is_under_way() {
        let replacements = Replacements::default();
        assert_eq!(replacements.read(|| 1), Some(1));
        replacements.replace(|| {
            assert_eq!(replacements.read(|| 2), None);
            // Another thread may replace all of it at the same time.
            replacements.replace(|| ());
            assert_eq!(replacements.read(|| 3), None);
        });
        assert_eq!(replacements.read(|| 4), Some(4));
        let overtaken = replacements.read(|| replacements.replace(|| ()));
        assert_eq!(overtaken, None);
    }

    #[test]
    fn a_reader_on_another_thread_never_sees_a_mixture() {
        let replacements = Replacements::default();
        let values: [AtomicU32; 32] = Default::default();
        std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                for new in 0..20_000 {
                    replacements.replace(|| {
                        for value in &values {
                            value.store(new, Ordering::Relaxed);
                        }
                    });
                }
            });
            while !writer.is_finished() {
                let read = || values.each_ref().map(|value| value.load(Ordering::Relaxed));
                if let Some(seen) = replacements.read(read) {
                    assert_eq!(seen, [seen[0]; 32]);
                }
            }
        });
    }
}
