import re

# The two entries this check cannot judge, because it is them.
#
# Named exactly rather than matched by pattern: an exemption that
# matches a shape excuses whatever grows into that shape later, and
# these two are the only entries whose lateness is a property of what
# they are. Everything else in the profile is a gate whose position is
# a choice somebody made.
#
# They cost a second between them, so exempting them hides nothing.
SELF = (
    "gate ordering",
    "the ordering gate can still go red",
)

# Steps that make something a later step consumes. Their position is a
# dependency rather than a choice, and their measured cost is whatever
# the build cache happened to hold: `cargo build --release` read 0s on
# a warm run and 28s on a cold one, and this check asked for the 0s one
# to be moved to the front. A build is not a judgement — nothing about
# it fails cheaply and early, which is the whole premise here.
#
# Each is verified to still exist in ship.sh below, so a renamed or
# deleted step cannot leave a line here excusing nothing in particular.
PRODUCES = {
    "cargo build -p smix-cli --release (for corpus gate)": "the corpus and android "
    "behaviour gates drive the binary it writes",
}

# The permission to publish, rather than a judgement about the tree.
#
# Every gate in this profile ran because it passed, so there is nowhere
# earlier to put anything: "behind the smoke gate" is where the whole
# ship is. Counting its minutes towards what a later judgement could
# have been paid before would ask for gates to run ahead of the thing
# that allows them to run at all.
#
# It is also the one step whose cost is a coin toss on a stamp: it
# re-runs when the last pass is over an hour old, so it read six minutes
# on this run and nothing on the one before. Verified to still exist in
# ship.sh with the others below.
PERMISSION = {
    "smoke gate stale or missing — running smoke first": "it is the permission to "
    "publish; every gate after it runs because it passed",
}

# Steps that consume something built or booted. PRODUCES is about the
# other direction — a step that makes what a later one reads — and this is
# its mirror: `clippy` shares target/ with the build before it, the v10
# gates drive a release binary against a running emulator. Their position
# is settled by that dependency, not chosen.
#
# The measured cost is the same coin toss PRODUCES describes, and it came
# up the other way once: on one ship clippy read 4m27s and the device
# gates were slower still, so none of them tripped this check. Every cache
# warm, they read 1s, 2s and 5s — the same judgements, now reported as
# cheap ones sitting behind minutes of work. A gate whose verdict flips
# with cache temperature is not measuring what it names.
#
# Derived from ship.sh rather than listed: a step is dependent when the
# commands under its `log` line touch a build product or a device.
DEPENDENT = re.compile(
    r"\bcargo\b|\./gradlew|xcrun simctl|\badb\b|SMIX_BIN|target/release"
    r"|xcodebuild|swift test|--device\b|--serial\b|_DEVICE\b|_SERIAL\b|_SIM\b"
)

# How many of ship.sh's steps must come out dependent for the parse to be
# believable. Far below what it finds today, and far above zero: a regex
# that stopped matching would put every device gate back into the budget
# and read as a stricter check rather than a broken one.
MIN_DEPENDENT = 8


def dependent_steps(ship_src):
    """Step names whose commands touch a build product or a device."""
    out, cur, name = set(), [], None
    for ln in ship_src.splitlines():
        m = re.match(r'^\s*log "(.+?)"', ln)
        if m:
            if name is not None and DEPENDENT.search("\n".join(cur)):
                out.add(name)
            name, cur = m.group(1), []
        elif name is not None:
            cur.append(ln)
    if name is not None and DEPENDENT.search("\n".join(cur)):
        out.add(name)
    return out


OPENER = re.compile(r"^(if|case|while|for|until)\b")
CLOSER = re.compile(r"^(fi|esac|done)\b")
FUNC_DEF = re.compile(r"^(\s*)([A-Za-z_][A-Za-z0-9_]*)\(\)\s*\{\s*$")
LOG_LINE = re.compile(r'^\s*log "(.+?)"')


