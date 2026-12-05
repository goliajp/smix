
problems = []

def a11y_tags(tree):
    """Every resource id the accessibility side carries, with its node."""
    found = {}

    def walk(n):
        i = n.get("identifier")
        if i:
            found[str(i)] = n
        for c in n.get("children") or []:
            walk(c)

    walk(tree)
    return found


def a11y_windows(tree):
    """Which top-level window each accessibility id sits in.

    The accessibility tree's root is the device; its children are the
    windows on it — the app's, the status bar's, the navigation bar's, the
    keyboard's. The window is what says whose a node is.
    """
    where = {}

    def walk(n, window):
        i = n.get("identifier")
        if i:
            where[str(i)] = window
        for c in n.get("children") or []:
            walk(c, window)

    for index, window in enumerate(tree.get("children") or []):
        walk(window, index)
    return where


def compose_area(sem_roots):
    """The rectangles the app's Compose roots occupy.

    The accessibility tree is device-wide: the status bar, the navigation
    bar and every other app's window are in it, and the probe will never
    see any of them because it only knows this app's Compose. Comparing
    the two sets whole reports fifty system ids as missing from the probe,
    which is true and useless.

    So the subject is scoped by window first (see `a11y_windows`) and by
    geometry inside it: what lies inside a Compose root of the app's own
    window is what both sides are supposed to be describing. Geometry
    alone was enough until API 36 drew apps edge to edge: the app's root
    then covers the status bar, and `status_bar` sat inside it while
    belonging to another window.
    """
    return [tuple(r["bounds"]) for r in sem_roots if "bounds" in r]


def contains_any(node, rects):
    """The node wraps a whole Compose root — it is a host, not a peer.

    A Compose root hangs inside real Views: the decor view, the activity's
    content frame. Those carry ids, are in the accessibility tree, and are
    not semantics nodes because they are not Compose. Told apart from a
    genuine disagreement by which way the containment runs: an ancestor
    holds the root, a missing sibling sits in it.
    """
    b = node.get("bounds") or {}
    try:
        x, y = float(b["x"]), float(b["y"])
        w, h = float(b["w"]), float(b["h"])
    except (KeyError, TypeError, ValueError):
        return False
    return any(x <= l and y <= t and x + w >= r and y + h >= bo
               for (l, t, r, bo) in rects)


def inside_any(node, rects):
    b = node.get("bounds") or {}
    try:
        x, y = float(b["x"]), float(b["y"])
        w, h = float(b["w"]), float(b["h"])
    except (KeyError, TypeError, ValueError):
        return False
    cx, cy = x + w / 2, y + h / 2
    return any(l <= cx <= r and t <= cy <= bo for (l, t, r, bo) in rects)


def semantics_tags(roots):
    """Every name the semantics side carries, with its node and root index.

    Two kinds of name, and a flow cannot tell them apart: a Compose node
    has a `testTag`, and a View that Compose hosts inside an `AndroidView`
    has its own resource id. The second kind arrived in v10.2 — before it
    the probe could not see hosted Views at all, which is the defect this
    reader's own assertion was supposed to catch and could not, having
    never been shown a screen with one on it.
    """
    found = {}

    def walk(n, root_index):
        t = n.get("testTag") or n.get("resourceId")
        if t:
            found[t] = (n, root_index)
        for c in n.get("children") or []:
            walk(c, root_index)

    for i, root in enumerate(roots):
        walk(root, i)
    return found


# ---------------------------------------------------------------------------
# The named differences. Each one says what it is about, and how to tell.
#
# `applies` decides from the DATA, not from a name — a rule that recognises
# the fixture is a rule that only holds here.
# ---------------------------------------------------------------------------

def in_secondary_root(tag, sem, a11y):
    """A Compose root other than the one the opt-in was set on.

    `Modifier.semantics { testTagsAsResourceId = true }` is a property of the
    subtree it is written on. A dialog, bottom sheet or popup composes into
    its OWN root, which that subtree does not reach — so its tags arrive on
    the semantics side and nowhere on the accessibility side. Measured:
    with the fixture's dialog open the probe reports two roots, and the
    button in root 0 is absent from the accessibility tree entirely.
    """
    node_root = sem.get(tag)
    return node_root is not None and len(set(i for _, i in sem.values())) > 1 \
        and node_root[1] != _primary_root(sem)


