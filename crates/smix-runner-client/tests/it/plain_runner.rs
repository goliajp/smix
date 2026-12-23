//! A runner on a plain listener: each path gets the answer given for it,
//! and every request is written down. It is gone when its test is.

#[path = "stand_in.rs"]
pub mod stand_in;

use stand_in::{Connection, serving};
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, LockResult, Mutex, MutexGuard};

/// Every request the runner got, in order.
#[derive(Default)]
pub struct Log {
    requests: Mutex<Vec<(String, serde_json::Value)>>,
    methods: Mutex<Vec<String>>,
    targets: Mutex<Vec<String>>,
    bundles: Mutex<Vec<Option<String>>>,
    modes: Mutex<Vec<Option<String>>>,
}

impl Log {
    /// Each request's path and its JSON body, `Null` for one without.
    pub fn lock(&self) -> LockResult<MutexGuard<'_, Vec<(String, serde_json::Value)>>> {
        self.requests.lock()
    }

    /// Each request's method and path, as `POST /tap`.
    #[allow(dead_code)] // shared by path with crates whose tests read no method
    pub fn methods(&self) -> Vec<String> {
        self.methods.lock().expect("methods").clone()
    }

    /// Each request's method and target, the query included, as
    /// `GET /keyboard-state?focused=skip`.
    #[allow(dead_code)] // shared by path with crates whose tests read no query
    pub fn targets(&self) -> Vec<String> {
        self.targets.lock().expect("targets").clone()
    }

    /// Each request's `App-Bundle-Id` header, `None` for one without.
    #[allow(dead_code)] // shared by path with crates whose tests read no header
    pub fn bundles(&self) -> Vec<Option<String>> {
        self.bundles.lock().expect("bundles").clone()
    }
}

impl Log {
    /// Each request's `Input-Dispatch-Mode` header, `None` for one without.
    #[allow(dead_code)] // shared by path with crates whose tests read no mode
    pub fn modes(&self) -> Vec<Option<String>> {
        self.modes.lock().expect("modes").clone()
    }
}

pub type Asked = Arc<Log>;

/// A status line's tail and a body.
#[derive(Clone)]
pub struct Answer {
    status: &'static str,
    body: Vec<u8>,
    cut_short: bool,
    hangs_up: bool,
    held: std::time::Duration,
    before_file_exists: Option<(std::path::PathBuf, Box<Self>)>,
}

impl Answer {
    pub fn new(status: &'static str, body: impl Into<String>) -> Self {
        Answer {
            status,
            body: body.into().into_bytes(),
            cut_short: false,
            hangs_up: false,
            held: std::time::Duration::ZERO,
            before_file_exists: None,
        }
    }

    /// An answer whose body is not text, such as a screenshot's PNG.
    #[allow(dead_code)] // shared by path with crates whose tests serve only text
    pub fn bytes(status: &'static str, body: Vec<u8>) -> Self {
        Answer {
            body,
            ..Answer::new(status, "")
        }
    }

    /// This answer, declaring its whole body and closing the connection
    /// after half of it.
    #[allow(dead_code)] // shared by path with crates whose tests cut no body short
    pub fn cut_short(mut self) -> Self {
        self.cut_short = true;
        self
    }

    /// No answer: the request is read whole and the connection closed, as
    /// a runner that stops mid-request leaves it.
    #[allow(dead_code)] // shared by path with crates whose tests hang up on nothing
    pub fn hangs_up(mut self) -> Self {
        self.hangs_up = true;
        self
    }

    /// This answer, sent `held` after the request was written down: what
    /// a test does on seeing the request is done before the caller hears
    /// back.
    #[allow(dead_code)] // shared by path with crates whose tests hold no answer
    pub fn held_for(mut self, held: std::time::Duration) -> Self {
        self.held = held;
        self
    }

    #[allow(dead_code)] // shared by path with crates whose tests need no file condition
    pub fn before_file_exists(mut self, file: std::path::PathBuf, answer: Self) -> Self {
        self.before_file_exists = Some((file, Box::new(answer)));
        self
    }

    fn answer_now(&self) -> &Self {
        match &self.before_file_exists {
            Some((file, answer)) if !file.exists() => answer,
            _ => self,
        }
    }
}

/// A runner that gives each listed path its answer and every other path
/// `otherwise`. A path listed more than once gets its answers in that
/// order, the last one from then on. Returns its port and what it was asked.
pub fn runner(paths: &[(&str, Answer)], otherwise: Answer) -> (u16, Asked) {
    let paths: Vec<(String, Answer)> = paths
        .iter()
        .map(|(p, a)| (p.to_string(), a.clone()))
        .collect();
    runner_that(move |path, _, earlier| {
        let listed: Vec<&Answer> = paths
            .iter()
            .filter(|(p, _)| p == path)
            .map(|(_, a)| a)
            .collect();
        listed
            .get(earlier)
            .or(listed.last())
            .copied()
            .unwrap_or(&otherwise)
            .answer_now()
            .clone()
    })
}

/// A runner that answers each request with what `answer` makes of its path,
/// its JSON body and how many requests for that path came before it.
pub fn runner_that(
    answer: impl Fn(&str, &serde_json::Value, usize) -> Answer + Send + Sync + 'static,
) -> (u16, Asked) {
    let asked = Asked::default();
    let log = Arc::clone(&asked);
    let port = serving(move |incoming| {
        incoming.each_at_once(|connection| serve(&connection, &log, &answer));
    });
    (port, asked)
}

fn serve(
    connection: &Connection,
    log: &Asked,
    answer: &(impl Fn(&str, &serde_json::Value, usize) -> Answer + Sync),
) {
    let mut reader = BufReader::new(&**connection);
    loop {
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
            return;
        }
        let method = request_line.split_whitespace().next().unwrap_or_default();
        let target = request_line.split_whitespace().nth(1).unwrap_or_default();
        let path = target.split('?').next().unwrap_or_default();
        let mut length = 0usize;
        let mut bundle = None;
        let mut mode = None;
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).expect("header");
            if header == "\r\n" || header.is_empty() {
                break;
            }
            if let Some(v) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                length = v.trim().parse().expect("length");
            }
            if header.to_ascii_lowercase().starts_with("app-bundle-id:") {
                bundle = header.split_once(':').map(|(_, v)| v.trim().to_string());
            }
            if header
                .to_ascii_lowercase()
                .starts_with("input-dispatch-mode:")
            {
                mode = header.split_once(':').map(|(_, v)| v.trim().to_string());
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).expect("body");
        let body = if body.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::from_slice(&body).expect("a json body")
        };
        log.targets
            .lock()
            .expect("targets")
            .push(format!("{method} {target}"));
        log.bundles.lock().expect("bundles").push(bundle);
        log.modes.lock().expect("modes").push(mode);
        let mut methods = log.methods.lock().expect("methods");
        methods.push(format!("{method} {path}"));
        let mut requests = log.lock().expect("log");
        let earlier = requests.iter().filter(|(p, _)| p == path).count();
        requests.push((path.to_string(), body.clone()));
        drop(requests);
        drop(methods);
        let answer = answer(path, &body, earlier);
        let sent = if answer.cut_short {
            &answer.body[..answer.body.len() / 2]
        } else {
            &answer.body[..]
        };
        if connection.test_ends_within(answer.held) || answer.hangs_up {
            return;
        }
        let head = format!(
            "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            answer.status,
            answer.body.len(),
        );
        let whole = [head.as_bytes(), sent].concat();
        if (&**connection).write_all(&whole).is_err() || answer.cut_short {
            return;
        }
    }
}