def always_logged(ship_src):
    """The steps ship.sh logs on every run, up to this gate.

    A fixed floor on the profile's length ("at least twenty gates") is a
    number copied from one version of the ship; when the ship stopped
    re-running what CI had already judged, the floor outlived what it
    measured. So the floor is read from the ship: a `log` line that is
    not inside an if / case / loop runs every time, and so does one in a
    function the ship calls at the top level — the device chains run as
    such functions, side by side. Each of those names must be in the
    profile, which is a stronger check than a count: it notices the one
    step whose line was never written.
    """
    lines = ship_src.splitlines()
    stop = next(
        (i for i, ln in enumerate(lines) if 'log "the ordering gate can still go red"' in ln),
        len(lines),
    )
    funcs, top = {}, []
    i = 0
    while i < stop:
        m = FUNC_DEF.match(lines[i])
        if m and m.group(1) == "":
            name, body = m.group(2), []
            i += 1
            while i < len(lines) and not re.match(r"^\}\s*$", lines[i]):
                body.append(lines[i])
                i += 1
            funcs[name] = body
        else:
            top.append(lines[i])
        i += 1

    def unconditional(block):
        """(logged names, called words) at depth 0 of a block."""
        depth, names, words, skip_indent = 0, [], [], None
        for ln in block:
            if skip_indent is not None:
                if re.match(rf"^{skip_indent}\}}\s*$", ln):
                    skip_indent = None
                continue
            m = FUNC_DEF.match(ln)
            if m:
                skip_indent = m.group(1)
                continue
            t = ln.strip()
            if not t or t.startswith("#"):
                continue
            if CLOSER.match(t):
                depth = max(0, depth - 1)
                continue
            if OPENER.match(t):
                if not re.search(r"\b(fi|done|esac)\s*;?\s*$", t):
                    depth += 1
                continue
            if depth == 0:
                lm = LOG_LINE.match(ln)
                if lm:
                    names.append(lm.group(1))
                w = re.match(r"^(?:[A-Z_]+=\S*\s+)*([A-Za-z_][A-Za-z0-9_]*)\b", t)
                if w:
                    words.append(w.group(1))
        return names, words

    names, words = unconditional(top)
    for w in dict.fromkeys(words):
        if w in funcs:
            names += unconditional(funcs[w])[0]
    return list(dict.fromkeys(names))


def step_pattern(name):
    """A logged name as the profile will hold it: `$VAR` is whatever it held."""
    parts = re.split(r"\$\{?[A-Za-z_][A-Za-z0-9_]*\}?", name)
    return re.compile("^" + ".+".join(re.escape(p) for p in parts) + "$")


# Steps that can only run after the release has gone out.
#
# Publishing itself is no longer here: those lines are logged with `note`
# now, exactly as the comment beside the loop in ship.sh always said they
# should be, so they never reach the profile. An exemption for them would
# excuse the empty set — which reads identically to one that looked.
#
# What remains is `verify what the registries took`: seconds long, and
# last by necessity. Its position is settled by the publish before it, the
# same way PRODUCES and DEPENDENT are settled by a build or a device.
#
# Found from the first real `cargo publish` in ship.sh rather than by
# section name: there is a `# --- publish dag ---` gate four hundred lines
# earlier that is a judgement and must keep facing the budget.
FIRST_PUBLISH = re.compile(r'^\s*\(\s*cd "\$ROOT" && cargo publish -p')


def after_publish_steps(ship_src):
    """Step names that come after the release starts going out."""
    lines = ship_src.splitlines()
    at = next((i for i, ln in enumerate(lines) if FIRST_PUBLISH.match(ln)), None)
    if at is None:
        return None
    out = set()
    for ln in lines[at:]:
        m = re.match(r'^\s*log "(.+?)"', ln)
        if m:
            out.add(m.group(1))
    return out
