package dev.smix.runner

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PollTest {
    /** A clock that only moves when a look or a pause says so. */
    private class Clock(var now: Long = 0) {
        fun advance(ms: Long) { now += ms }
    }

    @Test
    fun aSlowLookBegunInsideTheBudgetIsNotTheLastWord() {
        // The first look begins at 0, takes 2100 ms and sees the old
        // state. Giving up there is the /back defect in general form.
        val clock = Clock()
        var looks = 0
        val seen = Poll.until(
            budgetMs = 2000,
            pauseMs = 50,
            look = {
                looks += 1
                if (looks == 1) { clock.advance(2100); "old" } else "new"
            },
            done = { it == "new" },
            nowMs = { clock.now },
            pause = { clock.advance(it) },
        )
        assertEquals("new", seen)
        assertEquals(2, looks)
    }

    @Test
    fun aLookBegunAfterTheBudgetThatStillSaysNoEndsTheWait() {
        val clock = Clock()
        var looks = 0
        val seen = Poll.until(
            budgetMs = 200,
            pauseMs = 50,
            look = { looks += 1; clock.advance(10); "old" },
            done = { it == "new" },
            nowMs = { clock.now },
            pause = { clock.advance(it) },
        )
        assertEquals("old", seen)
        // Looks begin at 0, 60, 120, 180 and 240; the one at 240 is the
        // first begun past 200, and it ends the wait.
        assertEquals(5, looks)
    }

    @Test
    fun theTimeLeftIsWhatRemainedWhenTheLookBegan() {
        val clock = Clock()
        val lefts = mutableListOf<Long>()
        Poll.until(
            budgetMs = 100,
            pauseMs = 60,
            look = { left -> lefts += left; clock.advance(10); false },
            done = { it },
            nowMs = { clock.now },
            pause = { clock.advance(it) },
        )
        assertEquals(listOf(100L, 30L, 0L), lefts)
    }

    /** A display whose rotation is the entry for the look's number, the last one from then on. */
    private fun turned(clock: Clock, vararg rotations: Int): Pair<() -> Int, (Long) -> Int> {
        var looks = 0
        return Pair({ looks }, { _ -> looks += 1; clock.advance(5); rotations[minOf(looks, rotations.size) - 1] })
    }

    @Test
    fun aRotationReadOnceAndGoneAgainIsNotOneThatStayed() {
        // the defect: the display read landscape (1) at one look and was
        // portrait (0) from the next on; the first look had been the answer
        val clock = Clock()
        val (looks, display) = turned(clock, 0, 0, 1, 0)
        val held = Poll.untilItStays(3000, 50, 500, display, { it == 1 }, { clock.now }, { clock.advance(it) })
        assertEquals(Poll.Held(0, stayed = false, left = 1, before = 0), held)
        // looks begin every 55 ms; the first begun at or past 3000 ends it
        assertEquals(56, looks())
    }

    @Test
    fun aRotationThatStaysIsAnsweredOnceItHasBeenReadForTheWholeSpan() {
        val clock = Clock()
        val (looks, display) = turned(clock, 0, 0, 1)
        val held = Poll.untilItStays(3000, 50, 500, display, { it == 1 }, { clock.now }, { clock.advance(it) })
        assertEquals(Poll.Held(1, stayed = true, left = 0, before = 1), held)
        // first read as asked by the look begun at 110; the look begun at
        // 660 is the first one 500 ms after it
        assertEquals(13, looks())
        assertEquals(665L, clock.now)
    }

    @Test
    fun aRotationLostOnceAndThenKeptCountsItsSpanFromTheSecondArrival() {
        val clock = Clock()
        val (looks, display) = turned(clock, 1, 1, 0, 1)
        val held = Poll.untilItStays(3000, 50, 500, display, { it == 1 }, { clock.now }, { clock.advance(it) })
        assertEquals(Poll.Held(1, stayed = true, left = 1, before = 1), held)
        // the second arrival is the look begun at 165; 500 ms on is 715
        assertEquals(14, looks())
    }

    @Test
    fun aRotationThatArrivesAsTheBudgetEndsIsFollowedForItsSpan() {
        val clock = Clock()
        var looks = 0
        val display: (Long) -> Int = { _ -> looks += 1; clock.advance(5); if (clock.now > 2990) 1 else 0 }
        val held = Poll.untilItStays(3000, 50, 500, display, { it == 1 }, { clock.now }, { clock.advance(it) })
        assertEquals(Poll.Held(1, stayed = true, left = 0, before = 1), held)
        assertTrue("ended at ${clock.now}", clock.now in 3500L..3600L)
    }

    @Test
    fun aRotationThatNeverArrivesEndsOnTheFirstLookPastTheBudget() {
        val clock = Clock()
        val (looks, display) = turned(clock, 0)
        val held = Poll.untilItStays(200, 50, 500, display, { it == 1 }, { clock.now }, { clock.advance(it) })
        assertEquals(Poll.Held(0, stayed = false, left = 0, before = 0), held)
        assertEquals(5, looks())
    }
}
