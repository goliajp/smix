//! The emulator processes on this machine, read from the process table.

use std::collections::HashMap;

use smix_lease::procinfo::{self, ProcRow};

/// One running emulator, as its own command line names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmulatorProcess {
    /// The qemu process.
    pub pid: u32,
    /// The AVD it was started for (`-avd NAME`, or `@NAME`).
    pub avd: String,
    /// The console port it was given (`-port`), when it was given one.
    pub port: Option<String>,
}

impl EmulatorProcess {
    /// The serial adb lists this emulator under, when its command line
    /// says which port it took.
    #[must_use]
    pub fn serial(&self) -> Option<String> {
        self.port.as_ref().map(|port| format!("emulator-{port}"))
    }
}

/// The emulator the process `pid` is, when its arguments, its program
/// first, say it is one: a `qemu-system…` program given an AVD. A shell or
/// `caffeinate` run with that command line is another program.
#[must_use]
pub fn emulator_process(pid: u32, args: &[String]) -> Option<EmulatorProcess> {
    let program = args.first()?.rsplit('/').next()?;
    if !program.starts_with("qemu-system") {
        return None;
    }
    let after = |flag: &str| args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone());
    let at = || {
        let named = args[1..].iter().find_map(|word| word.strip_prefix('@'));
        named.map(str::to_owned)
    };
    Some(EmulatorProcess {
        pid,
        avd: after("-avd").or_else(at)?,
        port: after("-port"),
    })
}

/// The emulators a process table holds, one per emulator.
///
/// A process that forks keeps its command line in the child until the
/// child runs another program, so for that long one emulator shows in two
/// rows. A row whose parent is in the table under the identical command
/// line is that copy and is left out: the parent is the emulator. Rows are
/// never merged by AVD or port, which two emulators can share.
///
/// `args_of` gives a process's arguments kept apart: a row's joined command
/// line does not say where its program, in `…/Application Support/…`, ends.
#[must_use]
pub fn emulators_of(
    rows: &[ProcRow],
    args_of: impl Fn(u32) -> Option<Vec<String>>,
) -> Vec<EmulatorProcess> {
    let cmd_of: HashMap<u32, &str> = rows.iter().map(|r| (r.pid, r.cmd.as_str())).collect();
    rows.iter()
        .filter(|r| cmd_of.get(&r.ppid) != Some(&r.cmd.as_str()))
        .filter(|r| r.cmd.contains("qemu-system"))
        .filter_map(|r| emulator_process(r.pid, &args_of(r.pid)?))
        .collect()
}

/// Every emulator process this user can see.
#[must_use]
pub fn emulator_processes() -> Vec<EmulatorProcess> {
    // a process gone since the look is no emulator to count
    emulators_of(&procinfo::list(), |pid| procinfo::args(pid).ok().flatten())
}

/// [`emulator_processes`], where a process table that could not be read is
/// not a machine without emulators. Another user's process whose arguments
/// the system keeps back is none of this user's emulators and is left out.
///
/// # Errors
///
/// The process table, or a process of this user that may be an emulator,
/// was not read.
pub fn emulator_processes_read() -> Result<Vec<EmulatorProcess>, String> {
    table().map(|table| table.running)
}

fn table() -> Result<Table, String> {
    read_from_table(
        &procinfo::list(),
        std::process::id(),
        args_of_running,
        procinfo::is_another_users,
    )
}

/// The emulator whose process runs on `serial`'s port, asked of the process
/// table: adb can stop listing an emulator that still runs, and lists none
/// that hangs before its first answer.
///
/// An emulator started without `-port` names no serial. It is the one on
/// this port when the port answers and no other such emulator runs.
///
/// # Errors
///
/// The process table was not read, or which of several emulators without
/// `-port` holds the port cannot be told, or the port answers and the only
/// process that may be its emulator is another user's.
pub fn process_on(serial: &str) -> Result<Option<EmulatorProcess>, String> {
    of_serial(table()?, serial, answers)
}

/// Whether an emulator process runs the AVD `name`, whatever adb lists.
///
/// # Errors
///
/// As [`emulator_processes_read`].
pub fn process_of_avd(name: &str) -> Result<Option<EmulatorProcess>, String> {
    let running = emulator_processes_read()?;
    Ok(running.into_iter().find(|emulator| emulator.avd == name))
}

/// Something listens on the console port of `serial`.
fn answers(serial: &str) -> bool {
    let port = serial
        .strip_prefix("emulator-")
        .and_then(|port| port.parse::<u16>().ok());
    port.is_some_and(|port| {
        let at = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        std::net::TcpStream::connect_timeout(&at, std::time::Duration::from_secs(1)).is_ok()
    })
}

