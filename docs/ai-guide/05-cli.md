# 05 — CLI

> What the commands of `smix` do and print, with examples. Every command and argument is listed in the [command reference](cli-reference.md), and which device each works on in the [capability matrix](capability-matrix.md). For a first run see [01-quickstart.md](01-quickstart.md).

## Looking for a target

An action that names an element looks for it first. Tree selectors and
`ocrText:` have a 5 s default target lookup. Set `--timeout-ms` on `tap`,
`sim notification tap` or `system-popup-action`, `timeoutMs` on the
[MCP selector tools](11-mcp.md#target-lookup-with-timeoutms), a duration on
the [SDK methods](09-sessions.md#rust-sdk), or `timeout:` on YAML steps
that expose it, such as `scrollUntilVisible`. A bound of zero means one
look. It covers the search and nothing after it: a fill that has found its
field goes on to tap it, wait for the focus, empty it, type and read it back
past the bound, each within the runner's own limits (emptying an Android field,
`/clear-text`, can take up to 31 s). An explicit point is used directly. When a tap or text target is
absent, the action fails without tapping or typing elsewhere. A scroll
can swipe while looking for its target. For a snapshot
of the current screen, `smix find`, `smix_find` and `runFlow.when` look
once and refuse a supplied lookup bound by name.

## `--json` on every command

Every command takes `--json` and then prints one JSON object on stdout
instead of text: the command's own fields with `ok` beside them, nothing
wrapped around them. Field names are camelCase. Four commands have no
`--json`: `sim exec` (prints what simctl prints), `runner forward` and
`runner supervise` (stay in the foreground), `guard lifecycle` (a hook's
protocol on stdin and its exit code). Each says why on a line of its
`--help` that starts `No --json:`.

- A command that reads prints what it read: `find` prints `exists` and
  `selector` (and exits 0 either way) from one look, `wait-for` prints `found` and
  `waitedMs` after looking until the element is there or `--timeout-ms` has
  passed. `find` takes no `--timeout-ms`: given one it exits 2 before asking
  the runner anything, with the sentence ``find looks once and takes no
  --timeout-ms; to wait for an element use `smix wait-for <selector>
  --timeout-ms <ms>` ``; `sim list` prints `devices`, `sim crashes` prints `crashes`,
  `sim notification list` prints `notifications`, `system-popups` prints
  `popups`, `sim frontmost` prints `package` and `activity` (both `null`
  when nothing is in front), `sim screenshot` prints `result` (`path`,
  `bytes`), `sim budget` prints `room` (`budgetGib`, `usedGib`, `freeGib`),
  `short`, `avdHomeOnly`, `avdHome` and `notCounted`, `record status` prints
  `recording` and `output`, `bench` prints `metrics` (each with
  `name` and `ns`) and `regressed`, `diagnostic store` prints `stores`,
  `authoring suggest` prints `suggestions` (an empty list, `ok: true` and
  exit 0 when nothing matched), `authoring diff-tree` prints
  `differences`, `lease status --scope` with no name prints `scopes`.
- A command that checks the screen against something the caller supplied
  fails when it does not match; a command that looks for something answers
  what it found. `wait-for` that ran out of time and `authoring diff-tree`
  that found a difference exit 1 and print the failure object below with
  their own fields kept in it; `find` and `authoring suggest` that found
  nothing exit 0 with `ok: true`.
- A command that changes something prints a result that says whether the
  change was read back (next section): the commands that touch, type and
  gesture through a runner, the `sim` commands that start, stop and arrange
  a device and its apps, and the commands that change what this machine
  holds (`runner`, `capsule`, `record`, `lease`, `down`, `cleanup`,
  `migrate`, `annotate`, the `authoring` commands that write a file).
- A command with nothing of its own to print prints `{"ok": true, "verb":
  "sim install"}`: that it did what was asked, and which command it was.
  `ok` is false exactly when the exit code is not 0.
- A command that ends in an error prints the failure shape of the next
  item, whichever command it was, with `windows`, `visibleTotal` and
  `visibleElements` null when no screen was read: a command line refused
  before anything ran (`cause: "flow"`: a flag or a command that does not
  exist, a missing value, a 26 spelling, a selector named twice, an
  `--owner` that is not a name, a value typed for another kind of device),
  a device nobody registered (`flow`), a device another session holds
  (`host`, exit 7), a registry file that cannot be read (`host`), and a
  failure of `xcrun simctl`, `adb` or `devicectl` that the command handed
  up as it was: the tool could not be started or timed out (`host`), the
  device is locked, still starting or did not take the change (`device`),
  the app is not installed (`flow`) or has no launcher activity (`app`).
  A ledger or a store of this machine that cannot be found, read or
  written, or that says two things about a device, is `host`: no home
  directory to keep ledgers in, no `.smix/` workspace above the working
  directory, a diagnostic store that does not open, a lease that cannot be
  released. `fill` with neither `--text` nor `--text-env`, and a
  `SMIX_RUNNER_PORT` that is not a port, are `flow`. `annotate` says
  `host` for an image or font that cannot be read and an output that
  cannot be written, `flow` for a file that is no image, an annotation
  that does not parse and an unknown `--compression`, and `smix` when
  drawing itself fails.
  The refusals that choose an exit code of their own print it too: a lease
  scope another holder has, from `lease acquire`, `lease scope --remove`
  and any device command on a device in that scope (`host`, exit 7);
  `lease renew` by a holder that does not hold the scope (`flow`, exit 1);
  two ledgers that disagree about a device in `lease reconcile` (`host`);
  `cleanup` with no owner, `migrate --in-place` with no path, `sim
  screenshot - --json`, `capsule down --runner-port` naming another port
  than the capsule's, a file `--host` cannot send (`flow`, exit 2); a
  machine `--host` could not reach to stage files or start ssh on (`host`,
  exit 255); an ssh that `--host` started ending with 255 or stopped by a
  signal after the command over there began (`host`, exit 255 or 1, and
  130 or 143 when it was stopped here); a
  ledger `cleanup` could not read (`host`).
  `code` is `DRIVER_ERROR` for all of these but a screenshot held back by
  the pacer (`CAPTURE_BACKPRESSURE`). One kind is `cause: "unknown"`:
  another program or the system ended in failure and gave only words,
  with nothing smix can branch on (a tool that exited non-zero: its exit
  code and stderr are in `message`, and smix does not read whose failure
  they name). Every error smix builds itself is judged. `unknown` says smix did not establish
  whose failure it is, not that it is nobody's. `message` is the sentence
  stderr carries after `error: `, with nothing added. For a line
  that does not parse, `--json` is read off the words as typed: a word of
  its own before any `--`; `verb` is the deepest command the words name.
  A line that stops at a group of commands, or goes wrong there, has the
  group (`smix sim --json`: `"sim"`); `verb` is `null` when the line
  named no command (`smix --json`). Both exit 2 with this object.
- A command that reports a failure in a result of its own (a change that
  left something behind, a list with a part that could not be read) prints
  that result with `ok: false`; the reason is in it and on stderr. Beside
  `ok` it has `cause`, whose failure it is (one of the seven words in the
  errors guide), judged where the result is built; a result that is ok has
  no `cause` key. These are the results of `sim boot`, `runner up`,
  `runner down`, `capsule down`, `cleanup --orphans` and `migrate` (the
  sentence is `why`) and of `status` (the sentences are in `unreadable`).
  `sim list` whose simulators simctl did not list prints the failure
  shape of the item above with `devices`, the Android rows, in it.
  `sim budget` with no room has `cause: "host"` beside `room` and `short`,
  and `bench` with a metric past its baseline `cause: "unknown"` (the code
  measured, or the load on the machine that measured it).
  Where one result reports several things that failed (`migrate`'s
  `failed`, `status`'s `unreadable`, the `steps` of `capsule down` and
  `cleanup --owner`), each item has its own `cause` and
  `message`, in the order they happened, and the result's `cause` is the
  first item's: an item further down can be someone else's failure.
  `cause` is `unknown` where smix has only a tool's sentence, or a count
  of things that each failed for a reason of their own (`cleanup
  --orphans`). With `--host`, the object is the one the command printed on the other
  machine; when ssh ends with 255 after that command started, or the
  command is stopped by a signal before it printed one, the object is a
  failure of `cause: "host"` printed here.
- A command that drives a runner and fails prints the failure instead:
  `ok` (false), `device`, `verb`, `cause` (whose failure it is, one of the
  seven words in the errors guide), `code`, `message`, `hint`, `stepIndex`
  (null: a command is not inside a flow), `windows`, `visibleTotal`,
  `visibleElements` and `suggestions`. `windows`, `visibleTotal` and
  `visibleElements` are null when the screen was not read for the failure.
  A failure decided by a reading that differs from what was asked (a
  `TAP_MISSED`, a `fill` whose field reads other text) also has
  `readOutcome: "differs"`, `read`, the value read, and `why`, the same
  sentence as `message`. These are `tap`, `long-press`, `fill`, `scroll`, `swipe`, `press-key`,
  `drag`, `pinch`, `hover`, `rotate-crown`, `window-size`,
  `hide-keyboard`, `system-popup-action`, and `find`, `tree`, `describe`
  and `system-popups` when they fail. A `hide-keyboard` the runner refused
  reads the tree once more and adds `after: {"keyboard": true}` (or
  `false`), the keyboard as that read found it; `after` is left out when
  the tree could not be read. `wait-for` that ran out of time prints the
  same object with `cause: "unknown"` and `code: "TIMEOUT"`, and `found`
  and `waitedMs` beside them. `authoring diff-tree` whose tree differs from
  the baseline prints it with `cause: "app"`, `code: "ASSERTION_FAILED"`
  and `differences` beside them. A command that exits non-zero having
  built no object of its own prints it with `cause: "unknown"` and a
  `message` that points at stderr. The text on stderr is unchanged.
- `sim log --json` prints one object a line, `{"line": "…"}` for each log
  line, and ends with `{"ok": …, "verb": "sim log"}`.
- `sim screenshot --device <DEVICE> - --json` is refused: `-` writes the
  PNG to stdout, where the object would go.

### Which smix this is (`smix --version`)

```bash
smix --version          # smix 27.0.0 (0123456789ab)
smix --version --json   # one object, exit 0
```

`smix --version` (or `-V`) prints one line on stdout and exits 0. The line
begins `smix <version>`, the version being three numbers with dots between
them, and that beginning does not change within 27.x: a script reads the
major version with `^smix (\d+)\.`. What follows the version is a space and,
in parentheses, the 12-digit commit the binary was built from, or `commit
unknown` where the build could not tell.

With `--json`, typed before or after `--version`, the answer is one object:

| Field | What it is |
|---|---|
| `ok` | `true` |
| `version` | the version, as in the text line: `"27.0.0"` |
| `commit` | the 12-digit commit, or `null` where the build could not tell |
| `wireSchema.supports` | the wire schemas this smix speaks to a runner, a list of numbers. A runner's `/health` names its own in `wireSchema.supports`, and `runner up` needs one in common |
| `runnerSources.ios`, `runnerSources.android` | the stamp of the iOS and of the Android runner project this binary carries: the version, a space, and 16 hex digits read from the packed sources. `runner install --json` reports the one of the platform it installed as `after.stamp`. Two binaries with the same stamp build the same runner |

`--version` answers for the binary that was run and reads nothing else on
the line: with `--host <HOST>` the other machine is not asked, and `--owner`
is not checked. It is a flag of `smix` itself; after a command (`smix sim
boot --version`) it is a usage error, exit 2.

`--help` prints text. `<command> --help --json` prints the same help and
exits 0. `--json` belongs to a command, so `smix --json` with no command
and `smix sim --json` are usage errors, exit 2.

### The result of a command that changes something

```json
{
  "ok": false,
  "cause": "device",
  "device": { "id": "emulator-5554", "kind": "emulator" },
  "verb": "window-size",
  "before": null,
  "after": { "widthDp": 800, "heightDp": 600 },
  "verified": false,
  "why": "the window was asked to be 1024x768 dp and reads back at 800x600 dp: the app or the system kept it at another size",
  "readOutcome": "differs",
  "read": { "widthDp": 800, "heightDp": 600 }
}
```

| Field | What it says |
|---|---|
| `ok` | The command did what it was asked and nothing it read back differs from that. False exactly when the exit code is not 0. |
| `cause` | Present when `ok` is false: whose failure it is. For a reading that differs, the cause of whoever answered otherwise (the device, the app). |
| `device` | `id` and `kind` (`simulator`, `emulator`, `physical-ios`, `physical-android`) of the device named with `--device`. A command addressed by `--runner-port` or `SMIX_RUNNER_PORT` alone names the device whose runner this machine recorded as started on that port (by `smix runner up`) and still running. `null` when the command acts on no device, when no such record names exactly one device for the port (a runner started some other way), and when nothing on this machine tells the device's kind. |
| `verb` | The command, as `sim permission`. |
| `before`, `after` | What was read before and after the change, in the command's own shape. `null` when it was not read, never `{}`. A command that reads back a setting it wrote itself names in `after.read` where it read it (below). |
| `verified` | `after` was read back and is what was asked for. |
| `why` | When `verified` is false: why the change could not be read, or what was read instead. `null` when `verified` is true. A sentence for a person: a program reads `readOutcome`, `read`, `lastReads`, `misses` and `cause`, never the words of `why`. |
| `readOutcome` | What the read-back came to: `matched` (read as asked; `verified` is true), `differs` (read, and another value than the one asked for), `unread` (no reading that can be judged: nothing was read, or what was read still changed when the looking ended). |
| `lastReads` | On an `unread` whose reading still changed when the looking ended: the last two reads, older first. Absent from every other result. On a result with one value it is at the top; on a result that lists `misses` it is on the row that was still changing and never at the top. |
| `read` | On a `differs`: the value read, in the command's own form (a word, `true` / `false`, a number, an object, `{"chars": n}` for a field whose text is not shown). Absent otherwise. A long text under `read` is cut; see [ASSERTION_FAILED](07-errors.md#assertion_failed). |
| `allowedBy` | On a `differs` that a switch accepts: the switch, as `SMIX_TAP_HIT_MISMATCH=warn`. The result is then `ok: true`, exit 0, with `read` beside it. |
| `misses` | On a command that sets several settings at once (`sim settings`, `sim accessibility`, `sim locale`, and the default settings of `sim boot` and of `runner up` on iOS): one row for each setting that did not read as asked, a list of one row for one miss. Each row has the keys `setting`, `asked`, `read`, `readOutcome`, `cause`, `why`, in that order, and `lastReads` on a row that was still changing. `setting` and `asked` are `null` on a row that belongs to no one setting; `read` is `null` where nothing was read; `cause` is `null` on an `unread` row, except a row whose read failed between smix and its runner, which names whose that failure is. A result holding a `differs` row and an `unread` row is `differs`; the top-level `read` and `cause` come from the same row, the first that differs, and the top-level `cause` is the one all `differs` rows share where they share one. A caller that routes on the cause reads the rows. The rows come in a fixed order: for `sim settings` the order the settings were given; for `sim accessibility` the fixed order the command lists its switches (`--screen-reader`, `--switch-control`, `--reduce-motion`, `--reduce-transparency`, `--bold-text`, `--increase-contrast`, `--text-size`), then the rows about what an app reads; for `sim locale` language, then region. |
| `lookedMs` | How long a read-back that reads again took, in whole milliseconds (below). Absent from a result whose read-back reads once. |
| `readOnce` | `true` when `verified: true` came from a read that answered at the first look that read what was asked, and the device can undo that state afterwards (the table below). Absent otherwise: from a result that is not verified, from a read that required the state to stay, and from `sim terminate --signal KILL`. |

Some changes finish on the device after the call that asked for them has
returned: a stopped app's process ends, a dismissed popup leaves the list,
an app comes in front. A read-back of such a change reads again, with a
0.1 s rest between two reads and none before the first, until it reads
what was asked for or 3 s have passed. It then answers `verified: false`
with what it last read, and `why` says `after looking until the 3 s bound`
(once for each setting, where a command sets several). At the bound the
last two looks decide: the same other value at both is `differs`; two
different values are `unread`, with both in `lastReads`, older first; a
single look, or a last look with no read before it, is `unread` without
`lastReads`, and `why` says that whether it still changes is not known.
The sentence names
the bound, not the time taken, so it is the same on every run. The time
is in `lookedMs`: from the start of the first read to the end of the last,
on every result of a read-back that reads again, whichever way the looking
ended (what was asked was read, the same other value was read at two looks
in a row, or the 3 s passed). The reads count in it, so where one read is
slow itself (`sim settings` reads each setting with its own simctl or adb
command) `lookedMs` is more than 3000. `sim accessibility` with a runner up
reads twice this way, the setting and then what an app reads, and gives
the sum. A read-back that reads once has no `lookedMs`, except `sim
launch`, which says how long its read took whichever way it ended, a read
that failed included.
A read that fails is not made again: `why` is the read's error. One read
through a runner that takes the connection and never answers can itself
take a while, because each request to the runner is waited for its
route's longest wait and a read is sent up to 3 times: the read of a
hardware keyboard (`GET /keyboard-state`, 51 s for each try) takes up to
153 s, and `why` then says `took the /keyboard-state request and did not
answer within 153 s (3 tries of 51 s)`, followed by one possible reason (the
app under test keeping the runner waiting, for example on a busy main
thread) and what to look at next. This differs from a runner that could
not be reached at all, which `why` says as `could not be reached`. The
failure of a command that ends on such a read has `cause: "host"`. `sim settings hardware-keyboard` reads the keyboard once
before the change and once after it, so against such a runner it takes
about 306 s. The read-backs that look this way: `system-popup-action`
(the popup list), `sim terminate` (the app's process), `sim launch` on a
simulator (the app's process), `sim launch` on Android without a runner
and `sim notification tap` on Android (the resumed app), `runner down` on
Android (the runner's process), `sim
accessibility` that changed a switch (what an app reads, while it differs
from the setting) and `sim orientation` on an iPhone or iPad that does not
fold (the orientation the runner reads). `sim terminate --signal KILL`
reads again too, for up to 15 s with 0.2 s between two reads, until the
process is gone and has its exit record; without them it fails.

Three of them read a state the device can take back after it was read: an
app that is listed as running and has crashed a moment later, an app that
is resumed and hands over to another activity, a device still turning. `sim
launch` on Android without a runner, `sim notification tap` on Android and
`sim orientation` answer `verified: true` only when the state was read as
asked at every look for 0.5 s on end (`sim launch` on a simulator also looks
at the app's process until it has stayed 0.5 s, and then needs XCUITest as
well); a look that reads
otherwise starts the 0.5 s again. So each of these takes at least 0.5 s
longer than its act when it is verified. A state that was read as asked
and lost answers `verified: false`, and `why` names both readings: `<app>
had a process on <device> (the simulator's launchd) and it did not stay so
for 0.5 s on end (once in the 3 s it was looked for): it has none`; `adb
dumpsys activity said <app> was resumed and it did not stay so for 0.5 s
on end (once in the 3 s it was looked for): <other> is resumed`.

Ten read-backs read a state the device can undo after the answer. Seven
of them were read on a device after a `verified: true` to see whether it
did. One, `system-popup-action` on Android, was seen undone within half a
second and reads until the state has stayed 0.5 s, like `sim launch`
above. The others answer at the first look that reads what was asked and
say so with `readOnce: true` beside `verified`. Two were not read after a
`verified: true`, and they too answer at the first look and say so:
`window-size`, and `sim launch` with a runner up, where no launch was
verified in the rounds read. `sim wake` and `sim lock` were read in part
and say so as well. A result with `readOnce: true` says the state
was so at that look and no more: read again when a later step depends on
it. A cell with `—` is a read the platform does not make.

On Android, when a later step depends on the keyboard being down and
`hide-keyboard` came right after a tap on a field, read again: the
keyboard was up at the first read after the answer in every such round.

`system-popup-action` goes by the device's own platform, or by
`--platform` where the device is not known. Given a `--runner-port` that
no recorded runner is on and no `--platform`, it cannot tell which it is:
it reads until the popup has stayed gone 0.5 s, and does not say
`readOnce`.

| Read-back | iOS | Android | What can undo it | What was read |
|---|---|---|---|---|
| `hide-keyboard` | read once | read once | a field that takes the focus back opens the keyboard again; on Android possibly also a keyboard that was still coming up when it was asked to go, which is not known | iOS: the keyboard did not come back within 2 s in 40 of 40 rounds, on two screens (on iOS 27 a keyboard has also been seen to leave the tree and return about 1 s later). Android: hidden right after the tap that raised it, it was up at the first read after the answer in 10 of 10 rounds, six of which had answered `verified: true`, and the time between the answer and that read was not recorded; hidden after it had been up for 2 s, it stayed down for 2 s in 10 of 10 |
| `window-size` | — | read once | the app or the system resizing the window again | not read: the emulator's app filled the display and has no window size to set |
| `sim launch (runner up)` | read once | read once | the app crashing, or another activity coming in front after the launch was read | no verified launch was read: in 20 of 20 rounds the app had handed over to the settings before the answer, which was `verified: false` |
| `smix_launch_app` | read once | read once | an app that crashes a moment after it is read in front and listed as running, or another app coming in front | iOS: the app stayed listed for 2 s in 20 of 20 rounds, read about every 0.2 s. Android: the read of `sim launch (runner up)`, and no verified launch was read |
| `system-popup-action` | read once | stays 0.5 s | an app that asks for the same permission again at once | Android: of 7 rounds answered `verified: true`, the popup was back by the first look in 4 (117 to 150 ms after the answer) and at 237 ms in one, and not within 3 s in 2. iOS: it was not back within 3 s in 5 of 5 rounds, first looked for about 0.5 s after the answer and then every 0.5 s; an app asking again did not show it, 5 of 5 |
| `sim terminate` | read once | read once | another process starting the app again, such as a notification sent to it | the process did not come back within 3 s in 10 of 10 rounds on each platform; on iOS the first look came 0.2 s after the answer, and the next ones every 0.2 s |
| `sim terminate --reclaim` | read once | read once | a sticky service the system restarts with its process | Android: the process came back in 2 of 10 rounds, after 0.7 s and 3.7 s; on a simulator `--reclaim` is the same as without it |
| `sim wake / sim lock` | read once | read once | the screen timing out, a notification lighting it | read in part. iOS: a lock held at every look, the first 0.12 to 0.16 s after the answer, one every 0.2 s and the last at 4.9 s, in the 4 of 10 rounds that could be judged, with no control round. Android: a wake held for 9 s in 3 of 3 rounds, read every second; after `sim lock` the screen read `Asleep` or `Dozing` at every look of 10 rounds, the first 0.12 to 0.14 s after the answer, but the check also asked for a lock screen, which the emulator does not have, so those rounds were not judged: a lock screen read up after `sim lock` was never seen. Whether the state is undone is not known |
| `sim accessibility (app side)` | read once | read once | an app that reads the setting once and keeps it | what the app read did not change within 5 s in 10 of 10 rounds on each platform; the first look came 0.3 to 0.6 s after the answer on Android, with one every 0.2 s, and 1.1 to 2.0 s after it on iOS, with one every 1 to 2 s |
| `press-key (focus)` | read once | — | the app moving the focus again | tab moved the focus in 10 of 10 rounds, return took it off the field in 10 of 10, and neither was undone within 2 s |

A read never seen undone was read in 40 rounds for `hide-keyboard` on iOS
(a state undone in more than about 7% of runs would have shown, at 95%
confidence), in 20 for `smix_launch_app` on iOS (about 14%), in 10 (about 26%)
or, for `system-popup-action` on iOS, in 5 (about 45%). What happened
between the answer and the first look was not seen. The runner's own
answers carry the same flag: see [the wire format](wire-format.md).

For `sim orientation`: on an emulator and on an iPhone or iPad that does not fold it
answers `verified: true` only when the
orientation was read as asked at every look for 0.5 s on end; a look that
reads otherwise starts the 0.5 s again. On an iPhone or iPad that does not
fold the looks are 0.1 s apart, and an orientation that was read as asked
and lost answers `verified: false` with `after.orientation` the one last
read and a `why` that names both: `the runner read the device as portrait
and it did not stay so for 0.5 s on end (once in the 3 s it was looked
for): it now reads the device as landscapeRight`. A device never read as
asked keeps `asked for <orientation> and the runner reads the device as
<other> after looking until the 3 s bound`; a 27 runner reads the device back itself for
3 s before answering, and then the `why` is `asked for <orientation> and the
runner read the device back as <other> after the turn` with no looks of its
own, and a reading that is no orientation (`faceUp`, `faceDown`, `unknown`)
reads nothing. On Android the runner looks every 0.05 s,
and a rotation read and lost comes back as `the turn was made and the
display's rotation reads otherwise: the display read rotation 1 and did not
stay there: it reads 0 (asked for 1)`, followed by what the app in front
asks for. A verified turn therefore takes at least 0.5 s.

`fill` reads the focused field before the keys, after any clear, and
again after typing. For a named field it checks for the typed text after
replacement. For `focused` it checks for the previous text with the new
text entered once. Use `--reads` or `--reads-env` to supply the
expected replacement or insertion when an app reformats the text.
A masking field is checked by length. Two consecutive reads 100 ms apart
that match the expected value give `verified: true`. A fill fails
with exit 1, code `ASSERTION_FAILED` and cause `app` when two reads in a
row agree on other text. While the field shows nothing of the expected
text yet, or only its beginning, smix first keeps reading, for up to 3 s
by default. The
message shows what a plain field read or the length of a masking field.
On Android, supplying the expected reading disables the per-chunk
checks: keys that did not arrive are never sent again, and the fill then
fails this check.

An Android fill empties the field first, and `clearedBy` in the result says
how: `select-delete` (select all and Delete, as keys), `set-text` (its text
was set to nothing), `key-events` (delete keys, at most 64) or
`already-empty`. A Compose field, and any field before Android 14 (API 34),
where the runner cannot read past its cached window list to see that the keys
go to the field's window, is `set-text`; any other field is
`select-delete`, and `set-text` when the keys did not select or delete all
its text. A runner older than 27.0 never says `select-delete`. The key is
left out on iOS.

A keyboard that has just started can refuse the first keys typed after a
View's text was set. Measured on an API 36 emulator with Gboard: keys were
refused in 20 fills of 20 when the fill's own tap was what first showed the
new keyboard process, and in none of 26 when that keyboard had been shown
before the tap. The keys of `select-delete` do not cause it. What is left of
it:

- a field cleared by `set-text`, which before Android 14 is every field that
  held text: there a keyboard that has just started can still refuse the
  first keys. Without `--reads` smix types the missing
  keys again. With `--reads` the fill fails, and its message says that the
  field was cleared by setting its text: fill it again, or fill it without
  `--reads`
- a text set on the field (`fill --set-text`, or text past plain ASCII)
  followed by a step that types. The typing step reports what it read, and
  does not say that the step before it set the text
- an app that sets the empty text itself when the field goes empty.
  `clearedBy` is then `select-delete`, and the failure does not name the
  keyboard. When the app puts other text back, the runner clears once more
  by a set: `clearedBy` is `set-text`, and a failure with `--reads` names it
- a Compose field so old that its nodes do not list
  `androidx.compose.ui.semantics.id` is taken for a View and cleared by keys

An app that acts on `Ctrl+A` or Delete itself hears them now. For an app
that this upsets, `fill --set-text` clears and writes without any key; a
field that refuses the set keeps its text, and the fill fails.

For `fill`, `verified: false` means there was no judgeable reading. The
field may supply no value, leave the screen or lose focus. If it is
still changing after 3 s, the result gives the last two readings. An
older runner gives a warning and leaves the readings unknown. On iOS the
runner cannot tell a value equal to the placeholder from the
placeholder, so text equal to it cannot be told from nothing typed. Type
other text or read the field yourself. On iOS, a field without an
accessibility identifier is identified by type and frame, marked
`identifiedBy: "typeAndFrame"` with low confidence; while the field is
cleared, by type alone. Android reads the editable node and reports
`identifiedBy: "node"`.

A named fill tells the runner what it tapped and where. The runner
types or deletes only when it sees the keyboard focus in the tapped
element, under it in the tree, or drawn inside its bounds, or, when it
finds no element with the element's identifier, label or (Android)
words, in a field at the place that was tapped. Otherwise it looks
again for up to 6 s and then refuses with `ELEMENT_NOT_FOUND`, sends no
key in that request and says where the focus is or that no element held
it. On Android a field needs a focused node that takes text, and a fill
refused after its clear says what that clear did to the field.
`focusJudged` is `in` or `inBox` when the focus was seen where the tap
went. On iOS `--force-key-events` sends the keys when the runner did not
see the focus there: the result is then `verified: false`, `focusJudged`
is what its one look saw (`elsewhere`, `noFocusSeen` or
`tappedNotSeen`), nothing is read after the keys, and `warning` says
that text the field already held may remain. The answer of a 26.16 runner
leaves `focusJudged` out; the result is then `verified: false` and
`warning` gives the commands that replace the runner.
The key is absent for `focused`. On Android `fill`, `fill --set-text` and clear
prefer an input field over other selector matches, as on iOS.

`sim settings`, `sim accessibility` and `sim locale` read the same way a
setting the device may keep at another value than the one set, a size it
rounds or holds within its own limits: the read goes on for the 3 s while
the setting still reads what it read before the change, or while two reads
in a row differ. Two reads in a row of the same other value are the
answer, and `why` says `<setting> was set to <value> and reads <read>, and
read the same at two looks in a row`.

A read-back comes to one of three outcomes, in `readOutcome`:

- `matched`: the change reads as asked. `verified: true`, exit 0.
- `differs`: the change was read and reads otherwise. The command fails:
  exit 1, `ok: false`, `cause` naming whoever answered otherwise and `read`
  the value read. Without `--json` it prints `error: <why>` on stderr. A
  switch that accepts the difference (`SMIX_TAP_HIT_MISMATCH=warn` for a
  tap) leaves it `ok: true` and exit 0, names itself in `allowedBy`, and
  keeps `read`.
- `unread`: no reading could be judged. `verified: false`, `ok: true` and
  exit 0: the command acted and could not confirm the result. Accept that,
  or check with a read of your own. Without `--json` it adds one line,
  `  not verified: <why>`.

`verified: true` says what the read-back read, and no more. Where a command
reads back the thing it wrote itself, the answer does not say that an app
took the change. Seven of these commands say in `after.read` where the
read was made: one word fixed for each command, except `sim orientation`,
which says the word of the reader its turn went through:

- `runner-set-value`: the runner made the change and the same runner read
  it back
- `settings-store`: the system's store of settings the command wrote to
  (for `sim settings --default`, the defaults file on this machine)
- `grant-record`: the system's record of what an app is granted
- `forward-list`: adb's list of forwarded ports
- `devicectl-display`: `devicectl` read the facing of a foldable
  simulator's lit screen, which the runner neither turned nor read

`after.read` is there whenever `after` is; a result with `after: null`
read nothing. It says where the value was read, not whether the value
was required to stay.

| Command | `after.read` | The read-back reads | It does not read |
|---|---|---|---|
| `sim orientation` on an iPhone or iPad | `runner-set-value` | the orientation the runner has just set (`XCUIDevice.shared.orientation`), not the app's layout. The app's frame is read once more after it, as `after.appFrame`, and `after.appTurned` says whether the app turned | whether the app's interface turned, except as `after.appTurned` reads it from the frame: an app that supports portrait only stays in portrait on a device turned to landscape, the turn is verified, and `after.appTurned` is `false` |
| `sim orientation` on Android | `runner-set-value` | the display's rotation, read by the runner that turned it | the app's layout. An app that fixes its orientation keeps the display where it is, which is read: `verified: false`, naming the app and the orientation it asks for |
| `sim orientation` on a foldable iOS simulator | `devicectl-display` | the lit screen's facing, as `devicectl` reads it | the app's layout |
| `sim settings`, `sim locale` | `settings-store` | the stored setting, through `defaults` and `simctl` on a simulator and `settings`, `wm` and `cmd` on Android | whether an app already running took it: a language, a region, an hour cycle, units, right-to-left layout, dark mode as the app's configuration |
| `sim accessibility` | — | the stored setting, as `sim settings` reads it; with a runner up on the device, also what the runner's app sees | whether another app already running took it |
| `sim stay-awake` | `settings-store` | the setting `stay_on_while_plugged_in` | whether the screen stays on |
| `sim permission` | `grant-record` | the system's record of the permission | whether a running app has asked again and seen it |
| `sim reverse` | `forward-list` | adb's list of reversed ports | whether the device can connect through the port |
| `window-size` | `runner-set-value` | the window's bounds as the system reports them, read by the runner that resized it | what the app drew at that size |
| `sim keyboard --full-access` | — | the preference; `takesEffect` in the result says when it applies | — |

`after.appFrame` is the app's frame from the runner's `/coordinate-space`
(`x`, `y`, `w`, `h` in points), read once after the orientation was
read; `null` when that read did not answer, and then the text output
says why in a line `  app frame not read: <why>`. `after.appTurned` is `true`
when the frame is wider than tall for a landscape asked for, or taller
than wide for a portrait; `false` the other way; `null` for a square
frame or a frame not read. A frame cannot tell portrait from upside
down. Both appear only on an iPhone or iPad that does not fold, and only
when the orientation was read. `verified` does not change with them: it
still says the runner reads the device as asked.

| Command | `verified` is true when | `before` / `after` |
|---|---|---|
| `tap` | the touch landed inside the element aimed at (the hit check). A `point:` or `ocrText:` target has no element to compare, so it is false with the reason | — |
| `long-press` | as `tap` | — |
| `fill` | the expected value is read twice in a row. A masking field is checked by length. Two reads in a row that agree on other text fail; while the field shows nothing of the expected text yet, or only its beginning, smix first keeps reading, for up to 3 s by default. An unreadable or still-changing field answers `verified: false` with a reason | `before.chars`, `after.chars` and their `masked` flags, `identifiedBy`, `focusJudged` when available. A mismatch gives `read` (text or `{"chars": N}` for a masking field or a declared secret). On a fill's result `lastReads` is at the top level and appears only when the field is still changing, older read first. Read these keys. Do not take the value out of the message |
| `scroll` | the target was found in the tree, wholly in view, by the look made after the last swipe. One exception counts as in view: a target the status bar partly covers once the screen can scroll no further. A target found by OCR (`ocrText:`) is a text frame, not an element, and is false with the reason | — |
| `hide-keyboard` | a tree read after the runner answered has no keyboard in it. The tree is read again, every 0.1 s in the first second and every 0.3 s after it, until the keyboard is out of it: a keyboard on its way out is still in the tree for a moment. A read begun 2 s after the first that still holds one ends the wait: false, with `a keyboard was still in the tree at each of <n> reads over <seconds> s after it was told to go`. On iOS and on Android alike | `after.keyboard` |
| `system-popup-action` | no popup listed afterwards has the title of the one pressed, under any id (an id is a place in the list); the list is read for up to 3 s after the press. False with the reason when the list could not be read before the press (`before` is `null`; the button is pressed all the same) or after it | `before.popups`, `after.popups`: the ids listed |
| `window-size` | the window reads back at the size asked for, in dp and in the runner's own comparison in pixels. Another size read at the last two looks fails the command (exit 1, `cause: device`, `read` the size); two different sizes are `unread` with `lastReads`, exit 0 | `after.widthDp`, `after.heightDp` |
| `press-key back` | the runner saw the screen change after the press: its answer says `titleChanged` (iOS) or `screenChanged` (Android). False with the runner's word when it settled another way — on iOS `sustainedAbsence` (the navigation bar stayed absent, which the runner takes for a destination without one; no new title was seen) and `noIdentity` (the screen had no title before the press, so the runner waited a fixed time without looking) — and when the runner did not say. The command fails when the runner saw that nothing went back | — |
| `press-key` for tab, return and shift+tab on an iPhone or iPad whose runner reports the keyboard state | the focused element, read again after the key every 0.1 s until it is another element than before it or 3 s have passed (`lookedMs` says how long), is another element: compared by identifier when both have one, so a label that changed on one element is not a move; otherwise by identifier, label and role. False with `why` when it is still the same at the bound (`the focused element is the same before and after the key (<the element, or "nothing is focused">), after looking until the 3 s bound; what else the key did is the app's state`), when the focus could not be read before or after the key (`the focused element could not be read before the key …`: the app was not in front or its elements could not be read — that is not "it stayed"), and when the key was sent and the read after it failed (`the key was sent, and the keyboard state could not be read after it: …`; the command exits 0, the key is not sent again, and `after` carries `sentAs` alone) | `before.focused`, `after.focused`: `{identifier, label, role}` or `null`; `after.hardwareKeyboard`: `connected` or `not-connected`, as the device reports it; `after.hardwareKeyboardSet`: `true` when a keyboard was set on for this simulator through `smix sim settings` on this machine, the one thing a hardware key is sent by; `after.sentAs`: `hardware key` or `software keyboard` |
| `press-key <key>` on an iPhone or iPad for every other key, and every combination but shift+tab | nothing: these keys have no effect the focused element shows, so the result answers at once, waits for nothing and has no `lookedMs`. `verified` is false and `why` names the kind of key: `an arrow key has no read-back: it may move a caret, a selection or nothing`; `a delete key has no read-back: it may remove a character, a selection or nothing`; `a space key has no read-back: it may type a space, press the focused control or nothing`; `an escape key has no read-back: it may dismiss something, cancel an edit or nothing`; `a device button has no read-back: it acts on the device and not on the focused element` (home, lock, volume up, volume down); `a key pressed with modifiers held has no read-back: it may run a key command of the app, move the focus or nothing`. The arrow, delete, space, escape and combination sentences hold where the keyboard state was read before the key; the device-button sentence holds everywhere | `before.focused` where the runner reports the keyboard state; `after.sentAs` |

These never read back, and say why in `why`, word for word:

| Command | `why` |
|---|---|
| `press-key` (any key but `back` on Android; every key but a device button and `back`, where the runner reports no keyboard state, as on an Apple TV). On iOS `after.sentAs` says `runner key` | a device button, a key on Android and a key on a device whose runner reports no keyboard state leave nothing that can be read; on an iPhone or iPad the focused element is read before and after the key |
| `swipe` | a swipe names no target to read back |
| `pinch` | a zoom level is the app's own state |
| `rotate-crown` | a crown has no position to read |
| `drag` | where a drop lands is the app's to decide |
| `hover` | no platform reports what is hovered |

#### A device's power and its apps

Every row names the device in `device` unless it says otherwise. A physical
iPhone is driven through `devicectl`, which smix asks only to act: an app
installed, removed, launched or stopped there is `verified: false` with
`smix reads no app list from an iPhone: devicectl is only asked to act on one`.

| Command | `verified` is true when | `before` / `after` |
|---|---|---|
| `sim boot` | **iOS simulator**: simctl's device list, read after smix's own calls on the device (its registered locale, this machine's default settings), says `Booted`. Another state fails the command, `cause: device`, `read` the state. **Android emulator**: the device, asked again after smix's own calls on it (the unlock, the default settings), answers as booted with the boot id it had when it came up, and `dumpsys power` and `dumpsys window` each answered with their own dump while that boot id held, before smix's own calls. When it does not answer as that boot, the command fails (exit 1) and `booted:` is not printed. A boot that held while `dumpsys power` or `dumpsys window` had not answered when its 180 s ran out is `verified: false` naming the service that did not answer, `booted:` is still printed and the exit code is 0. This machine's default settings (`sim settings --default`) are held to the rule `sim settings` follows: a default that reads otherwise fails the boot (exit 1) with every default that missed in `misses`; defaults that could not be read back, none reading otherwise, leave the boot as the device read it, are listed in `misses`, and one line `settings: <id>: <why> (not read back)` goes to stderr. | Android: `after.bootId`; `after.avdUnread` when the emulator was found running and its console did not name its AVD (why, also said on stderr); `processNotRecorded` beside the result's own fields (string, only when present) when the emulator smix started could not be recorded in the device ledger by its process, naming the device and why; it is in a failed boot's result too, and stderr says it once as `warning: …` |
| `sim shutdown` | simctl's list no longer says the simulator is `Booted`; adb no longer lists the emulator and its process is gone. A device already off is true. False with what was read instead: `simctl's device list was not read: …`, `simctl no longer lists <udid>, so whether it is running was not read`, `adb's device list was not read: …`, or that the tool still lists it as running. **An emulator ended by its process** (its process is running, adb lists no device for it after a 30 s wait, whether it was unlisted from the start or left the list at `emu kill`, and this machine's ledger says smix started that process): the process is gone and adb does not list the serial; false with `pid <n> is still running` or `adb lists <serial>` | an emulator ended by its process: `after.endedBy` (`"process"`), `after.pid`, `after.snapshotSaved` (`false`) |
| `sim create` | `--ios`: simctl lists the new UDID. `--android`: the AVD's own `.ini` file is in the AVD home (without it the command fails) | `--android`: `after.avd`, `after.file`, and `device` is `null`, since an AVD is not a device until it runs |
| `sim delete` | a simulator: simctl no longer lists it. An AVD: its `.ini` file is gone from the AVD home, and `device` is `null` | — |
| `sim install` | **Android**: `pm list packages -f`, read once before the install and once after, shows exactly one package in a new place (every install, a reinstall of the same file included, gives the package a new directory). No package moved, several moved, or a list that was not read is false with that reason. **iOS simulator**: the bundle id in the app's `Info.plist` has an app container on the simulator | `after.app`: the package or bundle id the device now lists |
| `sim uninstall` | the simulator has no app container for the bundle id; `pm list packages` on Android no longer lists the package | — |
| `sim launch` | **iOS simulator with a runner up for the device**: XCUITest sees the app in front, and the simulator's launchd lists its process at a look made after XCUITest answered (the process is first looked at until it has stayed 0.5 s). The runner answers within 7 s; when another client's request held XCUITest for more than 0.5 s of that time and the app was not seen in front, the front is unread, and `why` says so; an app with no process still fails. **iOS simulator without a runner**: whether the app is in front is not read: `verified: false`, `readOutcome: "unread"`, exit 0, and `after.running` says the process was listed. **Android with a runner up for the device**: the runner's window list has a window of the app and `adb dumpsys activity` names it resumed, waited for up to 20 s; the wait ends early, false, once another app has stayed resumed for 2 s after the launch drew. **Android without a runner**: `adb dumpsys activity` names the app as resumed at every look for 0.5 s. `--front <app>` names the app expected in front when the launched one hands over to it; the read is then of that app. A system alert over the app does not take it out of front: on iOS XCUITest still sees the app under it in front, and on Android a permission dialog in the app's own task is the app in front, with `after.over` naming the dialog's package. A read that failed is false and says which read. A reading that differs (no process of the app, another app's task resumed, or XCUITest seeing the app in the background, `read: "running-background"`; both of the last carry the cause of `APP_NOT_IN_FOREGROUND`, `device`) fails the command with what it read | `after.running` (the launched app, when a read found its process), `after.front` (the app read in front), `after.readThrough`: the reads made, joined with `, ` (`the simulator's launchd`, `XCUITest`, `adb dumpsys activity`, `the runner's window list`), `after.over` (the package of an activity over the app in front) |
| `sim terminate` | the app has no process: the simulator's launchd, `pidof` on Android, read for up to 3 s after the stop. With `--reclaim` on an emulator the process list is what the command waits on, so its result is true. **`--signal KILL`**: each pid the signal was sent to is gone and the system's exit record of it says reason 2 with status 9, read for up to 15 s; anything else fails the command (exit 1) | `--signal KILL`: `after.exits`, one `{ "pid", "reason", "reasonName", "status", "importance", "inFront" }` for each pid, and `signalled` beside the result's own fields: the pids the signal was sent to |
| `sim clear-data` | **iOS simulator**: nothing is left on disk in the app's sandbox, and the simulator, asked for the app's preferences afterwards, has none; what is left is named and fails the command. No answer to that question is false, exit 0, with the reason. On Android it is not read (below) | — |
| `sim notification tap` | **Android**: `adb dumpsys activity`, read after the notification left the shade, names the app as resumed at every look for 0.5 s. Another app resumed, none resumed, or a read that failed is false. **iOS**: the notification is no longer among the app's delivered notifications; which app is in front is not read. The command waits up to `--timeout-ms` (5 s by default) for the specified app's delivery. A same-title banner alone fails without a touch at the deadline, even if the banner disappears | Android: `after.opened` (the title), `after.front`, `after.readThrough`: `adb dumpsys activity`. iOS: `after.opened`, `after.readThrough`: `the app's delivered notifications` |
| `sim repair` | the store PosterBoard could not load was rebuilt and PosterBoard can load all of it: a running simulator was shut down and booted again, or the store was whole already. On a simulator that is off the broken store is removed and nothing is there to read until the next boot: `verified: false`, exit 0 | on a simulator that is off: `after.storeRemoved`: `true` |
| `sim register` | the registry, read again from disk, has the alias for the device given | `after.alias`, `after.destructiveAllowed`; `after.runnerBundlePrefix` when the device has one |
| `sim unregister` | the registry, read again from disk, no longer has the alias. The files kept by the id of a device whose last alias this was are removed and looked for again before the result is printed | — |
| `sim allow-destructive` | this machine's registry, read again from disk, allows destructive actions on the device | `after.alias`, `after.destructiveAllowed` |
| `sim revoke-destructive` | this machine's registry, read again from disk, has the opt-in of the device under none of its aliases. False names the aliases that still have it, or says the registry could not be read | `alias` and `destructiveAllowed` in both: whether the device allowed them before, and whether any alias still has the opt-in |

Read in part, or never. `why` is word for word:

| Command | `why` |
|---|---|
| `sim clear-data` (Android) | an app's data is not readable from outside on Android without run-as on a debuggable build; the iOS sandbox is read back |
| `sim erase` | an erased simulator has nothing to compare against except its creation state, which simctl does not report |
| `sim keychain-reset` | a keychain is not readable from outside the app that wrote it |
| `sim openurl` | what a URL opens is the app's or the system's choice; on Android smix reports the app in front afterwards as after |
| `sim push` | delivery to the app is the app's to show; smix reads that the payload was accepted |
| `sim exec` | a passthrough cannot know what the verb changed (`sim exec` has no `--json`, so it prints no result) |

`sim openurl` on Android carries `after.front`, the package `adb dumpsys
activity` names as resumed once the URL was opened, `null` when none is; when
that read fails, `after` is `null` and stderr has a line `note: which app is
in front on <id> was not read: …`. On a simulator and an iPhone `after` is
`null`.

#### A device's settings and screen

| Command | `verified` is true when | `before` / `after` |
|---|---|---|
| `sim settings name=value …` | every setting asked for reads back as asked, and with `--app` the language that app sees is the one asked for. Each that does not is named in `why` (`appearance was set to dark and reads light`), joined with `; ` | `before.settings`, `after.settings`: every setting by name, as the read form prints them; `after.app` with `--app` |
| `sim settings --default name=value …` | the defaults file, read again, holds what was written | `before.defaults`, `after.defaults`; `device` is `null` |
| `sim accessibility --<setting> …` | every setting asked for reads back as asked, and, with a smix runner up on the device, an app reads the same. A runner that does not answer is false | `before`, `after`: `screenReader`, `switchControl`, `reduceMotion`, `reduceTransparency`, `boldText`, `increaseContrast`, `textSize`; `after.app`: what the runner's app reads, `null` without a runner |
| `sim locale` | the language, and the region when the tag has one, read back as asked. With `--reboot`, a running simulator whose locale does not read as asked is not rebooted | `before`, `after`: `language`, `region` |
| `sim lock` | **iOS simulator**: SpringBoard's lock state reads locked, before the button or within 5 s of it. **Android**: within 5 s the screen is off and the keyguard is showing, or the device has no lock screen | iOS: `after.locked`: `true`. Android: `after.screen`: `off`, `after.locked` |
| `sim wake` | `dumpsys power` says the device is awake within 2 s of the wake key | `after.screen`: `on` |
| `sim stay-awake` | `stay_on_while_plugged_in`, read after it is written, is what was asked | `after.stayAwake` |
| `sim navigation <mode>` | within 10 s the setting reads as the mode asked for and the navigation bar's height has changed; already in that mode is true | `before.navigation`, `after.navigation` |
| `sim orientation` | **Android**: the runner turned the device and read the display's rotation as asked at every look for 0.5 s. **iOS simulator**: the runner's `/coordinate-space`, asked after the turn, says the device faces the way asked at every look for 0.5 s. This is the device's orientation, not the app's layout, and the route answers only while an app is in front. **Foldable iOS simulator**: `devicectl` reads the lit screen facing the way asked. When `devicectl` cannot read the simulator's screens, smix cannot tell whether it folds and the turn is never verified | `after.orientation`: the orientation read; `after.read`; on an iPhone or iPad that does not fold, `after.appFrame` and `after.appTurned` (above) |
| `sim permission <name> grant\|revoke\|reset` | the state read after the change is the one asked for: `granted`, `denied`, `not asked`. **Android**: the package's line for the runtime permission; a change `pm` accepted and did not make is false with that line. **iOS simulator**: the simulator's privacy database, or SpringBoard's record for `notifications`. Where the simulator keeps a permission out of reach it is not read (below) | `after.state`: `granted`, `denied`, `limited` or `not asked` |
| `sim split` | the two apps asked for share the screen, and with `--ratio` the divider stopped within 0.05 of it. `--exit`: the screen is no longer split and the app kept fills it | splitting: `before.split`: `false`; `after.split`, `after.primary`, `after.secondary`, `after.primaryShare` (two decimals). `--exit`: the same four in `before`; `after.split`: `false`, `after.fills` |
| `sim reverse` | `adb reverse --list` shows the device port going to the host port asked for, or with `--remove` no longer shows it. A line of the list smix cannot parse makes the read fail, and the result false | `after.open`: every reverse the device has, as `devicePort` and `hostPort` |
| `sim keyboard --full-access on\|off` | the setting, read after it is written, is what was asked | `after.fullKeyboardAccess`; `after.takesEffect`: `next boot` when it reads on and the simulator was not rebooted (`--reboot`), else `now` |
| `sim posture` | the screen the posture lights is read as the lit one after the hinge report, and that screen tells the posture from the one before: `closed`, and `open` or `half-open` on a simulator that was closed | `after.posture` |

On a simulator `sim permission` cannot read `location` and
`location-always` (iOS keeps them outside the simulator's privacy
database): the change is sent, the text says `not read back: <why>`, and
the result is `verified: false` with that reason and no `after`.
`bluetooth`, `health`, `faceid` and `homekit` are not sent to a simulator
at all: the simulator's privacy tool has no service for them and smix has
no other way to change them there, so the command says so by name and
exits 2, as it does for a permission the device's platform does not have.

Read in part. `why` is word for word:

| Command | `why` |
|---|---|
| `sim keyboard <keys>` | a key press leaves nothing the host can read: what it moved or typed is the app's state; --full-access is read back |
| `sim posture open` or `half-open`, on a simulator already unfolded | open and half-open light the same panel, so on a device already unfolded neither can be read; closed, and any change of the lit panel, is read back |

The read forms (`sim settings`, `sim accessibility`, `sim permission <name>`,
`sim navigation`, `sim keyboard` with nothing to change) print what they
read and no result. `sim settings --json` and `sim accessibility --json`
name the device as a result does: `"device": {"id": …, "kind": …}`.

A setting that reads back as something else (`settings` shortened here to
the one asked for; the command prints every setting it read):

```json
{
  "ok": true,
  "device": { "id": "emulator-5998", "kind": "emulator" },
  "verb": "sim settings",
  "before": { "settings": { "appearance": "light" } },
  "after": { "settings": { "appearance": "light" } },
  "verified": false,
  "why": "appearance was set to dark and reads light"
}
```

#### Runners, recordings, ledgers and files

These read this machine's own books after writing them. `device` is the
device the command named; it is `null` for `runner install`, `down`,
`cleanup`, `lease scope`, `lease acquire`, `lease renew`, `lease release
--scope`, `lease migrate`, `migrate`, `annotate`, `authoring generate` and
`authoring propose`, which act on none. `--dry-run` (`cleanup`, `lease
prune`, `lease migrate`) is `verified: false` with `--dry-run changes
nothing, so there is nothing to read back`.

| Command | `verified` is true when | `before` / `after` |
|---|---|---|
| `runner up` | the device's ledger records a runner on the port asked for, and that port answers `/health`. On iOS, a simulator the command boots takes this machine's default settings by the rule of `sim boot`: one that reads otherwise fails the command, ones not read back are listed in `misses` with the line on stderr | `after.port`, `after.recorded`, `after.answers`; on Android, in the result of an `up` that failed, `runnerLeft` beside the result's own fields: `{ "device", "port", "pid" }` of the runner the command started, could not take back and left recorded, `null` when it left none, `{ "device", "unread" }` when the ledger did not read after the failure; on iOS also `runnerBundlePrefix` beside the result's own fields: the prefix the runner now serving the device was built under, read after bring-up from this machine's record of that build (`dev.smix` for a simulator, and for a phone built with none). A runner that was already up is not built again: a team or a prefix that was given, or a registered prefix, that differs from the ones it was built with is refused before anything is started, and a command that named no prefix keeps the runner and prints one line naming the team and prefix it has. It is `null` for a phone whose runner this machine has no build record for. It is what the build was told, not something read from the device |
| `runner cycle` | as `runner up`, and the runner's `/health` says another start of its service (`startedAtMs`) than before the cycle, or, where it does not say, the ledger names another runner process (pid or start time). A runner restarted inside the same process is told by its start alone. The port is looked at for up to 8 s (the 5 s a restart in place keeps it closed, and the 3 s bound). The same start as before at the last two looks is `differs`: the service was not restarted. A look before the last that read something else (no answer, or another start) is `unread` with `lastReads`; one look after the cycle is `unread`. A runner that does not say its start (older than 27.0.0) in the same process, and a port still silent at the bound while the process recorded before the cycle still runs, are `unread`. An Android runner always comes back in a new process | `before.pid`, `before.startedAt`, `before.startedAtMs`; `after.port`, `after.recorded`, `after.answers`, `after.pid`, `after.startedAt`, `after.startedAtMs` |
| `runner down` | the ledger no longer records the runner and its port refuses the connection. An iOS `runner down` prints `port <N> closed` only for a refused connection: for a port that takes the connection and does not answer it prints `port <N> was not refused after teardown` with what the read came to, exits 0, and the result is `verified: false`; for a port that still answers `/health` it exits 1 with `ok: false` and the same `before` and `after`. With `--device` on iOS, a port the ledgers also record for another device's runner or port forward that is still running is not asked, since an answer there would not be this runner's: the runner is stopped and its row dropped, the command exits 0, `after.answers` is `null`, and `verified: false` with a `why` that names the other device. The same when another device's ledger could not be read. On iOS also: the ledger no longer records a port forward for the device (a phone's runner is reached through one). On Android also: the runner's process is no longer on the device (`pidof`), since the host's port refuses as soon as the forward is gone | `after.port`, `after.recorded`, `after.answers`: `true` for a 200, `false` for a refused connection, `null` when the port accepted and did not answer, or was not asked (then `verified` is false); iOS: `before.forward` and `after.forward`, the pid of the port forwarder the ledger recorded before the stop and the one it records after, `null` for none; Android: `after.running`, `null` when the device could not be asked |
| `runner install` | the directory holds the version stamp of this smix | `after.path`, `after.stamp` |
| `runner uninstall` | on Android, adb no longer lists the runner's package on the device; on a simulator, simctl no longer has either of the runner's two apps | `after.installed` |
| `capsule up` | the capsule's record is there, names the runner port asked for, and that port answers `/health` | `after.active`, `after.runnerPort`, `after.answers` (as for `runner down`) |
| `capsule down` | the capsule's record is gone and its runner's port refuses the connection. False when the record could not be read before the change, since the port it named was never asked, and, for a capsule this machine had recorded, when the ledgers record another device on that port, as for `runner down` | the same three; and `oldRecord` beside the result's own fields while the workspace still has `.smix/capsule/<UDID>.state.json`, the file an smix from before the workspace's store kept a capsule in: its path; or, with no capsule of this smix recorded, the path of the workspace's store while an older smix's record of one is in it, which is named and not acted on. That file is not a capsule that is up (`after.active` is read from this machine's record alone), nothing is stopped on its word, and this version leaves it untouched; delete it by hand. With no record of this machine's, the runner port the file names is the one asked. A runner still answering there is not stopped, since the only record of it is that file: the command exits 1 with `ok: false`, `after.answers: true`, and a `why` that names the file and the command that stops the runner by its port (`smix runner down --runner-port <N> --include-unrecorded`), as a runner still answering after `runner down` is exit 1. `--runner-port <N>` does not choose what is taken down, the capsule's record does: typed on the command line with a port other than the recorded one (or, with no record of this machine's, the one the old file names) it is a usage error (exit 2) that names both ports, and nothing is stopped; read from `SMIX_RUNNER_PORT` with another port, the command works on the recorded port, the result carries `environmentRunnerPort` (the environment's port, which was not used) and one `note:` line on stderr says both ports. The recorded port given either way says nothing. With no capsule recorded for the device, by this smix or in an old file, a typed `--runner-port <N>` has nothing to be compared against: the command exits 0 as before, nothing on that port is asked or stopped, and one `note:` line on stderr says the port was not used and that `smix runner down --runner-port <N>` stops a runner by its port. An old file that is there and does not read (not a capsule record, or a read error) stops the command before anything is asked or stopped, a recorded capsule included: exit 1, `cause: host`, and the message names the file; move or delete it and run the command again. A path that is not UTF-8 is written in `oldRecord` as the text line shows it, each byte that is not UTF-8 as U+FFFD. |
| `record start` | the device's ledger holds a recording whose recorder is running and writes the file asked for | `after.recording`, `after.output`, `after.pid` |
| `record stop` | the ledger holds no recording row, and the recorder the row named is gone from the process table. Stopping a device that was not recording is true | `after.recording`: `false`; `after.pid`, `after.running` when a recorder was stopped (`running` is `null` when the process table could not be read) |
| `lease scope <name> --device …` | the scope's file, read again, covers the devices given with the `requireHolder` given. `--remove`: the scope is no longer among this machine's scopes | `after.devices`, `after.requireHolder`; `--remove`: `after.declared` |
| `lease acquire` | the scope's file names this holder | `after.holder`, `after.since`, `after.lastSeen`, `after.idleSecs`, `after.until` |
| `lease renew` | the scope's file names this holder, its `lastSeen` is no earlier than the time this renewal wrote, and `until` is the one given when one was | as `lease acquire` |
| `lease release` | `--scope`: the holder is neither the scope's holder nor in its queue. `--device`: the ledger holds no claim | `--scope`: `after.holder`, `after.queued`. `--device`: `after.claimed` |
| `lease claim` | the ledger holds a claim with the reason given. For a device smix booted no claim is written (it is answered for already): `verified: false` saying so | `after.claimed`, `after.reason` |
| `lease clear` | the device has no ledger any more; one set aside is also there under its new name. With nothing recorded it says so and is verified | `after.id`, `after.recorded`; `device` is `null` where nothing says what kind of device the ID is; beside the result's own fields, `removed`: the ledger as it was in the file, else `null`, and `setAside`: the new path of one that did not parse, else `null` |
| `lease reconcile` | the ledger, judged again, is free or adoptable: nothing is owed, nobody holds the device, and what is left is for the next command to take (a runner left serving, and what serves it). False when closes are still owed and when a live process holds the device. A verified result lists in `kept` each row the ledger still has, in its order, as `{ device, kind, pid, port, startedAtMs, why }`: `kind` as the ledger spells it; `pid` the process the row names while it is still that process, else `null`; `port` the port of this machine the row holds, else `null`; `startedAtMs` what that runner's `/health` says of its start (`null` for a runner whose process ended, whose port another device's ledger also records, or that does not say, and for every other kind); `why` one of `a runner left serving, for the next command to adopt`, `serves the runner that was left`, `a record of the device's state, not something to close`. A free ledger with no rows has `kept: []`; a result that is not verified has no `kept` | `after.ledger`: `free`, `adoptable`, `held` or `abandoned`; `after.owed`: how many closes are still owed; `kept` |
| `lease prune` | none of the ledgers deleted is listed again, and no ended runner row is left in a ledger rows were deleted from | `after.removed`, `after.stillThere` |
| `lease migrate` | every ledger moved and every device recorded can be read again from this machine's books. A registry that cannot be read is false with `the registry could not be read afterwards: …` | `after.ledgers`, `after.devices`: the ones found; beside the result's own fields, also with `--dry-run`, `optInsNotCarried` and `refusalsNotCarried` (see *Physical devices*) |
| `down` | no ledger is left that a second `smix down` would still have to settle. Devices held by another live process or protected by a scope are left alone | `after.ledgers`: the ones still open; `after.held`: the ones left to their process or scope holder |
| `cleanup` | a second cleanup would close nothing. `--orphans`: the device lists are read again, and a list that cannot be read is false with `after` `null` (a list that could not be read before anything was closed fails the command instead, exit 1) | `--owner`: `after.owner`, `after.left`; when something could not be closed (exit 1), `steps`: one `{ "step", "cause", "message" }` for each, in the order they failed, `step` the kind of close (`booted`, `runner`, `reversePort`, …), `ledger` or `owners` for a file of this machine that could not be read, `holder` for a holder whose process could not be read, and `message` the line text mode prints for it; `message` of the result is `<owner>: <n> resource(s) could not be closed; each is listed in steps with its own cause and words`. `--orphans`: `after.devices`, `after.settings`, the counts left; and beside the result's own fields `settingsLeft`, a list that is always there with `--orphans`: one `{ "device", "kind", "reason", "why" }` for every settings row the cleanup read and kept (`kind` is `null` when nothing says what kind of device it is; `reason` is listed under `cleanup`), `[]` when there is none, also in the result of a run that exits 1 |

These never read back. `why` is word for word:

| Command | `why` |
|---|---|
| `migrate` | a rewrite is checked by parsing it, not by reading a device |
| `annotate` | writes a file; nothing on a device to read |
| `authoring capture-taps`, `authoring capture-tree`, `authoring generate`, `authoring propose`, `authoring sample-tree` | writes a file |

`migrate --json` carries its own fields beside the result's: `warnings`,
and `migrated` (the flow as text) when it was not written back with
`--in-place`. The three `authoring` commands that read a runner
(`capture-taps`, `capture-tree`, `sample-tree`) name the device the way
every command addressed by runner port does.

## `smix run` — execute a flow YAML

### `smix run <YAML_FILE>` — run a flow

```bash
smix run [FLAGS] <FLOW.yaml>
```

Its arguments are in the [command reference](cli-reference.md#smix-run). What
the table there does not say:

- `--runner-port` left out is the port of the runner smix brought up on
  `--device` (while it is still running), else the device's registered
  `runnerPort`, else 22087 on iOS and 28080 on Android. The same holds for
  every command that takes `--device`.
- `--platform` left out is read from the named device: its registered kind,
  else what the device is — an emulator adb lists, a simulator simctl lists.
  When nothing knows the device, leaving it out is an error, not iOS.
- `--check` exits 0 when every file parses, and otherwise with the code the
  table below gives (1 or 4). With `--json` it prints the failure object,
  `cause: "flow"`, whose `message` is the stderr line of the first file that
  failed.
- `--app-log` on a physical iPhone or iPad is refused before the run (exit
  2): smix has no way to read its log, and Console.app on this Mac does.
- `--log-file` names a file that need not exist yet; a path that is there and
  is not a regular file (a fifo, a directory) is refused before the run (exit
  2). With `--parallel` each device's run reads its own app log and tails the
  same files; `--nodes` refuses `--log-file` (exit 2).
- `--metro-log-url` takes `ws://`, `wss://`, `file://<path>`, or `-` (also
  `stdin://`) for the lines piped into this command (`bun run metro-tail |
  smix run --metro-log-url - flow.yaml`). A pipe is read from its first byte,
  and a last line without a newline counts; a regular file (`< metro.log`) is
  tailed from its end, as `file://` is. The run ends when its flows end,
  whether the pipe is open or closed. Flows of one command, and retries, read
  the same input in turn: a line goes to the flow running when it comes, and
  is not read again. A terminal is not read, which is said on stderr; a
  closed or empty input has no lines.
- With `--host`, what is piped in is sent to the run on that machine; a
  regular file or a terminal is refused there (exit 2), as it would arrive as
  a pipe. With `--parallel` the URL is given to each device's run, and `-` is
  refused (exit 2): several runs cannot each read one input. With `--nodes`
  it is given to each node, where a `127.0.0.1` is that node's own, and `-`
  and `file://` are refused (exit 2).

A project's Metro log is named once in `.smix/config.yaml`, in the directory the
command runs in or the nearest one above it with a `.smix/`:

```yaml
metroLog:
  url: ws://127.0.0.1:8081/hot   # what --metro-log-url takes
  allowlist: ["^Require cycle:"] # regular expressions of the warnings and errors expectLogClean lets pass
```

`--metro-log-url` wins over `url`, and `url` is refused where the flag would be. With `--host`, `--nodes` and `--parallel` what the file says here goes with the run, by name and on no command line (a smix older than 27 there does not read it); a URL typed as `--metro-log-url` with `--host` is in the argument list of the ssh, as anything typed is. A line counts as a warning or an error when it is a JSON object whose `level` says so (`{"level":"warn","message":"…"}`); a line of plain text is neither. A key that is none of these two, a value of another type, a pattern that does not compile, or a file that is not YAML is refused before the run, named (exit 2).

Environment variables consumed by `smix run` (beyond the flag-bound ones above):

| Env | Default | Description |
|---|---|---|
| `SMIX_WEBVIEW_BRIDGE_PORT` | `28080` | Port of the in-app `SmixWebViewBridge` that `webviewEval` posts to on iOS. Infrastructure port like `SMIX_RUNNER_PORT`, not one of the behaviour switches below — it has no `.smix/config.yaml` equivalent |
| `SMIX_AUTO_OCR_FALLBACK` | (off) | `1`/`true`/`yes` — auto-lift bare-string selectors to `fallback: [text, ocrText]` at parse time; `A\|B` regex-OR strings split per alternative on the OCR tiers |

### Exit codes

A code means the same thing from every `smix` command:

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | the command ran and did not do what was asked. From `smix run` and `run --check`: a flow file, or a file it names, could not be read. From `smix run`: a physical device not opted in to what the flows do (`cause: flow`), or whose opt-in could not be read (`cause: host`); a device the registry could no longer be read for when a flow began, that is neither an `emulator-*` serial nor a UDID `simctl` lists, or one `simctl` had to be asked about and did not answer for (`cause: host`, nothing sent to it). From every command: stdout could not be written for a reason other than a reader that stopped reading; the one line on stderr is `error: stdout could not be written: <the system's words>`, and nothing more is printed. From every command that changes something: the change was read back as another value than the one asked for (`readOutcome: "differs"`), unless a switch accepted it (`allowedBy`); a change that could not be read back is exit 0 |
| 2 | usage error: the command line was refused before anything ran |
| 3 | a flow step failed at runtime (`smix run` only) |
| 4 | the flow file is invalid: YAML that does not parse, an unknown key, verb, value or direction, a `runFlow` cycle (`smix run` and `run --check`; `--check` does not follow `runFlow`) |
| 6 | no runner answered on the runner port the command resolved (runner not up / port wrong). From the commands that do their work through a runner, 28 of them: `run`, `tap`, `find`, `wait-for`, `fill`, `clear`, `press-key`, `scroll`, `swipe`, `drag`, `long-press`, `pinch`, `hover`, `rotate-crown`, `window-size`, `hide-keyboard`, `tree`, `describe`, `system-popups`, `system-popup-action`, `sim orientation`, `sim notification tap`, `sim screenshot` of a phone or of a desktop window, `authoring` (its five subcommands). Three of them ask the runner only on some devices and end before it on the others, by their own outcome: `rotate-crown` asks it on a device with a Digital Crown (an Apple Watch or Apple Vision Pro) and refuses a device it knows has none, exit 1 with `cause: flow`; `sim notification tap` taps through it once it has found the notification, and a notification that is not there is exit 1 with `cause: flow`; `sim screenshot` asks it for a phone and, with `--window`, for where the window sits on an Android device; it captures a simulator or an emulator through `simctl` or `adb`, exit 0 with no runner. The commands that start, stop or probe a runner keep their own answers: `doctor`, `diagnostic dump`, `down`, `capsule up`, `capsule down`, `runner cycle`, `runner supervise`, and `runner up`, `runner down`, `runner forward`, which take their port from their own flag or record. The commands that ask a runner only when this machine records one for the device finish without it and exit by their own outcome: `sim accessibility`, `sim settings`, `sim notification list`, `sim launch`. `sim keyboard` and `sim permission` read the recorded port to refuse beside a runner and ask it nothing. With `--json` the failure's `cause` is `host`: nothing listens on that port of this machine, and neither the device nor the app was asked anything. A port that takes the connection and closes it, with no answer ever read from it by the command, is the same 6: something holds the port open and no runner is behind it. The code is read from what the command got from the port and never from the words of a message, so a selector or an app's text that holds the no-runner sentence does not make a failure exit 6. A runner that answered anything (its `/health` included) and then took a request and closed or reset the connection without answering it stopped mid-request, and that is 6 as well, from `smix run` in a step and in bringing the app to the front before the first step too, where another failure there is 3: the message says `the request was sent and no answer came back`, an action it names may have happened on the device, and `cause` is the one the error names (`host` for a reset, `unknown` for a close; `smix run` stopped opening its iOS session says `host`). A request this machine stopped waiting for is not that one and stays 1. A runner that answered and then refused the connection at every try, with its `/health` not answering healthy (2xx) within a second, is gone: 6 with `cause: host`, wherever in `smix run` the request was, and the message says `runner died mid-session`. A connection refused at every try while `/health` still answers healthy is a runner that is there and refused the request: never 6, `cause: host`, 1 from a command and from `smix run` what any other failure at that point gives. A runner that answered and refused the request is 1 with `cause: host`, and so is `smix run` stopped because the runner port reaches another device than the one named or because the runner answered and could not open a session (a runner too old for this CLI; the message names its version). `smix run` stopped because the runner answered `/health` with a status that is not 2xx is 1 with `cause: smix`, and the message is `runner /health returned status <status>: <body>`, the body whole when it is the runner's own `{"error", "message"}` and its first 200 characters otherwise |
| 7 | refused because somebody else holds the device, the lease scope it is in, or a run the command would end: the message names the holder. `smix lease acquire` exits 7 for a scope that is held, at once or when `--max-wait-ms` runs out, and so does `smix guard lifecycle` for a command it refuses. A script running flow after flow can stop at the first 7 |
| 255 | `--host` or `run --nodes`: ssh could not reach the machine |

`smix run` also exits 1 when a runner answered and the flow was not driven
through it: the runner port reaches another device than the one named, the
runner answered `/health` with a status that is not 2xx, or it opened no
session. `smix diagnostic dump` tells the kinds of
exit 1 apart in the `errorClass` of the attempt: `FLOW_IO_ERROR` for a file,
`OPT_IN_REFUSED` for a physical device whose opt-in was taken back, or could
no longer be read, after an earlier flow of the same command (one that lacks
it from the start has no attempt: nothing of the command ran),
`REGISTRY_UNREADABLE` for a device the registry could no longer be read for
and that is neither an `emulator-*` serial nor a UDID `simctl` lists,
`NOT_REGISTERED` for a phone that is not registered, or not any more (these
two also with exit 3, when a flow was under way),
`SIMCTL_UNANSWERED` for a device `simctl` had to be asked about and did not
answer for, `RUNNER_REFUSED` for the runner. The other classes are `EXPECTATION_FAILURE`
(exit 3, a step ran and failed), `PREPARE_FAILED` (the device could not be
made ready before the first step, whichever code the run exited with but
6), `PARSE_ERROR` (exit 4), `RUNNER_UNREACHABLE` (exit 6: no runner
answered, or a runner hung up on a request mid-request, before the first
step or in a step), `SIGNAL` (130, 143) and `EXIT_<n>` for any other code.

Commands that do their work through a runner exit 6 when none answers:
there is nothing they can do without one, and starting one is the answer.
Commands that start, stop or probe a runner keep their own answers, because
a runner that is not there is what they are for: `doctor` reports it as a
finding, `diagnostic dump` prints what this side holds and
warns, `down` and `capsule down` stop what is recorded,
`capsule up` starts one, and `runner cycle` and `runner supervise`
refuse a port no record names, exit 1.

`sim accessibility`, `sim settings`, `sim notification list` and `sim
launch` do their own job through `simctl` or `adb` and ask a runner for one
more reading, only when this machine records a runner for the device. When
that runner does not answer they finish and exit by their own outcome, and
say what was not read in one sentence: `the runner recorded on port <port>
could not be reached, so <what> was not read`. The read forms print it, and with
`--json` it is in `notRead`, an object keyed by the part of the result that
was not read and empty when nothing was left unread: `notRead.app` from
`sim accessibility` (`app` is null), `notRead["hardware-keyboard"]` from
`sim settings`, `notRead.where` from `sim notification list` (each
notification's `where` is null). A change (`sim accessibility --<setting>`,
`sim settings hardware-keyboard=on`, `sim launch`) is `verified:
false` and its `why` carries the sentence: `sim launch` says `its window
list` on Android and `whether XCUITest sees the app in front` on a
simulator.

A refusal's code follows from what decided it. A value typed on the
command line that cannot apply to this kind of device is a usage error (2),
refused before anything is sent, and with `--json` it prints the failure
shape every command's failure has, with `cause: "flow"` and `code:
"DRIVER_ERROR"`:

| Command | Typed | Refused for |
|---|---|---|
| `runner up`, `runner down`, `runner cycle`, `runner uninstall` | `--platform` | a device of the other platform |
| `runner cycle` | `--platform android` | no device named |
| `runner cycle`, `runner supervise` | `--runner-project` | an Android device |
| `runner install --platform android` | `--path` | the Android runner's sources, which go under the machine directory |
| `runner up` | `--team`, `--runner-bundle-prefix` | a simulator, an Android device |
| `runner up --platform android` | `--runner-project`, `--supervise` | an Android device |
| `sim register` | `--runner-bundle-prefix`; `--avd` | a `--kind` other than `physical-ios`; a `--kind` other than `emulator` |
| `sim permission <name> grant\|revoke\|reset` | a permission only the other platform has; `bluetooth`, `health`, `faceid`, `homekit` | an Android device or a simulator; a simulator |
| `sim boot` | `--cold`, `--window`, `--unlock-pin` | a simulator |
| `sim launch` | `--child-env` | anything but a simulator |
| `sim terminate` | `--reclaim` | an Android phone |
| `sim terminate` | `--signal` | a simulator, an Android phone |
| `sim locale` | `--reboot` | an emulator |
| `run` | `--app-log` | a physical iPhone or iPad |
| `run` | `--log-file` | a path that is there and is not a regular file: a fifo, a directory, a socket, a device |
| `sim settings`, `sim accessibility`, `sim locale` | a setting the platform does not have (`time-zone` on a simulator, `reduce-transparency` on an emulator); a value only the other platform takes (`appearance=auto` on a simulator) | the device's platform |

The kind of a registered device is read from its record, so these are
refused the same way whether or not the device is running: `--reboot` for
a registered emulator that is not running exits 2, where a locale alone
would exit 1 saying the emulator is not running.

A command that has no path to a kind of device at all says that first and
exits 1, whatever else was typed: `sim boot`, `sim settings`, `sim
accessibility` and `sim locale` for a phone, `sim terminate` and `sim
permission` for a physical iPhone. Nothing typed but the device is at
fault there, and its kind is its record's.

`capsule down --runner-port <N>` typed with a port other than the one the
capsule is recorded on is a usage error as well. A refusal decided from
what the device or a record says is 1: a bundle prefix the device was
registered with, a runner built with another team, `sim boot --cold` or
`--window` for an emulator that is already running. A value no device takes (a setting that
does not exist, `text-size=huge`) is 1 too.

`smix run` over several flows exits with the largest code any of them
gave. A run ended by SIGINT exits 130 and by SIGTERM 143, and so does any
command sent with `--host`, where SIGHUP is 143 as well. No command keeps
codes of its own.

### Output formats

- `--json` prints one object on stdout as each flow ends: `ok`, `flow`,
  `runOutcome` (`"success"` or `"failure"`), `warnings`, `timing`, and on
  success `steps`, `skipped` and `expandedSubflows`, on failure
  `failure` (a step failed; `failure.stepIndex` is its `STEP n`) or `error`.
  Every object with `ok: false` has `cause` beside `ok`, whose failure it
  is; a step's `failure` carries the same word in `failure.cause`.
  A flow stopped before its first step (a flow file that does not parse, no
  runner answering, a device somebody else holds) prints `ok`, `flow`,
  `runOutcome`, `cause` (whose failure it is: `flow` for a file that is
  written wrong, `host` for one that could not be read or a runner that did
  not answer), `error`, `warnings: []` and `chainHit: []`. Each flow gets one
  object. `warnings` lists what the steps warned of, a subflow's included, up
  to where the run stopped, with a secret the flow typed as `***`. Each is
  printed on stderr as `WARN:` when its step ends, so one that quotes a secret
  only a later step types has it there; the notice that
  `SMIX_TAP_OCR_POLL_MS` has no effect is printed once for a command and
  listed for each flow.
  `failure.stepIndex` is `null` for a failure after the last step had
  passed. With `--parallel` the objects of every device's flows come on the
  same stdout, one a line, in the order the flows end.
  With `--fail-fast`, each flow after the one that stopped the run prints
  an object of three fields: `flow`, `runOutcome: "notRun"` and `because`,
  the path of the flow that stopped the run, as it was given. It did not
  fail, so it has no `ok` and no `cause`: the failed flow's object and the
  exit code carry the failure. Read `runOutcome` before `ok`.
- A successful or failed flow has a top-level `chainHit` list in
  `--json` and in any `run-summary.json` it writes. A failure before
  the first step has `chainHit: []`. A `notRun` entry has no such field. Each entry names
  the step that walked a fallback chain, its zero-based layer, the
  selector as shown in failure messages, the one-based pass and the
  outcome. The list is empty if no step walked a chain. A miss records
  how many passes were walked and has a null layer and selector, even
  if an optional step skipped. When a layer failure ends the chain,
  the entry names that layer and the run's failure explains the error.
  Step numbers may repeat in `repeat` or `retry`. With `--debug-output`,
  read `steps[].chainHit` in `run-summary.json`. It omits `step` and
  gives the last chain result for that step number. The top-level list
  keeps every occurrence. On an SDK step failure stdout has the list
  but no `steps` array.

  ```json
  [
    {"step": 2, "layer": 1, "selector": "{ id=\"b\" }", "pass": 3, "outcome": "hit"},
    {"step": 4, "layer": null, "selector": null, "pass": 24, "outcome": "missed"},
    {"step": 5, "layer": 0, "selector": "{ id=\"a\" }", "pass": 1, "outcome": "failed"}
  ]
  ```

- A step skipped by `optional: true` because no touch was sent has
  `untouched` in its entry under `timing.steps`, and in its file under
  `--debug-output`: one object for each element looked for, a chain's
  layers in order. `why` is `notThere`, `offScreen`, `covered`,
  `stillMoving` or `outOfReach` (the runner found it, says no touch reaches
  it, and the tree does not say why); `by` names what covers it, and is
  left out when that is not known.

  ```json
  "untouched": [{"selector": "{ id=\"menu\" }", "why": "covered", "by": "id=\"pay-sheet\""}]
  ```

- `--junit` with `--parallel` exits 2: each device's run would print a
  document of its own.
- `--junit` prints one JUnit XML document once every flow has run. A flow
  `--fail-fast` did not run is a `<testsuite>` with `skipped="1"` and
  `failures="0"`, whose `<testcase>` holds `<skipped>` naming the flow that
  stopped the run.
- With `--fail-fast`, in every format, stderr has one line for the flows
  that were not run: `smix run: N flows not run, skipped and not failed:
  --fail-fast stopped the run at <path>`.
- When a phone's registration is removed during a run, or the registry can no
  longer be read, the flows after that one are not run, with or without
  `--fail-fast`, and are reported the same way; the line on stderr says `a
  device that may not be reached any more stopped the run at <path>`.
- Without either, stdout has the summary line
  `{"ok":true,"steps":N,"warnings":N,"skipped":N,"expandedSubflows":N}` on
  success and nothing on failure.
- stderr has DEBUG / WARN lines (when `RUST_LOG=info` or higher)
- stderr has one `STEP n: <step>` line as each step starts and one as it
  ends, with its time: `STEP 3: tapOn → ok (412 ms)`, `→ FAILED (5012 ms)`,
  `→ SKIPPED: <reason> (3 ms)`
- Before the summary line, `time: 8423 ms — setup 1910 ms, steps 6380 ms, teardown 102 ms`
- Final line is `summary: N steps, X warnings, Y skipped, Z expanded subflows` on success

### What stays the same through 27.x

- A field a 27.x command prints under `--json` keeps its name and its
  meaning, at the top level and in the rows of a list. Later 27.x releases
  add fields and take none away, so a reader ignores one it does not know.
- Text printed without `--json` is for people and may change, except for
  what is in this table and the `smix <version>` line of `smix --version`:

  | Command | Text |
  |---|---|
  | `sim boot` | the line `booted: <device id>` on stdout |
  | `find` | `exists=true` or `exists=false`, with exit 0 for both |
  | `tree` | `id="…"` on each element that has an identifier |
  | `system-popups` | `id: "popup-<N>"` for a popup on an iOS device that has no identifier of its own, `id: "android-popup-<N>"` on Android and `id: "notification-<N>"` for an iOS notification banner, `N` from 0; `id: "b-<N>"` for an iOS button without an identifier; the title in the system's words, quoted, with a `"` in it written `\"` and a line break `\n` (`--json` has it plain) |
  | `lease acquire --wait` | `place <n>` while it is queued, on stderr |
  | `run --check` | `parse OK` on the line of each flow that parses and `parse FAIL` on the line of one that does not, on stderr; when every flow parses, a last line that counts them, with `parse OK` too |
  | `runner up` | `no readable application window` when the runner on an Android device can read no application window, of whichever app |
  | a command that names a lease scope | `no scope <name> is declared` when there is none; `lease scope <name> --remove` says `no scope <name> on this machine` |
  | `sim list --registered` | its columns, which start with the alias and the device id |

- The HTTP routes between smix and its runner are no part of this. They are
  negotiated between the two ([wire format](wire-format.md)), and a script
  asks through `smix tree --json` and `smix status --device <DEVICE> --json`.

### Where the time went

`--json` and `--debug-output`'s `run-summary.json` both carry a
`timing` object — on success and on failure, up to the step that failed:

```json
"timing": {
  "totalMs": 8423,
  "setupMs": 1910,
  "stepsMs": 6380,
  "teardownMs": 102,
  "steps": [
    { "index": 1, "summary": "launchApp jp.example", "verdict": "ok", "wallMs": 2210,
      "phases": [ { "name": "launch", "startMs": 0, "ms": 1490 },
                  { "name": "appear", "startMs": 1490, "ms": 702 } ],
      "steps": [] },
    { "index": 2, "summary": "tapOn id=login", "verdict": "ok", "wallMs": 412,
      "phases": [ { "name": "find", "startMs": 0, "ms": 98 },
                  { "name": "settle", "startMs": 98, "ms": 160 },
                  { "name": "touch", "startMs": 258, "ms": 150 } ],
      "steps": [] }
  ]
}
```

- `setupMs` is before the first step: parsing the flow, finding the runner,
  opening the session, quieting animations. `teardownMs` is after the last
  step: closing the session, putting animations back. `stepsMs` adds up the
  flow's own steps; `totalMs` beyond the three is time between steps.
- `phases` are the parts of a step the driver marks, in the order they
  ended, each with its offset from the step's start. A tap (`tapOn`, double
  tap, long press) has `find` (looking for the target in the tree),
  `settle` (waiting for it to hold still) and `touch` (sending the touch
  and reading where it landed); for `tapOn`, a target that leaves before
  the touch is aimed at again, and the three repeat. `launchApp` has
  `permissions` when it sets any, `launch`, and on iOS `appear` (until
  XCUITest sees the app in front). What a step's `wallMs` holds beyond its
  phases is the step's own work outside the driver.
- `steps` under a step are the steps it ran: a `runFlow`'s, a `repeat`'s,
  a `retry`'s. Steps inside `repeat`, `retry` and an inline `runFlow` are
  not numbered on stderr and have `"index": null`.
- `--junit` gives each flow's whole run as its `time`, in seconds.
  Several flows in one `smix run` are one document, a `<testsuites>` holding
  one `<testsuite>` per flow; a flow run more than once by `--retry` is
  there once, as its last attempt.

### Distributed runs across machines (`--nodes`)

`smix run <flows...> --nodes <roster.yaml>` shards the listed flows
round-robin across every device of every node in a roster, runs each
shard remotely over ssh, and merges the results into one JSON document
on stdout. Nodes list simulators/emulators only — the simulator-only
invariant holds across machines.

Roster shape (conventionally `.smix/nodes.yaml`):

```yaml
nodes:
  - name: studio
    host: localhost
    repo: /Users/me/workspace/smix
    devices:
      - { device: sim-smix-02, platform: ios }
    runnerPort: 22097        # optional; forwarded as --runner-port
  - name: mini
    host: mini
    repo: /Users/me/workspace/smix
    devices:
      - { device: sim-smix-001, platform: ios }
      - { device: sim-smix-android-01, platform: android }
```

Each device carries its `platform` (`ios` or `android`), and the run on
that node is given it as `--platform`. A node's smix reads a device's
platform from its own registry and refuses a device it has not
registered rather than guess; the roster is where that is declared, so a
device need not be registered on the node. A device without a platform
is a parse error that names it — including the bare-string form
(`devices: [sim-smix-02]`) that rosters used before 11.0.

Node preparation is the operator's job, not the CLI's. Before a run,
each remote node needs two steps (the scheduler repo is the authority):

```bash
rsync -a --exclude target/ --exclude .git/ ./ <host>:<repo>/
ssh <host> 'cd <repo> && cargo build --release -p smix-cli && touch target/.smix-fed-stamp'
```

The CLI runs a per-node readiness gate first (binary present, stamp
present, no source newer than the stamp) and fails fast if any node is
stale or unreachable — the gate only judges, it never rebuilds. Flow
paths are repo-relative and must exist at the same path on every node;
a flow missing on the scheduler fails before any ssh is dialed.

```bash
smix run smoke.yaml checkout.yaml --nodes .smix/nodes.yaml --debug-output ./artifacts
```

- **Output**: one merged JSON document on stdout, shaped
  `{"nodes":[{"node":"studio","exit":0,"cause":null,"flows":[…]}],"aggregateExit":0}` —
  the flow leaves are each node's `--json` report lines verbatim. A node's
  `cause` is `null` when it exited 0, `host` when ssh did not reach it
  (exit 255), and otherwise the cause its first failed flow names
  (`unknown` when that flow names none). With `--json` the document also
  has `ok`, and when `ok` is false a `cause`: that of the first node in
  roster order whose exit is `aggregateExit`.
  A node that exited non-zero and answered for no flow (ssh did not reach
  it, or its smix stopped before any flow) has `flows: []` and two more
  fields, named as a flow stopped before its first step names them:
  `runOutcome: "failure"` and `error`, a sentence that ends `none of its
  flows reached a step`. No other node object has them.
- **`--junit`**: each node prints its own JUnit
  document and stdout has one `<testsuites>` document holding every node's
  suites in roster order, each `<testsuite>` with `hostname="<node>"`. A
  flow a node did not run under `--fail-fast` is `<skipped>` there as on
  one machine. A node's device that exited non-zero and printed no suite
  is a suite with `errors="1"` whose `<testcase classname="smix.node">`
  holds `<error>` with the sentence above. The JSON document is not
  printed then; `--json` and `--junit` together exit 2, as on one machine.
- **Exit**: worst of nodes. `255` means an ssh transport failure on at
  least one node (never produced by smix itself, so it cannot be masked).
- **`--debug-output <dir>`**: each node stages its artifacts under
  `.smix/fed-artifacts` in its repo (overwritten in place, never
  pre-cleaned), and the CLI rsync-pulls them back into `<dir>/<node>/`
  after the run. A failed pull fails the whole run.
- **Mutually exclusive** with `--device`, `--also-device` and
  `--parallel`: device placement belongs to the roster. Note that an
  exported `SMIX_DEVICE` counts as `--device` being present and triggers
  the conflict — unset it when using `--nodes`.
- **Not consulted** in this lane: `--runner-port` (ports are per-node —
  set `runnerPort` in the roster instead).
- **Log sources**: `--app-log` is passed to every node, and each reads
  the app log of its own device. `--log-file` exits 2: the file is on this
  machine and every flow runs on another.
  `--metro-log-url` goes to every node, except `-` and `file://`, which
  exit 2 for the same reason.
- **`--env`**: a bare `--env NAME` is set on each node from ssh's standard
  input, and the node's run reads it by its name, so its value is in no
  process list on either machine (in 26.16 it was given to every
  node as `--env NAME=VALUE`). A pair typed as `--env NAME=VALUE` is
  passed as typed. A node's run gets no other input. With `--parallel`,
  each device's run inherits this one's environment and is given a bare
  `--env NAME` the same way.

### Running smix on another Mac over ssh

When a whole test run moves to another Mac — a runner script started there
over ssh, its results copied back — smix on that machine needs nothing a
person at its keyboard would have provided:

- **Install with npm**, the same version as everywhere else:
  `npm install -g @goliapkg/smix-cli@<version>` brings `smix` and
  `smix-mcp` together and builds nothing on the host. A plain
  `ssh host 'smix …'` session's `PATH` often lacks npm's bin directory; run
  through a login shell (`ssh host "zsh -lc 'smix …'"`) or put it on `PATH`.
- **adb and the Android SDK are found without `PATH`.** smix runs the SDK's
  own adb — `$ANDROID_HOME`, then `$ANDROID_SDK_ROOT`, then
  `~/Library/Android/sdk` — before any `adb` on `PATH`, and passes the SDK
  to gradle when it builds the Android runner. `smix doctor` says which adb
  is in use and which rule found it.
- **An adb that cannot start is named, not waited on.** smix asks once,
  with a time limit, whether the adb starts. An adb Homebrew installed
  carries the `com.apple.quarantine` attribute; on its first launch macOS
  waits for a Gatekeeper answer that, over ssh, nobody gives. smix says so
  and how to clear it. The adb commands a flow sends also carry a time
  limit, past anything a working one takes.
- **A device the machine has not registered** is driven by saying its
  platform: `smix wait-for --device emulator-5560 --platform android …`,
  as `smix run --platform` already took. Or register it once with
  `smix sim register`.
- **The app's probe is its own version.** It is built into the app, so a
  new smix's probe fixes reach a run only once the app depends on
  `jp.golia.smix:smix-probe:<version>` and is rebuilt. Most releases leave
  the probe unchanged, so a run says so once only when the app's probe is
  older than the release the current probe source dates from, and names
  that release; a probe from that release or later is current whatever its
  number.

### One command on another machine (`--host`)

`--host <ssh target>` (or `SMIX_HOST`) runs a single command on another
machine — the one whose simulators and emulators it is about — and answers
here as if it had run here:

```bash
smix sim boot --device qa-iphone --host build-mac
smix sim install --device qa-iphone build/App.app --host build-mac     # the .app here is sent there
smix tap --device qa-iphone "text:Sign in" --host build-mac
smix sim screenshot --device qa-iphone shots/home.png --host build-mac # the PNG lands in shots/ here
smix run e2e/login.yaml --host build-mac --debug-output ./artifacts
smix lease status --scope qa --host build-mac
```

- **Files.** Each path argument a command reads is sent ahead into a
  staging directory over there; each one it writes is brought back to the
  path given here; the staging directory is removed afterwards. Which
  arguments are which is decided per command. Output that names a staged
  path says the path given here. A flow is sent with the directory it is
  in, which holds what it refers to by relative path; a flow that refers to
  a file outside its directory (`../shared/login.yaml`, an absolute path)
  is refused before anything is sent.
- **That machine's state.** Devices, the registry, the device ledger and
  lease scopes are the other machine's: a scope declared there is checked
  there, against the `SMIX_LEASE_HOLDER` sent along. `SMIX_*` settings are
  sent, except those naming a path here (`SMIX_MACHINE_DIR`,
  `SMIX_SIMS_JSON`, …) and `SMIX_HOST` itself.
- **Values stay off both process lists.** The variables a command reads
  by name (`--text-env`, `--reads-env`, a bare `--env NAME` or
  `--child-env NAME`) and the `SMIX_*` settings above are set over there
  from ssh's standard input, ahead of the caller's own input: the line
  ssh is given, which any process on either machine can read while the
  command runs, names them and holds none of their values. The command
  still gets the caller's input byte for byte (a file, a pipe, a
  terminal, an empty or closed input); one that ends without reading it
  ends smix here too. A value typed on the command line (`--env
  NAME=VALUE`, `--text`) is in that line on both machines, as it is in
  this one's. Three settings are meant to be read there and are in it on
  purpose: the project part of `SMIX_OWNER` in the lock's key, the
  `SMIX_LEASE_HOLDER` (or `SMIX_OWNER`) a boot's lock note names, both
  shown by `bench-lock status`, and `SMIX_HOST_SMIX`, the program run.
  A name the shell over there cannot set (`my-key`) is refused before
  anything is sent (exit 2). When the values do not
  arrive whole, the command is not run there: exit 255 and
  `--host: the values sent ahead of standard input did not arrive whole`
  on stderr. In 26.16, the release `--host` came with, every one of
  these values was written into
  the line given to ssh, and stood in the process list of both machines
  while the command ran.
- **bench-lock.** On a machine with `/usr/local/bin/bench-lock`, a command
  that drives a device runs under `bench-lock heavy`, so a benchmark there
  is not run over. A command that drives none, or only waits (`lease
  acquire --wait`), holds no lock: waiting inside one would hold up a
  queued benchmark and everything behind it. A `sim boot` is not locked
  while it waits for room; once the device is up, a `bench-lock hold`
  declaration stays there for as long as it runs (`smix keeps <device> up
  (<udid>)` in `bench-lock status`); it locks nothing and holds nobody up,
  looks every 30 s and ends when the device is no longer running, whoever
  shut it down. Each lock is taken with `--key smix:<project>:<command>`.
  `<project>` is the owner (`--owner` / `SMIX_OWNER`) up to its first
  colon, so `shop:q477acc` and `shop:e2e` both give `shop`; with
  no owner, or one whose first part is empty, it is `-`. `<command>` is
  the command's words joined by `-`. A tap for `shop:q477acc` is
  `smix:shop:tap`, a boot `smix:shop:sim-boot`, the declaration that
  boot leaves `smix:shop:sim-boot-keeper` (`smix:shop:runner-up-keeper`
  when `runner up` did the booting), and a tap with no owner
  `smix:-:tap`: the same on every run, with no device, port or file in
  it, so the lock can learn how long such a step takes. A non-empty
  `BENCH_LOCK_KEY` in the environment `smix` is called from is used as the
  command's key instead, unchanged, and the declaration takes that key
  with `-keeper` added, so the two are never filed together. This is the
  `--host` path only: a boot on the machine itself under `SMIX_BOOT_LOCK`
  / `SMIX_DEVICE_HOLD` (below) is given no key by smix.
- **Stopping.** Stopping the command here (Ctrl-C, SIGTERM) stops it there.
  A caller killed outright (SIGKILL) or a dropped connection cannot say so,
  and the command there runs until it ends by itself.
- **Exit code** is the command's own, or 130 (Ctrl-C) or 143 (SIGTERM,
  SIGHUP) when it was stopped here; 255 means ssh could not reach the
  machine or the connection went, and 1 with `--host: ssh to <machine> was
  stopped by signal <n>` on stderr means ssh itself was stopped. When the
  other machine runs a different smix version, a note on stderr says so.
  `SMIX_HOST_SMIX=<path there>` runs a smix other than the one on that
  machine's `PATH`.
- **`--json`.** Stdout is held until ssh has ended, then printed as the
  command there printed it. When ssh ended with 255 or by a signal, what
  the command had printed may be cut off: it goes to stderr after a line
  saying so, also after a Ctrl-C here, and stdout is one failure object,
  `cause: "host"`, whose
  `message` is the sentence on stderr after `error: `. Without `--json`
  the output is passed on line by line while the command runs.
- **A boot** waits for room first holding no lock (`smix sim budget --device
  <device> --wait-ms <ms>`), then boots under `bench-lock heavy` (its note:
  `smix boots <device> (<udid>) for <SMIX_LEASE_HOLDER or SMIX_OWNER>`), so
  a benchmark measuring there holds the boot back.
- Not with `smix run --nodes`, which already places flows on machines.

The MCP server needs no `--host`: it speaks over standard input and output,
so `ssh <machine> smix-mcp` as the server's command runs every tool there.
See [the MCP guide](11-mcp.md#on-another-machine).

## `smix` — environment + low-level

### Sim management (`smix sim …`)

```bash
smix sim list                  # simulators and Android devices (--json: one object, the rows under "devices", each with "id" and "kind": simulator | emulator | physical-ios | physical-android); an attached phone nobody registered is listed from adb's line and not asked anything ("registered": false); an emulator whose console did not name its AVD stays listed with "avdUnread" saying why (smix asks the console itself for 2 s, then `adb emu avd name` for 5 s: about 7 s for a console that accepts and never answers); a device whose shell does not answer a release or form-factor read within 5 s stays listed without that field, said on stderr; on a Mac where simctl gives no list (no `xcrun`, or one that fails) the Android devices are still listed and the command fails, exit 1, saying the iOS simulators are not in the list and why; when `adb devices` does not answer in 30 s, or ends in failure, the simulators are still listed and the command fails, exit 1, saying the Android devices are not in the list and why (a machine with no adb has none, and the command succeeds)
#   --json rows carry "formFactor": "phone" | "tablet" | "watch" | "tv" | "vision" — a simulator by its device type; a running emulator or registered phone by `ro.build.characteristics` naming tablet / tv / watch, else smallest width ≥ 600 dp is a tablet; absent for an attached phone nobody registered and for an Android device that does not answer
smix sim resolve --device <ALIAS>       # alias → UDID
smix sim boot --device <ALIAS|UDID>     # boot; an emulator whose registered port is taken starts on a free one, in a process group of its own so it outlives the terminal that started it; `booted: <id>` is the last line printed, after `locale:` and `settings:`, and is not printed when one of smix's own calls on the device failed (exit 1, the device left running); an emulator alias whose emulator process is running while adb does not list it (whether it is starting, restarting or shutting down is not read) is waited for up to 30 s, said on stderr with the AVD and the pid, then read as already running, or failed (exit 1) naming the AVD and the pid: a second emulator of the same AVD is never started
smix sim create --android --image "system-images;android-37.0;default;arm64-v8a" --profile pixel_8 --name <AVD>   # make a new AVD from an image installed in the SDK whose emulator smix starts (ANDROID_HOME); --profile is a profile from `avdmanager list device -c`; refuses a name that exists; creates only — register and boot it as below
smix sim create --ios --profile "iPhone 16" --name <NAME>   # make a new simulator with simctl, on the newest available iOS runtime (`--runtime <identifier>` to choose); creates only, prints the new UDID last; it is recorded as one smix made
smix sim delete --device <UDID|AVD|ALIAS>   # remove a simulator or AVD that `smix sim create` made; refused while it is running (shut it down first), while somebody holds it, for a device smix did not make, and when any of those cannot be read
smix sim register <ALIAS> --device emulator-<port> --kind emulator --avd <AVD>   # an Android emulator, registered while it is off; `sim boot` starts that AVD on that port (a running one is registered without --avd, its AVD read off it; one whose console does not name its AVD within 5 s is refused, saying the emulator itself may be fine, what `adb get-state` read of it then, and that the same command may be run again)
smix sim boot --device <ALIAS>          # an Android emulator runs with no window on the desktop unless asked
smix sim boot --device <ALIAS> --window # an Android emulator with its window on the desktop; refused on an iOS simulator, whose boot opens no window (exit 2, nothing is booted), on an emulator already running and on a phone (exit 1)
smix sim boot --device <ALIAS> --cold   # an Android emulator boots from scratch instead of its Quick Boot snapshot, which keeps whatever state the device stopped in (a system UI that died stays dead); refused on anything else, and on an emulator already running
smix sim boot --device <ALIAS> --unlock-pin 1357   # an Android emulator with a lock-screen PIN (or a password of up to 16 printable ASCII characters) is unlocked once it is up, with no window, before `booted` is printed; SMIX_UNLOCK_PIN is the default. Unlocked means both the user unlocked and the lock screen gone: the lock screen comes back whenever the screen goes off, so an emulator already running whose lock screen is back has its PIN entered again, and one without a PIN has its lock screen dismissed. Without a PIN, a locked emulator fails the boot with "is locked" or "shows its lock screen again"; a pattern cannot be entered. An emulator that is locked and does not say whether it has a credential (Android 10 does not) fails the boot as that when no PIN is given, and is not said to lack one; with a PIN given, it passes when it opens by itself, has the PIN typed when it asks for one, and else fails as that, saying whether the PIN was typed. Works with the runner up. The PIN is never written down. It goes to adb on its standard input and is in no argument list smix gives on this machine; given as `--unlock-pin <PIN>` it is in the list of the `smix` you typed and, with `--host`, of the ssh it starts; from SMIX_UNLOCK_PIN it is in none. On the emulator it is an argument of the `input text` that types it, for less than a second, where adb's shell and the system can read it
smix sim shutdown --device <ALIAS|UDID> # shutdown; an emulator is off once adb no longer lists it and its process is gone; one whose process is running while adb does not list it is waited for up to 30 s, then its process is ended (SIGTERM, then SIGKILL) only when this machine's ledger says smix started that very process (same pid, same start time) and no other live process holds the device; otherwise exit 1 naming the pid, nothing ended and the boot record kept
smix sim erase --device <ALIAS|UDID>    # wipe (reset content)
smix sim repair --device <ALIAS|UDID>   # rebuild PosterBoard's store when PosterBoard cannot load it; a running simulator is shut down and booted again, refused unless smix booted it and nobody holds it
smix sim screenshot --device <ALIAS|UDID> <out.png>   # simulator → simctl, Android → adb, physical iPhone → devicectl (Xcode 27) or the runner (Xcode <= 26, must be up); a foldable simulator is photographed on its lit screen
smix sim screenshot --device <ALIAS|SERIAL> --window [--app <package>] <out.png>   # Android, the runner up: the picture cut to the app's desktop window, its caption bar included, where the runner says it sits; a window in front of it is in the picture too; --app defaults to the app in front; an app that fills the display is refused, and so are a window on another display than the main one and every Apple device, exit 1, before a picture is taken
smix sim posture --device <ALIAS|UDID> closed|half-open|open   # foldable iOS simulator only (iPhone Duo); no window, no permission; returns once the posture's screen is lit; a screen still unlit at the last two looks of 15 s fails it (exit 1), and screens still changing then are "not verified", exit 0; open and half-open light the same screen, so on a simulator already unfolded the posture is sent and not read back
smix sim launch --device <ALIAS|UDID> --app <bundle-id>   # every kind; --child-env is a simulator facility and is refused elsewhere
smix sim terminate --device <ALIAS|UDID> --app <bundle-id>   # every kind but a physical iPhone (devicectl stops by pid, not by bundle id)
smix sim terminate --device <ALIAS|SERIAL> --app <package> --signal KILL   # Android emulator with a root shell only; SIGKILL to the app's main process, in front or not, and the exit record the system made of it is printed (see below)
smix sim install --device <ALIAS|UDID> <path/to.app|.apk>   # every kind; reinstalling stops the running copy of the app, and the command says so
smix sim uninstall --device <ALIAS|UDID> --app <bundle-id|package>  # every kind; on a physical one, after allow-destructive; on a simulator the app's preferences (its defaults domain) go with it
smix sim clear-data --device <ALIAS|UDID|SERIAL> --app <bundle-id|package>  # empty the app's data and keep it installed: files and preferences, on Android also its permission grants (`pm clear`); a running simulator app is stopped first; refused on a physical iPhone, after allow-destructive on an Android phone
smix sim openurl --device <ALIAS|UDID> <url>   # every kind; deeplink, app-level, no device lease needed
smix sim settings --device <ALIAS|UDID|SERIAL> appearance=light|dark   # simulator and emulator; read back after it is set; another value read at the last two looks fails it (exit 1), a value still changing is "not verified", exit 0; no runner needed (every setting: see `smix sim settings` below)
smix sim accessibility --device <ALIAS|UDID|SERIAL> [--screen-reader on|off] [--switch-control on|off] [--reduce-motion on|off] [--reduce-transparency on|off] [--bold-text on|off] [--increase-contrast on|off] [--text-size <size>] [--json]   # the accessibility rows of `sim settings`; simulator and emulator; without a setting prints them all; each setting asked for is read back, and with a smix runner on the device, also as an app reads it
smix sim locale --device <ALIAS|UDID|SERIAL> <tag> [--reboot]   # `sim settings` language (and region, when the tag has one) in one word: `ja-JP`; works on a shut-down simulator, which boots with it; --reboot restarts a running simulator so every app reads it, and does not restart it when the locale does not read back as asked
smix sim navigation --device <ALIAS|SERIAL> [three-button|gesture]   # Android emulator only; without a mode prints the one in use (three-button, two-button or gesture); returns once the setting and the navigation bar have both changed, and a setting or bar that reads the same other mode at the last two looks of 10 s fails it (exit 1), one still changing then is "not verified", exit 0; no runner needed
smix sim orientation --device <ALIAS|UDID> portrait|landscape|landscapeLeft|landscapeRight|portraitUpsideDown   # simulator and emulator, through the device's runner (must be up); the same turn as `setOrientation`; a turn that was sent and reads back otherwise fails it (exit 1); one whose reading still changed at the bound prints `was sent <orientation>` and "not verified", exit 0
smix sim keychain-reset --device <ALIAS|UDID>   # simulator only
smix sim allow-destructive --device <ALIAS|UDID>   # physical devices only; once, not per command; holds until revoked
smix sim revoke-destructive --device <ALIAS|UDID>   # take that back, for every alias of the device; succeeds when there was nothing to take back
smix sim exec --device <ALIAS|UDID> <verb> [args...]
```

`sim orientation` and the flow step `setOrientation` on an emulator also
turn the device as a hand would: its gravity sensor reads the side asked
for as down. An activity that follows the sensor (`sensorLandscape`,
`fullSensor`) ignores the rotation a user locked, and used to stay where
it was (`rotation_did_not_take`); it now turns to either landscape, and
the runner's read-back agrees for every kind of activity. A
physical device is refused, by the command and by the step.

`sim accessibility`, setting by setting:

| Setting | iOS simulator | Android emulator |
|---|---|---|
| `--screen-reader` | apps read VoiceOver as running (`UIAccessibility.isVoiceOverRunning`); the simulator does not run VoiceOver, so nothing speaks | TalkBack, when the system image carries it; apps read touch exploration as on |
| `--switch-control` | apps read Switch Control as running; nothing scans | Switch Access, when the image carries it |
| `--reduce-motion` | Reduce Motion | "Remove animations": the three animator scales at 0 |
| `--reduce-transparency` | Reduce Transparency | refused: Android has no such setting |
| `--bold-text` | Bold Text | bold text (font weight adjustment) |
| `--increase-contrast` | Increase Contrast | high-contrast text |
| `--text-size` | `simctl ui content_size` names, `large` the default | font scale, 0.85 to 2.0, 1.0 the default |

A running app reads each change at once; nothing is restarted. A touch
smix sends still goes in as a touch with TalkBack on. Physical devices are
refused: their accessibility is their owner's.

Which devices a command works on, and why it is refused on the others, is in
the [capability matrix](capability-matrix.md) and on the last lines of the
command's `--help`.

**A reinstall ends the running copy of the app it replaces.** That is `adb
install -r` and `simctl install` alike, and it does *not* touch the runner —
`smix sim install` names the app it stopped so the two are not confused:

```
installed: app-debug.apk on emulator-5554
  dev.smix.fixture was running and this reinstall stopped it — bring it back with `smix sim launch --device <device> --app dev.smix.fixture`
```

### How an Android app was ended (`smix sim terminate`)

An app can ask the system why it ended last time
(`getHistoricalProcessExitReasons`), and the three ways of ending it are
recorded differently (read on API 36.1):

| command | recorded reason | status | app |
|---|---|---|---|
| `smix sim terminate --device <DEVICE> --app <PACKAGE>` | 10, user requested (force stop) | 0 | in front or not |
| `… --reclaim` | 10, user requested (kill background) | 0 | in the background only |
| `… --signal KILL` | 2, signaled | 9 | in front or not |

`--signal KILL` is what an app's "the process was killed by the system"
path needs:

```bash
smix sim terminate --device emulator-5554 --app com.example.app --signal KILL
# killed: com.example.app on emulator-5554, pid 2577: reason 2 (SIGNALED), status 9, in front (importance 100)
```

- It prints what the system recorded for that pid, read back with `dumpsys
  activity exit-info`, and exits 0 only for reason 2 with status 9. Another
  reason, no record within 15 s, a process still running after 15 s, or a
  record it cannot read exits 1 and says the signal was sent and what was
  read.
- The app's earlier exit records are read before the signal is sent, so that
  an old record is not taken for the new one. If they cannot be read,
  nothing is sent and the command fails.
- "In front" is the system's word at the moment the app ended (importance
  100). An app sent to the background keeps it for a moment.
- An app that is not running is a failure, and nothing is sent.
- It needs a root shell: an emulator image with Google APIs and without the
  Play Store. Without one it is refused; it never falls back to another way
  of ending the app.
- A simulator and an Android phone are refused before anything is sent, as
  a usage error (exit 2). On a simulator smix has not established a system
  record of the signal to answer from. `sim terminate` does not work on a
  physical iPhone at all, with the flag or without it (exit 1).
- The signal goes to the app's main process. Its extra ones
  (`<package>:name`) are not ended.
- The system may start the app again at once, with a new pid; that is not a
  failure.

With `--json` the result has the record in `after.exits`, one for each pid,
and the pids in `signalled`:

```json
{ "ok": true, "device": { "id": "emulator-5554", "kind": "emulator" },
  "verb": "sim terminate", "before": null,
  "after": { "exits": [ { "pid": 2577, "reason": 2, "reasonName": "SIGNALED",
                          "status": 9, "importance": 100, "inFront": true } ] },
  "verified": true, "why": null, "lookedMs": 412, "signalled": [2577] }
```

It has no `readOnce`: the app running again does not change the record. A
failure has the failure shape with `signalled` beside it: the pids the
signal is known to have been sent to before the command failed. When adb
did not come back from a `kill` in time, or ended in failure without a word
from the device's own `su` or `kill` (a connection that was lost, for
example), the pid is not in `signalled`, and `message` says that whether the
signal reached it is not known. So `[]` alone does not say that nothing was
sent; `message` does.

