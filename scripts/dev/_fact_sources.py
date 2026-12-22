import re

# Each entry: (file, regex with ONE capture group = the version it states).
# A file listed here that stops matching is an error, not a skip — a
# coordinate that silently vanishes from the check is how drift starts.
VERSION_COORDINATES = [
    # Any artifact under the group, not `smix-sdk` by name. `smix-probe`
    # was documented in the README, the guides and the Android SDK README
    # for a whole release with the pattern naming only the other one, so
    # writing the wrong version beside it went unnoticed — the coordinate a
    # consumer is told to copy is exactly the one that must not go stale.
    ("README.md", r'jp\.golia\.smix:[a-z-]+:([0-9][0-9a-zA-Z.\-]*)'),
    ("README.md", r'from: "([0-9][0-9a-zA-Z.\-]*)"'),
    ("npm/smix-rn/package.json", r'"version":\s*"([^"]+)"'),
    (
        "android-runner/app/src/main/kotlin/dev/smix/runner/SmixRunner.kt",
        r'const val VERSION[^=]*= "([^"]+)"',
    ),
    ("android-runner/sdk/build.gradle.kts", r'val mavenCentralVersion = "([^"]+)"'),
    # The probe publishes under the same coordinate and reads it from here.
    # Two files stating one version is a copy; both being swept is what
    # stops the copy going stale.
    ("android-runner/gradle.properties", r'smixVersion=([0-9][0-9a-zA-Z.\-]*)'),
    ("web/src/data/site.ts", r'@goliapkg/smix@([0-9][0-9a-zA-Z.\-]*)'),
    ("web/src/data/site.ts", r'jp\.golia\.smix:[a-z-]+:([0-9][0-9a-zA-Z.\-]*)'),
    ("llms.txt", r'jp\.golia\.smix:[a-z-]+:([0-9][0-9a-zA-Z.\-]*)'),
    # The lockfile records the workspace packages' own versions, and
    # nothing here looked at it: it sat at 2.3.0 through three majors
    # while every `package.json` moved. It stayed invisible because a
    # lockfile is not a surface anybody reads — until CI's bun got
    # strict enough to compare the two, and then every job that runs
    # `bun install --frozen-lockfile` went red at once, on a commit that
    # had not touched a single npm file.
    # Every `@goliapkg` entry, not one of them. The first version of this
    # pinned `smix-cli` alone and reported clean on a lockfile where
    # `smix-node` was a release behind — a rule that names one member of
    # a set reads as though it covered the set.
    *[
        ("bun.lock", rf'"{name}"[^}}]*?"version":\s*"([^"]+)"')
        for name in ("@goliapkg/smix", "@goliapkg/smix-cli", "@goliapkg/smix-node")
    ],
]

# Check 5 — the same coordinates, found rather than listed.
#
# The list above is a list, and a stale coordinate in a file nobody
# added to it is invisible: android-runner/sdk/README.md told readers to
# depend on jp.golia.smix:smix-sdk:0.1.0 through the whole 1.x line and
# into 2.0, while the root README beside it said 2.0.0 and every check
# passed. So these patterns are swept across the tree instead, and any
# file that is NOT to be swept has to say why, out loud, below.
# One pattern per coordinate form the root README's Install block
# offers. Adding a form there without adding it here is the same hole
# one level up: the Swift Package coordinate went stale at 0.1.0 while
# the swept Maven and npm ones beside it were correct.
DISCOVERED_COORDINATE_PATTERNS = [
    r"jp\.golia\.smix:[a-z-]+:([0-9][0-9a-zA-Z.\-]*)",
    r"@goliapkg/smix@([0-9][0-9a-zA-Z.\-]*)",
    r"smix-cli --version ([0-9][0-9a-zA-Z.\-]*)",
    r'from: "([0-9][0-9a-zA-Z.\-]*)"',  # Swift Package Manager
    r'\.exact\("([0-9][0-9a-zA-Z.\-]*)"\)',  # SPM pinned
]

# Paths whose version coordinates are HISTORY and must not be rewritten:
# a shipped-version note to a consumer is true as of its date.
#
# Everything this check walks comes from `git ls-files`, so a prefix naming
# an ignored directory can never exclude anything.
# Four such entries sat here until 9.0.0 printing "coordinates not swept"
# for directories the walk had never reached, which reads exactly like the
# gate looked at them and decided. An exemption that excuses nothing is
# checked below rather than trusted, so this list cannot grow another one.
COORDINATE_EXEMPT = [
    ("CHANGELOG.md", "every release's coordinates, by definition"),
]


# Check 6 — a coordinate can name the wrong THING, not just the wrong
# version. llms.txt, which is the file agents read, told them to depend
# on `product: Smix` for two minor lines; Package.swift has never
# offered a product by that name. Wrong-version and wrong-product fail
# a build identically, so they are checked identically.
SPM_PRODUCT_CLAIM = re.compile(r"product:\s*\"?([A-Za-z][A-Za-z0-9_]*)\"?")


