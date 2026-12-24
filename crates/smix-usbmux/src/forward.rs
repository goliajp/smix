//! A local port that behaves like a port on the device.
//!
//! The tunnel from [`crate::connect`] is a `UnixStream`, and almost
//! nothing speaks HTTP over one of those — `reqwest` certainly does not.
//! Rather than teach every caller a second way to reach a runner, this
//! puts a TCP listener on the host and hands each inbound connection its
//! own tunnel.
//!
//! The result is that `http://127.0.0.1:22087` works for a phone exactly
//! as it does for a simulator, and the layers above never learn there was
//! a difference. That is the whole design: the tunnel is plumbing, and
//! plumbing that the rest of the house has to know about is a leak.
//!
//! One tunnel per connection, never shared. usbmux's `Connect` socket is
//! a pipe to one port on one device; two HTTP requests sharing it would
//! interleave their bytes into nonsense.

use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use crate::UsbmuxError;

/// How a forwarder reaches the device.
///
/// A trait so the forwarding logic can be exercised without an iPhone:
/// tests substitute a local TCP echo server. Without this the only way to
/// run this code would be to have hardware attached, and the logic that
/// matters here — one tunnel per connection, both directions, clean
/// shutdown — has nothing to do with USB.
pub trait Connector: Send + Sync + 'static {
    /// Open one connection to the device side.
    ///
    /// # Errors
    ///
    /// Whatever prevented the connection, verbatim — the forwarder turns
    /// it into a closed local connection rather than a hang, and the
    /// caller needs to know which it was.
    fn open(&self) -> Result<Box<dyn ReadWrite>, UsbmuxError>;
}

/// A bidirectional stream that can be split for copying.
pub trait ReadWrite: io::Read + io::Write + Send {
    /// Clone the handle so one side can be read while the other writes.
    ///
    /// # Errors
    ///
    /// Propagates the underlying duplication failure.
    fn try_clone_box(&self) -> io::Result<Box<dyn ReadWrite>>;

    /// Say end of stream to the other side while still reading its answer.
    ///
    /// # Errors
    ///
    /// Propagates the underlying shutdown failure.
    fn shutdown_write(&self) -> io::Result<()>;

    /// End the connection both ways, so that a read waiting on it returns.
    ///
    /// # Errors
    ///
    /// Propagates the underlying shutdown failure.
    fn shutdown_both(&self) -> io::Result<()>;
}

impl ReadWrite for std::os::unix::net::UnixStream {
    fn try_clone_box(&self) -> io::Result<Box<dyn ReadWrite>> {
        Ok(Box::new(self.try_clone()?))
    }

    fn shutdown_write(&self) -> io::Result<()> {
        self.shutdown(std::net::Shutdown::Write)
    }

    fn shutdown_both(&self) -> io::Result<()> {
        self.shutdown(std::net::Shutdown::Both)
    }
}

impl ReadWrite for TcpStream {
    fn try_clone_box(&self) -> io::Result<Box<dyn ReadWrite>> {
        Ok(Box::new(self.try_clone()?))
    }

    fn shutdown_write(&self) -> io::Result<()> {
        self.shutdown(std::net::Shutdown::Write)
    }

    fn shutdown_both(&self) -> io::Result<()> {
        self.shutdown(std::net::Shutdown::Both)
    }
}

/// The usbmux connector: one tunnel per call.
pub struct UsbmuxConnector {
    /// The daemon's number for the device.
    pub device_id: u32,
    /// The port on the device.
    pub device_port: u16,
}

impl Connector for UsbmuxConnector {
    fn open(&self) -> Result<Box<dyn ReadWrite>, UsbmuxError> {
        Ok(Box::new(crate::connect(self.device_id, self.device_port)?))
    }
}

/// Whether the device may still be reached, or why not. Asked before each
/// connection to it, and again while one is open.
pub type MayReach = dyn Fn() -> Result<(), String> + Send + Sync;

/// What the connections of one forwarder share.
#[derive(Default)]
struct Carried {
    open: Vec<(u64, TcpStream, Box<dyn ReadWrite>)>,
    next: u64,
    /// Why nothing goes to the device any more.
    refused: Option<String>,
}

struct Gate {
    may_reach: Arc<MayReach>,
    carried: Mutex<Carried>,
    changed: Condvar,
}

impl Gate {
    fn carried(&self) -> MutexGuard<'_, Carried> {
        self.carried
            .lock()
            .expect("nothing panics while it holds the connections")
    }

    /// Ask, and on a refusal cut every connection to the device.
    fn asked(&self) -> bool {
        let Err(why) = (self.may_reach)() else {
            return self.carried().refused.is_none();
        };
        let mut carried = self.carried();
        for (_, client, device) in carried.open.drain(..) {
            let _ = device.shutdown_both();
            let _ = client.shutdown(std::net::Shutdown::Both);
        }
        carried.refused.get_or_insert(why);
        self.changed.notify_all();
        false
    }

    /// Keep handles to a connection so that a refusal can cut it; `None`
    /// once there was one.
    fn enter(&self, client: TcpStream, device: Box<dyn ReadWrite>) -> Option<u64> {
        let mut carried = self.carried();
        if carried.refused.is_some() {
            let _ = device.shutdown_both();
            return None;
        }
        let id = carried.next;
        carried.next += 1;
        carried.open.push((id, client, device));
        self.changed.notify_all();
        Some(id)
    }

    fn leave(&self, id: u64) {
        self.carried().open.retain(|(open, ..)| *open != id);
    }
}