| what happened (exit 1) | `cause` | `code` | `signalled` |
|---|---|---|---|
| the app is not running | `app` | `APP_NOT_RUNNING` | `[]` |
| the device gives no root shell | `device` | `DRIVER_ERROR` | `[]` |
| the system recorded another reason; `after.exits` has it | `device` | `DRIVER_ERROR` | the pids |
| no record within 15 s, or a process still running then | `device` | `DRIVER_ERROR` | the pids |
| an answer before the signal (the root shell's, `pidof`'s, the earlier exit records) is in a form smix does not read | `smix` | `DRIVER_ERROR` | `[]` |
| an answer after the signal (whether the process is there, its exit record) is in a form smix does not read | `smix` | `DRIVER_ERROR` | the pids |
| adb failed: `host` when it could not be run or did not come back, `unknown` when it exited non-zero | `host`, `unknown` | `DRIVER_ERROR` | the pids it is known to have been sent to by then |

### Pushes and notifications (`smix sim push`, `smix sim notification`)

```bash
smix sim permission --device <DEVICE> --app <BUNDLE> notifications allow      # no prompt; deny, reset
smix sim push --device <DEVICE> --app <BUNDLE> --payload push.json   # or `--payload -` for standard input
smix sim notification list --device <DEVICE> --app <BUNDLE> [--json]
smix sim notification tap --device <DEVICE> --app <BUNDLE> --title "Order shipped" # wait for this app's delivery
smix sim notification tap --device <DEVICE> --app <BUNDLE> --index 0 # 0 is the newest in `list`
smix sim notification tap --device <DEVICE> --app <BUNDLE> --title "Order shipped" --timeout-ms 3000   # set a shorter delivery wait
```

