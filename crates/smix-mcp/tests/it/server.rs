use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

pub(super) struct Server {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Server {
    pub(super) fn start() -> Self {
        Self::start_with(&[])
    }

    /// [`Self::start`], with `env` set over what it sets.
    pub(super) fn start_with(env: &[(&str, String)]) -> Self {
        let mut command = Self::command();
        command
            // nothing listens on port 1 and the only adb fails: no adb server
            // of the machine is asked, and none is started
            .env("ANDROID_ADB_SERVER_PORT", "1")
            .env("ANDROID_HOME", super::no_adb_sdk::no_adb_sdk())
            .env_remove("ANDROID_SDK_ROOT")
            .env("SMIX_RUNNER_PORT", "1")
            .envs(env.iter().map(|(name, value)| (name, value)))
            .stderr(Stdio::null());
        Self::from_command(&mut command)
    }

    pub(super) fn command() -> Command {
        Command::new(env!("CARGO_BIN_EXE_smix-mcp"))
    }

    pub(super) fn from_command(command: &mut Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("smix-mcp spawns");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Server {
            child,
            stdin,
            stdout,
        }
    }

    pub(super) fn pid(&self) -> u32 {
        self.child.id()
    }

    pub(super) fn call(&mut self, req: Value) -> Value {
        self.call_wire(req).0
    }

    pub(super) fn call_wire(&mut self, req: Value) -> (Value, String) {
        self.notify(req);
        self.answer_wire()
    }

    /// The next line the server prints.
    pub(super) fn answer(&mut self) -> Value {
        self.answer_wire().0
    }

    fn answer_wire(&mut self) -> (Value, String) {
        let mut line = String::new();
        self.stdout.read_line(&mut line).expect("read");
        let reply =
            serde_json::from_str(&line).unwrap_or_else(|e| panic!("not JSON-RPC: {line:?} ({e})"));
        (reply, line)
    }

    pub(super) fn notify(&mut self, req: serde_json::Value) {
        writeln!(self.stdin, "{req}").expect("write");
        self.stdin.flush().expect("flush");
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Server {
    pub(super) fn initialized() -> Self {
        Self::start().shaken()
    }

    /// This server, once the handshake is done.
    pub(super) fn shaken(mut self) -> Self {
        self.initialize();
        self
    }

    pub(super) fn initialize(&mut self) {
        let init = self.call(json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "tool-contract", "version": "0" }
            }
        }));
        assert!(init.get("result").is_some(), "no handshake: {init}");
        self.notify(json!({
            "jsonrpc": "2.0", "method": "notifications/initialized"
        }));
    }

    pub(super) fn listed(&mut self) -> Vec<Value> {
        let listed = self.call(json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/list"
        }));
        listed["result"]["tools"]
            .as_array()
            .unwrap_or_else(|| panic!("tools/list returned {listed}"))
            .clone()
    }

    pub(super) fn tool_error(&mut self, name: &str, arguments: Value) -> Value {
        let reply = self.call(json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        }));
        assert!(
            reply["error"].is_object(),
            "expected an error from {name}: {reply}"
        );
        reply["error"].clone()
    }
}