def _primary_root(sem):
    """The root holding the most tags — the screen, as opposed to a popup."""
    counts = {}
    for _, i in sem.values():
        counts[i] = counts.get(i, 0) + 1
    return max(counts, key=counts.get) if counts else 0


def clipped_away(tag, sem, a11y):
    """The probe can see a node that is placed and entirely clipped.

    A row scrolled past the end of its viewport is still composed and
    still has a position; the accessibility path drops it, and the probe
    reports it with an empty rectangle and `visible: false`. Both are
    right, and the difference is one the probe is ALLOWED to have —
    unlike the reverse, which is the defect this gate exists for.

    Told from the data: the semantics side says nothing of it shows.
    Exhibited by `.InteropActivity`, whose scrolling column has five rows
    below its viewport.
    """
    node = sem.get(tag)
    if node is None:
        return False
    n = node[0]
    if n.get("visible") is False:
        return True
    b = n.get("bounds")
    return isinstance(b, list) and len(b) == 4 and (b[2] <= b[0] or b[3] <= b[1])


def hosts_a_view(tag, sem, a11y):
    """A Compose node whose content is a View Compose hosts.

    `AndroidView` does not project its own semantics node to
    accessibility — the hosted View's nodes are projected in its place.
    So the wrapper's testTag is on the semantics side and nowhere on the
    other, while everything inside it is on both.

    Told by geometry rather than by name: some hosted View node (one
    carrying a `resourceId`, which only a View has) lies inside this
    node's rectangle. Exhibited by `.InteropActivity`.
    """
    node = sem.get(tag)
    if node is None:
        return False
    outer = probe_rect(node[0])
    if outer is None:
        return False
    for other, (n, _) in sem.items():
        if other == tag or not n.get("resourceId"):
            continue
        inner = probe_rect(n)
        if inner is None:
            continue
        if (outer[0] <= inner[0] and outer[1] <= inner[1]
                and outer[2] >= inner[2] and outer[3] >= inner[3]):
            return True
    return False


# The named differences, each with a screen that produces it.
#
# The first draft of this list carried a `secondary-compose-root` rule for
# dialogs. Driving it showed the rule could not be exhibited without also
# destroying what it was an exception TO: with a Compose dialog open, the
# accessibility path does not lose the dialog, it loses THE WHOLE APP — 16
# compose ids one second, zero the next, while the probe still reported 17.
# That was not a difference to be excused; it was the defect v10 existed to
# close, so the rule went rather than being kept as an exemption that
# excludes the empty set while printing that it considered something.
#
# The two below are different: each is a case where the probe legitimately
# sees MORE than the accessibility path, which is the direction this gate
# allows, and `--prove-differences-exhibited` requires each to match on the
# screen it names.
RULES = [
    ("clipped-away", "a placed node with nothing of it showing", clipped_away),
    ("hosts-a-view", "an AndroidView wrapper, whose hosted View is projected instead",
     hosts_a_view),
]