# Check 7 — documented constants.
#
# Every "polls 250ms" / "default 3000 ms" / "first 20 nodes" in the
# docs is a number a reader will plan around, and each one lives
# somewhere in the source as a literal. All four claims happen to be
# true; nothing was keeping them that way.
#
# PINS maps a claim to the file whose literal decides it. It is a
# hand-written mapping — but an INCOMPLETE one fails: any numeric claim
# the scanner finds that no pin covers is an error, so adding a
# documented constant without pinning it cannot pass quietly. That is
# the property the hand-listed VERSION_COORDINATES lacked.
CONSTANT_CLAIM = re.compile(
    r"(polls?|default|bare form:|first)\s+(?:ceiling\s+)?(\d+)\s*(ms|nodes|seconds|s)\b"
    r"|(\d+)\s*(ms)\s+(apart)"
    r"|(\d+)\s*(ms)\s+(by default)",
    re.I,
)


def constant_mentions(doc_lines, lineno):
    line = doc_lines[lineno - 1]
    before = "\n".join(doc_lines[max(0, lineno - 4) : lineno - 1])
    context = "\n".join(doc_lines[max(0, lineno - 4) : lineno + 2])
    for match in CONSTANT_CLAIM.finditer(line):
        filled = [group for group in match.groups() if group]
        if filled[0].isdigit():
            number, unit, keyword = filled
        else:
            keyword, number, unit = filled
        keyword, unit = keyword.lower(), unit.lower()
        subject = context
        if keyword == "apart":
            # The double-tap table documents two platforms on one line.
            # Each claim uses its own clause, with an optional "on iOS" suffix.
            clause = re.split(r"[;|]|\.(?=\s)|\n\s*\n", before + "\n" + line[:match.start()])[-1]
            platform = re.match(r"\s+on (iOS|Android)\b(?:,\s*~?(\d+)\s*ms\s+on (iOS|Android)\b)?",
                                line[match.end():], re.I)
            subject = " ".join((clause + (" " + platform[1] if platform else "")).split())
            gesture = re.search(r"\b(?:clicks|taps|touches)\b", clause, re.I)
            # "80 ms apart on iOS, ~150 ms on Android" repeats the same gesture.
            if gesture and platform and platform[3] and platform[1].lower() != platform[3].lower():
                yield keyword, platform[2], unit, f"{gesture[0]} on {platform[3]}"
        yield keyword, number, "s" if unit == "seconds" else unit, subject


PINS = [
    # (claim keyword, unit, source file, regex that must contain the number,
    #  and optionally a subject regex the claim's own line must match)
    #
    # The subject is what lets two different facts share a phrasing. Both
    # `runner up`'s wait and `scrollUntilVisible`'s limit are written
    # "default N s" in the guides, and without a subject every pin for
    # that pair judged every such claim: the scroll timeout was read as a
    # claim about `runner up` and reported as a lie. A pin with no
    # subject still applies to every claim of its pair, so nothing that
    # was pinned before has been narrowed.
    ("polls", "ms", "swift-bridge/Sources/SmixSDK/Locator.swift", r"milliseconds\((\d+)\)"),
    (
        "polls",
        "ms",
        "android-runner/sdk/src/main/kotlin/dev/smix/sdk/Locator.kt",
        r"(\d+)\.milliseconds",
    ),
    ("first", "nodes", "swift-bridge/Sources/SmixSDK/App.swift", r"prefix\((\d+)\)"),
    (
        "first",
        "nodes",
        "android-runner/sdk/src/main/kotlin/dev/smix/sdk/App.kt",
        r"take\((\d+)\)",
    ),
    (
        "bare form:",
        "ms",
        "crates/smix-adapter-maestro/src/parser/steps/assert.rs",
        r"ceiling_ms: (\d+)",
    ),
    # `runner up`'s wait, which the errors guide names when it tells a
    # reader a cold rebuild may need longer than it.
    (
        "default",
        "s",
        "crates/smix-capsule/src/runner.rs",
        r"(?:IOS|ANDROID)_UP_TIMEOUT_SECS: u64 = (\d+)",
        r"runner up|SMIX_RUNNER_UP_TIMEOUT_SECS|rebuild",
    ),
    # The timeout of the step `--await-signal` appends.
    (
        "default",
        "ms",
        "crates/smix-adapter-maestro/src/entry/prepare.rs",
        r"timeout_ms: (\d+)",
        r"expect\.signal",
    ),
    # How far apart the readings are that say a target has settled.
    (
        "apart",
        "ms",
        "crates/smix-driver/src/settle.rs",
        r"POLL: Duration = Duration::from_millis\((\d+)\)",
        r"Readings in a row",
    ),
    # `scrollUntilVisible`'s limit, the other "default N s" in the guides.
    (
        "default",
        "s",
        "crates/smix-driver/src/scroll_until.rs",
        r"DEFAULT_SCROLL_TIMEOUT: Duration = Duration::from_millis\((\d+)_000\)",
        r"timeout|scroll",
    ),
    # How long the two picture assertions watch when `within` is not given.
    (
        "default",
        "s",
        "crates/smix-adapter-maestro/src/parser/video.rs",
        r"PLAYING_WITHIN_MS: u64 = (\d+)_000",
        r"assertVideoPlaying|within this long",
    ),
    (
        "default",
        "s",
        "crates/smix-adapter-maestro/src/parser/video.rs",
        r"FROZEN_WITHIN_MS: u64 = (\d+)_000",
        r"assertVideoFrozen|for this long",
    ),
    # The parity page said long-press was 700 ms and not configurable;
    # it is 500 and takes `{ duration: N }`.
    (
        "by default",
        "ms",
        "crates/smix-adapter-maestro/src/parser/steps/touch.rs",
        r"LONG_PRESS_DEFAULT_MS: u64 = (\d+)",
    ),
    (
        "apart",
        "ms",
        "android-runner/app/src/androidTest/kotlin/dev/smix/runner/TapRoutes.kt",
        r"Thread\.sleep\((\d+)\)\s+val second = input\.press\(px, py\)",
        r"(?=.*\bAndroid\b)(?=.*\b(?:clicks|taps|touches)\b)",
    ),
    # iOS double tap: a two-touch burst on the tap route, spaced by the
    # timeline's default interval.
    (
        "apart",
        "ms",
        "swift-bridge/Sources/SmixRunnerCore/TouchTimeline.swift",
        r"defaultIntervalMs: Int = (\d+)",
        r"(?=.*\biOS\b)(?=.*\b(?:clicks|taps|touches)\b)",
    ),
    (
        "apart",
        "ms",
        "crates/smix-runner-client/src/route_limits.rs",
        r"\bTYPED_READ_REST_MS: u64 = (\d+)",
        r"\btwo\s+(?:[\w-]+\s+){0,4}(?:reads|readings)\b",
    ),
]