These shell commands target simulators and emulators. To tap a visible
banner by title in a flow, use [YAML `tapOn`](02-yaml-reference.md#notifications)
with its title, including on a phone.

- **`push`** delivers the whole payload as it is, nested keys included. On a
  simulator it is an APNs payload (`aps` and the app's own keys, 4096 bytes
  at most; a `Simulator Target Bundle` key is not needed). On an emulator it
  is an FCM message — `{"notification": {"title", "body"}, "data": {…},
  "android": {"notification": {…}}}`, with or without the outer `message` —
  and reaches the app's own `FirebaseMessagingService` the way Google Play
  services hands one over. FCM's `data` values are strings, so nested JSON
  goes there as text. That needs a root shell: an emulator image with Google
  APIs and without the Play Store.
- **Exit codes**: 0 delivered; 1 refused, whatever the reason. The reason
  is the sentence on stderr, and with `--json` the failure's `cause` and
  `code`: `app` / `APP_NOT_RUNNING` the app is not installed; `device` /
  `DRIVER_ERROR` it may not show notifications (an Android data message is
  delivered anyway, with a note); `flow` / `DRIVER_ERROR` the payload is not
  one the platform takes, or `--via` names a way smix cannot deliver by;
  `host` the payload file could not be read; `unknown` anything else simctl
  or adb said. Android
  delivers nothing to a force-stopped app, a real push included, and `push`
  says so; `smix sim terminate` force-stops. For a killed app that
  still gets pushes, send it to the background and run `smix sim terminate
  --device <DEVICE> --app <BUNDLE> --reclaim`, which ends it the way the system does to
  take its memory back.
- **`permission … notifications`** on a simulator is SpringBoard's record.
  Setting it restarts SpringBoard (a few seconds, and whatever app is open
  ends), so it is refused while a runner is up; already as asked, it does
  nothing.
- **`list`** reads what the app was delivered and nobody has opened or
  dismissed, newest first. With a runner up it also says where each is:
  `banner`, `list` (on screen now, in the notification centre, the shade or
  on the lock screen) or `hidden`. Stopping an Android app takes its
  notifications away.
- **`tap`** needs the runner up. It opens the notification from wherever it
  is: a banner, the notification centre or shade, folded in its app's
  group, or on the lock screen with the screen off; the app may be in the
  background or not running. It returns once the notification is gone from
  the app's list, and fails naming the ones there are when none has that
  title. By default it waits up to 5 s for the notification to appear in
  the specified app's list, looking every 100 ms. Use `--timeout-ms <ms>`
  to change the wait, or `--timeout-ms 0` to read the list once. Several
  alike are told apart by `--index` only when all of them are on screen.
  A screen locked with a PIN has to be unlocked first. What its
  result reads differs by platform: on Android, `adb dumpsys activity`
  afterwards, which has to name the app as resumed; on iOS, the app's
  delivered notifications, which the one tapped has to have left (nothing
  says which app is in front on a simulator). On iOS, if only a same-title
  banner is visible at the end of the wait, without a delivery record for
  the specified app, the command fails without a touch. The disappearance
  of that banner does not count as opening the notification. To tap a
  visible banner by title, use the [YAML `tapOn` step](02-yaml-reference.md#notifications),
  for example `- tapOn: "Order shipped"`.

### A simulator's hardware keyboard (`smix sim keyboard`)

Whether a control can be reached and pressed with a keyboard alone:

```bash
smix sim keyboard --device <DEVICE> --full-access on --reboot   # Full Keyboard Access; on needs a reboot, off does not
smix sim keyboard --device <DEVICE>                             # is it on?
smix sim keyboard --device <DEVICE> tab down space              # press keys, one after another
smix sim keyboard --device <DEVICE> shift+tab                   # with ctrl, shift, alt or cmd
smix sim screenshot --device <DEVICE> focus.png                 # the focused control is outlined
```

Keys: `tab`, `space`, `return`, `escape`, `delete`, `up`, `down`, `left`,
`right`, the letters, the digits and `f1`–`f12`, each alone or with
`ctrl`, `shift`, `alt`, `cmd` and `+`. They are sent from the Mac to the
simulator as the key events of a hardware keyboard.

`sim keyboard` keeps its own key words, older than `smix press-key`'s
combinations and not the same: its modifiers are `ctrl`, `shift`, `alt`
and `cmd` only (no `control`, `option`, `command` or `meta`), and `delete`
after a modifier is still the key that deletes backwards, so
`ctrl+delete` here is Ctrl-Backspace. In `smix press-key` and a flow's
`pressKey`, `delete` alone deletes backwards, and in a combination
`delete` is forward delete and `backspace` is the key that deletes
backwards (`ctrl+backspace`).

`sim keyboard` sends keys; it does not connect a hardware keyboard to the
simulator. Whether one is connected is a setting of the device,
`smix sim settings --device <DEVICE> hardware-keyboard=on|off` (below).
With none connected a Tab sent this way types a tab character into the
field being edited; with one connected it leaves the field, and Tab and
Shift-Tab move focus between groups of controls, the arrows inside a
group. To press a key and have the focused element read before and after
it, use `smix press-key` with a runner up.

`--full-access` is read back after it is written, and its result carries
`after.takesEffect`: `next boot` when it was turned on without `--reboot`,
`now` otherwise. Pressed keys are not read back: what they moved is the
app's state.

**With Full Keyboard Access on, no runner may be up on the simulator**, and
pressing is refused while both are: a UI-test session lets Full Keyboard
Access show its outline and then take no further key. Run `smix runner
down --device <DEVICE>` first, or turn Full Keyboard Access off. Full
Keyboard Access's outline goes away when a runner comes up, so which
control it outlines is read from a screenshot taken before that; the first
Tab does not always start at the same control, and `up` gets to a known
one. With Full Keyboard Access off, keys are sent with a runner up as
without one.

### Physical devices

A physical device must be **registered before it can be addressed** — smix
never reaches "whatever happens to be plugged in":

```bash
smix sim register <ALIAS> --device <UDID-or-SERIAL> --kind physical-ios --name "my phone"
smix sim register <ALIAS> --device <UDID> --kind physical-ios --runner-bundle-prefix com.example.team   # the runner is signed under your team's ids
smix sim register <ALIAS> --device <SERIAL> --kind physical-android
```

One iPhone has one runner bundle id prefix, however many aliases name it.
The prefix is kept for the device's id, not for the alias, so:

- registering a second alias for the same iPhone with a different
  `--runner-bundle-prefix` replaces the prefix for every alias of it;
- registering an alias that already exists again without the flag removes
  the prefix for every alias of it;
- registering a new alias without the flag, for an iPhone that already
  has a prefix, leaves the prefix as it is.

Whenever this changes or removes the prefix under another alias, the
command prints one line that names the device, the other aliases and the
prefix before and after. Two aliases of one iPhone cannot have two
different prefixes; a build that needs another prefix once is given it
with `smix runner up --runner-bundle-prefix`, which changes nothing kept.
`--runner-bundle-prefix` with any other `--kind` is a usage error (exit 2)
and registers nothing.

The identifier is taken as given for a physical device — a UDID for iOS, an
adb serial for Android — and is not checked against a catalogue, because
there is no catalogue of phones to check against. Registration is the
deliberate act; that is why it is required.

A virtual device is checked against the catalogue its own platform keeps:
`--kind simulator` (the default) against `simctl list devices`, `--kind
emulator` against `adb devices`. Each kind also has its own identifier shape —
a CoreSimulator UDID for a simulator, `emulator-<port>` for an emulator — and
registering one under the other kind is refused, naming the shape that kind
actually uses.

The MCP server drives an iOS simulator, an Android emulator or a registered
Android phone, and refuses an iPhone or iPad by name: `smix_use` signs no
runner for one. Drive it with these commands.

The clipboard verbs — `setClipboard`, `copyTextFrom`, and `pasteText` with no
text — work on a registered iPhone from Xcode 27 on, through `devicectl device
pasteboard copy` and `paste`. What comes back is checked against the byte count
`devicectl` reports, and bytes that are not UTF-8 are an error rather than
replacement characters. Under Xcode <= 26 `devicectl` has no such verb and the
error is its own. Mind whose clipboard it is: a phone's general pasteboard
travels by Universal Clipboard to every device on the same Apple ID, so a flow
that sets it also sets the one on the Mac beside it. A simulator is no
different: its general pasteboard is kept in step with the Mac's, so
`setClipboard` on a simulator replaces what you last copied on the Mac — and,
through Universal Clipboard, on your phone.

`setLocation` and `travel` work on a registered iPhone from Xcode 27 on too,
through `devicectl device simulate location coordinate` and `route`. `travel`
returns at once and the phone keeps moving, as on a simulator; without a speed
it goes at 20 m/s. **A simulated location stays on the phone until it is
cleared, and no flow verb clears it** — every map and weather app on that phone
is wrong until you run:

```bash
xcrun devicectl device simulate location clear --device <UDID>
```

`devicectl` has no verb that reads a phone's current simulated location back, so
what smix checks is `devicectl`'s own account of what it set against what was
sent; a disagreement is an error, not a success.

### A device's user settings (`smix sim settings`)

Tests that check an app still works under any user setting change them on
a running simulator or emulator and read them back. A setting that reads
back as another value fails the command (exit 1, `cause` and `read`, every
setting that missed in `misses`); one that could not be read back is
reported, not failed: the command exits 0, prints `  not verified: <why>`,
and with `--json` says `"verified": false`:

```bash
smix sim settings --device qa-iphone                              # every setting, as read
smix sim settings --device qa-iphone language=en region=US        # change, then read all back
smix sim settings --device qa-pixel window-animation-scale=0 display-size=560 rtl=on
smix sim settings --device qa-pixel network-speed=edge network-delay=umts charging=off battery-level=15 battery-saver=on
smix sim settings --device qa-iphone language=ja --app com.example.app --relaunch
smix sim settings --device qa-ipad hardware-keyboard=on           # connect a hardware keyboard (iPhone / iPad simulator)
smix sim settings --device qa-iphone --json                       # record the state with a result
smix sim settings --list                                 # every setting, per platform
smix sim settings --default language=en region=US        # what every boot here applies
```

- **Settings**: screen-reader, switch-control, reduce-motion,
  reduce-transparency (iOS), bold-text, increase-contrast, text-size (iOS:
  the `simctl ui content_size` names; Android: a font scale 0.85–2.0), the
  three Android animator scales each on its own, display-size (Android
  density, or `default`), appearance (dark / light; Android also `auto`, the
  schedule), language (a tag such as `en`, `ja`, `zh-Hans`, read whatever
  its case: `ZH-hans` is `zh-Hans`), region, hour-cycle (12 / 24 / auto), first-weekday
  and units (iOS), time-zone (Android), rtl (Android's forced
  right-to-left). A setting a platform has no counterpart for is refused
  with why: a simulator has no Display Zoom, keeps the Mac's time zone, and
  has no device-wide right-to-left switch (use an RTL language).
- **Conditions** (Android emulators): network-speed (the emulator's names
  gsm, hscsd, gprs, edge, umts, hsdpa, lte, evdo, full, or
  `download:upload` in whole kbit/s), network-delay (gsm, edge, umts, gprs,
  none, or `least:most` in ms), airplane-mode, battery-level (0–100),
  charging, battery-saver, dont-keep-activities, background-process-limit
  (how many background processes the system keeps, or `default`), and
  auto-rotate. The network and the battery are the emulator's virtual
  hardware, so an app sees a slow link or an unplugged, draining battery
  as on a phone. Android keeps battery saver off while the device charges,
  so `battery-saver=on` needs `charging=off` with it. A simulator has
  none of these: it uses the Mac's network and has no battery.
- **hardware-keyboard** (`on` / `off`; iPhone and iPad simulators): whether
  the simulator has a hardware keyboard connected through smix. It is the
  device's state, set through CoreSimulator; no preference of Xcode's
  simulator window on the Mac is written. Connected, the software keyboard no longer
  shows (text is still typed by `fill`) and keys move focus: this is what
  `smix press-key tab`, the arrows, `escape` and combinations such as
  `shift+tab` need, and a key press never turns it on. Disconnected, the
  software keyboard shows again at the next tap on a field.
  `on` also writes the simulator's UDID down on this machine (under
  `$XDG_DATA_HOME/smix`, `~/.local/share/smix` or `SMIX_MACHINE_DIR`) and
  `off` removes it: a key is sent as a hardware key only on a simulator
  whose keyboard was set on this way *and* that reports one connected. A
  simulator can report a connected keyboard nobody set through smix (one
  set on stays connected across a reboot; what else connects one is not
  measured), and that report alone sends no hardware key. The record is
  this machine's: a simulator set on from another machine or another
  `SMIX_MACHINE_DIR` reads as not set here.
  What the device reports is read through a runner, and the read form
  puts the two together:
  - set on through smix, and the device reports a keyboard: `on`.
  - set on through smix, and the device reports none: unknown, with the
    sentence `hardware-keyboard was set on for <udid> through smix and the
    device now reports none connected; set it again with …`. A key press
    in this state fails with the same mismatch and presses nothing.
  - not set through smix: `off`. When the device reports a connected
    keyboard all the same, a note says so (`the device reports a connected
    hardware keyboard that smix did not set; …`), and when the device was
    not read (no runner up, or it did not answer), a note says that.
  - set on, and the device could not be read: unknown, with the reason
    (no runner recorded, the runner did not answer, the runner has no
    `/keyboard-state` route, or the runner's own reason).
  Unknown is not `off`: with `--json` the setting is left out of
  `settings` and its reason is in `notRead["hardware-keyboard"]`; a note
  is in `notes["hardware-keyboard"]`. A change is `verified: true` only
  when the device was read and agrees; otherwise `verified: false` with
  the sentence (`hardware-keyboard was set to on and was not read back:
  …`). A change is compared with what the device reports, not with this
  machine's record: after `off` a device that still reports a keyboard
  connected is read again, like one that does not yet report it after
  `on`, until it lets go, two reads in a row agree, or 3 s pass, and then
  `why` is `hardware-keyboard was set to off and the device still reports
  one connected` followed by `, and read the same at two looks in a row`
  or `, after looking until the 3 s bound`. Refused by name on an Apple Watch, Apple TV or Apple Vision Pro
  simulator and on Android (an emulator takes keys and combinations
  without it), and not kept as a `--default`: no runner is up at boot to
  read it.
- **Read back**: after a change every setting is read again; one that does
  not read as asked is named in `why`, with a row in `misses`. One that
  reads another value fails the command (exit 1); one that could not be
  read back, or was still changing at the bound, leaves it at exit 0 with
  `  not verified: …`, so a script that needs the setting reads
  `verified`. A write that could not be sent still fails the command. On Android each change
  reaches running apps at once. On iOS an app reads its language and region
  when it starts: `--app <id> --relaunch` stops and launches it again.
- **`--app <id>`** also says what that app sees: a language it set for
  itself (iOS per-app language, Android per-app locales) overrides the
  device's, and when it differs from a language asked for, the result is
  not verified and says so.
- **Defaults**: a simulator takes its first language from the Mac it runs
  on. `--default name=value …` keeps settings for this machine that every
  `smix sim boot` applies and says it did; `SMIX_DEFAULT_LOCALE=en-US` does
  the same for language and region in one command, and a device registered
  with its own locale keeps that. With none, a boot says the language and
  region the device came up with.
- **A shut-down simulator** holds only its language and region where smix
  can reach them, in its preferences file: they are read and written there,
  and it boots with them. Any other setting is refused until it boots.
- `sim accessibility` and `sim locale` are this command under other names:
  the same reads, the same writes, the same read-back.
- Physical devices are refused: their settings are their owner's.

### Arranging a device, and asking what it is doing

A run needs the screen on, the screen to stay on, permissions in a known
state, and — when something goes wrong — an answer to "what was in front" and
"did it crash". All of these take the device explicitly.

```bash
smix sim wake --device <DEVICE>                                    # turn the screen on
smix sim stay-awake --device <DEVICE> on                           # and keep it on while charging
smix sim permission --device <DEVICE> --app <BUNDLE> camera grant        # grant (allow) / revoke (deny) / reset one permission, read back
smix sim permission --device <DEVICE> --app <BUNDLE> camera              # what it is: granted, denied, limited or not asked
smix sim lock --device <DEVICE>                                    # screen off, locked when it has a lock screen
smix sim frontmost --device <DEVICE>                               # which app is in front
smix sim crashes --device <DEVICE> --app <BUNDLE>                  # what the device recorded
smix sim log --device <ANDROID> --app <PKG> --since 10m --level W   # logcat of an emulator or a registered Android phone, narrowed; --grep <regex>; --follow --timeout-ms <ms>
smix sim split --device <EMULATOR> --primary <PKG> --secondary <PKG> --ratio 0.33  # two apps side by side; --exit [--keep <PKG>] ends it
```

Things worth knowing before you rely on them:

- **`permission` reads the device back** after a change: grant reads
  `granted`, revoke `denied` (the user declined and is not asked again),
  reset `not asked` (the app's next request prompts, for retesting a first
  launch). A state that reads as another one fails the command (exit 1,
  `read` the state); one that could not be read is not a failure: the
  command exits 0, prints `  not verified: <why>`, and with `--json` says
  `"verified": false`. An Android revoke marks
  the permission declined-for-good, as iOS keeps a decline; a reset clears
  that mark. On a simulator `location` and `location-always` are written
  and not read back, and the text says `not read back: <why>`.
- **A permission a simulator cannot be told is refused** before anything
  is sent, as a usage error (exit 2): `bluetooth`, `health`, `faceid` and `homekit`, for
  which `simctl privacy` has no service — `faceid cannot be set on a
  simulator: the simulator's privacy tool (`simctl privacy`) has no
  service for faceid, and smix has no other way to change it there.
  Nothing was sent`.
- **A permission the device's platform does not have is refused** before
  anything is sent, as a usage error (exit 2): `faceid is an iOS permission; an Android device
  has nothing to set for it` on Android, and `<name> is an Android
  permission; a simulator has nothing to set for it` on a simulator.
- **`wake` turns the screen on. It does not unlock.** A device with a passcode
  keeps its keyguard, and nothing here gets past it. A screen that does not
  read as on within 2 s fails the command (exit 1) when it reads off at
  the last two looks; a screen still changing then is not verified, exit 0.
- **`stay-awake` writes a device setting**, so it outlives the run that set it.
  `off` is how it goes back. It is read back, and a value that reads
  otherwise fails the command (exit 1). `on` is `svc power stayon
  true` and `off` is `svc power stayon false`: Android writes the setting
  `stay_on_while_plugged_in` itself, 0 for off and for on a mask of every
  kind of power (read as 15 on an emulator). A device that had the setting at
  another value, 1 for AC only, is not put back to that by either word:
  write it with `adb shell settings put global stay_on_while_plugged_in 1`.
- **`lock`** on a device whose screen does not read as off and locked
  within 5 s (a simulator: whose lock state does not read locked) prints
  `was told to sleep` (a simulator: `was sent the lock button`). On
  Android the last two looks decide: the same other state at both fails
  the command (exit 1); a state still changing, a single look, or a state
  that could not be read is reported as not verified, exit 0. On a
  simulator a lock state read as unlocked fails the command (exit 1), and
  one that could not be read is reported as not verified, exit 0.
- **`permission` on Android reads the app's state back.** `pm` can exit 0 and
  change nothing — Android keeps a permission it granted on its own (flag
  `REVOKE_WHEN_REQUESTED`, as with `local-network` for an app that targets a
  release older than Android 17) — so the result is `verified: false` with
  the device's own line when the state did not change, and the command
  fails (exit 1). `local-network` is `ACCESS_LOCAL_NETWORK`, Android only.
- **`log` reads the logcat of an Android emulator or of a physical Android
  device registered with `smix sim register --kind physical-android`.** A
  phone that is plugged in and not registered is refused, as `sim resolve`
  refuses it. The two Apple kinds are refused by name (exit 1, `cause:
  "flow"`), with the reason and where to read that log instead:

  | Device | `sim log` |
  |---|---|
  | iOS Simulator | refused |
  | Android emulator | reads |
  | physical iPhone or iPad | refused |
  | registered physical Android device | reads |

  A registered phone is asked through adb with the same arguments as an
  emulator; only the serial differs. This path has not been measured on a
  real phone yet. `--app` matches the app's uid, so it isolates an installed app but not a system app that shares
  uid 1000. `--since` takes a span back from now (`90s`, `10m`, `2h`) or a time
  today (`14:05`); `--follow` needs `--timeout-ms` and exits 0 when it runs out.
  It exits 1 when the phone's registration is removed meanwhile.
- **`split` puts two apps side by side on an emulator** (Android 12L or
  later, a large screen, both apps resizable), the primary on the left, or on
  top when the screen is upright. Without `--secondary` the app in front takes
  the other side. `--ratio` is the primary's share: the divider is dragged
  there and settles where the device lets it, which on a stock tablet is 1/3,
  1/2 or 2/3. A divider that settled more than 0.05 away, a screen that did
  not split, and one that did not leave the split are judged by the last
  two looks: the same other state at both fails the command (exit 1); a
  state still changing, a single look, or one not reported is not
  verified, exit 0. The printed line gives each app's window size in dp either way. That size is
  what an app that lays itself out by window size sees: a 1280x800 dp tablet
  split at 1/3 gives the primary 417x800 dp. `--exit` leaves one app over the
  whole screen (the left or top one unless `--keep` names the other).
- **`crashes` exits 0 whether or not it finds anything.** A read that found
  nothing is not a failure; under `set -e` the other choice would kill a healthy
  run. With `--app` the last line says how many of the reports named that
  process, so "none of them was yours" reads differently from "the device
  recorded none".
- **`crashes` names a process that keeps crashing.** When one process crashed
  three times or more inside ten minutes, a line says so with the count and the
  times — a system process that dies as it starts is restarted and dies again,
  and on a simulator each crash is also reported on this Mac's desktop (a
  dialog, or a notification where CrashReporter is set to notify). Processes the system ended at shutdown for not exiting in time
  (`SIGTERM_TIMEOUT`) are counted apart; every simulator shutdown leaves a few,
  and they are not crashes.
- **Booting a simulator first checks PosterBoard's store.** PosterBoard (the
  lock screen and clock) can be left with a poster configuration it cannot load
  — a commit of its own fails and is rolled back incompletely — and from then
  on it crashes at every start. Any boot through smix (`sim boot`, `runner up`,
  `run`) finds such a store on a simulator that is off, removes it with a line
  saying which configurations were broken, and PosterBoard writes a new one;
  only the wallpaper and clock face go back to their defaults. On a simulator
  already running it is only reported, with `smix sim repair --device <UDID>`.
