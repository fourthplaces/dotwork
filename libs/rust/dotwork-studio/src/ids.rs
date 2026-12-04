//! Identities that never repeat: the canvas instance an undo step or activity entry acts on, and the
//! UUID strings activity entries are listed by.

use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

/// One canvas object, as opposed to its board id (`"c3"`). A closed canvas keeps its instance while an
/// undo step or activity entry can bring it back; a new canvas never gets an old instance, even when
/// a board hands out an id it used before (a board file read again). Revert and undo act only on the
/// instance they recorded, so they never touch a different canvas that has the same id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CanvasInstanceId(u64);

impl CanvasInstanceId {
    pub(crate) fn fresh() -> CanvasInstanceId {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        CanvasInstanceId(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for CanvasInstanceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "instance-{}", self.0)
    }
}

/// 64 random bits from the standard library's randomly keyed SipHash (no extra dependency).
pub(crate) fn random_u64() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    hasher.finish()
}

/// A version 4 UUID in Foundation's `uuidString` form (upper case).
pub(crate) fn uuid_v4() -> String {
    let high = (random_u64() & 0xffff_ffff_ffff_0fff) | 0x0000_0000_0000_4000;
    let low = (random_u64() & 0x3fff_ffff_ffff_ffff) | 0x8000_0000_0000_0000;
    format!(
        "{:08X}-{:04X}-{:04X}-{:04X}-{:012X}",
        high >> 32,
        (high >> 16) & 0xffff,
        high & 0xffff,
        low >> 48,
        low & 0xffff_ffff_ffff
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instances_and_uuids_are_unique() {
        assert_ne!(CanvasInstanceId::fresh(), CanvasInstanceId::fresh());
        let a = uuid_v4();
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
        assert!(matches!(&a[19..20], "8" | "9" | "A" | "B"), "{a}");
        assert_ne!(a, uuid_v4());
    }
}
