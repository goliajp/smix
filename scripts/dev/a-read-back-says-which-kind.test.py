#!/usr/bin/env python3
"""Exercise the real gate against a tracked scratch tree and independent ledger."""

import os
import shutil
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

DEV = Path(__file__).resolve().parent
GATE = "a-read-back-says-which-kind.py"
DRIVER = "crates/smix-driver/src/looked/unverified.rs"
VERIFIED = "crates/smix-cli/src/outcome/verified.rs"
TARGET = "crates/smix-target/src/environment.rs"
MCP = "crates/smix-mcp/src/read_back.rs"
TYPED = "crates/smix-runner-wire/src/typed.rs"
CLI = "crates/smix-cli/src/reads.rs"
EXTRA = "crates/smix-sdk/src/source.rs"
CAUSE = "crates/smix-error/src/cause.rs"
DEADLINE = "crates/smix-target/src/deadline.rs"
PINS = "crates/smix-cli/tests/it/pins.rs"
LEDGER = "scripts/dev/read-backs.tsv"
UNREAD = 'Verified::unread("no read");'
FLAG = "ReadValue::flag(true)"
# named by no row that passes: a helper, also after a test and after a comment
PLAIN = ("fn a_helper() {}\n// #[test]\nfn a_commented_one() {}\n"
         "#[tokio::test(start_paused = true)]\n#[ignore]\nasync fn it_changes() {}")
DIFFERS = f'Verified::differs(Cause::Device, {FLAG}, "x");'
DEFS = {
    DRIVER: "fn unread() { ReadOutcome::Unread; }",
    VERIFIED: "fn unread() { Unverified::Unread(x); }",
    TARGET: "fn unread() { ReadOutcome::Unread; }",
    MCP: "fn unread() { let x = (); }",
    TYPED: "fn unread() { ReadOutcome::Unread; }",
}
MAPPING = """impl FailureCode {
    fn usual_cause(self) -> Cause {
        match self {
            FailureCode::AppNotInForeground => Cause::Device,
            FailureCode::AssertionFailed | FailureCode::AppNotRunning => Cause::App,
            FailureCode::Timeout => Cause::Unknown,
        }
    }
}"""


ENDED = ("Unverified::at_the_deadline((&last, previous), Cause::App, |last| ReadValue::word(last), "
         "|at| said(at), |a, b| a == b);")


def row(line, constructor="unread", classification="R", whose="-", read="-", *,
        path=CLI, deadline="-", reason="A documented reading"):
    return "\t".join((path, constructor, classification, whose, read, line, deadline, reason))


def differs(line=DIFFERS, whose="device", read=FLAG, *, classification="D", deadline=None,
            reason="It differed"):
    judged = deadline or ("one-look" if classification == "D" else "-")
    return row(line, "differs", classification, whose, read, deadline=judged, reason=reason)


def pinned(test="it_reads_the_same"):
    return differs(deadline="two-valued", reason=f"It differed; test: {test}")


def ended(deadline="compares", path=DEADLINE):
    return row(ENDED, "as-ended", "by-ending", "app", "ReadValue::word(last)", path=path,
               deadline=deadline)


BASE = {
    **DEFS,
    CLI: f"fn reads() {{\n{UNREAD}\n{DIFFERS}\n}}",
    CAUSE: MAPPING,
    DEADLINE: f"fn judged() {{\n{ENDED}\n}}",
    PINS: "#[test]\nfn it_reads_the_same() {}\n" + PLAIN,
    LEDGER: "\n".join((row(UNREAD), pinned(), ended())),
}