fn of_serial(
    Table { running, hidden }: Table,
    serial: &str,
    answers: impl Fn(&str) -> bool,
) -> Result<Option<EmulatorProcess>, String> {
    if let Some(named) = running
        .iter()
        .find(|emulator| emulator.serial().as_deref() == Some(serial))
    {
        return Ok(Some(named.clone()));
    }
    let mut portless = running.into_iter().filter(|e| e.port.is_none());
    let first = portless.next();
    if (first.is_none() && hidden.is_none()) || !answers(serial) {
        return Ok(None);
    }
    let Some(first) = first else {
        return hidden.map_or(Ok(None), |pid| {
            Err(format!(
                "{serial}'s port answers, and pid {pid}, another user's, may be its emulator: \
                 the system does not give its arguments"
            ))
        });
    };
    match portless.next() {
        None => Ok(Some(first)),
        Some(second) => Err(format!(
            "{serial}'s port answers, and which emulator holds it cannot be told: pid {} \
             (AVD `{}`) and pid {} (AVD `{}`) were both started without `-port`",
            first.pid, first.avd, second.pid, second.avd
        )),
    }
}

/// The arguments of `pid`; `None` when it is gone, or has exited and is
/// only waiting to be collected.
fn args_of_running(pid: u32) -> Result<Option<Vec<String>>, procinfo::ProcUnreadable> {
    match procinfo::facts(pid)? {
        Some(found) if !found.state.starts_with('Z') => procinfo::args(pid),
        Some(_) | None => Ok(None),
    }
}

/// The system kept back the arguments of a process: what is given instead is
/// its name alone, in the brackets `ps` shows it in.
fn withheld(args: &[String]) -> bool {
    matches!(args, [name] if name.starts_with(['(', '[']))
}

/// What the process table says of the emulators on this machine.
#[derive(Debug, PartialEq, Eq)]
struct Table {
    running: Vec<EmulatorProcess>,
    /// Another user's process that goes by an emulator's name and whose
    /// arguments the system keeps back.
    hidden: Option<u32>,
}