def reconcile(a11y_tree, sem_roots, prove):
    if not isinstance(a11y_tree, dict) or "children" not in a11y_tree:
        problems.append(
            "the accessibility payload is not a tree — it has no `children`. "
            "If the wire grew an envelope again, `unwrap` is where that is "
            "known, and the recorded fixtures need re-recording with it"
        )
        return 0, {}
    a11y = a11y_tags(a11y_tree)
    sem = semantics_tags(sem_roots)

    both = set(a11y) & set(sem)
    only_sem = set(sem) - set(a11y)
    only_a11y = set(a11y) - set(sem)

    matched = {name: 0 for name, _, _ in RULES}
    for tag in sorted(only_sem):
        why = next((n for n, _, f in RULES if f(tag, sem, a11y)), None)
        if why is None:
            problems.append(
                f"`{tag}` is on the semantics side and not the accessibility "
                f"side, and no rule says why"
            )
        else:
            matched[why] += 1

    area = compose_area(sem_roots)
    window_of = a11y_windows(a11y_tree)
    # The app's windows: the ones holding an id both sides see.
    app_windows = {window_of[t] for t in both if t in window_of}
    outside = 0
    in_app = 0
    for tag in sorted(only_a11y):
        if window_of.get(tag) not in app_windows:
            continue
        in_app += 1
        if not inside_any(a11y[tag], area) or contains_any(a11y[tag], area):
            outside += 1
            continue
        problems.append(
            f"`{tag}` is on the accessibility side, sits inside a Compose "
            f"root, and is not on the semantics side — the probe is the one "
            f"that should see more, not less"
        )
    # The presence half of the geometric scoping, inside the app's own
    # windows: the views that host a Compose root (the decor, the content
    # frame) wrap it and are excused by shape. If none was, the rectangles
    # are wrong and the scoping is excusing by accident rather than by shape.
    if in_app and outside == 0:
        problems.append(
            "every accessibility id fell inside a Compose root — the system "
            "bars did too, so the root rectangles are not what they claim"
        )

    if prove:
        for name, why, _ in RULES:
            if matched[name] == 0:
                problems.append(
                    f"the rule `{name}` matched nothing on this screen — it "
                    f"excuses the empty set while printing that it considered "
                    f"something. Drive a screen that exhibits it, or drop the "
                    f"rule ({why})"
                )

    return len(both), matched


def superset(a11y_tree, sem_roots):
    """Whatever the accessibility path can see, the probe can see too.

    Holds on every screen state, which is what makes it worth asserting:
    with a Compose dialog open the accessibility path sees nothing of the
    app and this is trivially true; once that is fixed it is still true;
    and it goes red the day the probe starts missing something, which is
    the failure nobody would otherwise notice.
    """
    a11y = a11y_tags(a11y_tree)
    sem = set(semantics_tags(sem_roots))
    area = compose_area(sem_roots)
    # Scoped the same way as the reconciliation: system bars are not the
    # probe's to see.
    theirs = {
        t for t, n in a11y.items()
        if inside_any(n, area) and not contains_any(n, area)
    }
    missing = sorted(theirs - sem)
    for t in missing:
        problems.append(
            f"the accessibility path sees `{t}` inside a Compose root and the "
            f"probe does not — the probe reads the tree the other one is "
            f"projected FROM, so this is the probe being wrong"
        )
    if problems:
        report()
        return 1
    print(
        f"two-paths-agree: the probe sees all {len(theirs)} of the "
        f"accessibility path's in-root tags, and {len(sem) - len(theirs)} more"
    )
    return 0


def rect_of(node):
    """A node's rectangle as (left, top, right, bottom), or None."""
    b = node.get("bounds") or {}
    try:
        x, y = float(b["x"]), float(b["y"])
        w, h = float(b["w"]), float(b["h"])
    except (KeyError, TypeError, ValueError):
        return None
    return (x, y, x + w, y + h)


def probe_rect(node):
    """What the accessibility reader is answering about: the part that shows.

    The probe reports two rectangles — the node's own, and the part of it
    inside its scroll container and the screen. The accessibility path
    reports the second kind, so comparing it against the first would call
    the two readers wrong about every clipped row while they agree
    perfectly. `visibleBounds` when it is there; a probe too old to send
    it only ever had the one rectangle.
    """
    b = node.get("visibleBounds")
    if not isinstance(b, list) or len(b) != 4:
        b = node.get("bounds")
    if not isinstance(b, list) or len(b) != 4:
        return None
    try:
        return tuple(float(v) for v in b)
    except (TypeError, ValueError):
        return None


def centre(r):
    return ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)


def holds(r, point):
    return r[0] <= point[0] <= r[2] and r[1] <= point[1] <= r[3]