class Fixture:
    def __init__(self, root):
        self.root = root
        self.assertions = 0
        for script in (GATE, "_read_back_deadline.py", "_read_back_ledger.py", "_rust_production.py"):
            destination = root / "scripts/dev" / script
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(DEV / script, destination)
        subprocess.run(["git", "init", "-q"], cwd=root, check=True)

    def expect(self, expected, *messages, files=None, lines=(), rows=(), omit=(), mode=()):
        changed = dict(files or {})
        if lines:
            changed[CLI] = BASE[CLI] + "\n" + "\n".join(lines)
        if rows:
            changed[LEDGER] = BASE[LEDGER] + "\n" + "\n".join(rows)
        for path, body in (BASE | {EXTRA: ""} | changed).items():
            file = self.root / path
            if path in omit:
                file.unlink(missing_ok=True)
            else:
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text(body + "\n", encoding="utf-8")
        subprocess.run(["git", "add", "-A"], cwd=self.root, check=True)
        proc = subprocess.run(
            [sys.executable, "scripts/dev/" + GATE, *mode], cwd=self.root, capture_output=True,
            text=True, env=os.environ | {"PYTHONDONTWRITEBYTECODE": "1"},
        )
        if mode == ("--list",) and expected:
            messages_seen, unexpected = proc.stderr, proc.stdout
        else:
            messages_seen, unexpected = proc.stdout, proc.stderr
        if proc.returncode != expected or unexpected or not all(msg in messages_seen for msg in messages):
            raise AssertionError(f"expected {expected}, {messages}, got {proc.returncode}\n"
                                 f"{proc.stdout}{proc.stderr}")
        self.assertions += 1


def ledger_keys(case):
    case.expect(0, "read-backs: 3 sites:", "at the deadline: 0 one-look, 1 two-valued, 1 compares")
    case.expect(1, f"{CLI}:5: site has no row", lines=("Unverified::unread(other);",))
    case.expect(1, "row has no site", "Verified::unread(gone);", rows=(row("Verified::unread(gone);"),))
    changed = f"Verified::differs(Cause::Device, {FLAG}, words);"
    case.expect(1, "site has no row (differs, device)", "row has no site (unread, -)",
                files={CLI: BASE[CLI].replace(UNREAD, changed)})
    app = DIFFERS.replace("Cause::Device", "Cause::App")
    case.expect(1, f"{CLI}:3: site has no row (differs, app)", "row has no site (differs, device)",
                files={CLI: BASE[CLI].replace(DIFFERS, app)})
    split = "Verified::differs("
    case.expect(1, f"{CLI}:5: site has no row (differs, app)", "row has no site (differs, device)",
                lines=(split, f'    Cause::App, {FLAG}, "x");'), rows=(differs(split),))
    case.expect(1, "constructor unread disagrees with class D",
                files={LEDGER: "\n".join((row(UNREAD, classification="D"), pinned(), ended()))})
    unknown = DIFFERS.replace("Device", "Unknown")
    case.expect(1, "cause unknown resolves to forbidden unknown",
                lines=(unknown,), rows=(differs(unknown, "unknown"),))
    carried = DIFFERS.replace("Cause::Device", "cause")
    case.expect(1, "class D cannot have cause carried",
                lines=(carried,), rows=(differs(carried, "carried"),))
    reason = f"from {EXTRA}::cause"
    case.expect(0, "carried 1", lines=(carried,), files={EXTRA: "fn cause() -> Cause { c }"},
                rows=(differs(carried, "carried", classification="carried", reason=reason),))