# Markdown surfaces whose numbers are promises to a reader.
CONSTANT_SURFACES = ("docs/ai-guide/", "swift-bridge/README.md",
                     "android-runner/sdk/README.md", "npm/smix-rn/README.md",
                     "README.md")

TOOL_COUNT_CLAIM = re.compile(r"\b(\d+)\s+(?:MCP\s+)?tools\b", re.I)

# Surfaces whose quoted strings are user-visible copy. Checked raw.
STRING_SURFACES = ("web/src", "dashboard/src", "dashboard/index.html")
STRING_EXTS = (".ts", ".tsx", ".mdx", ".html")

NOISE = {
    "consumer-name": re.compile(r"\binsight\b", re.I),
    "consumer-bundle": re.compile(r"focusai", re.I),
    "ticket-ref": re.compile(r"gol-611", re.I),
    "version-cluster": re.compile(r"v\d+\.\d+(\.\d+)?\s*(c\d|Cluster|Phase)", re.I),
    "round-ref": re.compile(r"\bround-\d"),
    "ask-ref": re.compile(r"\bAsk \d"),
    "plan-ref": re.compile(r"plan-(cold|hot)"),
}

# Where tool-count claims are fair to make and must be true.
TOOL_CLAIM_SURFACES = [
    "README.md",
    "llms.txt",
    "crates/smix-mcp/README.md",
]


# Wording that tells a visitor the version is not out yet. The deployed
# site must carry one of these while the tag is missing.
UNRELEASED_MARKERS = ("not published yet", "unreleased", "pre-release")


# The third form is the number the site renders ("full table (N)"). It sat
# at 49 while the table grew to 53 — the comment beside it said 53 and was
# the only form this read.
VERB_COUNT_CLAIM = re.compile(
    r"table is (\d+) entries|verb table \((\d+) entries\)|VERB_TABLE_TOTAL = (\d+)"
)


# What a guide's prose says about behaviour, where the sentence and the
# code can disagree silently. `guide_gate` asks the behavioural half of
# each of these by running the example; these are the half that is a claim
# in words, and words are this scanner's jurisdiction.
#
# The actions guide printed `dispatch: daemonProxy` alongside an `id`
# selector for as long as it did because the prose said one thing and the
# function said another, and nothing asked them the same question.
PROSE_CLAIMS = [
    (
        "docs/ai-guide/04-actions.md",
        "### Tap with explicit dispatch",
        [
            ("/tap-at-norm-coord", True,
             "describes the default tap without naming the route it takes"),
            ("_XCT_synthesizeEvent", False,
             "attributes IOHID synthesis to the default tap; that is "
             "`dispatch: daemonProxy`"),
            ("Path A", False,
             "still describes a Path A / Path B fallback between the two "
             "routes; there is no fallback, `/tap-by-id` is opt-in"),
            ("Path B", False,
             "still describes a Path A / Path B fallback between the two "
             "routes; there is no fallback, `/tap-by-id` is opt-in"),
        ],
    ),
]
