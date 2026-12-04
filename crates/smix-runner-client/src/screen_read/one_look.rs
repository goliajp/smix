//! A look asked in one round trip: the runner says in the same `/tree`
//! request whether the app in front carries a probe, while the probe's tree
//! is asked for beside it.

use smix_screen::{A11yNode, derive_roles_recursive};

use super::probe_source::probe_version_note;
use crate::{HttpRunnerClient, IncludeScope, PerceivedTree, RunnerTransportError, TreeSource};

/// `hollow=` value asking the runner to leave hollow the app the probe
/// routes would ask, and only when that app carries a probe.
const HOLLOW_IF_PROBE: &str = "@probe";

/// What the runner's `X-Smix-Probe` header says.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ProbeSaid {
    /// No probe: the tree is the whole screen.
    Absent,
    /// The app whose windows were left hollow, and its probe library.
    Present { app: String, library: String },
}

pub(super) fn probe_said(header: &str) -> Option<ProbeSaid> {
    let mut words = header.split_whitespace();
    match words.next()? {
        "absent" => Some(ProbeSaid::Absent),
        "present" => Some(ProbeSaid::Present {
            app: words.next()?.to_owned(),
            library: words.next().unwrap_or("?").to_owned(),
        }),
        _ => None,
    }
}

impl HttpRunnerClient {
    /// The screen in one round trip, or `None` when this runner cannot
    /// answer it that way and the probe was there: then the caller asks
    /// `/probe` first, as before.
    ///
    /// A runner that does not know `@probe` (iOS, an older Android) sends
    /// no header and walks the whole screen, which is the answer whenever
    /// the probe's tree did not come back beside it.
    pub(super) async fn one_look(
        &self,
        include: Option<IncludeScope>,
    ) -> Result<Option<PerceivedTree>, RunnerTransportError> {
        let named = self.target_bundle_id.as_deref();
        let endpoint = format!("/tree?hollow={HOLLOW_IF_PROBE}");
        let (screen, app_tree) = tokio::join!(
            self.json_get_headed::<A11yNode>(&endpoint, include),
            self.probe_tree(named),
        );
        let (mut screen, headers) = screen?;
        derive_roles_recursive(&mut screen);
        let said = headers
            .get("x-smix-probe")
            .and_then(|v| v.to_str().ok())
            .and_then(probe_said);
        let app_tree = app_tree.ok().flatten();
        let (app, library) = match (said, app_tree.is_some()) {
            (Some(ProbeSaid::Present { app, library }), _) => (app, library),
            (Some(ProbeSaid::Absent), _) | (None, false) => {
                smix_screen::clip_to_scrollers(&mut screen);
                self.mark_a_one_app_root(&mut screen);
                return Ok(Some(PerceivedTree {
                    source: TreeSource::Accessibility,
                    root: screen,
                }));
            }
            (None, true) => return Ok(None),
        };
        if let Some(note) = probe_version_note(Some(&library), env!("CARGO_PKG_VERSION")) {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| eprintln!("{note}"));
        }
        if named == Some(app.as_str()) {
            self.remember_probe(&app);
        }
        // present, and its tree could not be had this time: the whole
        // screen from the accessibility reader, as the serial path does
        let Some(app_tree) = app_tree else {
            return self.accessibility_tree_only(include).await.map(Some);
        };
        let mut root = smix_screen::beside_other_windows(screen, app_tree, Some(&app));
        self.mark_a_one_app_root(&mut root);
        Ok(Some(PerceivedTree {
            source: TreeSource::Semantics,
            root,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_says_absent_or_which_app_and_library() {
        assert_eq!(probe_said("absent"), Some(ProbeSaid::Absent));
        assert_eq!(
            probe_said("present dev.smix.fixture 26.16.0"),
            Some(ProbeSaid::Present {
                app: "dev.smix.fixture".into(),
                library: "26.16.0".into()
            })
        );
        assert_eq!(
            probe_said("present dev.smix.fixture"),
            Some(ProbeSaid::Present {
                app: "dev.smix.fixture".into(),
                library: "?".into()
            })
        );
        assert_eq!(probe_said("present"), None, "present names its app");
        assert_eq!(probe_said("maybe"), None);
        assert_eq!(probe_said(""), None);
    }
}