/// [`emulators_of`], where a table that did not answer is not an empty one:
/// this process, `me`, is always in it.
fn read_from_table(
    rows: &[ProcRow],
    me: u32,
    args_of: impl Fn(u32) -> Result<Option<Vec<String>>, procinfo::ProcUnreadable>,
    another_users: impl Fn(u32) -> bool,
) -> Result<Table, String> {
    if !rows.iter().any(|row| row.pid == me) {
        return Err("the process table was not read".into());
    }
    let unread = std::cell::RefCell::new(None);
    let hidden = std::cell::Cell::new(None);
    let running = emulators_of(rows, |pid| {
        let why = match args_of(pid) {
            Ok(Some(args)) if withheld(&args) && another_users(pid) => {
                hidden.set(Some(pid));
                return None;
            }
            Ok(Some(args)) if withheld(&args) => "the system does not give them".to_string(),
            Ok(args) => return args,
            Err(e) => e.to_string(),
        };
        *unread.borrow_mut() = Some(format!(
            "pid {pid} may be an emulator, and its arguments were not read: {why}"
        ));
        None
    });
    match unread.into_inner() {
        Some(why) => Err(why),
        None => Ok(Table {
            running,
            hidden: hidden.get(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(pid: u32, avd: &str, port: Option<&str>) -> EmulatorProcess {
        EmulatorProcess {
            pid,
            avd: avd.into(),
            port: port.map(str::to_owned),
        }
    }

    #[test]
    fn the_emulator_on_a_serial_is_the_one_that_names_its_port() {
        let seen = |running, hidden| Table { running, hidden };
        let two = || {
            let both = vec![running(4, "tab", Some("6612")), running(5, "phone", None)];
            seen(both, Some(9))
        };
        let on = |serial, open| of_serial(two(), serial, |_| open);
        assert_eq!(
            on("emulator-6612", false),
            Ok(Some(running(4, "tab", Some("6612"))))
        );
        // one that names no port is on it only when the port answers
        assert_eq!(on("emulator-6610", false), Ok(None));
        assert_eq!(
            on("emulator-6610", true),
            Ok(Some(running(5, "phone", None)))
        );
        let several = vec![running(5, "phone", None), running(6, "tab", None)];
        let several = seen(several, None);
        let why = of_serial(several, "emulator-6610", |_| true).expect_err("either of two");
        assert!(why.contains("pid 5") && why.contains("pid 6"), "{why}");
        // another user's process matters only where the port answers
        let theirs = |answers| of_serial(seen(Vec::new(), Some(9)), "emulator-6610", |_| answers);
        assert_eq!(theirs(false), Ok(None));
        assert!(theirs(true).is_err_and(|why| why.contains("pid 9")));
    }

    #[test]
    fn a_table_that_did_not_answer_is_not_a_machine_without_emulators() {
        let me = row(1, "smix");
        let args = |_| Ok(Some(words(&row(40, PHONE))));
        let table_of =
            |rows: &[ProcRow],
             args: &dyn Fn(u32) -> Result<Option<Vec<String>>, procinfo::ProcUnreadable>,
             theirs| { read_from_table(rows, 1, args, |_| theirs) };
        let none = || {
            Ok(Table {
                running: Vec::new(),
                hidden: None,
            })
        };
        assert!(table_of(&[], &args, false).is_err());
        assert_eq!(table_of(std::slice::from_ref(&me), &args, false), none());
        let both = [me, row(40, PHONE)];
        let one = table_of(&both, &args, false).map(|table| table.running.len());
        assert_eq!(one, Ok(1));
        // it ended between the two reads
        assert_eq!(table_of(&both, &|_| Ok(None), false), none());
        let eio = |_| Err(procinfo::ProcUnreadable("EIO".into()));
        let why = table_of(&both, &eio, false);
        assert!(
            why.as_ref()
                .is_err_and(|e| e.contains("pid 40") && e.contains("EIO")),
            "{why:?}"
        );
        // its name is all there is of it: this user's may be the emulator
        // asked for, another user's is not
        let named = |pid| match pid {
            41 => Ok(Some(vec!["(qemu-system-aarch64)".to_string()])),
            _ => args(pid),
        };
        let [me, ours] = both;
        let beside = [me, ours, row(41, "(qemu-system-aarch64)")];
        let why = table_of(&beside, &named, false);
        assert!(why.as_ref().is_err_and(|e| e.contains("pid 41")), "{why:?}");
        let table = table_of(&beside, &named, true).expect("read");
        assert_eq!((table.running.len(), table.hidden), (1, Some(41)));
    }

    #[test]
    fn an_emulator_started_with_an_at_sign_is_one() {
        let started = row(
            9,
            "/sdk/emulator/qemu/qemu-system-aarch64 @phone -port 6584",
        );
        assert_eq!(
            emulator_process(&started),
            Some(running(9, "phone", Some("6584")))
        );
    }

    fn row(pid: u32, cmd: &str) -> ProcRow {
        child(pid, 1, cmd)
    }

    fn child(pid: u32, ppid: u32, cmd: &str) -> ProcRow {
        ProcRow {
            pid,
            ppid,
            cmd: cmd.to_string(),
        }
    }

    /// The arguments of a row none of whose arguments holds a space.
    fn words(row: &ProcRow) -> Vec<String> {
        row.cmd.split(' ').map(str::to_owned).collect()
    }

    fn emulators_of(rows: &[ProcRow]) -> Vec<EmulatorProcess> {
        super::emulators_of(rows, |pid| rows.iter().find(|r| r.pid == pid).map(words))
    }

    fn emulator_process(row: &ProcRow) -> Option<EmulatorProcess> {
        super::emulator_process(row.pid, &words(row))
    }

    const PHONE: &str = "qemu-system-aarch64-headless -avd phone -port 6610";

    fn pids(rows: &[ProcRow]) -> Vec<u32> {
        emulators_of(rows).iter().map(|e| e.pid).collect()
    }

    #[test]
    fn a_child_under_its_parent_s_command_line_is_not_a_second_emulator() {
        let table = [row(1, "launchd"), child(40, 1, PHONE), child(41, 40, PHONE)];
        assert_eq!(pids(&table), [40]);
        // listed child first: still the parent's pid
        let reversed = [table[2].clone(), table[1].clone(), table[0].clone()];
        assert_eq!(pids(&reversed), [40]);
    }

    #[test]
    fn a_chain_of_copies_is_the_emulator_at_its_top() {
        let table = [
            child(40, 1, PHONE),
            child(41, 40, PHONE),
            child(42, 41, PHONE),
        ];
        assert_eq!(pids(&table), [40]);
    }

    #[test]
    fn a_copy_whose_parent_has_exited_is_still_one_emulator() {
        // its parent (40) is gone from the table: the copy is all that is left
        let table = [row(1, "launchd"), child(41, 40, PHONE)];
        assert_eq!(pids(&table), [41]);
    }

    #[test]
    fn emulators_of_other_avds_on_one_port_are_each_counted() {
        let table = [
            child(40, 1, PHONE),
            child(50, 1, "qemu-system-aarch64-headless -avd tab -port 6610"),
        ];
        let read = emulators_of(&table);
        assert_eq!(read.len(), 2, "{read:?}");
        assert_eq!(
            read.iter().map(|e| e.avd.as_str()).collect::<Vec<_>>(),
            ["phone", "tab"]
        );
        // one started by the other is still another emulator
        let nested = [
            child(40, 1, PHONE),
            child(50, 40, "qemu-system-aarch64-headless -avd tab -port 6610"),
        ];
        assert_eq!(pids(&nested), [40, 50]);
    }

    #[test]
    fn a_child_that_ran_another_program_is_left_as_it_reads() {
        let table = [
            child(40, 1, PHONE),
            child(41, 40, "/sdk/emulator/crashpad_handler --database /tmp/x"),
            child(
                42,
                40,
                "qemu-system-aarch64-headless -avd phone -port 6610 -no-window",
            ),
        ];
        // the helper is no emulator; a child whose command line differs is
        // read on its own
        assert_eq!(pids(&table), [40, 42]);
    }

    #[test]
    fn an_emulator_is_read_from_its_own_command_line() {
        let qemu = "/sdk/emulator/qemu/linux-x86_64/qemu-system-x86_64-headless -avd phone -no-boot-anim -port 6610";
        let read = emulator_process(&row(4242, qemu)).expect("an emulator");
        assert_eq!(
            read,
            EmulatorProcess {
                pid: 4242,
                avd: "phone".into(),
                port: Some("6610".into()),
            }
        );
        assert_eq!(read.serial().as_deref(), Some("emulator-6610"));
        // started by hand without a port: still that AVD's emulator
        let bare = emulator_process(&row(7, "qemu-system-aarch64 -avd tab")).expect("an emulator");
        assert_eq!((bare.avd.as_str(), bare.serial()), ("tab", None));
        // the launcher that spawned qemu, and a qemu that names no AVD
        assert_eq!(
            emulator_process(&row(8, "emulator -avd phone -port 6610")),
            None
        );
        assert_eq!(
            emulator_process(&row(9, "qemu-system-x86_64 -port 6610")),
            None
        );
    }

    const QEMU: &str = "/Users/x/Library/Application Support/sdk/emulator/qemu/darwin-aarch64/qemu-system-aarch64-headless";
    const REAL: (u32, &[&str]) = (40, &[QEMU, "-avd", "phone", "-port", "6610"]);

    /// The emulators read from processes given as their arguments, each
    /// started by pid 1.
    fn read_from(table: &[(u32, &[&str])]) -> Vec<EmulatorProcess> {
        let rows: Vec<ProcRow> = table
            .iter()
            .map(|(pid, args)| row(*pid, &args.join(" ")))
            .collect();
        super::emulators_of(&rows, |pid| {
            let (_, args) = table.iter().find(|(p, _)| *p == pid)?;
            Some(args.iter().map(|a| (*a).to_owned()).collect())
        })
    }

    #[test]
    fn a_wrapper_that_quotes_the_command_line_is_not_an_emulator() {
        let line = "qemu-system-aarch64-headless -avd phone -port 6610; echo done";
        let wrapper: (u32, &[&str]) = (39, &["sh", "-c", line]);
        let read = read_from(&[wrapper, REAL]);
        assert_eq!(read.iter().map(|e| e.pid).collect::<Vec<_>>(), [40]);
        // the wrapper alone, before its emulator is up or after it has gone
        assert_eq!(read_from(&[wrapper]), []);
    }

    #[test]
    fn a_wrapper_given_the_emulator_s_path_is_not_an_emulator() {
        let wrapped = |by: &'static str| [&[by], REAL.1].concat();
        for by in ["caffeinate", "/usr/bin/nohup"] {
            let read = read_from(&[(39, &wrapped(by)), REAL]);
            assert_eq!(read.iter().map(|e| e.pid).collect::<Vec<_>>(), [40], "{by}");
        }
    }

    // red when the program is the command line up to its first space
    #[test]
    fn an_emulator_under_a_path_with_a_space_is_still_one() {
        let read = read_from(&[REAL]);
        assert_eq!(read.len(), 1, "{read:?}");
        assert_eq!(read[0].serial().as_deref(), Some("emulator-6610"));
    }

    #[test]
    fn a_name_with_a_space_is_read_whole() {
        let args = [
            QEMU,
            "-avd",
            "my phone",
            "-prop",
            "x=-port 1",
            "-port",
            "6612",
        ];
        assert_eq!(
            read_from(&[(41, &args)]),
            [EmulatorProcess {
                pid: 41,
                avd: "my phone".into(),
                port: Some("6612".into()),
            }]
        );
    }
}