def bounds_agree(a11y_tree, sem_roots, min_compared):
    """The two readers put the same element in the same place.

    Presence was the only thing compared here, and the second half of what
    a consumer reported was entirely about position: a row reported at
    [0,533,1080,743] while the screen showed it nowhere. Both readers
    naming a thing and disagreeing about where it is, is the same class of
    fault as one of them not naming it at all — and it is the half that
    decides where a tap lands.

    Not compared edge by edge, and not with a tolerance. The two readers
    report different rectangles for a good reason: the accessibility side
    of Compose reports a node's TOUCH TARGET, padded out to the minimum
    48dp, while semantics reports the visual box. Measured on the recorded
    fixture payloads, `compose_open_dialog` is 132px tall to one reader and
    110px to the other — a real 11px disagreement that means nothing, and
    a threshold loose enough to forgive it would forgive a row-height
    error too.

    So the question asked is the one that has consequences: does each
    reader's centre — where a tap is aimed — fall inside the other's
    rectangle. Padding cannot break that, and being in the wrong place
    cannot satisfy it.
    """
    a11y = a11y_tags(a11y_tree)
    sem = semantics_tags(sem_roots)
    compared = 0
    for tag in sorted(set(a11y) & set(sem)):
        theirs = rect_of(a11y[tag])
        ours = probe_rect(sem[tag][0])
        if theirs is None or ours is None:
            continue
        compared += 1
        if not (holds(theirs, centre(ours)) and holds(ours, centre(theirs))):
            problems.append(
                f"`{tag}` is in two places: the accessibility path says "
                f"{tuple(int(v) for v in theirs)} and the probe says "
                f"{tuple(int(v) for v in ours)}, and neither contains the "
                f"other's centre. A tap goes where the probe says."
            )
    # Non-empty: a comparison over nothing agrees with everything, and the
    # two readers naming disjoint sets of things is itself the finding.
    if compared < min_compared:
        problems.append(
            f"only {compared} element(s) had a rectangle on both sides, "
            f"expected at least {min_compared} — either the screen is not "
            f"the one this was pointed at, or the two readers are naming "
            f"different things"
        )
    return compared


# What each reader says about a node's state, keyed the way each spells it.
# Two constants in the probe's View walk (`focused = false`, `enabled =
# true`) passed this gate for as long as it compared only presence and
# place — while `inputText` after `tapOn` on a View field found no focused
# field on every run, because the flow read the probe's constant.
STATE_KEYS = (("hasFocus", "focused", "focus"), ("enabled", "enabled", "enablement"))


def state_agrees(a11y_tree, sem_roots, focus_tag):
    """Both readers say the same about focus and enablement.

    Compared over every name the two share. A key missing on one side is
    reported rather than skipped: that is a wire that changed, and a
    comparison that quietly stops comparing reads exactly like agreement.

    `focus_tag` is the presence half. On a screen where nothing holds
    focus, "both say false" agrees with a reader that cannot say true, so
    when a field has been focused on purpose, both must say so about it.
    """
    a11y = a11y_tags(a11y_tree)
    sem = semantics_tags(sem_roots)
    compared = 0
    for tag in sorted(set(a11y) & set(sem)):
        theirs, ours = a11y[tag], sem[tag][0]
        for their_key, our_key, what in STATE_KEYS:
            if their_key not in theirs or our_key not in ours:
                problems.append(
                    f"`{tag}`: no `{their_key}` from the accessibility path or "
                    f"no `{our_key}` from the probe, so its {what} was not "
                    f"compared"
                )
                continue
            compared += 1
            if bool(theirs[their_key]) != bool(ours[our_key]):
                problems.append(
                    f"`{tag}`: the accessibility path says {what} is "
                    f"{bool(theirs[their_key])} and the probe says "
                    f"{bool(ours[our_key])}. A flow reads the probe."
                )
    if focus_tag is not None:
        a = a11y.get(focus_tag)
        m = sem.get(focus_tag)
        if not (a and a.get("hasFocus")) or not (m and m[0].get("focused")):
            problems.append(
                f"`{focus_tag}` was tapped to take focus, and the accessibility "
                f"path says {bool(a and a.get('hasFocus'))} while the probe says "
                f"{bool(m and m[0].get('focused'))} — both must say it holds "
                f"focus, or \"they agree\" is only agreement that nothing does"
            )
    return compared


def report():
    print("two-paths-agree: FAIL")
    for p in problems:
        print(f"  - {p}")
