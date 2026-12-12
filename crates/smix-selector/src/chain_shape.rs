//! Where a point may stand in a `fallback:` chain.

use crate::Selector;

/// A point that is not the chain's last layer: its index and how many layers
/// follow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointNotLast {
    /// The point's index in the chain.
    pub index: usize,
    /// How many layers follow it.
    pub after: usize,
}

impl std::fmt::Display for PointNotLast {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "fallback[{}] is a point and {} layer(s) follow it. A point is a chain's last \
             resort: it is touched only when every other layer was looked for until the \
             bound and none was there, so the layers after it could never be reached. Put \
             the point last, or drop it",
            self.index, self.after
        )
    }
}

impl std::error::Error for PointNotLast {}

/// Refuse a chain with a point anywhere but last; the layers of the one chain
/// given are looked at, not those of a chain inside it.
pub fn chain_shape(chain: &[Selector]) -> Result<(), PointNotLast> {
    match chain
        .iter()
        .position(|s| matches!(s, Selector::Point { .. }))
    {
        Some(index) if index + 1 < chain.len() => Err(PointNotLast {
            index,
            after: chain.len() - index - 1,
        }),
        Some(_) | None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Modifiers;

    #[test]
    fn a_point_is_only_taken_last() {
        let id = Selector::Id {
            id: "a".into(),
            modifiers: Modifiers::default(),
        };
        let point = Selector::Point { nx: 0.5, ny: 0.5 };
        let refused = chain_shape(&[point.clone(), id.clone(), id.clone()]).expect_err("first");
        assert_eq!(refused, PointNotLast { index: 0, after: 2 });
        assert!(
            refused
                .to_string()
                .starts_with("fallback[0] is a point and 2 layer(s) follow it."),
            "{refused}"
        );
        assert_eq!(chain_shape(&[id, point.clone()]), Ok(()));
        assert_eq!(chain_shape(&[point]), Ok(()));
    }
}
