use super::*;

/// Where the corpus lives: this crate's own test data.
pub(super) fn corpus_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/guide-corpus/blocks")
}

/// Every documented example, page → blocks in the order the page prints
/// them.
///
/// This reads the corpus, not the guides. `scripts/dev/guide-corpus-sync.py`
/// is what extracts one from the other and, in `--check` mode, what fails
/// when they drift; it is the only thing in the project that crosses from
/// `docs/` into a crate. The gate used to `include_str!` nine guide pages
/// directly, which made this crate's test build depend on documentation and
/// forced preflight to carry a derivation mapping a changed guide back to
/// the crates that compiled it. Test data the crate owns needs neither.
///
/// Numbering counts every block on a page, flows and non-flows alike — the
/// filter below decides what to run, and `KNOWN_BROKEN` addresses blocks by
/// that number.
pub(super) fn guide_blocks() -> BTreeMap<String, Vec<String>> {
    let root = corpus_root();
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let pages = std::fs::read_dir(&root).unwrap_or_else(|e| {
        panic!(
            "reading the guide corpus at {}: {e}\nRun `python3 \
             scripts/dev/guide-corpus-sync.py` to write it from the guides.",
            root.display()
        )
    });
    for page in pages.flatten() {
        if !page.path().is_dir() {
            continue;
        }
        let name = page
            .file_name()
            .to_str()
            .expect("a corpus page name is utf-8")
            .to_string();
        let mut numbered: Vec<(usize, String)> = Vec::new();
        for block in std::fs::read_dir(page.path())
            .expect("reading a corpus page")
            .flatten()
        {
            let path = block.path();
            if path.extension().is_none_or(|e| e != "yaml") {
                continue;
            }
            // The file stem is the block's number on its page, and the
            // order they run in has to be that order rather than the
            // directory's: `10.yaml` sorts before `2.yaml` as text.
            let n: usize = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| panic!("corpus block {} is not numbered", path.display()));
            numbered.push((
                n,
                std::fs::read_to_string(&path).expect("reading a corpus block"),
            ));
        }
        numbered.sort_by_key(|(n, _)| *n);
        // The numbers are the page's block indices, so a gap means the
        // corpus lost one and every KNOWN_BROKEN entry after it now points
        // at the wrong example.
        for (i, (n, _)) in numbered.iter().enumerate() {
            assert_eq!(
                *n,
                i + 1,
                "corpus page {name} jumps from block {} to {n} — re-run \
                 guide-corpus-sync.py",
                i
            );
        }
        out.insert(name, numbered.into_iter().map(|(_, b)| b).collect());
    }
    assert!(
        out.len() >= 9,
        "only {} corpus pages found — the corpus is missing or partly \
         written; run `python3 scripts/dev/guide-corpus-sync.py`",
        out.len()
    );
    out
}

/// A block carrying its own flow header runs as-is; a bare step list
/// gets the header a reader would put around it.
pub(super) fn as_flow(block: &str) -> String {
    let is_separator = |l: &str| {
        l.strip_prefix("---")
            .is_some_and(|rest| rest.trim_start().is_empty() || rest.trim_start().starts_with('#'))
    };
    if block.lines().any(is_separator) {
        block.to_string()
    } else {
        format!("appId: com.example.app\n---\n{block}")
    }
}

/// Is this block a flow at all? Config-file shapes (sims.json,
/// `.smix/config.yaml`) live in the same guides and are not the
/// parser's jurisdiction.
pub(super) fn looks_like_a_flow(block: &str) -> bool {
    // `smix script` files are also yaml lists of steps, and 05-cli
    // shows one. Its entries carry `cmd:`, which no flow verb does.
    if block.lines().any(|l| l.trim_start().starts_with("cmd:")) {
        return false;
    }
    // Node rosters (`smix run --nodes`, 05-cli) are yaml lists too;
    // their entries carry `host:`, which no flow step does.
    if block.lines().any(|l| l.trim_start().starts_with("host:")) {
        return false;
    }
    block.contains("- ") || block.contains("appId:")
}

/// The fixture registry 06-fixtures tells the reader to write, read
/// out of the guide itself.
///
/// The `- fixture:` example one block below it names an id, and a
/// registry hand-written here would be a second copy of that block that
/// nothing keeps in step. Loading the printed one means the example and
/// the registry it depends on are checked together — if the guide
/// renames the fixture in one place, this stops resolving.
fn guide_registry() -> smix_fixture::FixtureRegistry {
    // Derived from the jsonc block in 06-fixtures by guide-corpus-sync.py,
    // so the `- fixture:` example and the registry its id comes out of are
    // checked together. It is a file already, and a read-only one, so both
    // arms of the corpus can load it concurrently — the previous reader
    // extracted the block and wrote a per-process temp file to avoid one
    // arm reading what the other was still writing.
    let path = corpus_root()
        .parent()
        .expect("the corpus root has a parent")
        .join("derived/fixture-registry.json");
    smix_fixture::FixtureRegistry::load(&path).unwrap_or_else(|e| {
        panic!(
            "loading the registry printed in 06-fixtures from {}: {e}\nRun \
             `python3 scripts/dev/guide-corpus-sync.py`.",
            path.display()
        )
    })
}

/// A log tail already carrying the signal the guide's registry waits
/// for.
///
/// `- fixture:` fires a chip and then blocks until a line matching the
/// declared regex appears. On a real run that line comes from the app;
/// here it is put there in advance, because the question is whether the
/// example is well-formed, not whether some app emits the line. Without
/// it the example spends its 8s timeout and reports a failure that says
/// nothing.
fn guide_metro_tail() -> smix_metro_log::MetroLogTail {
    let tail = smix_metro_log::MetroLogTail::new();
    tail.push(
        smix_metro_log::LogLevel::Info,
        "[qa] search-history primed count=5".to_string(),
    );
    // the line the guide's `expect: signal` example waits for, as the app writes it
    tail.push(
        smix_metro_log::LogLevel::Info,
        "Insight: dev-mutate handled: push".to_string(),
    );
    tail
}

