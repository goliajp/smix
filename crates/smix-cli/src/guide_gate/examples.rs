use super::*;

/// N1 — every command that dials the runner can reach the registry
/// rung the ladder in `05-cli` documents.
///
/// The page's §Environment-variable precedence says flag, then env,
/// then registry, then default. `smix run` had all four: its
/// `--runner-port` carries `env = "SMIX_RUNNER_PORT"`, so clap merges
/// the env rung before `run_port` sees it, and `--device` is what
/// indexes the registry. The single-shot verbs had flag and env and
/// then stopped — nothing on them named a device, so there was no key
/// to look a `runnerPort` up under, and in a workspace with a sim
/// registered on 22088 `smix tap` dialled 22087 while `smix run`
/// dialled 22088.
///
/// Asked of the clap tree rather than of a list written here, because
/// the first version of this probe asserted `run_port` had no env rung
/// — read off the function signature, without following the `env =`
/// attribute on the argument feeding it. It was wrong, and it was the
/// fifth record of its kind to be wrong that week.
#[test]
fn every_runner_dialling_command_can_reach_the_registry() {
    use clap::CommandFactory;
    let cli = crate::Cli::command();

    // Which commands dial the runner: the ones that take a port.
    // Derived, so a new verb of the same shape is covered on the day it
    // lands rather than when someone remembers to add it.
    let mut blind: Vec<String> = Vec::new();
    let mut checked = 0usize;
    fn walk(cmd: &clap::Command, path: &str, checked: &mut usize, out: &mut Vec<String>) {
        let here = if path.is_empty() {
            cmd.get_name().to_string()
        } else {
            format!("{path} {}", cmd.get_name())
        };
        let args: Vec<&clap::Arg> = cmd.get_arguments().collect();
        if args.iter().any(|a| a.get_id() == "port") {
            *checked += 1;
            let indexes_registry = args
                .iter()
                .any(|a| matches!(a.get_id().as_str(), "device" | "udid" | "alias"));
            if !indexes_registry {
                out.push(here.clone());
            }
        }
        for sub in cmd.get_subcommands() {
            walk(sub, &here, checked, out);
        }
    }
    walk(&cli, "", &mut checked, &mut blind);

    assert!(
        checked >= 8,
        "only {checked} commands take a `--runner-port` — the single-shot verbs \
         were renamed or restructured and this would pass by knowing \
         nothing"
    );
    assert!(
        blind.is_empty(),
        "{} runner-dialling commands cannot name a device, so the \
         registry rung of the documented ladder is unreachable from \
         them:\n  {}",
        blind.len(),
        blind.join("\n  ")
    );

    // The other half of the page's claim, and the shape the fix copies:
    // `smix run` reaches env through clap and the registry through
    // `--device`.
    let run = cli
        .get_subcommands()
        .find(|c| c.get_name() == "run")
        .expect("`smix run` still exists");
    let runner_port = run
        .get_arguments()
        .find(|a| a.get_id() == "runner_port")
        .expect("`smix run --runner-port` still exists");
    assert_eq!(
        runner_port.get_env().and_then(|e| e.to_str()),
        Some("SMIX_RUNNER_PORT"),
        "`smix run` lost its env rung — the ladder is short again, at \
         the other end"
    );
    assert!(
        run.get_arguments().any(|a| a.get_id() == "device"),
        "`smix run --device` is gone — it is what indexes the registry"
    );
}

/// N2 — the Android launch activity a reader configures reaches the
/// device.
///
/// `apps.yaml` takes `activity:`, and 08-cookbook shows it being set. For a long time
/// resolution then used the package alone and the Kotlin runner started
/// `<pkg>/.MainActivity` regardless — the field was read, defaulted,
/// carried as far as `ResolvedApp::Android`, and dropped. Asked
/// behaviourally: run a flow whose app config names a different
/// activity, and look for that activity in what reached the device.
#[test]
fn a_configured_launch_activity_reaches_the_device() {
    let cfg = smix_adapter_maestro::AppsConfig::from_yaml(
        "apps:\n  demoApp:\n    android:\n      package: com.example.app\n      activity: .NotMainActivity\n",
    )
    .expect("apps config parses");
    let mut flow = smix_adapter_maestro::parse_flow_yaml("app: demoApp\n---\n- launchApp\n")
        .expect("flow parses");
    smix_adapter_maestro::resolve_app_into_flow(&mut flow, &cfg, smix_driver::Platform::Android)
        .expect("resolve");

    let app = MockApp::default();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    rt.block_on(async {
        let mut adapter = smix_adapter_maestro::Adapter::new(
            &app,
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        );
        adapter.run(&flow).await.expect("run");
    });
    let trace: Vec<String> = app
        .calls
        .lock()
        .expect("mock lock")
        .iter()
        .map(MockCall::describe)
        .collect();
    assert!(
        trace.iter().any(|c| c.contains(".NotMainActivity")),
        "the configured activity reaches nothing — it is read from the \
         yaml, defaulted, and dropped before anything is dialled. \
         Trace: {trace:?}"
    );
}