- **`frontmost` reads the resumed activity**, not whichever window holds focus —
  a dialog on top does not change the answer. Nothing resumed (a lock screen, a
  device still booting) prints that and exits 0.

`wake`, `stay-awake` and `frontmost` are Android verbs: they refuse on an
iPhone or a simulator and say what to do instead — neither `simctl` nor
`devicectl` has a verb for any of them, and a simulator's screen never sleeps.
`crashes` also reads a simulator: its reports land in this machine's
`~/Library/Logs/DiagnosticReports` (and `Retired/` beneath it) beside every
other simulator's, and each names the simulator it ran in, so only that one's
are listed — the system's processes as well as your app. A physical iPhone
refuses it: its reports stay on the phone. `permission` answers on a simulator
through `simctl privacy`, and only a physical iPhone refuses, because those
grants are the owner's.

### Letting a device reach a server on this machine

An app under test often has to talk to something running on your machine — a
stub API, an asset server, a mock gateway. An emulator can reach it at the
special address `10.0.2.2`; a phone on the cable has no address for it at all.

```bash
smix sim reverse --device <DEVICE> 8080            # device dials 127.0.0.1:8080 → this machine's 8080
smix sim reverse --device <DEVICE> 8080 --to 3000  # → this machine's 3000 instead
smix sim reverse --device <DEVICE> 8080 --remove   # close it
```

