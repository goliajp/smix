//! A runner that never answered on the port a command dialled: whose
//! failure it is, the exit code, and a phone's screen asked of its runner
//! with a runner that is not there said the way every other command says it.

use crate::CliError;
use smix_capsule::runner::ScreenshotError;
use smix_error::Cause;

/// Whose failure it is when no runner answered: nothing listens on a port
/// of the machine smix runs on, and neither the device nor the app was
/// asked anything.
pub(crate) const CAUSE: Cause = Cause::Host;

/// Print the failure of a command no runner answered, with how to start
/// one on the device the command named, and give its exit code, 6. Only
/// `CliError::NoRunnerAnswered` and `CliError::RunnerHungUp` end here: the
/// code is read from the type of the error, and no sentence can ask for it.
pub(crate) fn exit(error: &str) -> std::process::ExitCode {
    let start = super::start_for_the_named_device()
        .map(|command| format!("\n  start it with: {command}"))
        .unwrap_or_default();
    eprintln!("error: {error}{start}");
    std::process::ExitCode::from(6)
}

/// The screen of the phone whose runner is on `port`.
pub(crate) fn phone_screen(port: u16) -> Result<Vec<u8>, CliError> {
    smix_capsule::runner::screenshot(port).map_err(|e| match e {
        // nothing listens on that port of this machine
        ScreenshotError::NoRunner { .. } => CliError::no_runner_answered(e.to_string()),
        ScreenshotError::Refused { .. }
        | ScreenshotError::Empty
        | ScreenshotError::Truncated(_) => screen_not_given(&e),
    })
}

/// A runner that answered and gave no picture of the screen.
fn screen_not_given(e: &ScreenshotError) -> CliError {
    let said = e.to_string();
    match e {
        ScreenshotError::NoRunner { .. } => CliError::no_runner_answered(said),
        // smix's own runner said the picture was taken and sent none
        ScreenshotError::Empty => CliError::said(Cause::Smix, said),
        ScreenshotError::Refused { .. } => CliError::unjudged(
            "a typed reason from the runner for the status it answered the screenshot request with",
            said,
        ),
        ScreenshotError::Truncated(_) => CliError::unjudged(
            "whether the runner closed the connection or this machine stopped waiting for the body",
            said,
        ),
    }
}

/// A port nobody listens on, held by a connected socket until this process
/// ends: one only given back can be the next test's a moment later.
#[cfg(test)]
pub(crate) fn a_closed_port() -> u16 {
    let peer = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let held = std::net::TcpStream::connect(peer.local_addr().unwrap()).unwrap();
    let port = held.local_addr().unwrap().port();
    Box::leak(Box::new((peer, held)));
    port
}

#[cfg(test)]
mod tests {
    use super::a_closed_port;
    use smix_runner_client::RunnerTransportError;

    /// Each way the real client and the SDK meet a port nothing listens on
    /// ends in the one type the exit code is read from.
    #[tokio::test]
    async fn every_way_the_client_says_no_runner_answered_is_the_one_type() {
        let client = smix_runner_client::HttpRunnerClient::new(a_closed_port());
        let probed = client
            .ensure_reachable()
            .await
            .expect_err("nothing listens there");
        let asked = client.display().await.expect_err("nothing listens there");
        let mut typed = 0;
        for e in [probed, asked] {
            assert!(
                matches!(e, RunnerTransportError::Unreachable { .. }),
                "a runner that never answered is another type: {e:?}"
            );
            assert!(smix_driver::no_runner_answered(&e), "{e:?}");
            assert!(
                matches!(
                    crate::CliError::runner(&e, e.to_string()),
                    crate::CliError::NoRunnerAnswered { .. }
                ),
                "{e:?}"
            );
            typed += 1;
        }
        let connected = match smix_sdk::App::connect_to_runner(a_closed_port(), None).await {
            Ok(_) => panic!("nothing listens there"),
            Err(e) => e,
        };
        assert!(connected.no_runner_answered, "{connected}");
        typed += 1;
        assert_eq!(typed, 3);
    }