/// N3 — the route 04-actions names for the default tap is the route it
/// takes.
///
/// The page used to describe this backwards in three ways at once: that
/// the default tap goes through `/tap-by-id` when the element has an
/// identifier, that `/tap-by-id` dispatches via IOHID
/// `_XCT_synthesizeEvent`, and that there is a Path A / Path B fallback
/// between them. `IosDriver::tap` fetches the tree, resolves host-side
/// and calls `/tap-at-norm-coord`, which is `coordinate(…).tap()` — the
/// Apple native event chain. `/tap-by-id` is `XCUIElement.tap()`, the
/// XCTest gesture-recogniser chain, and is reached only by
/// `dispatch: xcui` and the runtime's modal/tab id whitelist.
/// `_XCT_synthesizeEvent` belongs to `dispatch: daemonProxy`.
///
/// Two halves, because either alone can drift: the trace says which
/// route the example takes, and the page has to name that one.
#[test]
fn the_default_tap_takes_the_route_its_page_names() {
    let block = block_containing("04-actions", "home-increment-btn");
    let Verdict::Reached(calls) = run_example("04-actions", &block) else {
        panic!("the default-tap example no longer reaches a route at all");
    };
    let by_id = calls
        .iter()
        .any(|c| matches!(c, MockCall::TapXcui(_) | MockCall::TapWithMode(..)));
    assert!(
        !by_id,
        "the default tap took a runner-side route — the page describes \
         a host-side resolve. Trace: {:?}",
        calls.iter().map(MockCall::describe).collect::<Vec<_>>()
    );
    // What the page *says* about that route is checked by fact-scan,
    // which reads prose. This asks the behavioural half of the same
    // question: the example takes a host-side resolve.
}

/// P1 — `dispatch: daemonProxy` with an `id`, the pairing 04-actions
/// has printed since it was written and the driver refused on every
/// call until 2026-07-22.
#[test]
fn the_daemon_proxy_id_example_is_admissible() {
    let block = block_containing("04-actions", "dispatch: daemonProxy");
    let Verdict::Reached(calls) = run_example("04-actions", &block) else {
        panic!("the daemonProxy example no longer reaches a route");
    };
    let taps: Vec<&Selector> = calls
        .iter()
        .filter_map(|c| match c {
            MockCall::TapWithMode(s, smix_sdk::TapMode::DaemonProxySynthesize) => Some(s),
            _ => None,
        })
        .collect();
    assert!(
        !taps.is_empty(),
        "the example stopped routing through POST /tap — it is the \
         daemonProxy path or it is not this example"
    );
    for s in taps {
        smix_driver::require_runner_resolvable_selector(s, "/tap").unwrap_or_else(|e| {
            panic!(
                "the driver refuses the documented pairing again: {}",
                e.message
            )
        });
    }
}

/// Every node roster a guide prints parses with the roster parser.
///
/// A roster is not a flow, so the flow checks above skip it — and the
/// shape it documents changed in 11.0 (each device carries its platform)
/// with nothing to notice if the guide kept the old one. At least one
/// roster must be found: a walk that finds none is looking at nothing.
#[test]
fn every_roster_a_guide_prints_parses() {
    let mut found = 0usize;
    for (page, blocks) in guide_blocks() {
        for (i, block) in blocks.iter().enumerate() {
            let is_roster = block.trim_start().starts_with("nodes:")
                && block.lines().any(|l| l.trim_start().starts_with("host:"));
            if !is_roster {
                continue;
            }
            found += 1;
            if let Err(e) = crate::federation::parse_nodes(block) {
                panic!(
                    "{page} block {} is a roster the parser refuses: {e}\n{block}",
                    i + 1
                );
            }
        }
    }
    assert!(
        found >= 1,
        "no node roster found in the guides — the walk is looking at nothing"
    );
}

/// Print what the corpus came to.
///
/// A summary and not an assertion: everything here is checked above.
/// It exists because "the gate is green" says nothing about how much it
/// looked at, and that number is the one worth watching.
#[test]
fn summary() {
    let mut judged = 0usize;
    for (_, blocks) in guide_blocks() {
        judged += blocks.iter().filter(|b| looks_like_a_flow(b)).count();
    }
    println!(
        "guide-executability: {judged} yaml blocks judged · {} examples not \
         judged, all needing a device",
        KNOWN_BROKEN.len(),
    );
}