The app dials `127.0.0.1:<port>` on the device and lands here. It works the
same on an emulator as on a registered phone, so a flow never has to know which
one it is driving — that is the reason to use it on an emulator too rather than
teaching the app about `10.0.2.2`.

**What it opens stays open.** It outlives the command, the runner and the flow,
and goes only when `--remove` names it, when the device is unplugged or shut
down, or when a teardown closes the record smix keeps of it. That record is the
device's ledger, the same place a runner and a recording are written down, so a
route left behind by a session that died is closed by the next `smix lease
reconcile` rather than lingering until someone notices.

It is Android-only, and the two Apple kinds say why rather than doing nothing:
a simulator already shares this machine's loopback, so `127.0.0.1:<port>` on it
is already this machine's port; a physical iPhone has no such channel in that
direction, so the service has to be on an address the phone can reach over the
network.

Apple identifiers are normalised to upper case, because `devicectl` will not
match a lower-case spelling of a UDID it accepts in upper case. adb serials are
stored and returned verbatim, because `adb` matches them byte for byte.

What takes something away (`erase`, `uninstall`, `clear-data`,
`keychain-reset`, and a flow that clears the app: `launchApp` with
`clearState` or `clearKeychain`, `clearState`, `clearKeychain`,
`clearAppData`, `clearUserDefaults`, `resetAppData`) is **refused on a
physical device**, an iPhone or an Android phone alike, until you allow it
once:

```bash
smix sim allow-destructive --device <ALIAS>
```

Recorded in the registry, not confirmed per command — a confirmation that has to
be typed every time ends up pasted into a script, which is the same as not
having one. Simulators are never gated: they can be erased and rebuilt in a
minute, and a phone in somebody's pocket cannot.

It stays allowed until you take it back:

```bash
smix sim revoke-destructive --device <ALIAS>
```

Both are about the device, not the alias. A grant is recorded under every alias
this machine has for it and a revoke clears every one, so the commands above get
one answer whichever alias, device name or identifier they are given. Where the
aliases disagree, as an older smix could leave them, the phone is refused until it
is allowed again, and the refusal names which do and which do not. An alias
registered for a phone this machine already has takes the phone's present answer,
and registering an alias again (to change `--runner-port`, say) keeps it; a phone
this machine does not have is registered as refused. Revoking on a device that was
never allowed, or twice, succeeds and changes nothing; a device nobody registered
is refused by name. `smix sim list --registered` says which phones allow it now.

Only `smix sim allow-destructive`, run on this machine, turns the opt-in on. A
phone that only a checkout's old book allows is refused. Record it here with
`smix lease migrate` or `smix sim register`, neither of which brings an opt-in
along, then run `allow-destructive`. A name only a checkout has for a phone this
machine holds goes by what the machine allows, whatever kind of device the
checkout calls it, and granting or revoking by that name changes the machine's
record. When this machine's registry cannot be read, a phone found in a checkout's
book is refused, and the refusal says so.

A checkout's book can still withhold. When it has one of this machine's aliases
for the same phone without the opt-in, commands run in that checkout refuse the
phone under all its names, and a grant there is recorded and says so. The refusal
names every book of that checkout that refuses, and the way past them: run the
command outside that checkout, or take the alias out of each book. For a
`sims.json` that is an edit, done first; for a `.smix` store it is
`SMIX_SIMS_JSON='<checkout>/.smix' smix sim unregister <alias>`, and that command
also takes the rows of the `sims.json` in that store directory into the store, so
an alias still in the file comes back.

`SMIX_SIMS_JSON` names the registry to use in place of this machine's, so the
opt-in recorded there is the one that counts, and a grant or a revoke changes
that registry. smix keeps it in a store beside the `sims.json` and does not write
the file itself. What the file says is allowed is not taken over into the store:
a grant an older smix made in it has to be given again, and the refusal names the
file and the command.

An upgrade closes no phone this machine's registry already allows, including one
an older `smix lease migrate` copied from a checkout without a grant here; an
older smix still installed beside this one goes on copying them. Look at `smix sim
list --registered` once, and revoke what should not be open.

The consent is read from the registry when the action is about to happen, not
when a run starts, so taking it back stops the next such action of a run that
is going. That goes for a step that undoes something too: after a withdrawal
`clearLocation` is refused, and a location the run had set stays until the
phone is opted in again. A registry that cannot be read refuses, with
`cause: "host"`.

Changing one permission is not asked for (`setPermissions`, `unset` included,
and `smix sim permission reset`): only resetting all of an app's permissions
is.

`smix run` refuses before its first step, with exit 1, when a step that will
run needs the consent and the phone lacks it. Every such step of every flow on
the command line is named, files under `runFlow` and the bodies of `repeat`
and `retry` included, and neither the runner nor the app is touched:

```
$ smix run wipe.yaml --device phone
phone is a physical device and destructive actions are not allowed on it.
Whether to allow it is for the person who owns phone to decide. If you are acting for them, ask them first; do not run the command below on your own.
…
  smix sim allow-destructive --device phone
Refused before anything was sent to it: the run, which has
  reset.yaml step 2: clearState
  wipe.yaml step 1: launchApp with clearState
```

A step that only runs under a condition on the screen or on a variable
(`when: { visible }`, `repeat: { while }`, `true: ${…}`) is refused when it is
reached, as a failed step (exit 3) with nothing sent to the phone.
`optional: true` skips neither. With `--parallel` each device answers for the
flows it was given; with `--nodes` each node reads the registry of its own
machine, and a node whose smix is older than 27 clears the app without asking.

**Device lifecycle fence**: smix starts, stops, erases and creates devices, and
keeps who booted each one, who may shut it down and its PIN. In two places:

- The plugin's hook refuses, before it runs, a command that does any of that
  outside smix: `xcrun simctl boot|shutdown|erase|create|delete|clone`,
  `emulator -avd <name>` / `emulator @<name>`, `qemu-system-*`,
  `adb … emu kill`, `avdmanager create|delete`. Reading passes (`simctl list`,
  `adb devices`, `emulator -list-avds`), and so does text that only names
  them. The judgement is the binary's, `smix guard lifecycle` (the command on
  stdin; exit 7 refused), so it updates with smix rather than with the plugin.
- `smix runner up`, `smix run` and the MCP server's `smix_use` refuse a
  running simulator or emulator that smix neither booted nor was told to take
  on, which also catches a device a script started where no hook could see
  it. `smix sim list` and `smix doctor` name such devices. When
  `xcrun simctl list devices` fails, a simulator smix neither booted nor was
  told to take on cannot be told apart from one that is off, so `smix run` and
  `smix runner up` refuse it, exit 1 with `cause: "host"`, and `smix capsule up`
  exits 1 before it starts a runner or a capture. A UDID nobody registered is
  then said as one simctl did not list, `cause: "host"`, where it used to say
  simctl does not know it (`cause: "flow"`). An emulator or a phone is not refused for
  it: simctl is not asked about them.

The ways past are explicit, and written to `fence-exceptions.jsonl` in the
machine directory: `smix lease claim --device <DEVICE> --reason "<why>"` takes on a
running device, and `SMIX_FENCE_EXCEPTION="<why>" <command>` lets one command
through the hook (the prefix covers the command it stands in front of, not an
`export`). `smix sim exec --device <ALIAS|UDID> <verb> …` passes simctl verbs smix has no
command for, with the device named.

`smix doctor` marks an installed smix plugin older than the CLI (its exit
status is unchanged), and every refusal from the hook says so too.

`<ALIAS>` resolves against this machine's device registry, under
`$XDG_DATA_HOME/smix/devices` (or `~/.local/share/smix/devices`), created and
populated by `smix sim register <alias> --device <UDID>`. A simulator is an
operating-system object: its UDID, its runtime version and whether destruction
has been allowed on it do not change when you `cd`, so they are recorded once
for the machine rather than once per checkout.

A `.smix/` registry inside a checkout still resolves, as a read-only fallback,
and a device only a checkout knows about is named as such — no other tree can
see it. `smix lease migrate` folds those in; it adds aliases and never removes
one, so it is safe to run twice. It carries no opt-in over: a phone new to this
machine is recorded as refused, with a line that names the book that allowed it
and the command that allows it here, and what this machine says of a phone it has
is not changed, with a line for each phone a book refuses and this machine allows.
`--dry-run` prints the same lines, and with `--json` they are `optInsNotCarried`
and `refusalsNotCarried`, each a list of `{alias, id, book, command}`. An alias the
machine gives to another device is recorded with the start of the identifier after
it (`phone-1a2b3c4d`). Its two halves, the ledgers and the registry, each run
whatever the other found; when either fails it exits 1, and with `--json`
the failure's `cause` is the first failed half's (the ledgers before the
registry), its `message` says each failed half on a line of its own (`the
ledgers: …`, `the registry: …`), and `steps` lists each failed half in that
order as `{step, cause, message}`: `step` is `ledgers` or `registry`, `cause`
that half's own and `message` its line. `smix sim list --registered` shows
every recorded device and which of the two it came from.

A name (an alias, an AVD's name, a simulator's name) works only once it is
registered. A raw identifier works without a registry **only if the platform itself claims
it**: a UDID `simctl` lists, or an adb serial of the form `emulator-NNNN`.
Anything else — an unregistered phone's UDID, an unregistered adb serial — is
refused before the command runs:

```
$ smix sim erase --device D51116A4-B2AD-5432-8A75-6FBB13F17B58
error: D51116A4-… is not a device smix may address: nothing here has registered it, and
it was not found among the simulators of this Mac.
A phone or tablet has to be registered before it is addressed: being plugged in is not
registration, because the phone that happens to be attached is somebody's own.
  smix sim register <name> --device D51116A4-… --kind physical-ios
```

This is the enforcement of "registered before it can be addressed". It is a
separate question from whether a destructive action is allowed: registering a
phone makes it *reachable*, and `allow-destructive` is still needed before
anything may be taken away from it, by a command or by a flow, and before a flow changes the phone's own
state that outlives the test (`setClipboard`, `setLocation`, `travel`,
`addMedia`, quieting animations): the clipboard reaches the owner's other
devices, and a simulated location stays after the cable is out. Two gates,
asked in that order.

### Runner management

`smix runner down` stops the runner **recorded on that port** (`--runner-port`,
else the port `SMIX_RUNNER_PORT` holds, and then it says the port came from
the variable) in this machine's device ledger, and nothing else: with two
simulators each running one, taking one down leaves the other and its record
untouched, whichever checkout started them. When the ledger has two running
runners on the one port, a port does not say which is meant, and nothing is
stopped; `runner cycle --runner-port` and a `runner supervise` without
`--device` end the same way:

```
$ smix runner down --runner-port 22090
error: the ledger has 2 running runners on port 22090: <UDID-A> (pid 40112),
<UDID-B> (pid 40260) — a port is held by one process, so all but one of them is
not listening on it, and smix does not pick one. Each is stopped by its device,
unless another run holds it, leaving the others: `smix runner down --device
<UDID-A>`, `smix runner down --device <UDID-B>`.
```

If the port is held by a runner
the ledger has no record of, it says so and stops rather than ending it —
that runner may belong to another session:

```
$ smix runner down --runner-port 22087
error: port 22087 is held by a runner the device ledger has no record of
(pid 27155), and it is still running.
It may belong to another session — check before ending it:
  ps -o lstart=,command= -p 27155
If it should go, say so:
  smix runner down --runner-port 22087 --include-unrecorded
```

`--include-unrecorded` interrupts the `xcodebuild` whose arguments ask for
`test` or `test-without-building` and whose `-destination` names the runner's
device. A build of the same scheme for that device is not signalled, nor is a
session that started after the process holding the port or that the ledger
records for another port. A session that began after another port's runner
app was already up cannot drive that app, so it can still be a candidate
for this port. `xcodebuild test
-enumerate-tests` lists tests and drives nothing, and is not signalled. A
runner whose own session has exited keeps serving, and the command then says
the port still answers; where the ledger recorded that runner, it says its
session is stopped or gone and its app still serves, and takes no other
process for its session.

When it cannot be told that a session is this runner's, none is signalled,
with the flag or without it, and the command exits 1 (`cause: host`) with the
pids and the reason: more than one such session names the device, the device
has another runner on another port and no record says which of them the session
is for, or a start time, a process or the ledger could not be read. Look at
each, end the runner's own by its pid, and read `smix status` again:

```
$ smix runner down --runner-port 22087 --include-unrecorded
error: port 22087 is held by a runner the device ledger has no record of, and
more than one `xcodebuild` test session names its device (session pids 40112,
40260), so which of them drives the runner is not known and none was signalled.
Look at each:
  ps -o pid=,lstart=,command= -p 40112,40260
`smix status` lists the runners of every port. If this one should go and you
know which session is its, end that by pid:
  kill -INT <pid>
```

`smix runner up` refuses the same port for the same reason. The two commands
agree deliberately: ending somebody else's runner used to be one keystroke
away, and silent.

On iOS `runner up` also refuses, before it builds or starts a runner, a port
the ledgers record for another device's runner or port forward while that
process is running, whether or not anything answers there (exit 1,
`cause: host`):

```
$ smix runner up --device sim-a --app com.example.app --runner-port 22090
error: port 22090 is recorded for <UDID-B>'s runner (pid 40260), which is still
running, so a runner for <UDID-A> was not started there — no runner was built or
started. Bring this one up on another port with --runner-port, or stop the other
first with `smix runner down --device <UDID-B>` (refused while another run holds
<UDID-B>).
```

Two of them started at the same moment on one port do not both stay: one that
finds the other recorded after its own start stops what it started, exits 1 and
says so. It can happen to both. A ledger of another device that cannot be read is named
on stderr and does not stop the bring-up. A simulator that was off is booted
before the port is looked at, and the error then says it stays booted.

`--device` names the runner instead of a port: the platform is read from the
device, and on iOS the port is the one that device's runner is recorded on.
Only what that device's own ledger records is stopped. Another device recorded
on the same port keeps its runner, its forward, its supervisor and its rows,
with `--take-over` and `--include-unrecorded` too, and one line says the port
was not asked because of it: on stdout, or on stderr with `--json`. `runner cycle --device` on such a port cycles nothing
and exits 1, since what answers there may be the other device's runner.
When `runner cycle` or `runner up --force` has to stop the runner it was to
restart, and another command's is recorded for the device before that one was
stopped, the other is left alone, nothing is started, and the error (exit 1)
names its process.
A device with no recorded runner and no recorded forward stops nothing,
rather than falling back to 22087. The exception is a port typed beside it
with `--include-unrecorded`: the session of the runner on that port is
interrupted, whichever device it drives, where that session can be told as
described above. Where the ledgers record another device's running
runner or forward on that port, nothing is stopped (exit 1), and a row of
another device is never removed. A `--runner-port` typed beside a recorded
device and not the port of its runner is refused, by `runner cycle` and
`runner supervise` as well.
A port that only `SMIX_RUNNER_PORT` holds is not a second runner somebody
named, and is left out of that check:

```
$ smix runner down --device sim-smix-02
error: no runner is recorded for sim-smix-02, so nothing was stopped.
```