    #[test]
    fn a_runner_that_answered_is_not_one_that_never_did_whatever_its_words() {
        // the body carries the words a runner that never answered is said in
        let refused = RunnerTransportError::NonSuccessStatus {
            endpoint: "/hide-keyboard".into(),
            status: 500,
            body: format!("{} this port", smix_runner_client::NEVER_ANSWERED),
        };
        assert!(!smix_driver::no_runner_answered(&refused), "{refused}");
        let said = refused.to_string();
        assert!(said.contains(smix_runner_client::NEVER_ANSWERED), "{said}");
        let error = crate::CliError::runner(&refused, said);
        assert!(
            matches!(error, crate::CliError::Failed { .. }),
            "a sentence asked for exit 6: {error:?}"
        );
    }

    /// A runner that answers each of `times` connections with `answer`.
    fn answering(answer: &'static [u8], times: usize) -> u16 {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..times {
                let (mut stream, _) = listener.accept().unwrap();
                let mut asked = [0u8; 512];
                let _ = stream.read(&mut asked);
                stream.write_all(answer).unwrap();
            }
        });
        port
    }

    #[test]
    fn a_runner_that_gave_no_picture_says_whose_failure_it_is() {
        use smix_capsule::runner::ScreenshotError;
        use smix_error::Cause;
        let rows: [(&[u8], Cause, &str); 2] = [
            (
                b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n",
                Cause::Smix,
                "the runner answered 200 with an empty body",
            ),
            (
                b"HTTP/1.1 500 Internal Server Error\r\n\r\nno screen",
                Cause::Unknown,
                "the runner refused to capture the screen (500): no screen",
            ),
        ];
        let mut read = 0;
        for (answer, cause, says) in rows {
            let port = answering(answer, 2);
            let direct = smix_capsule::runner::screenshot(port).expect_err("no picture");
            let judged = super::phone_screen(port).expect_err("no picture");
            assert_eq!(judged.whose(), cause, "{judged}");
            assert_eq!(judged.to_string(), direct.to_string());
            assert!(judged.to_string().starts_with(says), "{judged}");
            read += 1;
        }
        assert_eq!(read, 2);
        let cut = ScreenshotError::Truncated("connection reset by peer".into());
        let judged = super::screen_not_given(&cut);
        assert_eq!(judged.whose(), Cause::Unknown);
        assert_eq!(judged.to_string(), cut.to_string());
        let none = super::screen_not_given(&ScreenshotError::NoRunner { port: 1 });
        assert!(matches!(none, crate::CliError::NoRunnerAnswered { .. }));
    }

    /// The shipped code of every crate, each file before its test module.
    fn shipped_sources(dir: &std::path::Path, into: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).expect("a source directory lists") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                shipped_sources(&path, into);
            } else if path.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&path).expect("a source file reads");
                let shipped = text
                    .find("\n#[cfg(test)]")
                    .map_or(&text[..], |at| &text[..at]);
                into.push((path.display().to_string(), shipped.to_string()));
            }
        }
    }

    /// The lines of `text` that look for the no-runner words in a string.
    fn asks_a_sentence(text: &str) -> Vec<&str> {
        let needle = [".contains(", "NEVER_ANSWERED"];
        text.lines()
            .filter(|line| {
                line.find(needle[0])
                    .is_some_and(|at| line[at..].contains(needle[1]))
            })
            .collect()
    }

    #[test]
    fn no_shipped_code_looks_for_the_no_runner_words_in_a_sentence() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the crates directory");
        let mut sources = Vec::new();
        for entry in std::fs::read_dir(crates).expect("the crates list") {
            let src = entry.expect("an entry").path().join("src");
            if src.is_dir() {
                shipped_sources(&src, &mut sources);
            }
        }
        assert!(sources.len() > 200, "only {} files read", sources.len());
        let found: Vec<String> = sources
            .iter()
            .flat_map(|(path, text)| {
                asks_a_sentence(text)
                    .into_iter()
                    .map(move |line| format!("{path}: {}", line.trim()))
            })
            .collect();
        assert_eq!(
            found,
            Vec::<String>::new(),
            "exit 6 and `verified` are read from the error's type, not from its words"
        );
        let planted = format!(
            "fn a() {{}}\nif said{}smix_driver::{}) {{ 6 }}\nlet b = 1;\n",
            ".contains(", "NEVER_ANSWERED"
        );
        assert_eq!(asks_a_sentence(&planted).len(), 1, "{planted}");
    }
}