/// What happened when an example was actually run.
#[derive(Debug)]
pub(super) enum Verdict {
    /// Reached the device calls listed.
    Reached(Vec<MockCall>),
    /// The runtime refused it before any device call — a parse error, an
    /// unsupported verb, a step that failed on its own terms.
    Refused(String),
}

/// Parse an example and run it against the mock, reporting what it
/// reached.
///
/// The AI tier is force-enabled for its own page: refusing those verbs
/// at parse time unless deliberately turned on is a promise
/// 10-ai-assertions makes, and its examples are written for a reader
/// who has turned it on.
pub(super) fn run_example(page: &str, block: &str) -> Verdict {
    let flow = {
        smix_adapter_maestro::set_ai_assertions_override(Some(page == "10-ai-assertions"));
        let parsed = smix_adapter_maestro::parse_flow_yaml(&as_flow(block));
        smix_adapter_maestro::set_ai_assertions_override(None);
        match parsed {
            Ok(f) => f,
            Err(e) => return Verdict::Refused(format!("parse: {e}")),
        }
    };
    let mut app = MockApp::default();
    never_visible_targets(&flow.steps, &mut app.absent);
    let base =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/guide-corpus/flows");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let outcome = rt.block_on(async {
        // the variable the guide's `secret:` example names, as a caller exports it
        let env = [("E2E_PASSWORD".to_string(), "guide-secret".to_string())].into();
        let mut adapter = smix_adapter_maestro::Adapter::new(&app, base)
            .with_fixture_registry(guide_registry())
            .with_metro_tail(guide_metro_tail())
            .with_env(env);
        let mut whole = flow.clone();
        // a step at a time, so the screen is set for each of the example's own
        for step in &flow.steps {
            for step in [Some(step.clone()), unconditional(step)]
                .into_iter()
                .flatten()
            {
                app.screen.set_for(&step);
                whole.steps = vec![step.clone()];
                adapter.run(&whole).await?;
                app.screen.refuse_unentered(&step);
            }
        }
        Ok::<(), smix_adapter_maestro::RunError>(())
    });
    remove_artifacts(&flow);
    match outcome {
        Ok(()) => Verdict::Reached(app.calls.lock().expect("mock lock").clone()),
        Err(e) => Verdict::Refused(format!("run: {e}")),
    }
}

/// `step` without its `when:`, where it has one. The mock answers a condition
/// one way, and what stands under it is judged whichever way that is.
pub(super) fn unconditional(
    step: &smix_adapter_maestro::Step,
) -> Option<smix_adapter_maestro::Step> {
    use smix_adapter_maestro::Step;
    let mut step = step.clone();
    let when = match &mut step {
        Step::RunFlowInline(block) => &mut block.when,
        Step::RunFlowConditional(block) => &mut block.when,
        _ => return None,
    };
    when.take().map(|_| step)
}

/// Delete what an example wrote.
///
/// `takeScreenshot: "step5.png"` resolves against the working
/// directory, which is right for a reader running `smix run` from their
/// project and wrong for a test: running the corpus left a stray
/// `step5.png` in the crate. The paths come from the parsed flow rather
/// than a list here, so an example that starts writing somewhere new is
/// cleaned up without anyone remembering to add it.
fn remove_artifacts(flow: &smix_adapter_maestro::Flow) {
    for step in &flow.steps {
        let path = match step {
            smix_adapter_maestro::Step::TakeScreenshot(
                smix_adapter_maestro::TakeScreenshotArgs { path: Some(p), .. },
            ) => p,
            smix_adapter_maestro::Step::StartRecording(
                smix_adapter_maestro::StartRecordingArgs { path },
            ) => path,
            _ => continue,
        };
        let _ = std::fs::remove_file(path);
        // write_yaml_output appends an extension when the yaml path has
        // none, so the file on disk may not be the name in the yaml.
        if !std::path::Path::new(path)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            let _ = std::fs::remove_file(format!("{path}.png"));
        }
    }
}

/// Examples this gate cannot judge, and why.
///
/// It used to hold two kinds: guides printing something the code
/// refuses, and examples whose outcome depends on what is on screen.
/// The first kind is empty now — every documented example that could
/// be judged, runs — so what remains is the second, and the type says
/// so rather than keeping a distinction nothing uses. A future defect
/// that has to be listed here re-introduces it deliberately.
///
/// Listing rather than simply going red keeps the gate wired: a red
/// gate that has to stay red until the last finding closes is a gate
/// nobody runs. The list stays honest in both directions — an unlisted
/// break fails, and so does a listed example that starts working.
pub(super) const KNOWN_BROKEN: &[(&str, usize, &str)] = &[
    (
        "02-yaml-reference",
        18,
        "setEnvironment reads, sets and puts back a real device's settings \
         and keeps the values in this machine's ledger; a mock has neither, \
         and a test must not write the machine's ledger.",
    ),
    (
        "10-ai-assertions",
        1,
        "assertCondition asks a vision model about the screen. The judge \
         runs; it is looking at a 1x1 pixel.",
    ),
    (
        "10-ai-assertions",
        2,
        "extractWithAI reads fields off the screen, then asserts on what \
         it read. Same 1x1 pixel.",
    ),
];

pub(super) fn known_broken(page: &str, block: usize) -> Option<&'static str> {
    KNOWN_BROKEN
        .iter()
        .find(|(p, b, _)| *p == page && *b == block)
        .map(|(_, _, why)| *why)
}
