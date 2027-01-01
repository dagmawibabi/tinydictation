package app.tinydictation

import org.junit.Assert.assertEquals
import org.junit.Test

class ChangeTest {
    @Test
    fun correctsOnlyWhatChanged() {
        assertEquals(0 to " there", change("Hello", "Hello there", 0))
        assertEquals(1 to "e it.", change("I sea", "I see it.", 0))
        assertEquals(5 to "", change("Hello", "", 0))
        // the cursor moved after "Hello": nothing of it is erased, and the rest goes on
        assertEquals(0 to " there", change("Hello", "hello there", 5))
        assertEquals(0 to "", change("Hello", "", 5))
        assertEquals(0 to " ነው", change("ሰላም", "ሰላም ነው", 0))
        // halves of one character are not "the same"
        assertEquals(2 to "😁", change("😀", "😁", 0))
    }
}
