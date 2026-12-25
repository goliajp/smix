package dev.smix.runner

import org.junit.Assert.assertEquals
import org.junit.Test

class OcrPickTest {
    @Test
    fun anExactLineWinsOverOneThatContainsIt() {
        assertEquals(listOf(1), OcrPick.matches("Allow", listOf("Don't Allow", "allow ", "Allow once")))
    }

    @Test
    fun theSameWordsTwiceAreInTwoPlaces() {
        assertEquals(listOf(0, 2), OcrPick.matches("smix fixture", listOf("smix fixture", "Press", "Smix Fixture")))
    }

    @Test
    fun everyContainingLineIsGivenWhenNoneIsExact() {
        assertEquals(listOf(0, 2), OcrPick.matches("Save", listOf("Save Draft", "Cancel", "Save As")))
    }

    @Test
    fun aTextThatIsNotThereOrIsEmptyIsNowhere() {
        assertEquals(emptyList<Int>(), OcrPick.matches("Save", listOf("Cancel")))
        assertEquals(emptyList<Int>(), OcrPick.matches(" ", listOf("Cancel")))
    }
}
