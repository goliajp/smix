package dev.smix.probe

import android.view.View

/**
 * Where a window's root View is drawn on the screen, and where the window
 * itself is.
 *
 * The two differ while the window is panned. With `adjustPan` and the
 * keyboard up, the system moves a window's content up by `mCurScrollY`
 * rather than resizing it, and the window stays where it was.
 * `getLocationOnScreen` and `getLocationInWindow` both subtract that pan, so
 * a View's location on the screen is where it is drawn. `getGlobalVisibleRect`
 * does not: the root of the hierarchy answers in the unpanned canvas and
 * clips to the window's size there. So a View's location minus its location
 * in the window is only the window's origin, and moving the visible rectangle
 * by that puts it lower than the View by the pan. The probe did that, and
 * every View lost the pan from its visible height; one shorter than the pan
 * was reported as showing nowhere (measured: a pan of 81, a field of 118
 * reported as 37, a label of 51 as 0).
 *
 * The visible rectangle is moved by where the root is drawn instead, and
 * then cut by the window, because what the pan pushed above the window is
 * not on the screen. Without a pan the two moves are the same.
 */
data class WindowPlace(
    /** Where the root View's top left corner is drawn on the screen. */
    val rootLeft: Int,
    val rootTop: Int,
    /** The window on the screen. */
    val window: Bounds,
)

/**
 * The place of a window whose root View is drawn at [rootOnScreenX],
 * [rootOnScreenY] and lies at [rootInWindowX], [rootInWindowY] in its window,
 * which is [width] by [height].
 */
fun windowPlace(
    rootOnScreenX: Int,
    rootOnScreenY: Int,
    rootInWindowX: Int,
    rootInWindowY: Int,
    width: Int,
    height: Int,
): WindowPlace {
    val left = rootOnScreenX - rootInWindowX
    val top = rootOnScreenY - rootInWindowY
    return WindowPlace(rootOnScreenX, rootOnScreenY, Bounds(left, top, left + width, top + height))
}

/**
 * Where the root View is drawn on the screen, at its full size: the
 * window's frame in the same pan as the locations of the Views and Compose
 * nodes in it, so a node measured from it keeps its place in the window
 * whether the window is panned or not. Without a pan it is [WindowPlace.window].
 */
fun WindowPlace.drawnFrame(): Bounds = Bounds(
    rootLeft,
    rootTop,
    rootLeft + (window.right - window.left),
    rootTop + (window.bottom - window.top),
)

/**
 * What a window's root paints on the screen: the root where it is drawn,
 * less what a pan has pushed out of the window.
 */
fun WindowPlace.rootFace(): Bounds = intersect(drawnFrame(), window)

/** The place of the window [v] is in; two location reads, once per walk. */
internal fun windowPlaceOf(v: View): WindowPlace {
    val root = v.rootView
    val onScreen = IntArray(2)
    root.getLocationOnScreen(onScreen)
    val inWindow = IntArray(2)
    root.getLocationInWindow(inWindow)
    return windowPlace(onScreen[0], onScreen[1], inWindow[0], inWindow[1], root.width, root.height)
}

/**
 * Each root with the place of its window, read once per window however many
 * roots it holds: every row of a list can be a Compose root of one window.
 */
internal fun <W, R> placedOncePerWindow(roots: List<Pair<W, R>>, placeOf: (W) -> WindowPlace): List<Triple<W, WindowPlace, R>> {
    val read = HashMap<W, WindowPlace>()
    return roots.map { (w, r) -> Triple(w, read.getOrPut(w) { placeOf(w) }, r) }
}
