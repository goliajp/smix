//! What a cleanup could not close or put back: how many, and whose the
//! first one was. A failure built from several takes the cause of the
//! first that failed.

use smix_error::Cause;

/// How many failed, and the party of the first (`None` inside when it
/// names none); nothing failed while `first` is `None`.
#[derive(Debug, Default)]
pub(crate) struct Failures {
    count: usize,
    first: Option<Option<Cause>>,
}

impl Failures {
    /// One more that failed, for `party`.
    pub(crate) fn add(&mut self, party: Option<Cause>) {
        self.count += 1;
        self.first.get_or_insert(party);
    }

    pub(crate) fn count(&self) -> usize {
        self.count
    }

    /// The party of the first that failed; `None` when nothing did.
    pub(crate) fn first(&self) -> Option<Option<Cause>> {
        self.first
    }

    /// These, then `later`'s: the first of these decides when there is one.
    pub(crate) fn then(self, later: Failures) -> Failures {
        Failures {
            count: self.count + later.count,
            first: self.first.or(later.first),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_failure_decides_and_every_one_is_counted() {
        let mut named = Failures::default();
        assert_eq!(named.first(), None);
        named.add(Some(Cause::Host));
        named.add(None);
        assert_eq!((named.count(), named.first()), (2, Some(Some(Cause::Host))));
        let mut unnamed = Failures::default();
        unnamed.add(None);
        unnamed.add(Some(Cause::Host));
        assert_eq!(unnamed.first(), Some(None));
        let both = unnamed.then(named);
        assert_eq!((both.count(), both.first()), (4, Some(None)));
        let later = Failures::default().then({
            let mut f = Failures::default();
            f.add(Some(Cause::Flow));
            f
        });
        assert_eq!((later.count(), later.first()), (1, Some(Some(Cause::Flow))));
    }
}
