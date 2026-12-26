package io.github.starmarine06.volo;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

public class DestinationsTest {

    @Test
    public void blankTextGivesNothing() {
        assertNull(Destinations.resolve(null));
        assertNull(Destinations.resolve(""));
        assertNull(Destinations.resolve("   "));
    }

    @Test
    public void fullAddressIsKeptAsTyped() {
        assertEquals("https://example.com/a?b=1", Destinations.resolve("https://example.com/a?b=1"));
        assertEquals("http://example.com", Destinations.resolve("  http://example.com  "));
    }

    @Test
    public void bareHostGetsHttps() {
        assertEquals("https://example.com", Destinations.resolve("example.com"));
        assertEquals("https://docs.example.co.uk/x", Destinations.resolve("docs.example.co.uk/x"));
    }

    @Test
    public void localhostWithPortIsAnAddress() {
        assertEquals("https://localhost:8080/x", Destinations.resolve("localhost:8080/x"));
    }

    @Test
    public void anythingElseIsASearchWithPercentEncodedSpaces() {
        assertEquals("https://duckduckgo.com/?q=hello%20world", Destinations.resolve("hello world"));
        assertEquals("https://duckduckgo.com/?q=a%20b.com", Destinations.resolve("a b.com"));
        assertEquals("https://duckduckgo.com/?q=cats", Destinations.resolve("cats"));
    }

    @Test
    public void searchTemplateCanBeChanged() {
        assertEquals("https://example.org/find?term=rust%20lang",
                Destinations.resolve("rust lang", "https://example.org/find?term=%s"));
    }
}
