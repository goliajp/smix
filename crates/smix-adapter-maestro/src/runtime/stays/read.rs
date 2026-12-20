//! One reading of the screen against a `stays` condition.

use smix_driver::absence::{Look, Unread};
use smix_sdk::ExpectationFailure;

use crate::{AppLike, Condition, Shown};

/// One reading of the screen against a condition.
pub(super) struct Reading {
    pub(super) holds: bool,
    /// What was read, in words: "showed 0.56 of itself (…)".
    pub(super) said: String,
}

fn rect(r: smix_sdk::Rect) -> String {
    format!("{:.0},{:.0} {:.0}×{:.0}", r.x, r.y, r.w, r.h)
}

pub(super) async fn read_shown<A: AppLike + ?Sized>(
    app: &A,
    shown: &Shown,
) -> Result<Reading, ExpectationFailure> {
    let tree = app.tree().await?;
    let Some(node) = smix_selector_resolver::resolve_selector(&tree, &shown.selector) else {
        return Ok(Reading {
            holds: false,
            said: "was not on the screen at all".into(),
        });
    };
    let Some(f) = smix_sdk::shown_fraction(node, &tree) else {
        return Ok(Reading {
            holds: false,
            said: format!("has a frame with no area ({})", rect(node.bounds)),
        });
    };
    let part = node
        .visible_bounds
        .map_or_else(String::new, |v| format!("{} of ", rect(v)));
    Ok(Reading {
        holds: shown.bound.met_by(f),
        said: format!("showed {f:.2} of itself ({part}{})", rect(node.bounds)),
    })
}

/// One reading, or a `notVisible` look at a screen without the app.
pub(super) async fn read<A: AppLike + ?Sized>(
    app: &A,
    condition: &Condition,
) -> Result<Result<Reading, Box<Unread>>, ExpectationFailure> {
    match condition {
        Condition::Visible(s) => Ok(Ok(Reading {
            holds: app.find(s).await?,
            said: "was not on screen".into(),
        })),
        Condition::NotVisible(s) => Ok(match app.look(s).await? {
            Look::Unread(u) => Err(u),
            look => Ok(Reading {
                holds: look != Look::Seen,
                said: "was on screen".into(),
            }),
        }),
        Condition::Shown(s) => read_shown(app, s).await.map(Ok),
    }
}