/// N7 — every regex 03-selectors prints is a regex.
///
/// The page said a string with regex meta characters becomes a pattern,
/// and only `|` ever did. Its own examples, `^Help$` and
/// `Row #[0-9]+`, came out of `text_to_pattern` as literals and were
/// matched with `eq_ignore_ascii_case` — no error, just an element that
/// is never found.
///
/// Widening the detection would have been worse: `Delete?` and `3.5`
/// are ordinary labels, and turning them into patterns silently
/// broadens what they match. The tagged form the wire type already
/// defined is now reachable from yaml instead, and the page shows it.
///
/// Read from the page's own examples, so changing what it prints means
/// re-reading this rather than passing on strings nobody documents.
#[test]
fn the_documented_regex_examples_are_patterns() {
    use smix_selector::Pattern;
    let blocks = guide_blocks()
        .remove("03-selectors")
        .expect("03-selectors is in the corpus");
    let regex_section = blocks
        .iter()
        .find(|b| b.contains("regex:"))
        .expect("03-selectors no longer prints an explicit regex example");
    for shown in ["^Help$", "Row #[0-9]+"] {
        assert!(
            regex_section.contains(shown),
            "03-selectors stopped printing {shown:?} as a regex example"
        );
    }
    let flow = smix_adapter_maestro::parse_flow_yaml(&as_flow(regex_section))
        .expect("the documented regex block parses");
    // The block also carries the literal example, deliberately — it is
    // the contrast the section is built around. Judge the two the page
    // presents as regexes, by the source they were written from.
    let patterns: Vec<Pattern> = flow
        .steps
        .iter()
        .filter_map(|s| match s {
            smix_adapter_maestro::Step::TapOn(smix_adapter_maestro::TapOnArgs {
                selector: smix_selector::Selector::Text { text, .. },
                ..
            }) => Some(text.clone()),
            _ => None,
        })
        .filter(|p| match p {
            Pattern::Text(t) => t.contains('[') || t.starts_with('^'),
            Pattern::Regex { regex, .. } => regex.contains('[') || regex.starts_with('^'),
        })
        .collect();
    assert_eq!(
        patterns.len(),
        2,
        "expected the two regex examples out of the block, got {patterns:?}"
    );
    for p in &patterns {
        assert!(
            matches!(p, Pattern::Regex { .. }),
            "a documented regex example parses as a literal: {p:?}"
        );
    }

    // The contrast, and the reason detection was not widened: a label
    // with punctuation in it stays a label.
    assert!(
        matches!(
            smix_adapter_maestro::text_to_pattern("Delete?"),
            Pattern::Text(_)
        ),
        "meta-character detection widened — an ordinary label is a \
         pattern now, and matches more than it says"
    );
}

/// N5 — every key 04-actions lists as available parses.
///
/// The page listed `BACK`, `POWER` and `SCREEN_LOCK`, and `KeyName` has
/// none of the three. `back` is deliberately not an alias: it was one
/// once, for Delete, and turned every `- back` step into a silent
/// backspace that reported success — navigation and keystrokes are
/// different things, and `- back` is the verb for the first.
///
/// Read from the page's own list rather than from a copy here, so
/// adding a key to the sentence without adding it to the enum fails.
#[test]
fn every_documented_key_name_parses() {
    let path = corpus_root()
        .parent()
        .expect("the corpus root has a parent")
        .join("derived/press-keys.yaml");
    let flow = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "reading {}: {e}\nThe key list is derived from the sentence in \
             04-actions by `python3 scripts/dev/guide-corpus-sync.py`.",
            path.display()
        )
    });
    let keys: Vec<&str> = flow
        .lines()
        .filter_map(|l| l.trim().strip_prefix("- pressKey: "))
        .collect();
    assert!(
        keys.len() >= 6,
        "only {} keys in the derived flow — the sentence changed shape and \
         this would pass by knowing nothing",
        keys.len()
    );
    let mut rejected = Vec::new();
    for key in &keys {
        // The runtime parses the key name, not the parser, so the
        // question has to be asked by running a step.
        if let Verdict::Refused(why) = run_example("synthetic", &format!("- pressKey: {key}\n")) {
            rejected.push(format!("{key}: {why}"));
        }
    }
    assert!(
        rejected.is_empty(),
        "04-actions lists {} keys that do not exist:\n  {}",
        rejected.len(),
        rejected.join("\n  ")
    );
}