/// A running forwarder.
///
/// Dropping it stops accepting new connections. Connections already in
/// flight finish on their own — cutting them at drop would turn an
/// orderly shutdown into a truncated response for whoever was mid-request.
pub struct Forward {
    local_port: u16,
    stop: Arc<AtomicBool>,
    gate: Arc<Gate>,
}

impl Forward {
    /// The port actually bound.
    ///
    /// Not the port asked for: passing 0 lets the kernel choose, and a
    /// caller that assumed otherwise would dial the wrong number.
    #[must_use]
    pub fn local_port(&self) -> u16 {
        self.local_port
    }

    /// Stop accepting. Idempotent.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        // Unblock the accept loop by connecting to it once.
        let _ = TcpStream::connect(("127.0.0.1", self.local_port));
    }

    /// Hold the forwarder until the device may not be reached any more, and
    /// answer why. While a connection is open that is asked every `each`. By
    /// the time this returns every connection is cut and the port refuses.
    pub fn until_refused(&self, each: Duration) -> String {
        let mut carried = self.gate.carried();
        loop {
            if let Some(why) = carried.refused.clone() {
                drop(carried);
                self.stop();
                return why;
            }
            if carried.open.is_empty() {
                carried = self.gate.changed.wait(carried).expect("see Gate::carried");
                continue;
            }
            drop(carried);
            std::thread::sleep(each);
            self.gate.asked();
            carried = self.gate.carried();
        }
    }
}

impl Drop for Forward {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Forward `127.0.0.1:local_port` to `device_port` on a device for as long as
/// `may_reach` allows it; see [`Forward::until_refused`].
///
/// `local_port` may be 0, in which case the kernel picks one and
/// [`Forward::local_port`] reports it.
///
/// # Errors
///
/// Binding failures only — a device that refuses the tunnel shows up per
/// connection, not here, because the device is not contacted until
/// somebody actually connects.
pub fn forward(
    device_id: u32,
    device_port: u16,
    local_port: u16,
    may_reach: Arc<MayReach>,
) -> io::Result<Forward> {
    let connector = Arc::new(UsbmuxConnector {
        device_id,
        device_port,
    });
    forward_with(connector, local_port, may_reach)
}

/// Forward using any connector. The seam the tests use.
///
/// # Errors
///
/// Binding failures.
pub fn forward_with(
    connector: Arc<dyn Connector>,
    local_port: u16,
    may_reach: Arc<MayReach>,
) -> io::Result<Forward> {
    let listener = TcpListener::bind(("127.0.0.1", local_port))?;
    let bound = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let gate = Arc::new(Gate {
        may_reach,
        carried: Mutex::default(),
        changed: Condvar::new(),
    });

    let (stop_for_thread, gate_for_thread) = (Arc::clone(&stop), Arc::clone(&gate));
    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            if stop_for_thread.load(Ordering::SeqCst) {
                return;
            }
            let Ok(client) = incoming else { continue };
            let (connector, gate) = (Arc::clone(&connector), Arc::clone(&gate_for_thread));
            std::thread::spawn(move || {
                if gate.asked() {
                    pump(&client, connector.as_ref(), &gate);
                }
            });
        }
    });

    Ok(Forward {
        local_port: bound,
        stop,
        gate,
    })
}

/// Carry one connection's bytes both ways.
fn pump(client: &TcpStream, connector: &dyn Connector, gate: &Gate) {
    let device = match connector.open() {
        Ok(d) => d,
        Err(_) => {
            // Close the local side rather than leaving it open with
            // nothing behind it. A caller reading from a socket that will
            // never answer sees a timeout, and a timeout and a refusal
            // call for different responses.
            let _ = client.shutdown(std::net::Shutdown::Both);
            return;
        }
    };
    let (Ok(device_cut), Ok(client_cut)) = (device.try_clone_box(), client.try_clone()) else {
        let _ = client.shutdown(std::net::Shutdown::Both);
        return;
    };
    let Some(id) = gate.enter(client_cut, device_cut) else {
        let _ = client.shutdown(std::net::Shutdown::Both);
        return;
    };
    carry(client, device);
    gate.leave(id);
}

fn carry(client: &TcpStream, device: Box<dyn ReadWrite>) {
    let Ok(mut device_write) = device.try_clone_box() else {
        let _ = client.shutdown(std::net::Shutdown::Both);
        return;
    };
    let Ok(mut client_write) = client.try_clone() else {
        return;
    };
    let Ok(mut client_read) = client.try_clone() else {
        return;
    };
    let mut device_read = device;

    // Up and down at once: a request can be answered before it has
    // finished being sent, and a half-duplex pump would deadlock on that.
    let up = std::thread::spawn(move || {
        let _ = io::copy(&mut client_read, &mut device_write);
        let _ = device_write.flush();
        // Dropping this handle closes only a duplicate: the read half still
        // holds the socket, so the device would never learn the host hung
        // up. A keep-alive server there then holds one descriptor for every
        // connection it was ever sent, until it runs out.
        let _ = device_write.shutdown_write();
    });
    let _ = io::copy(&mut device_read, &mut client_write);
    let _ = client_write.shutdown(std::net::Shutdown::Write);
    let _ = up.join();
}

#[cfg(test)]
mod tests;
