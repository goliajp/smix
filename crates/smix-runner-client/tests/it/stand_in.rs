//! A stand-in server that is gone when its test is: its listener and its
//! connections are closed and its threads have ended.
//!
//! The test harness gives each test a thread of its own, and a stand-in
//! belongs to the thread that started it: it is stopped and joined as that
//! thread ends, which a failing assertion brings about as well. A server
//! left to run until the process exits holds its descriptors through every
//! later test, and a suite of some hundreds of them is over the 256 open
//! files a Mac's shell allows.
//!
//! Shared by several crates' tests through `#[path]`; each uses a
//! different part of it.
#![allow(dead_code)]

use std::cell::RefCell;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Default)]
struct State {
    test_ended: bool,
    /// The port of a listener that is still open.
    listening: Option<u16>,
    connections: Vec<Weak<TcpStream>>,
}

/// Whether the test a stand-in belongs to is over.
#[derive(Clone, Default)]
pub struct Ending(Arc<(Mutex<State>, Condvar)>);

impl Ending {
    /// Waits `time`, or until the test ends: `true` when it ended.
    pub fn comes_within(&self, time: Duration) -> bool {
        let (state, changed) = &*self.0;
        let state = state.lock().expect("a stand-in's state");
        changed
            .wait_timeout_while(state, time, |s| !s.test_ended)
            .expect("a stand-in's state")
            .0
            .test_ended
    }

    fn now(&self) {
        let (state, changed) = &*self.0;
        let mut state = state.lock().expect("a stand-in's state");
        state.test_ended = true;
        for open in state.connections.drain(..).filter_map(|c| c.upgrade()) {
            // an error says the other side closed it first
            let _ = open.shutdown(Shutdown::Both);
        }
        changed.notify_all();
        // only a connection ends a blocked accept; the lock keeps the
        // listener open meanwhile, so the port is still this stand-in's
        if let Some(port) = state.listening {
            TcpStream::connect(("127.0.0.1", port)).expect("a connection to end the accept");
        }
    }
}

#[derive(Default)]
struct OfThisTest(Vec<(Ending, JoinHandle<()>)>);

impl Drop for OfThisTest {
    fn drop(&mut self) {
        for (ending, _) in &self.0 {
            ending.now();
        }
        for (_, thread) in self.0.drain(..) {
            // a stand-in that panicked has printed why
            let _ = thread.join();
        }
    }
}

thread_local! {
    static OF_THIS_TEST: RefCell<OfThisTest> = RefCell::default();
}

fn started(ending: Ending, work: impl FnOnce() + Send + 'static) {
    let thread = std::thread::spawn(work);
    OF_THIS_TEST.with_borrow_mut(|all| all.0.push((ending, thread)));
}

/// Runs `work` beside the test. It has to return once the test ends, which
/// it hears from its argument.
pub fn beside(work: impl FnOnce(&Ending) + Send + 'static) {
    let ending = Ending::default();
    let heard = ending.clone();
    started(ending, move || work(&heard));
}

/// Serves on a port the system picks until the test ends; the port.
pub fn serving(serve: impl FnOnce(Incoming) + Send + 'static) -> u16 {
    serving_on(TcpListener::bind("127.0.0.1:0").expect("bind"), serve)
}

/// [`serving`] on a listener the test made.
pub fn serving_on(listener: TcpListener, serve: impl FnOnce(Incoming) + Send + 'static) -> u16 {
    let port = listener.local_addr().expect("addr").port();
    let ending = Ending::default();
    ending.0.0.lock().expect("a stand-in's state").listening = Some(port);
    let incoming = Incoming {
        listener,
        ending: ending.clone(),
    };
    started(ending, move || serve(incoming));
    port
}

/// The connections to a stand-in, until the test ends. Dropping it closes
/// the listener.
pub struct Incoming {
    listener: TcpListener,
    ending: Ending,
}

impl Iterator for Incoming {
    type Item = Connection;

    fn next(&mut self) -> Option<Connection> {
        let (stream, _) = self.listener.accept().expect("a connection");
        let stream = Arc::new(stream);
        let mut state = self.ending.0.0.lock().expect("a stand-in's state");
        if state.test_ended {
            return None;
        }
        state.connections.retain(|c| c.strong_count() > 0);
        state.connections.push(Arc::downgrade(&stream));
        drop(state);
        Some(Connection {
            stream,
            ending: self.ending.clone(),
        })
    }
}

impl Incoming {
    /// Closes the listener and returns once a connection to its port is
    /// refused. A process another test starts holds a copy of the listener
    /// from its fork to its exec, and until then the system still takes
    /// connections, to reset them after. The test has to hold the port.
    pub fn stop_listening(self) {
        let at = self.listener.local_addr().expect("addr");
        drop(self);
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            match TcpStream::connect(at) {
                Err(e) if e.kind() == ErrorKind::ConnectionRefused => return,
                _ => assert!(Instant::now() < until, "{at} still takes connections"),
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Handles each connection on a thread of its own.
    pub fn each_at_once(self, handle: impl Fn(Connection) + Sync) {
        std::thread::scope(|threads| {
            for connection in self {
                threads.spawn(|| handle(connection));
            }
        });
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        // a stand-in that panicked while it held the lock still closes
        if let Ok(mut state) = self.ending.0.0.lock() {
            state.listening = None;
        }
    }
}

/// One connection to a stand-in, closed when it is dropped and shut down
/// when the test ends.
pub struct Connection {
    stream: Arc<TcpStream>,
    ending: Ending,
}

impl Connection {
    /// Waits `time`, or until the test ends: `true` when it ended.
    pub fn test_ends_within(&self, time: Duration) -> bool {
        self.ending.comes_within(time)
    }
}

impl std::ops::Deref for Connection {
    type Target = TcpStream;
    fn deref(&self) -> &TcpStream {
        &self.stream
    }
}

impl Read for Connection {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        (&*self.stream).read(buf)
    }
}

impl Write for Connection {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        (&*self.stream).write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        (&*self.stream).flush()
    }
}