A port forward recorded with no runner is found both ways. A phone's
`runner up` records its forwarder before the runner exists, so a ledger can
name a forward and no runner; `runner down --runner-port <port>` and
`runner down --device <device>` then stop that forwarder by the pid the
ledger recorded, drop its row, and say so (`stopping port forward on
<port>: pid=<pid>`; with `--json`, `before.forward` is that pid). The
device's holder is asked first, as for a runner: a forward on a device
another live process is driving is left alone and that process is named,
until `--take-over` says otherwise.

On Android the unit is the **device**, not the port. The instrumentation is
one package and the device-side port is fixed, so every host port forwards
onto the same server: a device has exactly one runner, and `runner down`
ends it whoever started it. Both verbs read the machine's lease ledger
first and stop when the device is being driven by a live process that is
not this one, printing its command line:

```
$ smix runner down --device emulator-5554 --platform android
error: emulator-5554 is being driven by another process, so `runner down`
would end a run that is not ours.

  pid 928: smix run --device emulator-5554 --platform android
           --runner-port 28080 ~/their-project/qa/playback.yaml

An Android device has one runner -- one instrumentation package, one
device-side port -- so there is no version of this that touches only ours.
Wait for it, or say `--take-over` to replace it deliberately.
```

`--take-over` is not `--force` and not `--include-unrecorded`. `--force`
cycles a runner of yours whose session has stopped working; the runner here
is working fine and is not yours. `--include-unrecorded` is for a runner the
ledger does not know about; this one it knows and says is somebody else's.

On iOS the unit is the port, and `runner down` asks the same question of
the simulator behind it: when a live process other than this one is driving
that simulator — a `smix run`, an MCP session, an SDK program — the runner is
left running and the holder is named:

```
$ smix runner down --runner-port 22197
error: the runner on port 22197 is on a device another process is driving, so
`runner down` would end a run that is not ours.

  pid 91353: smix run --device A6E0D8D5-… ~/their-project/qa/settings.yaml

Wait for it to finish, or say `--take-over` to stop it deliberately.
```

`smix down` names such a runner and leaves it, and goes on with the rest of
the sweep. It also reports devices protected by a lease scope and leaves
their ledger, recorder, runner, forward, and boot state alone. A protected
device on the requested runner port leaves the rest of the sweep eligible
to proceed. Before shutting down an iOS simulator, `smix down` and
`smix capsule down` also check for a runner session on every port that
leads to it. They leave it running if a session holds it, if which
session drives it is unclear, or if the process survey could not answer.
`smix down` continues on other devices and exits 1 (`cause: host`) when
such a refusal leaves a device running. It waits for the runner-port
teardown before shutting down any iOS simulator, and leaves all iOS
simulators running if that teardown refuses without identifying its device.
`smix runner cycle` does not ask
whose run it is: it brings the same runner back on the same simulator and
port, for whoever is driving it.

A holder whose process has exited is not a holder, so the ordinary teardown
after a flow is unaffected.

When the holder cannot be read at all — the device's ledger is not valid
JSON or cannot be opened, or the process table does not answer for the pid
it names — `runner up`, `runner down`, `runner cycle`, `smix down` and
`capsule down` stop without ending anything, and say which device, why, and
how to look for yourself. `--take-over` does not get past this: it replaces
a holder smix has read and can name, and an unreadable one is neither
somebody nor nobody. Check by hand. When a ledger does not parse and nothing
runs on the device any more, the person at the machine can set it aside with
`smix lease clear --device <ID>`, which keeps the file under another name; an
agent acting for them asks first, since every smix on the machine reads that
file:

```
$ smix runner down --device emulator-5554 --platform android --take-over
error: `runner down` stopped: cannot tell who holds emulator-5554 — lease
ledger ~/.local/share/smix/leases/emulator-5554.json is malformed: … Not being
able to read the holder is not the same as nobody holding the device, so
nothing was ended, and `--take-over` does not cover this case: it replaces a
holder that could be read. Check by hand: `smix status --device emulator-5554`,
`cat ~/.local/share/smix/leases/emulator-5554.json`.
```

When the ledger names a pid that could not be read, the last command is
`ps -o pid,lstart,command -p <pid>`. `smix down` does the same per device:
the devices it could not read are left as they are, the rest of the sweep
goes on, and it exits non-zero with each of them listed.

`runner up` also checks that the runner already answering is one this smix
built. Another install's runner answers `/health` perfectly, and `up` used
to report success while driving it — a 10.0.0 CLI drove a 9.0.0 runner and
the routes added in between came back `not_implemented`. It now compares
`runnerVersion` with its own and replaces on a mismatch. A runner too old to
report a version is left alone.

They take the same `--runner-port` too. They did not until 2.4.0 —
`down` read `SMIX_RUNNER_PORT` and rejected the flag — so a teardown
written as the obvious mirror of the bring-up failed its argument parse
and left the runner running.

Every command that talks to a runner takes `--runner-port` (env
`SMIX_RUNNER_PORT`) and lists it in its `--help`. Until 11.0 eight of them
read the variable without offering the flag — `runner cycle`,
`capsule up` / `down`, `diagnostic dump`,
`sim screenshot` (a phone photographed through the runner), `down` and
`doctor` — so a script could not see from the help that they would reach
whichever runner the environment named.

The runner is the on-device server smix drives. `runner up` blocks until
its `/health` answers **and its session answers**, so when the command
returns you can run a flow.

Those are two questions, and it is worth knowing which is which.
`/health` says the runner's HTTP server is answering: it is a handler
over a boot date, and it never touches the app. So a runner whose app was
reinstalled underneath it — `simctl install` over a running build is the
usual way — answers `/health` 200 and fails every real call. Until 4.3
`runner up` read only the first of those and returned "already up", which
made the one command that could recover the runner the one refusing to.

Now it says so, and names the fix:

```
$ smix runner up --device <UDID> --app com.example.app
error: port 22087 answers /health, but its session is not usable: not-running

the runner said:
  The app is not running — it was terminated, or reinstalled out from under
  the runner. Launch it again, or `smix runner cycle` to rebind, then retry.

Recover it in place (seconds, without restarting xcodebuild):
  smix runner cycle
or have this command do it for you:
  smix runner up --device <UDID> --app com.example.app --force
```

`--force` runs that cycle for you. It is not a way past the ownership
check: a runner recorded for another device, or one the store has no
record of, is refused with the flag exactly as without it —
`runner down --include-unrecorded` stays the sanctioned way through, and
stays a separate decision.

**If the bring-up runs out of time, it tries once more the other way
round.** The first attempt asks the runner to launch the app; when that
never finishes, the app is often launchable by other means, so smix
foregrounds it with `simctl launch` and attaches to it instead. There is
no flag for this — it is what the command does when it runs out of time.
Two consequences worth knowing:

- **The worst case is twice `--runner-port`'s timeout**, not once: the
  second attempt starts a fresh clock. Giving it the remains of the first
  would be designing the fallback to fail. The startup banner says so.
- **It happens at most once.** A second timeout stops and says both ways
  were tried.

It does not happen on a physical device (no `simctl launch` to
foreground with — launch the app yourself and pass `--no-launch`), when
no `--app` was given (there is nothing to foreground), or when the
attempt already was the attaching one (`--no-launch` asks the same
question twice). Each of those says which it is rather than quietly
skipping the retry.

**iOS** — drives `xcodebuild` against the XCUITest runner:

```bash
smix runner up --device <ALIAS|UDID> --app com.example.app
smix runner up --device <ALIAS|UDID> --app com.example.app --supervise
smix status
smix runner down --device <ALIAS|UDID>
```

`smix status` is the one to reach for before touching anything: it reads
this machine's ledgers *and* the listening sockets, and where only one of
them has something it says which. A runner nobody wrote down is exactly
the one you cannot decide about from the ledger alone.

**A physical iPhone or iPad** takes the same command, once the device is
registered with `--kind physical-ios`:

```bash
smix runner up --device <ALIAS> --app com.example.app
smix runner up --device <ALIAS> --app com.example.app --team <TEAM_ID>
smix runner up --device <ALIAS> --app com.example.app --runner-bundle-prefix com.example.team
```

Two things happen that do not on a simulator, both without asking you to
configure anything:

- **The build is signed.** The team is discovered from this machine's
  signing identities; `--team` is only needed when several could sign,
  which is a question smix refuses to answer for you. `--team` is for a
  physical iPhone only: typed for a simulator or an Android device, whose
  runners nothing signs, it is a usage error (exit 2) that names the flag,
  the team typed and the kind of device, before anything is built, started
  or stopped.
- **The runner's bundle ids can be your team's own.** The runner is an
  app of its own, two of them: `dev.smix.SmixRunner` and
  `dev.smix.SmixRunnerUITests`. `--runner-bundle-prefix <PREFIX>` signs
  them as `<PREFIX>.SmixRunner` and `<PREFIX>.SmixRunnerUITests`
  instead. On the device the second one is installed as
  `<PREFIX>.SmixRunnerUITests.xctrunner`, the name `sim uninstall --app`
  takes. The prefix is a reverse-DNS string your team may register
  (`com.example.team`: two or more segments of ASCII letters, digits and
  hyphens, separated by single dots); anything else is a usage error.
  Priority: the flag, then the prefix the device was registered with
  (`smix sim register … --kind physical-ios --runner-bundle-prefix
  <PREFIX>`), then `dev.smix`. The flag is for that build: it does not
  change the registered prefix, and a registered prefix that cannot be
  read does not stop a command that was given the flag (the file is
  named on stderr). When a prefix is in effect, `runner up` prints the
  ids a runner built by this command is signed as. A simulator's runner
  is unsigned and an Android runner is an APK, so the flag, or a
  registered prefix, is refused for either rather than dropped: the flag
  as a usage error (exit 2) in the sentence that refuses `--team` there,
  naming both when both were typed, and a registered prefix with exit 1.
- **A runner that is already there is not built again, and a value it
  was not built with is refused.** When this machine records a running
  runner for the device, `runner up` keeps it (with `--force`, cycles it
  as it was built). A `--team` or a prefix that differs from the ones
  that runner was built with cannot be applied to it, so the command
  exits 1 before it builds, forwards or stops anything, names the value
  given and the value in effect, and says what applies it: `smix runner
  down --device <ALIAS>` first, then the same `runner up`. A row of the
  table is one case:

  | given on the command line | registered for the device | recorded for the runner there | `runner up` |
  |---|---|---|---|
  | `--runner-bundle-prefix`, not the recorded prefix | anything | a team and a prefix | refuses |
  | `--team`, not the recorded team | anything | a team and a prefix | refuses |
  | no prefix | a prefix, not the recorded one | a team and a prefix | refuses |
  | nothing | nothing | a prefix that is not `dev.smix` | keeps the runner; the result carries the recorded prefix, and one line says the runner was not built again |
  | what is recorded, or nothing | what is recorded, or nothing | the same | keeps the runner; the result carries the recorded prefix |
  | `--team` or `--runner-bundle-prefix` | anything, or with neither flag a prefix | no record | refuses: the runner was started by a build that left no record of how it was signed (an smix before 27.0), so nothing given can be compared with it |
  | nothing | nothing | no record | keeps the runner; `runnerBundlePrefix` is `null`, and one line says why |

  A row left in the ledger by a runner whose process has ended is no
  runner to keep: the next one is built as asked.
- **A runner another team signed is not replaced.** iOS refuses to
  install over an app with the same bundle id signed by another team.
  `runner up` then names the team of the installed runner, the team
  that signed this build, and the two ways out: a prefix of your own, or
  `smix sim uninstall --device <ALIAS> --app <the installed bundle id>`,
  which is a destructive action on a physical device (`smix sim
  allow-destructive --device <ALIAS>` first). smix never removes the
  installed runner by itself. A build that stops on a signing error
  names the prefix setting too.
- **A phone that is not registered any more is reached no more.** A
  registration can be removed while a command runs. `smix run` asks the
  registry before each step and every second in between, `runner forward` at
  each new connection and every second while one is open, `runner supervise`
  before each probe and each restart, and `sim log --follow` every second.
  Each then ends with the refusal: a flow fails (exit 3), is not retried, and
  the flows after it are not run; the forward closes its port and every
  connection through it; the supervisor restarts nothing. The last three exit
  1. Nothing more is sent to the phone, not even to clean up, so the message
  says what is still there: the runner, the settings a run had changed
  (`setEnvironment`), each by name, and a recording that was not finished
  (`/data/local/tmp/smix-record-…` on an Android phone). The phone's owner can
  end that on the phone, or register it again, after which `smix runner down
  --device <ALIAS>` ends the runner. A registry that cannot be read ends them
  the same way. Every other command asks before each `adb`, `devicectl` or
  `xcodebuild` it starts against the phone: `runner up` and `runner cycle` stop
  between two steps, and end an `xcodebuild` that is under way. A command that
  had made its change by then and could only not read it back says `not
  verified`, exit 0.
- **A port forward opens first.** The runner listens on the *device's*
  loopback, so smix runs a forwarder that makes `127.0.0.1:<port>` reach
  it. It is a separate process (`smix runner forward`, visible in `ps`)
  because it has to outlive the command that started it, and it is
  recorded in the device ledger so a later teardown can find it.
  `runner down` closes both, in that order — the runner's last requests
  still travel through the pipe. A `runner up` that ends without a runner
  (the build failed, the runner never answered, its version did not
  match) stops the forwarder it started and drops its record before it
  returns, and says so. A device whose ledger already records a forwarder
  that is still running gets no second one: `runner up` names its pid and
  port and stops, and `smix runner down --device <ALIAS>` is what clears
  it. A port that already takes connections while the ledger records no
  running forwarder is held by some other process: `runner up` says so
  and starts neither a forwarder nor a build, since the forwarder could
  not bind the port and the runner would be asked for through a listener
  that is not its forward.
- **A rebuild is signed the way the runner was.** `runner up` writes the
  team and the prefix it built with into a file of the device's own in
  the machine directory, `runner-builds/<UDID>.json`; the device's ledger
  holds no row for it. `smix runner cycle`, the `--supervise` sidecar and
  `runner up --force` read them there when they have to start
  `xcodebuild` again, so the runner comes back for `platform=iOS` under
  the same team and the same bundle ids; a `runner up --force` given a
  team or a prefix the record does not have is refused as above. `runner down` removes the
  file with the runner, and so does a `runner up` that started one and ends
  without it. A file written for another runner since then stays.
  The file names the runner process it was written for. An smix before
  27.0 knows nothing of the file: when one takes the runner down and
  brings another up, the file is still there and describes a runner that
  is gone, so it is read as no record of the one running now.
  A phone's runner with no such record (one brought up by an smix before
  27.0) is not rebuilt on a guess, whether its forwarder's row is still
  in the ledger or only the registry says the device is a phone: the cycle stops before it stops
  anything and names `smix runner down --device <ALIAS>` then `smix
  runner up --device <ALIAS> --app <bundle-id> --team <TEAM>`, with
  `--runner-bundle-prefix <PREFIX>` when the runner on the device was signed under one. A record
  that is there and cannot be read stops the cycle the same way, named by
  its path, and the same two commands replace it. A cycle the runner
  answers in place builds nothing and needs neither.

`--app` is required: it binds the runner's `XCUIApplication`, and
without it every `/tree` reads the wrong app. `--supervise` attaches a
sidecar that re-cycles the runner if it dies; `runner down` cascades to
it. A supervisor that restarted the runner goes on with the new one, and
`runner down` stops it, also one you started yourself with `runner
supervise`; the sidecar recorded before it is ended. When another command's
runner is the recorded one by then, it stops the one it started and ends. The sidecar is `smix runner supervise --device <UDID> --runner-port
<port>`: it watches the runner that device's own ledger records, so two
supervised runners in one checkout each watch their own. It looks there before
each probe of the port, every 10 s, and before each cycle, not in between. It
ends (exit 1), having sent nothing to the port since that look, when that runner is no longer recorded,
another one was started in its place, it is recorded on another port or in a
ledger that cannot be read, or when another
iOS device's running runner or forward is recorded on its port by then. When a
cycle is due, it also ends if any other device's ledger cannot be read. An
Android runner that took the port since is not looked for. The reason is in
`.smix/runner/supervise-<UDID>.log`:

```
error: supervise: cycle failed: port 22090 is also recorded for <UDID-B>'s runner
(pid 40260), so what answers there may not be <UDID-A>'s runner — nothing was
cycled. …
```