def variants(case):
    case.expect(1, "Verified::Differs belongs", lines=("let x = Verified::Differs(d);",))
    case.expect(1, "ReadOutcome::Unread belongs", lines=("let x = ReadOutcome::Unread;",))
    case.expect(0, "0 elsewhere", lines=("match x { ReadOutcome::Unread => 0, _ => 1 }",))
    case.expect(0, "0 elsewhere", lines=("x == ReadOutcome::Unread;",))
    case.expect(0, "0 elsewhere", lines=("matches!(", "    x,", "    ReadOutcome::Unread", ");"))
    # Unread is restricted, so it must be the first alternative to test the continuation.
    case.expect(0, "0 elsewhere", lines=("match x {", "    ReadOutcome::Unread", "",
                "    | ReadOutcome::Matched", "    | ReadOutcome::Differs => 0,", "}"))
    case.expect(1, "ReadOutcome::Unread belongs", lines=("ReadOutcome::Unread", "break;"))
    forward = "Unverified::differs(cause, read, words);"
    case.expect(0, "constructor bodies left out: 6",
                files={DRIVER: DEFS[DRIVER] + f"\nfn differs() {{ {forward} }}"})
    case.expect(1, "site has no row (differs, carried)",
                files={DRIVER: DEFS[DRIVER] + f"\nfn other() {{ {forward} }}"})
    case.expect(1, "write Cause:: at the call site",
                files={DRIVER: DEFS[DRIVER] + f'\nfn differs() {{ {forward.replace("cause", "Cause::App")} }}'})
    case.expect(1, "retired spelling Verified::No", lines=('Verified::No("x");',))
    case.expect(1, f"variants named: 0 in {DRIVER}",
                files={DRIVER: "fn unread() { let x = (); }"})
    case.expect(1, f"definition file is missing: {DRIVER}", omit=(DRIVER,))
    case.expect(1, "read-backs: 0 sites:", omit=tuple(BASE))


def causes(case):
    def via_code(name, status, message, files=None):
        call = DIFFERS.replace("Cause::Device", f"FailureCode::{name}.usual_cause()")
        case.expect(status, message, lines=(call,), rows=(differs(call, f"code:{name}"),), files=files)

    via_code("AppNotInForeground", 0, "device 2", None)
    via_code("AppNotInForeground", 0, "app 2, host 0, device 1",
             {CAUSE: MAPPING.replace("Cause::Device", "Cause::App")})
    via_code("AppNotInForeground", 0, "device 2", {
        CAUSE: MAPPING + "\n" + MAPPING.replace("impl FailureCode", "impl Irrelevant"),
    })
    via_code("Timeout", 1, "code:Timeout resolves to forbidden unknown")
    via_code("Missing", 1, "code:Missing resolves through 0 usual_cause arms")
    via_code("Timeout", 1, "code:Timeout resolves through 2 usual_cause arms",
             {CAUSE: MAPPING.replace("FailureCode::Timeout =>", "FailureCode::Timeout => Cause::App,\n"
                                                              "FailureCode::Timeout =>")})

    call = DIFFERS.replace("Cause::Device", "cause")
    origin = f"from {EXTRA}::find_cause"
    carried = differs(call, "carried", classification="carried", reason=origin)
    case.expect(1, "lacks function find_cause", lines=(call,), rows=(carried,))
    case.expect(1, "holds Cause::Unknown", lines=(call,), rows=(carried,),
                files={EXTRA: "fn find_cause() -> Cause { Cause::Unknown }"})
    case.expect(0, "carried 1", lines=(call,), rows=(carried,),
                files={EXTRA: "fn find_cause() -> Cause { from_driver() }"})
    for expression in ("(Cause::Unknown)", "{ Cause::Unknown }"):
        inline_unknown = call.replace("differs(cause,", f"differs({expression},")
        case.expect(1, "a carried cause expression contains Cause::Unknown", lines=(inline_unknown,),
                    rows=(differs(inline_unknown, "carried", classification="carried", reason=origin),),
                    files={EXTRA: "fn find_cause() -> Cause { from_driver() }"})

    methods = ("impl PutFailure { fn cause(&self) -> Cause { Cause::Device } }\n"
               "impl StepFailure { fn cause(&self) -> Cause { Cause::Unknown } }")
    put = differs(call, "carried", classification="carried",
                  reason=f"from {EXTRA}::PutFailure::cause")
    step = differs(call, "carried", classification="carried",
                   reason=f"from {EXTRA}::StepFailure::cause")
    case.expect(0, "carried 1", lines=(call,), rows=(put,), files={EXTRA: methods})
    case.expect(1, "StepFailure::cause holds Cause::Unknown", lines=(call,), rows=(step,),
                files={EXTRA: methods})

    temporary = 'Verified::unread("temporarily unread");'
    case.expect(1, "constructor unread disagrees with class temporary", lines=(temporary,),
                rows=(row(temporary, classification="temporary", reason="until later: no state"),))


