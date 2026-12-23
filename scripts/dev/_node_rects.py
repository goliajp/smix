"""Where each of the two readers puts a node, as (left, top, right, bottom)."""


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


def whole_off_screen(node, theirs, screen):
    """The probe's whole rectangle for a node both readers put off the screen.

    A virtual node (a chart's bar) scrolled past the screen's edge: its
    provider gives accessibility the whole rectangle, which nothing cuts,
    while the probe says where it is and that none of it shows. Told from
    the data: the probe says it does not show, and the accessibility
    rectangle meets no part of the screen. Where the two put it is still
    compared. Exhibited by `.VirtualActivity`.
    """
    b = node.get("bounds")
    if node.get("visible") is not False or screen is None or not isinstance(b, list):
        return None
    off = (theirs[2] <= screen[0] or theirs[0] >= screen[2]
           or theirs[3] <= screen[1] or theirs[1] >= screen[3])
    return tuple(float(v) for v in b) if off else None