A `--runner-port` typed beside `--device` that is not the port of its runner is
refused, as by `runner cycle`; the [capability
matrix](capability-matrix.md#the-runners-commands) says what each of the
runner's commands does on each kind of device. Without `--device`
the supervisor watches the runner recorded on the port; with two running runners
recorded there it stops and names both. The port `runner up` uses comes from
`--runner-port`, else `SMIX_RUNNER_PORT`, else the alias's `runnerPort` in the
registry, else 22087.

`capsule up` on a simulator while `xcrun simctl list devices` fails exits 1
with `cause: "host"` before it starts anything, and leaves nothing.

A failure of `runner up` on iOS, of `capsule up`, of `runner cycle` or of a
restart by `runner supervise` after the command started something ends with a
line saying what it leaves, after the failure's own words: `Left on <udid>: the
simulator this command booted stays booted (smix sim shutdown --device <udid>
stops it)` when the command booted the simulator and a later step failed (a
simulator that was already up is not named); `Left on <udid>: the runner this
command started, up and recorded on port <port> (smix runner down --device
<udid> stops it)` when the runner came up and the command failed after it,
reading this machine's record of its build, comparing the team or prefix it was
built with, or, for `runner supervise`, writing itself into this machine's
records (the runner then runs on and nothing watches it); `Left on <udid>: the
runner this command started, recorded on port <port>, and its supervisor pid
<pid>, which no row records` when `--supervise` started a supervisor that could
not be recorded; `Left on <udid>: the capture this command started` when
`capsule up` failed after its capture started and the capture server gave no
rollback token; `Left on <udid>: the runner on port <port> and the capture this
command started; no capsule state was written, so capsule down does not find
them` when `capsule up` could not write its state; and `Nothing runs on <udid>
for port <port>: the runner that was there before this command was stopped and
not replaced` when `runner cycle` or `runner supervise` stopped the runner and
could not start the new one.

**Android** — extracts the runner project if it is not already
installed, builds and installs the instrumentation APK, forwards the
port, and `am instrument`s the Kotlin runner:

```bash
smix runner up --device emulator-5554 --platform android
smix runner down --platform android --device emulator-5554
```

An `up` whose instrumentation ends before it answers, never answers
within the time limit, or answers and sees no application window, takes
back what it started before it returns: the `am instrument` it launched,
the runner's process on the device (read back from the device's process
list), the `adb forward` of the host port and the ledger row. The error
then ends with `nothing of it is running on <serial>` (the runner's
package stays installed on the device), and what it names as
the way on is the next `runner up`, since there is no runner to bring
down. When something could not be taken back the error ends with `Left
on <serial>: the runner behind host port <port>, recorded as pid <pid>`,
the ledger row is kept, and `smix runner down --device <serial>` finishes
it. With `--json` the result of a failed Android `up` (`ok: false`, exit
1) has `runnerLeft` beside its own fields: `{ "device", "port", "pid" }`
of the runner still recorded, `null` when the command left none, and
`{ "device", "unread" }` when the ledger could not be read after the
failure: whether a runner is still recorded is then not known, and
`unread` says why the ledger did not read.

An `up` that has to replace a runner already answering (one from another
smix version, or from an APK just rebuilt) stops that runner first. When
the device refuses the stop, the command ends before it installs,
forwards or records anything, and the error names what is still there:
`Still on <serial>: the runner that answered on host port <port> before
this command`.

Nothing to fetch or build first: the runner project ships inside smix,
the same way the Swift one does. The first `up` of a smix build on a
machine extracts it to
`~/.local/share/smix/runner-sources/android/<version>-<digest>/` (`smix runner
install --platform android` does that alone) and runs a gradle build there, which takes a build's worth of time; later runs find
the APK already built. Each set of runner sources has a directory of its
own, so two smix builds on one machine (an installed release beside one a
checkout builds) never replace each other's tree; the two most recently
used other trees are kept, and any used in the last hour. An Android SDK is required, the way the iOS side requires Xcode.

The device is an adb serial or a registered alias. An emulator's alias
resolves to the AVD it was registered as, wherever that AVD is running now —
a serial is a port, and an AVD can come up on a different one — and a
checkout's book that gives the alias to another device stops the command
(see *Which book answered*). An alias whose AVD no ready emulator answers as
is refused with what this machine shows of it. Only an AVD with no emulator
here is told `Start it with smix sim boot`. An emulator adb lists in a
state other than `device` (such as `offline`; whether it is starting,
restarting or shutting down is not read) is said with that state; an emulator process started for the AVD
that adb does not list is said with its pid; an emulator adb lists that
did not say which AVD it runs is said as that, since it may be this one.
An `adb devices` that failed or did not answer in 30 s is said as that, with
`cause: "host"`: whether the AVD runs is not known, so nothing is started and
no other port is dialled in its place.
In the three cases before that the emulator is on the machine, and the command is to
be run again once `adb devices` lists it as `device`. `smix sim boot` and
`smix sim shutdown` do that waiting themselves, for up to 30 seconds, and
say on stderr what they wait for. A boot whose emulator returns reads it as
already running; one whose emulator does not return exits 1 and starts no
second emulator. A shutdown whose emulator returns is the ordinary one;
when only the process is left, it is ended by its pid if the ledger says
smix started that process, and the result says `endedBy: process` and
`snapshotSaved: false`, since an emulator ended this way saved no
snapshot. With no such record, another live holder, a holder that could
not be read, or a pid that is now another process, the shutdown exits 1,
names the pid and ends nothing. The same holds for a device named by its
serial (`emulator-5554`), for an emulator that leaves adb's list at the
shutdown while its process stays, and for the emulators `lease reconcile`,
`cleanup` and `down` shut down. Default port is the device's registered `runnerPort`, else 28080; `--runner-port` sets the host side, which
adb forwards to the runner's own port inside the device. Verbs given `--device` and no port dial the port the runner was brought up on. `runner down` takes the device positionally too, as `runner up` does. `runner up` is
idempotent: if `/health` already answers on that port it says so and
returns rather than stacking a second instrumentation onto it.

**The app under test, and the screen in front of it.** `--app` means
the same here as on iOS: `runner up` finishes with that app in front —
restarted on a fresh bring-up, only brought forward with `--no-launch`
or when the runner was already up. That is what an `adb install` needs
afterwards: installing an app stops it, the launcher comes to the front,
and without `--app` the next flow's first step found the launcher.

```bash
smix runner up --device emulator-5554 --platform android --app com.example.app
[runner] brought com.example.app forward (com.android.launcher3 was in front)
```

Before it answers, `runner up` also looks at what is covering the
screen. With the notification shade pulled down, the only windows are
system UI, and system UI holds the focus; `runner up` puts the shade
away, says so in one line, and asks again. Each step is read back from
the device — the activity manager for what is resumed, the runner's own
window list for what it can read — and nothing waits a fixed time:
a step ends when the device says it is done, or after 20 seconds.

- **Nothing nobody named is ever brought forward.** Without `--app`,
  whatever app is in front stays there. Whose device this is was
  already settled by the lease before any of this runs; which app
  belongs in front is the caller's to say.
- **A package that is not installed is refused by name**, with the
  command that installs it.
- **Only system UI after the shade is put away** is refused, and the
  refusal names both things it can be: a lock screen (smix does not
  unlock a device) or an instrumentation that crashed and was restarted
  (`--force` cycles it). Before this, a pulled-down shade was reported
  as the runner's accessibility connection having fallen behind, with
  `--force` as the fix — which cycled a working runner and left the
  shade where it was.

`runner down --platform android` requires `--device`, because an adb
command without a serial acts on whichever device happens to be
attached — and a developer's own phone is often plugged in next to the
emulator. Every adb call smix makes names its device explicitly for the
same reason; note that `gradlew install*` does **not**, so prefer these
commands over gradle install tasks.

It stops the instrumentation and closes the forward — the one adb
actually has, read back from `adb forward --list` rather than assumed
from the port passed in. The package stays installed so the next `up`
does not re-push 50 MB. When you do want it gone — and on a device that
is not yours, you do:

```bash
smix runner uninstall --device <SERIAL>
```

On a simulator the same command stops the runner recorded there and removes
its two apps, `dev.smix.SmixRunner` and `dev.smix.SmixRunnerUITests.xctrunner`.
A physical iPhone or iPad is refused.

It asks whether the package is there before removing it. Android answers a
missing package with `DELETE_FAILED_INTERNAL_ERROR`, which is also what a
device policy refusing the removal returns — reading idempotence out of that
string would swallow the refusal. Absent is reported as absent; a refusal
stays an error.

`smix runner cycle --device <SERIAL>` stops the instrumentation and starts it
again on the same port, in a new process, and the app the runner was brought up
for comes to the front without being relaunched. One that could not be stopped
is not started again. A device a live session holds is refused, naming the
holder, and so is a port another device's running runner is recorded on. `smix runner supervise --device <SERIAL>` stays in
the foreground, asks the port every 10 s and does that cycle after three
failed probes in a row, also while a run of yours holds the device: a runner
that stopped answering serves nobody. It does not read the instrumentation's
log (`.smix/runner/runner-<SERIAL>.log`). It ends when another device's running
runner is recorded on the port. On a phone it ends when the
phone's registration is removed. Neither takes `--runner-project`, which names
an Xcode project; a `SMIX_RUNNER_PROJECT` in the environment is left alone.

Bringing the Android runner up by hand, if you need to:

```bash
adb -s emulator-5554 install -r -t \
  ~/.local/share/smix/runner-sources/android/<version>-<digest>/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
adb -s emulator-5554 forward tcp:28080 tcp:28080
adb -s emulator-5554 shell am instrument -w \
  -e class dev.smix.runner.RunnerTest#runServerForever \
  dev.smix.runner.test/androidx.test.runner.AndroidJUnitRunner
```

A typo in any of those three coordinates produces `OK (0 tests)` — a
silent no-op that reads as success.

### First run (`smix sim register`)

`smix sim register` is the bootstrap: it registers a **dedicated device for
this project** under the alias you give it, and records that alias as the
project's default — so later commands here need no `--device` at all. It
creates the registry when there is none yet, and, once the registration
stood, a `.smix/` workspace in the directory it ran in when that directory
is not inside one already. Installing the app is a separate command,
`smix sim install`.

A physical device is never a project's default: registering one records no
default, and `smix run` stops, running nothing, when a default written by an
earlier version names one. A phone is driven only by a command that names it
with `--device`.

```bash
smix sim register staging --device <UDID>               # the alias is yours to choose; recorded as this project's default
smix sim boot --device staging                          # an install needs the device running
smix sim install --device staging ./MyApp.app           # put the app on it
```

Afterwards, `smix run <flow>` in this project needs no `--device` — it resolves
the project's default device (the pointer lives in the machine store, keyed by
the project path; only the pointer is per-project — the device's facts stay in
the machine registry). An explicit `--device` still wins.

It does not choose between devices: `--device` is required. It also never
repoints an alias that already exists — an alias is what every later command resolves through, so
silently moving one would take over every flow written against it.

### Doctor (housekeeping)

`smix doctor` answers whether this machine can drive anything yet and, when it
cannot, prints the command to run next. Checks stop at the first blocked one:
being told to run `smix sim register` with no Xcode command-line tools installed would
send you to a command that cannot succeed. `--json` gives the same verdict as
`{ready, checks[], next}` for scripts. Each check's `status` is `ok`,
`blocked` or `skipped`; `skipped` was not looked at because an earlier one is
blocked, or was asked and gave no answer (an `adb devices` that failed or
had not answered after 30 s; an `xcrun simctl list devices` that failed, for
which `next.command` is that command).

```bash
smix doctor                    # verdict + the next command to run
smix doctor --json             # same, machine-readable
smix down                      # close what is no longer held, then sweep for residue
```

`down` works from the device ledgers first: it closes each recorded resource by
name and prints what it closed — the supervisor before the runner it watches,
because a supervisor exists to restart a runner it finds dead. Pattern matching
on process names runs afterwards, as a backstop for things no ledger covers, and
anything it finds is reported rather than silently swept.

A ledger whose holder is still running, and is not this process, is named and
left alone. The ledgers describe the machine, so the directory holds other
people's sessions as well as yours; "which directory it is in" was never the
question, and "is its holder still there" is one that can be answered.

`down` differs from `smix lease reconcile` in a way worth knowing: `reconcile`
settles what a *dead* holder left behind and refuses to touch a live session,
while `down` is you saying "close what I started" — a running runner is exactly
what it will close.

If XCUITest / xcodebuild processes remain after teardown, start with `smix
status`: it prints every runner on this machine with its port and its
device, and says whether the ledgers know about it. `pkill xctrunner` reaches
every runner on the machine including other people's sessions, which is the
failure this ledger exists to prevent — end the one you meant by its pid.

### Screen recording (`smix record …`)

```bash
smix record start --device <DEVICE> --output run.mov   # begin recording
smix record status --device <DEVICE>                   # is it recording, and where is it writing
smix record stop --device <DEVICE>                     # stop, letting the file finish properly
```

A recording is written into the device ledger, which is what makes it
survive the command that started it. `simctl io recordVideo` writes an
mp4's trailer when it receives SIGINT and at no other time, so a recording
whose only handle is one process's memory becomes an unplayable file the
moment that process is killed. The ledger row means `smix record stop`
works from a different shell than `smix record start`, and that a
recording left behind by a killed session is closed properly by
`smix lease reconcile` rather than left writing into nothing.

`status` reports the path, not just yes-or-no — the question people
actually have is where the footage is going. A row whose process is gone
is reported as left behind, with the command that closes it, rather than
as recording.

`record stop` reads the ledger again and asks the process table for the
recorder it stopped: its result carries `after.pid` and `after.running`,
and a recorder still running is not verified. A recording that was not
stopped cleanly fails the command, and the error names what did not close
(`… was not stopped cleanly: <reason>`).

### Device ledger (`smix lease …`)

`smix runner up` records what it opened on a device in
`~/.local/share/smix/leases/<UDID>.json`. On the machine, not in the checkout: a
lease says who holds a device, what they opened on it and on which port, and
every one of those is a fact about this machine. Stored per checkout, a runner
could hold a port while the tree asking about it saw an empty ledger directory.
When the process holding a session dies without tearing it down — Ctrl-C on
`xcodebuild`, an IDE restart, a CI timeout — that ledger is what lets the next
command find the runner it left behind and stop it the way the dying process
never got to: SIGINT first, so `testmanagerd` ends the XCUITest session cleanly
instead of the runner dying by SIGABRT and macOS raising a crash-report dialog.

```bash
smix status                    # every device with a ledger or running, who holds it, and every runner
smix lease status --device <DEVICE>     # the holder, what is open, and what is owed
smix lease status --device <DEVICE> --json  # {device, path, lease, heldBy}: the ledger as stored, the file it lives in, and who holds the device now (null when free)
smix status --device <DEVICE> --json   # who answers for it, in `owner`: "smix", "claim", "scope" or null
smix lease claim --device <DEVICE> --reason "<why>"   # answer for one this machine did not boot; the reason is kept in the ledger and the fence log
smix lease release --device <DEVICE>    # give that up again
smix lease clear --device <ID>          # take away the row of a device no other command settles, registered or not (see below)
smix lease acquire --scope <S> --holder <H> --wait   # take a shared group of devices in turn (see below)
smix lease reconcile --device <DEVICE>  # close what an abandoned session left open
smix lease prune               # drop ledgers that no longer describe anything, and runner rows whose process has ended
smix lease prune --dry-run     # ...or say what it would drop, row by row, and drop nothing
smix lease prune --device <DEVICE>   # ...looking at that one ledger and no other
smix lease history             # devices that left while a ledger still described them (--json)
smix lease migrate --from <DIR>  # fold a checkout's old ledgers and registry into this machine's; DIR is the checkout, its .smix or its .smix/leases
```

`reconcile` never preempts a live session — it reports the holder and stops.
A session counts as live while anything it started is still running, even
after the command that started it has exited, which is the normal state
once `smix runner up` returns.
When the device's scope does not authorize the caller, `reconcile` reports
the scope refusal and exits 7.

`lease clear` is for a person, and for the row `reconcile`, `prune` and
`cleanup` leave: of a phone that is gone or was unregistered, or of a ledger
that does not parse. It sends nothing to the device and prints the row it takes
away (`removed` with `--json`). It exits 7 and changes nothing while the holder
or any process the row names is alive, naming each, or while a scope keeps the
caller off the device. It exits 1 and changes nothing while a simulator or
emulator is on that the row says smix booted, on which a run left a route or a
setting, or of which a newer smix wrote a row this one does not know, and says
what settles each (that smix booted an emulator keeps no row once that one has
quit, also while another is on its port); when whether something
still runs could not be read; and when the row
was written again while it looked. No option gets past that. A ledger that does not parse is
renamed to `<ID>.json.malformed-<time>` in the same directory (`setAside` with
`--json`), whoever held it: what runs there cannot be read from it, so look with
`smix status` first.

Two things it will not do, both deliberate:

- **It never signals a pid it cannot re-verify.** Each row records the process
  start time alongside the pid, because a pid alone gets reissued to unrelated
  processes. A row whose pid now belongs to something else is reported and left
  untouched.
- **It only shuts down a device it booted.** Finding a device already up and
  turning it off would take away someone else's session as the price of
  cleaning up after yours.

### A device that left

A ledger describes a device as present for as long as it exists. When the
device goes without smix being told — an emulator that exits or crashes, a
simulator shut down from outside, a phone unplugged — the ledger goes on
describing it. The next `run`, `runner`, `sim` or `lease` command notices,
keeps the departure as a fact, and says so once on stderr:

```
note: emulator-5554 (AVD sim-smix-android-02) left without smix hearing about it.
Last heard from at 2026-09-24T00:31:03Z, held by pid 73835 (`smix sim boot
--device sim-smix-android-02`, no longer running); smix booted it — recorded;
`smix lease history` has it
```

`smix lease history` reads them back: which device and AVD, when it was
noticed, when its ledger last heard from it, who held it and whether that
process was still running, whether smix booted it, what AVD answers on its
port now — and, for an emulator smix started, the last twenty lines it
printed. smix keeps an emulator's console under
`~/.local/share/smix/emulator-console/`, one file per start, because a
restart would otherwise overwrite the run that died.

Two limits, said plainly. An emulator smix did not start has no console
here to read. And an emulator's exit status cannot be recovered afterwards:
it is started detached, so by the time it exits nothing that smix runs is
its parent. What it printed is what there is.

A departure is noticed when a smix command next runs, so `noticed` is not
when it happened; `last heard from` is the other end of that window.

### Claiming a device nothing here booted

Gates and scripts ask who answers for a device before they drive anything, and until
7.0 the only answer that let them through was "smix booted it". A machine's
own dedicated emulator, started by hand and sitting idle, was therefore
drivable by nobody — and the way past it was an environment variable that
means "this one is mine" to a single command and is gone when that command
exits. The next run had to decide again, and nobody could read what was
decided last time.

```bash
smix lease claim --device emulator-5554 --reason "AVD kept running for the nightly"  # yours to drive; still not yours to switch off
smix status --device emulator-5554 --json   # "owner": "claim", not "smix"
smix lease release --device emulator-5554   # or let the device going off end it
```

A claim grants exactly one of the two things a boot row grants. `lease
reconcile` and every teardown path still refuse to switch off a device this
machine did not boot, because the claim says in as many words that it did
not. It is refused while somebody else's live session holds the device:
claiming is a statement about a device nobody is using, not a way past one
that is.

### Taking turns on shared devices (`smix lease acquire`)

When several agents or scripts share a few devices, one at a time, a scope
gives them out in turn. Name the devices once, then each agent takes the
scope before it drives them and lets go when it is done:

```bash
smix lease scope qa --device sim-qa --device qa-android-01   # which devices it covers
smix lease acquire --scope qa --holder agent-3 --wait --until "+40m login suite"
export SMIX_LEASE_HOLDER=agent-3                             # every device command runs as the holder
smix run login.yaml --device sim-qa
smix lease renew --scope qa --holder agent-3                 # during a long step that touches no device
smix lease renew --scope qa --holder agent-3 --until "+20m retry"   # and say a new end time
smix lease release --scope qa --holder agent-3
smix lease status --scope qa                                 # holder, queue, recent automatic releases
smix lease status --scope                                    # every scope on this machine
smix lease status --scope qa --json                          # the same for a script
smix lease scope qa --remove                                 # delete it; exits 7 while held or waited for
```

- **In turn.** `--wait` queues and returns when it is this holder's turn,
  in the order holders asked, however often each one asks. Without
  `--wait`, a scope somebody else holds exits 7 at once and names them.
  `--max-wait-ms <ms>` gives up with exit 7, naming the holder and the queue.
- **`--until` is for the others.** A relative `+40m` (also `+SECS`, `+Nh`)
  counts from when the scope is granted, not from when the holder started
  waiting: the queue shows it as written, the holder's line as a clock time.
  `lease renew --until` replaces it; anything not starting with `+` is kept
  as written. `lease renew` from a holder that does not hold the scope
  exits 1 and says who does.
- **One place per holder.** Asking again as the same holder keeps the place
  it has; it does not add another.
- **Released when the holder goes quiet.** Every device command run with
  `SMIX_LEASE_HOLDER=<holder>` renews the hold; `lease renew` does for a
  step that runs no device command. A hold not renewed for `--idle-ms`
  milliseconds (default 1200000, twenty minutes) is released and the next in line gets it, and
  `status` shows it was released automatically and why. A holder's process
  is not used to decide this, because agents running inside one long-lived
  process share it. A caller that has a process of its own can pass
  `--pid <pid>`: the hold then also ends when that process exits.
- **Enforced.** While the scope is held, a device command on any of its
  devices from anyone else, or with `SMIX_LEASE_HOLDER` unset, is refused
  with exit 7 before it touches the device, and says who holds it. That
  covers `sim` commands, every command given `--device`, `smix run`,
  `runner up`/`down`, `smix_use` of the MCP server and each of its tools
  that drives the bound device. The same goes for a scope nobody holds that
  was declared with `--require-holder`, and one that cannot be read.
  `smix_release`, and the server once the device is idle, then unbind it and
  give the server's lease back, and leave its runner running. A command given
  only `--runner-port` is matched to the device whose runner smix started on that
  port; a port no runner of smix's answers on is not checked.
- **Devices are compared as devices.** A registry alias covers the UDID or
  serial it runs as, so declaring `qa-android-01` also covers the
  `emulator-5560` it is running as today. Devices in no scope are not
  affected.
- **Open to anyone while free, unless you say otherwise.** Declared with
  `--require-holder`, its devices are refused (exit 7) while nobody holds
  the scope, too. Declaring a scope again replaces its devices and this
  setting, so repeat the flag to keep it.
- **Declared first.** `acquire`, `renew`, `release` and `status --scope NAME`
  on a scope that covers no device are an error (exit 1) naming the scopes
  there are: a misspelt name would otherwise protect nothing.
- **`--json`** prints `{"scope", "devices", "requireHolder", "holder",
  "queue", "released"}`; `holder` is `{"holder", "since", "lastSeen",
  "idleSecs", "until", "pid"}`, or null when nobody holds it. Times are
  RFC 3339. A bare `--scope` prints an array.
- `--until` works as in `bench-lock`: `+40m <note>` is turned into a clock
  time when the hold starts.

A scope is a queue, not the device ledger. The ledger records who answers
for a device and what to close after a session dies; a scope only says
whose turn it is.

### Whose a device is, and the whole machine (`--owner`, `smix status`)

Several tasks can share one machine. Give each a name, and what it boots or
brings up is recorded as that task's:

```bash
smix --owner qa-run-2 sim boot --device sim-smix-02      # or SMIX_OWNER=qa-run-2 for every command
SMIX_OWNER=qa-run-2 smix run login.yaml --device sim-smix-02
smix status                                     # every device and every runner on the machine
smix status --device sim-smix-02                # one device: who answers for it, who holds it, its runner's sessions
smix status --all                               # also the rows long out of use
smix status --json                              # one object: ok, devices, runners, hidden, unreadable
```

`--owner` (or `SMIX_OWNER`) takes 1 to 64 letters, digits, `.`, `_`, `-` and
`:`; anything else is refused before the command runs. The name is written
beside the device's ledger for each thing recorded — the boot, the runner, a
recording, a forward — and goes when that thing does. The boot keeps the
owner of whoever turned the device on: a later command that finds it up and
brings its own runner owns the runner, not the device. No name given is
recorded as none, never guessed: shown as `owner —`, and for a device smix
booted, with `booted without --owner or SMIX_OWNER`, in `smix status` and in
the device budget's refusal, so whoever is waiting knows what was missing.

`smix status` lists every simulator and emulator running here and every
device smix keeps a ledger for: its alias, owner, whether smix booted it,
since when, who holds it now and whether that process is still alive, the
runner port, and the memory it takes — each process's `phys_footprint`
summed over the simulator's process tree, or the emulator's `qemu` process.
An idle iPhone simulator is about 8.5 GiB, an Apple TV about 3.7 GiB, an
Android 16 phone emulator about 6.7 GiB. It writes no ledger and signals
no process; the one thing it asks of a device is what `--device` asks the
device's runner: which sessions it has open.

Below the devices it lists every runner here, from this machine's ledgers
and from the sockets that are listening, and says which side knows each:
`both`, `ledger-only` (recorded, nothing listening), `process-gone` (the
recorded process has ended; `smix lease prune` clears such rows),
`process-only` (listening, and no ledger here records it), `not-probed` or
`unverifiable`. A runner nobody wrote down is exactly the one you cannot
decide about from the ledger alone. A ledger that cannot be read, in this
machine's directory or in the checkout underfoot, and `lsof` or `pgrep`
when it cannot be run, are each named on stderr, and so is an `adb devices`
that failed or did not answer in 30 s, or an `xcrun simctl list devices`
that failed, since which emulators or simulators run and what memory they
hold is then not known (with `--device`, only the list that device would be
in). A Linux host has no simulators and a machine with no adb has no
Android devices; a Mac with only the Command Line Tools has an `xcrun` whose
`simctl` exits 72, which is a list that failed, so `status` there exits 1 even
for someone who drives only Android devices.
`ok` is then `false` and
the exit code 1. With `--json` each is one `{ "cause", "message" }` in
`unreadable`, a list that is `[]` when everything was read; all of them
are reads of this machine, so each `cause` is `host`, and the object's
`cause` is the first one's.

`--json` prints one object:

```json
{
  "ok": true,
  "devices": [
    { "id": "…", "kind": "simulator", "name": "sim-smix-02", "running": true,
      "owner": "smix", "owners": { "booted": "qa-run-2" }, "bootedBySmix": true,
      "since": "2026-12-01T06:00:00Z",
      "holder": { "pid": 4242, "alive": true, "cmd": "smix run login.yaml" },
      "runnerPorts": [22088], "sessions": null, "memoryBytes": 9126805504,
      "changed": [] }
  ],
  "runners": [
    { "port": 22088, "deviceId": "…", "seen": "both", "appPid": 4250,
      "ledgerPid": 4242, "sessionPid": 4242, "note": null }
  ],
  "hidden": 0
}
```

- `kind` is `simulator`, `emulator`, `physical-ios` or `physical-android`.
- `owner` is who answers for the device: `"smix"` when a ledger says smix
  booted it, `"claim"` when somebody claimed it, `"scope"` when a lease
  scope somebody else holds covers it (`ownerWhy` then names the scope and
  its holder), and `null` when nobody here does. The command exits 0 on
  each of these: the answer is the field. `claimedAt` is when the claim
  was made, on a claimed device. `owners` is the task names given with
  `--owner`.
- `holder.alive` is `null` when the process table could not say, with the
  reason in `holder.unverifiable`.
- `sessions` is what the device's runners have open, and is asked only with
  `--device`: each runner the device's ledger records is asked, after
  checking the port still reaches that device. It is `null` when no runner
  was asked or none answered; `sessionsUnread` then says why a recorded
  runner gave none.
- `hidden` counts the device rows left out: a device that is off, whose
  holder has exited and whose ledger's `heartbeatAt` is more than 5 days
  old (it is set when a holder takes the ledger, adds to it or renews it,
  not when a row is removed). A `ledger-only` or `process-gone` runner row
  of such a device is left out of `runners` too, and is not counted.
  `--all` lists them and `hidden` is 0. `--device` always shows its
  device. Nothing is deleted by hiding.

### A machine's own lock around a boot (`SMIX_BOOT_LOCK`, `SMIX_DEVICE_HOLD`)

A machine that shares its cores with benchmarks may keep a lock that a
benchmark waits on. smix knows no particular lock; a machine names its own
in two settings (its shell environment, e.g. `~/.zshenv`), each a command
prefix smix adds a note and then a command to:

```bash
export SMIX_BOOT_LOCK='/usr/local/bin/bench-lock heavy --until'    # the boot itself
export SMIX_DEVICE_HOLD='/usr/local/bin/bench-lock hold --until'   # while the device stays up
```

`smix sim boot` then waits for room taking no lock, boots under
`SMIX_BOOT_LOCK` (note `smix boots <device> for <SMIX_LEASE_HOLDER or
SMIX_OWNER>`), and once the device is up starts a watch under
`SMIX_DEVICE_HOLD` (note `smix keeps <device> up (<udid>)`) that ends when
the device is no longer running. Unset, a boot is what it always was.

smix adds only the note and the command to these two prefixes, no `--key`:
a lock taken this way is filed however the lock files a command without
one. To give each a key, write it into its prefix before `--until`
(`… heavy --key qa:boot --until`, `… hold --key qa:boot-keeper --until`),
a different one for each: a variable such as `BENCH_LOCK_KEY` set where
`smix` is called reaches both and files the seconds of a boot together
with the hours a device stays up. The keys described under `--host` are
for commands sent to another machine.

### Room to boot (`smix sim boot --wait-ms`)

`smix sim boot` first weighs what is already running on the machine — every
simulator and emulator, smix's or not — against a budget, and refuses a
boot there is no room for, naming each running device, its owner and since
when:

| device | counted as |
|---|---:|
| iPhone, iPad simulator | 9 GiB |
| Apple TV simulator | 4 GiB |
| Vision Pro simulator | 12 GiB |
| Apple Watch simulator | 3 GiB |
| Android phone emulator | 7 GiB |
| Android tablet emulator | 8 GiB |

(what each holds idle, measured on an Apple-silicon Mac; Vision Pro at what
it reached with an app open). The budget is 60% of physical memory, or
`SMIX_DEVICE_BUDGET_GIB`. A Vision Pro or an Apple TV runs alone — it is
refused beside anything else, and nothing boots beside it, except an Android
emulator while simctl cannot list the simulators (below) —
unless `SMIX_HEAVY_DEVICES_ALONE=0`. Whatever the weights say, nothing boots
while the kernel reports critical memory pressure or less than 15% of memory
is free. Swap in use is not read: macOS keeps it long after the pressure that
grew it has passed. A device that is already running is not weighed again.
Emulators are read from the machine's process table, whoever started them:
each process whose own program is named `qemu-system…` and whose arguments
give its AVD (`-avd`). One started by hand without a port (`-port`) is
weighed too: it is listed as `avd:<name>`, with no owner, since nothing on its
command line says which serial it has. A `sh -c` or `caffeinate` that wraps an
emulator is not a second one. Simulators are read from simctl's list. When it
cannot be read on a Mac, a simulator is not booted and `smix sim budget`
fails (exit 1), since the machine would count as empty; an Android emulator,
which needs nothing else from simctl, is weighed against the running
emulators alone. It then boots even beside a Vision Pro or an Apple TV
simulator, and whatever memory the running simulators hold. A line on stderr
says so: `note: running simulators are not counted in the room for <device>,
neither the memory they hold nor whether one is a Vision Pro or an Apple TV,
which run alone: simctl could not list them (…)`. An
emulator that is already running is booted without asking simctl. `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1` counts only
the emulators whose AVD this AVD home holds (an `<avd>.ini` in
`ANDROID_AVD_HOME`, else `~/.android/avd`), although memory is shared by
every emulator on the machine, whichever AVD home it comes from: it exists
so that a run can weigh only the emulators it started itself. Set to 1 while
neither `ANDROID_AVD_HOME` nor `HOME` is set, the budget is refused (exit 1,
`cause: "flow"`) rather than counting no emulator; any value other than 0 or
1 is refused.

```bash
smix sim boot --device sim-smix-02 --wait-ms 600000    # queue for up to ten minutes instead of refusing
```

`--wait-ms` looks again every ten seconds and boots as soon as there is room;
when the time runs out it refuses with the same names. While it waits it
says so on stderr: `waiting up to 600 s for room to boot <device>, looking
again every 10 s: <what is running, whose, since when>` at the first look
that finds no room, and `still waiting for room to boot <device>, <n> s of
600 s gone: …` whenever what is in the way changes and once a minute while
it does not. A script that keeps stderr sees what the boot waits on; stdout
carries only the result.

To ask before booting anything, `smix sim budget` lists what is running, what
each holds and how much of the budget is free. `--need <kind>` (repeatable:
`phone`, `tablet`, `tv`, `vision`, `watch`, `android-phone`,
`android-tablet`) checks the devices about to be booted against it, in order,
and exits 1 naming the first that would be refused and how many GiB are
short:

```bash
smix sim budget --need phone --need android-phone
```

While `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1` is in effect, `smix sim budget`
says so in a line of its own, `SMIX_DEVICE_BUDGET_AVD_HOME_ONLY=1: counted
only the emulators of AVD home <path>; running and not counted: <serial>
(<avd>), …` (`none` when every running emulator is this home's), also with
`--device`, where the line comes before `room for: <device>`. With
`--json` it prints `avdHomeOnly` (`true` or `false`), `avdHome` (the AVD
home it counted by; `null` when the variable is not in effect) and
`notCounted`: each running emulator left out of the count, as `serial` and
`avd` (`serial` is `null` for an emulator whose command line names no port),
and an empty list when the variable is not in effect. Those emulators hold
memory all the same.

### Taking down one task's resources (`smix cleanup`)

```bash
smix --owner qa-run-2 cleanup --dry-run   # list what would be closed
smix --owner qa-run-2 cleanup             # close it
```

Closes what was recorded under that owner — its runners, supervisors,
recordings, forwards and the devices it booted — by the same graceful path
`smix lease reconcile` uses, in its order: the device last, once nothing is
talking to it. Each line says what was closed, what was left and why: a
resource of another owner (`left booted — qa-run-1's`), one with no owner,
or a device whose holder is still running, which gives up nothing — closing
a runner under a live command pulls it out from under work in progress.
Simulator runtimes and images belong to the machine and are never touched.
The exit code is 1 when something of the owner's could not be closed.
For both owner and orphan cleanup, a device protected by a scope is
reported and left alone. Cleanup continues with the other devices. This
also applies to the orphan reclamation before `smix sim boot`.

```bash
smix cleanup --orphans --dry-run          # devices left behind, listed
smix cleanup --orphans                    # closed
```

A device is left behind when smix booted it, nobody holds it, and no smix
command has touched it for `SMIX_IDLE_DEVICE_SECS` — 30 minutes by default,
`0` for never. A task between two runs holds nothing either, so the time is
what tells a pause from a device its task forgot. `smix sim boot` reclaims
these first, before it weighs whether there is room, and says each one it
closed; a device somebody else booted by hand is never one of them.

`--orphans` also puts back the settings a killed run left changed with
`setEnvironment`, on any running device nobody holds — the device itself is
left as it is.

Both act only on a device that is running, read from simctl's list of
simulators and adb's list of devices. An emulator adb does not list is looked
for in this machine's process table as well, and is reclaimed when its process
runs; a table that could not be read fails it the way an unread list does. When
the list a device would be in
cannot be read, a device that would be reclaimed, or whose settings would
be put back, is not taken for off: the command prints `could not reclaim
<id>: whether <id> is running was not read: simctl could not list the
simulators: …` (or `could not put back <id>'s settings: …`, or `adb could
not list its devices: …`), leaves the device and its ledger, and exits 1.
A list that cannot be read fails no device it does not matter for: a
machine without Xcode still reclaims its emulators.

Which list a device is in is its kind in the registry (`smix sim register
--kind`); an unregistered device is a simulator when its id is a simulator
UDID and an emulator when it is `emulator-<port>`. A registered physical
device is in neither list, and a cleanup reaches no phone: settings a
killed run left changed on one are left as they are, and each run prints
one line on stdout for every such row: `left <id>'s settings as they are:
<id> is registered as a physical device, and a cleanup reaches no phone:
whether it is on was not read. Before the run that changed them: appearance
was "no"; …`. The same line, with `nothing on this machine says what kind
of device <id> is`, is printed for a ledger whose device is not registered
and has neither form of id. Neither is a failure: the command still exits
0, and `after.settings` counts only what a second cleanup would put back.

With `--json` the rows are the result's `settingsLeft`, and the lines go
to stderr:

```json
{
  "ok": true, "device": null, "verb": "cleanup", "before": null,
  "after": { "devices": 0, "settings": 0 }, "verified": true, "why": null,
  "settingsLeft": [
    { "device": "<id>", "kind": "physical-ios", "reason": "physical", "why": "<id> is registered as a physical device, …" },
    { "device": "<id>", "kind": null, "reason": "kind-unknown", "why": "nothing on this machine says what kind of device <id> is — …" }
  ]
}
```

`settingsLeft` has every settings row the command read in a ledger and
kept, not only those two. `reason` is one of:

| `reason` | The row was kept because | Fails the command |
|---|---|---|
| `holder-running` | the process that holds the device still runs | no |
| `scope-protected` | the device's scope does not authorize this command | no |
| `not-running` | the simulator or emulator is off | no |
| `not-answering` | the emulator's process runs and adb does not list it as `device` | no |
| `physical` | it is a registered physical device | no |
| `kind-unknown` | nothing says what kind of device it is | no |
| `dry-run` | `--dry-run`: it would have been put back | no |
| `running-unread` | the list the device would be in could not be read | yes |
| `holder-unread` | whether its holder still runs could not be read | yes |
| `put-back-failed` | putting the settings back was tried and failed | yes |

Settings recorded for an emulator that has quit are not put on an emulator
of another AVD that has its port by then. The command says what they were
before the run and drops the row; so do `smix run`, `lease reconcile`,
`down` and `sim boot` when they come to it first. The same AVD started again
has its settings put back.

A row kept for a reason that does not fail the command is also a `left
<id>'s settings as they are: …` line; one that fails it is a `could not
put back <id>'s settings: …` line on stderr. `kind` is `null` for a device
of no known kind. The list is in every `cleanup --orphans` result,
`--dry-run` included and exit 1 included (`ok` is then `false`, `why`
says what failed and `cause` is the cause of the first thing that
failed, `unknown` only where simctl or adb exited in failure and gave
words only: the things that failed are a count, each with its own reason
on stderr), and is `[]` when no row was kept; it is `null` only
when the ledgers could not be walked at all. The rows stay in the ledger
until the settings are put back; `smix status` lists them.

### Perf regression (`smix bench`)

```bash
smix bench                      # measure the in-process corpus, compare to the committed baseline, fail on >5% drift
smix bench --update-baseline    # overwrite the baseline with this run (do this on the machine that will gate)
```

The absolute `perf_gate` budgets catch a spike; this catches slow drift under them. The baseline holds absolute times from the machine that captured it, so run `--update-baseline` on the machine that will gate. Do not compare against a baseline captured on another machine: CPUs differ by more than the 5% tolerance, so every metric would read as a regression.

### Low-level probes (use a running runner)

These act on the runner's currently-active sim. Used for ad-hoc debugging without writing YAML.

The selector is a positional argument in `<kind>:<value>` shorthand —
`id:` / `text:` / `label:` / `role:` / `ocrText:` / `point:`.
`tap`, `find`, `wait-for`, `fill`, `clear`, `scroll` and `long-press` also
take it as a flag, the way the MCP tools name it: `smix tap --text OK` is
`smix tap text:OK`, and `--id`, `--label`, `--role`, `--ocr-text` likewise.
On `fill`, `--text` stays the text to type. A selector given both ways, or
two flags, is refused.

For `fill`, `--text` supplies literal keystrokes and `--text-env NAME`
takes them from an environment variable. If a field formats its input,
give the expected reading with `--reads`, or with `--reads-env NAME`
to keep it off the command line. For example, use
`smix fill id:phone --text 5551234 --reads 555-1234`.
A field that does not mask its text is printed as read when it differs
unless you declare the input as a secret, in which case only lengths are
printed. Use `--text-env` for a password in a plain field, even when
supplying `--reads`. Either environment flag declares the reading secret.

The value is taken as the shell passes it, character for character. A
text or label over several lines needs a real line break in it, which
bash and zsh write as `$'text:First line\nSecond line'`; inside ordinary
quotes `\n` stays a backslash and an `n` and matches nothing.

`role:` takes the word a person writes, the same vocabulary yaml and MCP
read: `button`, `Button`, `text_field`, `heading`, `tab`.

`--ocr-locale zh-Hans` (repeatable, best first) says which languages to read an
`ocrText:` selector in. The value cannot ride in the token because `text:` may
legally contain any character. Left out, iOS reads the text as English, so
name the language of any other text: in the wrong one it is misread, not
refused, and the command says it found no such text. Android reads Latin script
whatever is named. It refuses Chinese, Japanese, Korean, Russian, Arabic and
the few others it knows to be in another script; any other is read as Latin
and not found.

`ocrText:` reads the screen with text recognition (Apple Vision on iOS, ML
Kit on Android) instead of the accessibility tree — for a canvas, an image of text, anything the tree cannot see. It
costs a vision pass, so reach for it after the others. `tap`, `find` and
`wait-for`, `long-press`, `drag` and `scroll` take one. `fill` refuses
it because an OCR hit describes pixels on screen and has no input field
to read back. Text read in more than one place answers `find` and
`wait-for` with yes; `tap`, `long-press` and `drag` need one place and
fail with `AMBIGUOUS`, naming each.

`point:` is the last resort — `point:50%,80%`, or the same point written
`point:0.5,0.8`. A fraction of the viewport, never pixels, because a flow
written in pixels runs on one screen size. A point tap waits for the
screen to stop moving first, and says so when it was still moving after
3 s. `tap`, `long-press`, `drag` and `pinch` take one, `find`, `fill`,
`scroll` and `wait-for` do not:
there is nothing at a coordinate to find, fill, scroll to or wait for,
and those four say so rather than resolving something that cannot
resolve.

```bash
smix tap id:home-increment-btn
smix tap "text:Submit"
smix tap id:play-btn --then-screenshot /tmp/bar.png   # tap and frame, one command
smix tap id:submit --timeout-ms 2000       # look for it at most 2 s; 0 looks once
smix tap "ocrText:Continue" --timeout-ms 3000   # override OCR's 5 s default

smix find id:home-counter-label            # prints exists=<bool>, exits 0 either way; one look
smix wait-for id:loading-spinner --timeout-ms 5000    # milliseconds
smix wait-for id:loading-spinner --absent  # wait until it is GONE

smix fill id:form-email-input --text alice@example.com
smix fill id:form-email-input --text alice@example.com --set-text   # Android: without the keyboard (see 04-actions)
smix fill id:input-password --text-env E2E_PASSWORD   # the value from the environment, off the command line
smix clear id:form-email-input             # empty a field; see below
smix press-key return                      # positional key name, read as a flow's pressKey reads it
smix press-key shift+tab                   # a combination; on an iPhone / iPad simulator after `sim settings hardware-keyboard=on`
smix press-key ctrl+backspace               # in a combination `backspace` deletes backwards and `delete` is forward delete; `press-key delete` alone deletes backwards
smix press-key back                        # navigation back — fails when the runner saw that nothing went back
smix press-key a                           # exit 1, cause flow: a letter alone is not a key; type text with `fill`, or press `cmd+a`
smix scroll "text:Row #5000" --direction down   # stops when it is wholly in view
smix scroll "ocrText:Row #5000" --direction down # looks with OCR too
smix swipe --direction up                              # one gesture; the finger moves up, so what is below comes into view
smix pinch id:player --from 1 --to 3       # two fingers about the element's centre: zoom in threefold
smix pinch point:50%,50% --from-span 0.6 --to-span 0.2   # zoom out about a point
smix pinch id:player --from 1 --to 3 --pan 0,-0.2        # then drag up a fifth of the screen before lifting
smix pinch id:player --from 1 --to 3 --run-up slide      # for a recognizer that counts from the touch
smix long-press id:list-row-3 --duration-ms 1500     # press and hold an element
smix long-press point:50%,45% --duration-ms 1000      # …or a place: a home screen's edit mode
smix drag id:weather_widget point:50%,12%             # press, hold 500 ms, move 800 ms, rest 300 ms, lift
smix drag point:62%,62% point:42%,37% --hold-ms 500 --duration-ms 800 --release-ms 300
smix hover id:settings_row                 # Android: a mouse pointer rests on the element (hover style shows)
smix hover --away                          # …and leaves the app
smix window-size 839x768 --app com.example # Android desktop window: resize to 839x768 dp, read it back; another size read back fails it (exit 1)
smix window-size compact                   # …or a named size: compact / medium / expanded
smix hide-keyboard
smix rotate-crown 1                        # Apple Watch / Vision Pro: one full turn of the Digital Crown
smix rotate-crown -0.5 --velocity 2        # …half a turn back, two turns a second

smix tree --json | jq .                    # full a11y tree
smix tree                                  # human-readable outline
smix tree --keyboard                       # …including the keyboard's keys
smix describe                              # visible interactive elements
smix describe --compact                    # …one line each: role, name, id
smix system-popups                         # list active popups
smix system-popup-action <popup-id> <button-id>
smix system-popup-action <popup-id> <button-id> --timeout-ms 2000   # a popup still on its way
```

`tap` looks for tree and `ocrText:` targets for up to 5 s by default on
both iOS and Android. With `--timeout-ms <ms>`, a touch starts as soon as
the target is there. The bound covers finding it and aiming again if it
moved, left, or was covered as the touch was about to go out. A last read
can finish after the bound, and waiting for a moving element to settle
has its own limit. A miss carries a `message` ending in `(looked once)`
or `(looked for up to <ms> ms)`, plus `lookedMs` and `lookedOnce` in
JSON. An `ocrText:` tap miss is a `TIMEOUT` with the same two fields.
A `point:` is touched where it is and refuses `--timeout-ms`.

A target with something drawn over part of it is touched on the part
that shows. When every part of it that shows is under the keyboard, `tap`
touches nothing and fails with `NOT_VISIBLE`, naming the keyboard and the
part it covers, and exit 1; `hide-keyboard` first. On iOS the keyboard
counts as its whole extent: the keys and the row drawn above them
(suggestions, the Passwords key). Before 27 a button between the keys and
that row was tapped, the touch pressed a suggestion, and the tap answered
`verified: true`. A key or a suggestion is itself touched as before, and
so is a `point:`, wherever it falls.

`drag` looks for both endpoints within one 5 s bound when either is an
element, including `ocrText:`. It aims at the centre of the visible part
of a partly off-screen tree element. `long-press` looks for a named
target, including `ocrText:`, for up to 5 s before pressing.

On iOS, smix retries a tree read whose runner did not answer for up to
5 s, even with a one-look target lookup. This is a transport retry
within one read.

A flow tap with `dispatch: xcui` or `dispatch: daemonProxy` can still
take about 12 s or 8 s respectively. Those iOS dispatches can spend time
looking or sending the touch inside the runner, beyond the host's lookup
bound. The extra time is up to about 7 s for `xcui` and 3 s for
`daemonProxy`.

`system-popup-action` reads the popup list every 100 ms for up to 5 s by
default. Use `--timeout-ms <ms>` to change the wait or `--timeout-ms 0`
to read once. The runner makes the press attempt when that wait ends or
the popup is found. If the runner has no such popup or button, it fails
naming both ids.

With `--device`, each of these first checks that the runner port reaches
that device, and refuses before sending anything when it reaches another:
with two simulators running, a port held by one is never read or tapped as
the other. `smix run` has always checked; since 22.1.0 the one-shot verbs
do too.

When the window in front on Android is the system's — the runtime
permission dialog, the notification shade — `smix tree` opens with a line
saying so: whose window it is, the buttons it has, and the commands that
press one (`smix tap "text:Don't allow"`, or `smix system-popups` and
`smix system-popup-action`). The dialog's buttons are in the outline below,
after the status bar.

### A container that holds several inputs

A fill can name the element around its field. When that element holds two or
more inputs, smix taps it and the app decides which of them takes the focus.
A fill, or a clear, that no input took the focus for fails, and its message
names each input: by its id, else its label or its placeholder, else its
role. A fill that went in has a `warning` that names the input that took the
text:

```text
warning: { id="form" } holds 2 inputs, and the text went into { id="email" }: name that one to fill it
```

A field that is not counted, such as a native `AutoCompleteTextView`, can
take the text too; the warning then names it by its id beside the inputs.
Where the field was not seen, the warning lists the inputs and says so. smix
tells a field by the identifier the runner reads. An input without one, or
one that shares it, is told only when it is still where it was and the tap
went to it; a Compose `testTag` is an identifier to the runner only when the
app sets `testTagsAsResourceId`. A runner older than 27 does not say which
field took the text. With `--text-env` or `--reads-env` no label and no
placeholder are shown. In a flow the warning is among the run's warnings.

### Emptying a field (`smix clear`)

```bash
smix clear <selector> [--force-key-events] [--device <device>] [--runner-port <port>] [--platform <ios|android>] [--json]
smix clear id:form-email-input
smix clear focused                         # the field that has the focus; nothing is tapped
```

`clear` names its field as `fill` does, taps it, deletes what it holds and
reads it back. It refuses an `ocrText:` hit and a `point:`, which name no
field. A field read empty is `verified: true`. One whose reading cannot be
judged is `verified: false`, with `ok: true`, `why` and exit 0. One that
still holds text, and one that did not take the keyboard focus, fail with
exit 1. With `--force-key-events` on iOS a field that did not take the focus
is not refused: the result is `verified: false` with exit 0. The other exit
codes are those of `fill`.

A clear that leaves text in a field that does not mask prints that text,
so a secret typed into a plain field can show in the failure.

With `--json` the result has `before`, an object with `chars`, how many
characters the field held, and `masked`, whether it hides them; it is
`null` when the field was not read. `focusJudged` and `warning` are as for
`fill`.

`--force-key-events`, on `clear` and on `fill`, is for a field whose focus
the accessibility tree cannot report. It holds for that one command. On
iOS the keys are then sent even where the focus is not seen in the
field: 4 delete keys, then the text for `fill`, to whichever element
holds the focus, which can be another field. The result is then
`verified: false`, nothing is read after the keys, and text the field
already held may remain. On Android the flag changes how
`fill` sends the characters and not whether the focus is checked.

### What `bounds` is measured in, and why the two platforms differ

Every node in `smix tree --json` carries `bounds: {x, y, w, h}`. **The
unit is not the same on both platforms**; the top-level `unitsPerPoint`
says how many of those units make one point (iOS) or dp (Android) — `1`
on iOS, the density on Android (`2.75` on a 440dpi device):

| | unit | on a device |
|---|---|---|
| iOS | **points** | iPhone 17 Pro sim: root `402×874`, screenshot `1206×2622` px (3×) |
| Android | **pixels** | Pixel-class AVD: root `1080×2340`, which is the physical size |

So a size rule written against one does not port to the other by
changing the constant:

* **iOS** — Apple's 44pt minimum compares **directly** against `w`/`h`.
* **Android** — Material's 48dp does not. Divide by the density first:
  `dp = px / (densityDpi / 160)`. On a 440dpi device that is 2.75×, so
  48dp is **132px**, and comparing `w >= 48` would pass a target a third
  of the required size.

The failure is silent in both directions — a checker ported without the
conversion either passes everything or fails everything, and both look
like a working checker. Divide by `unitsPerPoint` from the same output
rather than assuming a number.

A control can be drawn small and still take touches over a larger area:
on Android, a parent View's `TouchDelegate` hands one of its children a
wider rectangle. `bounds` is what is drawn; `smix tree` also puts the
delegated rectangle on that child as `touchBounds` (same unit as
`bounds`, cut to the parent that hands it out), from either reader. A
size check that should count such a control as big enough reads
`touchBounds` when it is there. Flows do not ask for it, since it costs
the runner a second walk of the screen when the app carries the probe.

On iOS the tree is what XCUITest exposes. A UIKit screen's plain views
are in it as `other` nodes with their frames — a view controller's view,
a cell's content view, a table's 1pt separators — but a view
accessibility hides is not, and neither is anything that is not a view,
such as a SwiftUI background.

**`--then-screenshot` is for UI that does not wait.** A control bar that
hides itself after a few seconds outlives neither a second command nor
the turn between two tool calls, and the usual answer is to change the
app so the thing stays up long enough to photograph. This takes the
frame from the same process that tapped, in the same call, on both
platforms: measured at about 88 ms after the tap returns, against
roughly 325 ms going out to device tooling. (Before 10.2 the Android
runner served no such route and this answered `501 not_implemented`; a
runner older than that now says so and asks to be brought up again,
rather than handing back a frame taken by something else.) The line it prints says which route took the frame and
how many milliseconds late it is, so the number is reported rather than
promised.

A tap that fails writes nothing. A frame taken after a tap that did not
land is a picture of the screen nothing happened on, and it looks
exactly like evidence.

It needs a selector the tree can resolve — `point:` and `ocrText:` are
both dispatched without resolving a target, so there would be nothing to
say about where the touch landed. Use `smix tap` and `smix sim
screenshot` separately if that is what you want.

**`find` prints, `wait-for` asserts.** `smix find` writes
`exists=<bool>` and exits 0 whichever it is, so a shell script has to
read its output to branch. On Android a look whose tree has no window of
the app is no `false`: it is made again for up to 3 s, and `find` fails
with `SCREEN_NOT_READ` when no look read the app. `smix wait-for` polls until the element is
there and exits non-zero when the timeout passes, which is what lets it
stand alone in a `&&` chain. `--absent` is the same command waiting for
the opposite: it prints `gone <selector>` as soon as a look of the app's
screen does not find the element, and fails if it is still there when
time runs out. Use it for a spinner or a modal you need off the screen
before the next step. On Android a look whose tree has no window of the
app answers nothing; if the last look did not read the app, it fails with
`SCREEN_NOT_READ`, never with `gone`. With `--json` a pass carries
`applicationWindows`, how many application windows the deciding look
read (`null` on iOS, whose tree is one app's own, and for an `ocrText:`
selector), and `unreadLooks`, how many looks before it read no app (`0`
for `ocrText:`, which reads the pixels); a failure carries `unreadLooks`
too, under `TIMEOUT` and `SCREEN_NOT_READ` alike. On
iOS `--absent` fails with `APP_NOT_IN_FOREGROUND` or `APP_NOT_RUNNING`
once the app has been stopped. It can pass on a screen that has started
and not yet drawn its content: wait for something of the new screen
first. `smix tree` puts `# no application window is in this tree: …` on
its first line when the tree it read holds none, and `smix tree --json`
carries `applicationWindows` beside `source`.

**`swipe` is one gesture, `scroll` stops at something.** `smix scroll`
takes a selector and keeps going until that element is **wholly** on
screen and has stopped moving — the same rule and the same loop
`scrollUntilVisible` runs, with its defaults (100% visible, 20 s). An
`ocrText:` selector works: every look reads the tree first, then OCR.
On an Apple TV `smix swipe` is refused by name — a television has no touch
screen — and the refusal names the `smix press-key` to run instead, such as
`smix press-key arrowDown` for `smix swipe --direction up`.

`smix swipe` does a single swipe and returns. The two read a direction
differently. For `scroll` it is which way to look: `down` brings what is
below into view, and the finger moves the other way. For `swipe` it is
the way the finger moves, as in a flow's `swipe: { direction }`: `up`
brings what is below into view.

**The software keyboard's keys are collapsed.** A key per letter plus
`Next keyboard`, `Dictate`, shift and delete is around sixty nodes that
are the same sixty on every screen of every app, and this output is
read by an AI paying for each one. The keyboard node itself always
shows — a keyboard covering the element you wanted is the explanation
for a failure — and the outline says how many keys were left out.
`smix tree --keyboard` includes them; `smix describe` never enumerates
them, because it is the summary view. To press a key, `smix press-key`
names them directly.

Every one of these takes `--runner-port` and `--device`, and resolves the port
by the precedence at the bottom of this page. `--device` is narrower
here than on `smix run`: it names a UDID or a registry alias purely so
the port that device is registered on can be looked up. It does not
change which simulator the call reaches — the port already does that,
because a runner is a process listening on one.

```bash
smix sim register jp --device <UDID> --runner-port 22088
smix tap id:home-tab --device jp           # dials 22088, not 22087
```

### Sequential CLI calls

For matrix runs, repeated probes, anything that needs several `smix` commands
in order, write a shell script: every command exits non-zero when it fails, so
`set -e` stops at the first one that does.

```bash
set -euo pipefail
smix sim boot --device <device>
smix runner up --device <device> --app com.example.app
smix tap id:tab-home --device <device>
```

For app UI flows, use `smix run`.

### Device registry

```bash
smix sim list                                # find the UDID
smix sim register dev --device <UDID>          # record it under an alias
smix sim register jp --device <UDID> --locale ja-JP --runner-port 22088
```

`register` writes to this machine's registry, creating it when absent
(`$XDG_DATA_HOME/smix/devices`, or `~/.local/share/smix/devices`;
`SMIX_MACHINE_DIR` moves the whole of smix's machine data, and
`SMIX_SIMS_JSON` names one registry and only that one). Device name,
runtime, and device type are read from `simctl`, so only the UDID and
alias are yours to choose. After this, every command accepts the alias
where it accepts a UDID — from any directory on the machine, not just
the tree you registered it from.

`smix sim unregister <alias>` is the other half: it forgets a name, not
a device, so another alias for the same device keeps working. When the
last alias of a device goes, so do the two files this machine keeps by
the device's id: its runner bundle id prefix and the record of how its
runner was signed. A file that cannot be removed is named and the
command exits 1.

What is recorded, per device:

```
ALIAS                UDID                                     KIND       SCOPE      DESTRUCTIVE
dev                  47ACEAE5-36BA-4C62-811B-F09B397910D7     simulator  machine
phone                00000000-0000000000C0FFEE                physicalios machine    refused
```

`smix sim list --registered` prints it. Each row carries the device name,
runtime, device type, and — for a physical device — whether destructive
actions are allowed on it now: `allowed` or `refused` under `DESTRUCTIVE`,
blank for a simulator or emulator, which is never asked. With `--json` every
row has `destructiveOptIn`, `true` or `false`. `--locale` and `--runner-port` are optional
and set at registration. So is `--runner-bundle-prefix`, for a physical
iPhone only (see *Physical devices*): `--json` rows carry it as
`runnerBundlePrefix` when the device has one. The prefix is not part of
the device's row: it is a file of its own in the machine directory,
`runner-bundle-prefix/<UDID>`, holding the prefix and nothing else, so
it belongs to the device whatever alias names it, and every alias row
of the device shows it. Registering an alias again without the flag
removes the file; registering another alias for a device that already
has one, without the flag, leaves it. A registration that changes or
removes the prefix while another alias names the device prints one line
with the device's id, the aliases, and the prefix before and after. A
physical iPhone whose id cannot name a file is refused before its row is
written; a device of any other kind has no such file and its id is not
looked at for one. A file there that does not hold a prefix is an error
that names it, in `sim list --registered --json` and in a `runner up`
without the flag, never a device without one.

These live in a store on this machine rather than in a file you edit.
`smix sim register` and `smix sim unregister` are the way in and out.

### Which book answered

A checkout may still carry a `.smix/sims.json` from before 2.1. smix reads it
and never writes it — not even to import it — and it counts for less than this
machine's registry:

- An alias only that file holds is answered from it, with a note that
  `smix lease migrate` records it on this machine.
- An alias this machine's registry holds is answered from the machine.
- An alias the two give to **different devices** is refused, naming both files
  and both identifiers. Nothing is driven: a checkout's book can stop a
  decision, and it does not get to make one.

`smix sim resolve` says which of these answered, on stderr — the identifier
alone goes to stdout, so `$(smix sim resolve --device phone)` keeps working:

```text
$ smix sim resolve --device phone
resolved `phone` from this machine's registry (~/.local/share/smix/devices)
47ACEAE5-36BA-4C62-811B-F09B397910D7
```

**A harness that drives smix from outside should ask smix, not read a file.**
`smix sim resolve --device <alias> --json` gives one object with `ref`, `id`, `alias`,
`source` (`kind` is `machine`, `checkout`, `named` or `literal`, with its
`path`), `deviceKind`, and for an emulator its `avd`. Reading the legacy
`.smix/sims.json` directly answers from a book that `smix sim register` does
not add to: a device registered a minute ago is missing from it, which reads
exactly like a broken harness.

## The probe — reading the toolkit's own tree

smix perceives through the accessibility tree. On iOS that is what SwiftUI
publishes, and it is faithful. On Android with Jetpack Compose it is not:
the whole UI is one `AndroidComposeView` and the nodes are synthesised from
semantics, so a `testTag` arrives only when the app opted in with
`testTagsAsResourceId` — and that opt-in is a property of the subtree it is
written on. A dialog composes into its own, so its controls arrive as
unnamed views and `smix find id:…` answers `exists=false` about a button
plainly on screen.

An app can hand smix the semantics tree instead. One line, debug only:

```kotlin
dependencies {
    debugImplementation("jp.golia.smix:smix-probe:27.0.0")
}
```

No app code — a content provider arms it before `Application.onCreate`, which
is what puts it ahead of the first `setContent`. It is never in a release
build.

**Without it everything works exactly as before.** What changes is that smix
says which tree answered instead of quietly giving the lesser one:

```bash
smix tree --device <d> --runner-port <p> --json | jq -r .source   # a11y | semantics
```

The human outline prints the same thing as a header when the answer came from
the accessibility reader, along with what that reader cannot see.

### What the probe does and does not do

It widens what smix can **see**, never what it can **reach**.

- It reads the app, and only the app. A `semantics` tree is the whole
  screen all the same: the app's windows come from the probe, and every
  window that is not the app's — the keyboard, the system bars, another
  app's dialog on top — from the accessibility reader, each saying whose
  it is. `role: keyboard` answers on an app with the probe as it does
  without one.

- With a modal open, controls behind it are not addressable through the
  probe. It can see them; a user cannot touch them.
- Its action surface is only what brings a node within reach of a real
  touch. A Compose semantics `OnClick` fires the composable's lambda with no
  hit-testing — measured firing through a dialog's scrim onto a button no
  touch could reach — so smix refuses it and names what to use instead.

### What it reports about where things are

Two things changed in 10.2, and an app that upgrades the probe will see
both.

**A View that Compose hosts is in the tree.** `AndroidView` puts a real
View inside a composition, and the probe used to walk semantics only — so
adding the probe to an app took its hosted controls *away*, while the
accessibility reader still saw them. They are now reported with their own
resource id, so `id: btn_player_fullscreen` addresses one, and with the
same role the accessibility reader gives it (`role: button`).

**A node's rectangle is the part of it on screen**, not the part the
layout drew. A row half-scrolled out of a list reports the half that
shows; one scrolled out entirely reports an empty rectangle and does not
count as visible. A node the toolkit composed but never placed — the
state a lazy list leaves a prefetched row in — is **not reported at
all**, because the only position it has is one it never had.

If a flow asserted on something in one of those last two states, it was
passing on a node that was not on screen; it will now fail. That is the
intended change.

### Elements a View draws itself

A chart that draws its bars on a canvas has one View and no child Views.
When it tells accessibility about its bars through an
`AccessibilityNodeProvider` (`ExploreByTouchHelper` is one), the probe
reports each bar under the chart: its id, label, text, rectangle, whether
it is selected and, for one that can be checked, whether it is checked.
Address a bar by its short id, the one the tree shows: `bar-1` for
`com.example:id/bar-1`.

- It takes Android 14 (API 34). On Android 13 these elements are not in the
  probe's tree, and a command that reads the screen through the probe says so
  on stderr, once a run; `smix tree --reader a11y` lists them.
- If the View's provider throws while the probe asks it, the probe's read of
  the whole screen fails (`the probe could not read the tree: …`), and smix
  reads that screen from the accessibility tree, as in an app with no probe.
- The content of a `WebView` is not reported, only the `WebView` itself.
- For an element the provider marks as a password, the text, description and
  hint are masked with `•`. Find it by its id, where it has one.
- **smix touches the centre of an element's rectangle.** The View decides
  what was touched, and where its shapes are not rectangles (the curves of a
  flow plot) the centre may be on another shape or on none. Assert what the
  tap changed after such a tap.
- When the centre is inside several of the elements one View draws, smix
  cannot say which of them the touch was on. The tap goes in. `smix tap`
  answers `verified: false` with a `why` that names them; a flow's `tapOn`
  passes and prints nothing about it, so assert what the tap changed. Only
  elements with an id, label or text are counted, and one that lists a counted
  element at that point inside it is not.
- That is told only for a tap judged from the probe's tree. Judged from the
  accessibility tree (an app with no probe), a tap whose centre is inside
  several such elements answers `verified: true`.
- `verified: true` can also be wrong where elements one View draws lie over
  each other at the point tapped and smix does not see all of them. It leaves
  out an element that has no id, label or text, one whose provider gives no
  rectangle for it or for the group it is in, and one that has the id of a
  real child View it overlaps, or of something that child draws. The touch
  may then have been on the one left out.
- `verified: false` can also come from a tap on the View itself, when it has
  the id of one of several elements it draws at its centre (or, where neither
  has an id, the label).
- An element with an id, label or text that stands for the whole drawing
  counts as one of them, and every tap on a bar then answers
  `verified: false`, unless the bars are listed inside it. It does not count
  when it has no id and its rectangle is exactly the View's: give it that
  rectangle and no id.

### Whether a touch would land

`smix find` answers two questions now, because they are two facts:

```
exists=true
reachable=false  it is on screen and something is on top of it; a tap here would be refused
```

`smix find --json` prints both: `exists`, and `reachable` as `true`,
`false`, or `null` when the reader that found the element cannot say.

`exists` is about the tree; `reachable` is about hit-testing. A `tap` at
something reported unreachable fails and names what is covering it, rather
than dispatching an event the presentation swallows and reporting success.

A runner that predates this says nothing about reachability, and silence is
not a refusal — taps proceed as they always did.

### Which windows a flow can reach

An app that pushes pages as dialogs has several windows on screen at once.
The probe reports what a person could touch:

- A window the app paints **opaquely over another** hides what is under it:
  nodes lying wholly inside it are left out, the way a View set `GONE` is.
- A window that **takes every touch** — focusable and without
  `FLAG_NOT_TOUCH_MODAL`, as a dialog is — hides every window below it from
  reach, even where they show through, because a touch there would go to
  the dialog. The topmost such window decides; one that lets touches
  through hides nothing.

An app built with a probe older than this is judged by the shapes of its
windows, as before.

## Migration and authoring

### `smix migrate` — maestro yaml to smix

```bash
smix migrate flow.yaml              # rewritten yaml to stdout
smix migrate flows/                 # every .yaml under a directory
smix migrate flow.yaml --json       # the result object (verified: false, a rewrite is not read from a device) with "migrated": "<the yaml>" and "warnings": [...] beside it
```

Renames verbs to their smix spellings (`tapOn` → `tap`,
`extendedWaitUntil` → `expect` + `timeoutMs`, `retry.max` →
`retry.maxRetries`) and drops deprecated argument forms. A verb it does
not recognise is passed through unchanged with a `WARN:` line on
stderr — migrate never silently drops a step it cannot translate.

A file that could not be migrated is said on stderr, the others are still
migrated, and the command exits 1. With `--json` the result then has
`ok: false` and a `failed` list (`[]` when every file was migrated), one
`{ "file", "cause", "message" }` for each such file in the order given:
`cause` is `host` for a file that could not be read or written, `flow`
for one that is not a flow (not YAML, or no list of steps), `smix` for
output smix could not write as YAML. The result's `cause` and `why` are
the first failed file's.

It also warns about selector keys v2 refuses (`enabled:` is one), since
those fail at parse time and it is better to hear it here than on the
next run.

### `smix authoring` — compose against a live sim

Suggest selectors matching a partial spec, and capture or diff
accessibility-tree baselines for visual gates. Requires a runner.

**Record → generate.** A recording of a live session becomes a flow. The
capture leg is platform-specific (iOS `RecordingApp`, Android accessibility
events, web Playwright injection) but every leg emits the same
`smix-authoring-ir::IRAction` stream, so the generator produces a
byte-identical maestro or rust flow from any of them.

```bash
# live Android session -> maestro flow (records for --duration-ms while you drive):
smix authoring capture-taps --device emulator-5554 --format maestro -o flow.yaml --duration-ms 15000

# an IRAction JSON file (from any capture leg) -> flow, device-free:
smix authoring generate events.json --format maestro -o flow.yaml
smix authoring generate events.json --format rust -o flow.rs --test-fn-name my_test
```

`--format maestro` writes a maestro-compatible yaml flow; `--format rust`
writes an XCUITest-style rust test. `capture-taps` is Android-only today (the
Android runner emits IRAction directly); web capture goes through the
`@goliapkg/smix-web-record` Playwright bridge, which writes an IRAction JSON
file that `generate` then consumes. Web recordings generate native flows —
there is no in-browser replay.

`smix authoring propose` closes the loop on a failed run: it reads the
flow plus the on-disk bundle a failed run left behind, asks the local
`claude` CLI to propose edits, applies them, and writes the amended
flow. It is device-free — producing the bundle is the caller's step:

```bash
# 1) produce the bundle by running the (failing) flow on a device:
smix run --device <SERIAL> --platform android --debug-output ./bundle --json corrupt.yaml > ./bundle/failure.json
# 2) device-free: propose + amend from the on-disk bundle via local claude:
smix authoring propose corrupt.yaml --bundle-dir ./bundle -o amended.yaml
```

The proposal step is non-deterministic (a model is in the loop) and
fenced like `smix-ai-tier`: deletable, opt-in, never on the sense/act
path.

### `smix annotate` — draw on a screenshot

Circle, arrow, text, box and line primitives over a PNG, for failure
reports a human or an agent has to read.

### `smix capsule` — one-command bring-up and teardown

Headless boot, capture and runner start together (`up`), and the
reverse (`down`). The guard rejects a windowed session by default;
`--soft` accepts the soft-capsule fallback.

The record of a capsule is this machine's, `capsules/<UDID>.json` under the
machine directory, so `capsule down` works from any directory. One an older
smix left in the checkout, in its store or in the file from before it, is not
acted on: `capsule up` refuses while it is there, and `capsule down` names it
when this smix has no capsule of its own there, with its path in `oldRecord`.

A capsule ends what it started and nothing else. Its record names its runner by
process id and start time (`runner cycle` and `runner supervise` keep that up to
date) and says whether `capsule up` turned the simulator on. `capsule up`
refuses while a runner that no capsule of this smix has is running on the
simulator, one from `runner up` included, and `capsule down` refuses when the
runner there is not its own: exit 1, `cause: host`, with whose runner it is as
far as the ledger knows, and nothing started or stopped. A simulator that was on
before `capsule up` stays on after `capsule down`.

`capsule down` goes on past a step that did not finish (the runner's
teardown, reading the device's ledger, stopping the capture, the shutdown)
and keeps the capsule's record when any did. With `--json` it exits 1 with
the failure object, whose `cause` is the first failed step's and whose
`message` is `capsule down did not finish, its record is kept: ` and each
failed step's sentence, joined by `; `. Beside them, `steps` lists every
failed step in the order they ran, one object each: `step` (`runner`,
`ledger`, `capture` or `shutdown`), `cause` (that step's own, so a later
step's cause is not lost behind the first's) and `message` (that step's own
sentence, as it stands in the top-level `message`).

```json
{"ok": false, "verb": "capsule down", "cause": "flow", "code": "DRIVER_ERROR",
 "message": "capsule down did not finish, its record is kept: capture: only http:// supported, got ftp://made-up/api/capture/stop; shutdown: xcrun simctl shutdown <UDID> exited 3 (200ms): …",
 "steps": [
   {"step": "capture", "cause": "flow", "message": "capture: only http:// supported, got ftp://made-up/api/capture/stop"},
   {"step": "shutdown", "cause": "unknown", "message": "shutdown: xcrun simctl shutdown <UDID> exited 3 (200ms): …"}
 ], …}
```

iOS Simulators only, and it says so rather than trying: all three of its
legs — the simulator-window guard, `simctl boot`, the `/live` capture — are
simulator machinery with no counterpart on an emulator or a physical
device.

The guard asks whether a boot of this simulator would be on screen. On
Xcode <= 26 that is Simulator.app running, which opens a window for every
boot. On Xcode 27 it is Device Hub showing this simulator: Device Hub shows
only the simulator selected in it, and shows that one again as soon as it
boots, so another simulator selected there leaves the capsule hard.
Reading which simulator Device Hub shows needs the Accessibility
permission of the app the command runs under (System Settings > Privacy &
Security > Accessibility); without it, and with a Device Hub window on
screen, the guard cannot tell, says so, and comes up soft —
`--require-hard` refuses instead. Those are brought up with
`smix runner up --device <device> --app <bundle-id>` instead
(`--platform android` for an emulator or an Android phone; an iPhone registered as `physical-ios` needs no flag for its kind).

### `smix diagnostic store` — read the persisted state

```bash
smix diagnostic store               # this workspace's .smix (flows and traces; devices and leases are the machine's)
smix diagnostic store --root PATH   # another store
```

Prints everything smix has persisted, as JSON: the device registry,
runner handles and the diagnostic buffers, and in a checkout an older smix
used, that smix's capsule records. State used
to be JSON files you could `cat`; this is what replaces that. A value
that is not valid JSON is shown as hex rather than stopping the dump,
because this is what you run when something is already wrong.

## Common command recipes

### Smoke test the running sim quickly

```bash
smix find "text:Welcome" || echo "not on welcome screen"
smix tree | head -50   # see what's on screen right now
smix system-popups     # check for blocking system alerts
```

### Reset to known state between tests

```bash
smix sim exec --device <device> terminate com.example.app
smix sim exec --device <device> launch com.example.app
sleep 2
smix find id:home-container   # confirm fresh launch
```

### Capture per-step screenshot (debug aid)

```bash
smix sim exec --device <device> io screenshot /tmp/s.png && open /tmp/s.png
```

### iOS + Android in one terminal

```bash
# iOS port 22087 (default)
smix run --device <iosudid> --runner-port 22087 --no-launch flow.yaml

# Android port 28080
smix run --device emulator-5554 --platform android \
  --apps-config apps.yaml \
  --runner-port 28080 --no-launch flow.yaml
```

## Environment-variable precedence

```
1. Explicit CLI flag (highest)
2. ENV var (e.g. SMIX_DEVICE)
3. this machine's device registry, then a checkout's, for aliases
4. Hardcoded default in code (lowest)
```