def deadlines(case):
    def in_function(*body, deadline="one-look", after=(), reason="It differed"):
        return {"lines": ("async fn reads_it() {", *body, DIFFERS, "}", *after),
                "rows": (differs(deadline=deadline, reason=reason),)}

    again = "and the function looks again"
    case.expect(1, again, **in_function("tokio::time::sleep(pause).await;"))
    case.expect(0, "1 one-look, 1 two-valued", **in_function("pause();"))
    shown = "end the sentence with test: <name>"
    case.expect(1, shown, **in_function("sleep(pause).await;", deadline="compares"))
    case.expect(0, "2 compares", **in_function("sleep(pause).await;", deadline="compares",
                                               reason="It differed; test: it_changes"))
    case.expect(0, "3 compares", lines=("fn reads_it() {", DIFFERS, ENDED, "}"),
                rows=(differs(deadline="compares"), ended(path=CLI)))
    case.expect(1, shown, lines=("fn reads_it() {", DIFFERS, "}", "fn other() {", ENDED, "}"),
                rows=(differs(deadline="compares"), ended(path=CLI)))
    case.expect(1, "no test is named gone_since", **in_function(
        deadline="compares", reason="It differed; test: gone_since"))
    settle = ("async fn settle() {", "tokio::time::sleep(pause).await;", "}")
    case.expect(1, again, **in_function("settle().await;", after=settle))
    case.expect(0, "1 one-look", lines=(DIFFERS, *settle), rows=(differs(),))
    case.expect(1, again, **in_function("looked::until_it_stays(look, asked).await;"))

    def base(*rows):
        return {LEDGER: "\n".join((row(UNREAD), *rows))}

    case.expect(1, "no test is named gone_since", files=base(pinned("gone_since"), ended()))
    for plain in ("a_helper", "a_commented_one"):
        case.expect(1, f"no test is named {plain}", files=base(pinned(plain), ended()))
    case.expect(1, "two-valued ends its sentence with test:",
                files=base(differs(deadline="two-valued"), ended()))
    case.expect(1, "at the deadline needs one of", files=base(differs(deadline="-"), ended()))
    case.expect(1, "is not one-look", "at the deadline: 0 compares",
                files=base(pinned(), ended("one-look")))
    case.expect(1, "at the deadline: 0 two-valued", files=base(differs(), ended()))
    case.expect(1, "class R has no deadline to judge at", files={
        LEDGER: "\n".join((row(UNREAD, deadline="compares"), pinned(), ended()))})


def values(case):
    formatted_words = DIFFERS.replace('"x"', 'format!("{x} is running")')
    case.expect(0, "read values: 2 flag", lines=(formatted_words,), rows=(differs(formatted_words),))
    for value in ('ReadValue::word(format!("{x} is running"))', "ReadValue::word(why)",
                  'ReadValue::word("a sentence")', "ReadValue::word(format_args!(\"{x}\"))"):
        line = DIFFERS.replace(FLAG, value)
        case.expect(1, "a sentence dressed as a value", lines=(line,), rows=(differs(line, read=value),))
    null = "ReadValue::of(serde_json::Value::Null)"
    line = DIFFERS.replace(FLAG, null)
    case.expect(1, "requires a non-null value", lines=(line,), rows=(differs(line, read=null),))
    split = "Verified::differs("
    case.expect(1, f"{CLI}:5: code read ReadValue::flag(false)", FLAG,
                lines=(split, 'Cause::Device, ReadValue::flag(false), "x");'),
                rows=(differs(split),))

    second_value = "ReadValue::flag(false)"
    case.expect(0, "read values: 3 flag",
                lines=(split, f'Cause::Device, {FLAG}, "x");',
                       split, f'Cause::Device, {second_value}, "y");'),
                rows=(differs(split, read=second_value), differs(split)))

    handed = DIFFERS.replace(FLAG, "read")
    parameter = "fn from_parameter(read: ReadValue) {"
    case.expect(0, "1 from", lines=(parameter, handed, "}"),
                rows=(differs(handed, read=f"from {CLI}::read"),))
    external = handed.replace("Cause::Device", "FailureCode::AssertionFailed.usual_cause()")
    source = "fn read_value() -> ReadValue { value }"
    origin = f"from {EXTRA}::read_value"
    external_row = differs(external, "code:AssertionFailed", origin)
    case.expect(0, "1 from", lines=(external,), rows=(external_row,), files={EXTRA: source})
    case.expect(1, "a value with no source", lines=(parameter, handed, "}"),
                rows=(differs(handed, read="read"),))
    case.expect(1, "a value with no source", lines=(external,),
                rows=(differs(external, "code:AssertionFailed", "read"),), files={EXTRA: source})
    case.expect(1, "does not exist", lines=(external,), rows=(external_row,), omit=(EXTRA,))
    case.expect(1, "lacks function or ReadValue parameter read_value", lines=(external,),
                rows=(external_row,), files={EXTRA: "let value: ReadValue;"})
    case.expect(1, "never names ReadValue", lines=(external,), rows=(external_row,),
                files={EXTRA: "fn read_value() -> Value { value }"})
    why = handed.replace(", read,", ", why,")
    case.expect(1, "a sentence dressed as a value", lines=(parameter, why, "}"),
                rows=(differs(why, read=f"from {CLI}::read"),))
    qualified_value = "smix_runner_wire::" + FLAG
    qualified = DIFFERS.replace(FLAG, qualified_value).replace("Cause::", "smix_error::Cause::")
    case.expect(0, "device 2", "read values: 2 flag",
                lines=(qualified,), rows=(differs(qualified, read=qualified_value),))


def constructor_shapes(case):
    missed = 'Miss::read_failed(cause, "x");'
    case.expect(0, "1 failed", lines=(missed,), rows=(row(missed, classification="failed"),))
    case.expect(1, "site has no row", lines=(missed,))
    mapped = "x.map_err(Unverified::unread);"
    case.expect(0, "handed on as a function: 1", lines=(mapped,), rows=(row(mapped),))
    case.expect(1, "site has no row", lines=(mapped,))
    case.expect(1, "must be called at the site", lines=("x.map(Unverified::differs);",))

    self_mapped = "x.map_or_else(other, Self::unread);"
    mcp = {MCP: DEFS[MCP] + "\n" + self_mapped}
    case.expect(0, "handed on as a function: 1", rows=(row(self_mapped, path=MCP),), files=mcp)
    case.expect(1, "site has no row", files=mcp)
    case.expect(0, "handed on as a function: 0", lines=(self_mapped,))
    still = 'Unverified::still_changing("x", older, newer);'
    case.expect(0, "4 sites", lines=(still,), rows=(row(still),))

    extra_hit = 'Verified::differs(Cause::Unknown, ReadValue::word(why), "x");'
    case.expect(0, "read-backs: 3 sites:", lines=("#[cfg(test)]", "mod test_fixture {", extra_hit, "}"))
    case.expect(0, row(UNREAD).rsplit("\t", 1)[0], differs().rsplit("\t", 2)[0], mode=("--list",))
    case.expect(1, "must be called at the site", lines=("x.map(Unverified::differs);",), mode=("--list",))
    case.expect(1, "0 read-back sites to list", omit=tuple(BASE), mode=("--list",))


def main():
    with TemporaryDirectory(prefix="smix-read-back-gate-") as directory:
        case = Fixture(Path(directory))
        ledger_keys(case)
        variants(case)
        causes(case)
        deadlines(case)
        values(case)
        constructor_shapes(case)
        expected = 86
        if case.assertions != expected:
            raise AssertionError(f"executed {case.assertions} cases, expected {expected}")
        print(f"read-back gate self-test: {case.assertions} assertions passed")


if __name__ == "__main__":
    main()
