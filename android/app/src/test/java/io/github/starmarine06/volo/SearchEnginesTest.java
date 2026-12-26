package io.github.starmarine06.volo;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.util.HashSet;
import java.util.Set;
import org.junit.Test;

public class SearchEnginesTest {

    @Test
    public void everyEngineHasAPlaceForTheQuery() {
        for (SearchEngines.Engine e : SearchEngines.ALL) {
            assertTrue(e.id, e.template.contains("%s"));
            assertTrue(e.id, e.template.startsWith("https://"));
        }
    }

    @Test
    public void idsAreUnique() {
        Set<String> ids = new HashSet<>();
        for (SearchEngines.Engine e : SearchEngines.ALL) {
            assertTrue(e.id, ids.add(e.id));
        }
    }

    @Test
    public void unknownIdFallsBackToDuckDuckGo() {
        assertEquals(SearchEngines.DUCKDUCKGO, SearchEngines.byId("altavista"));
        assertEquals(SearchEngines.DUCKDUCKGO, SearchEngines.byId(null));
    }

    @Test
    public void knownIdGivesThatEngine() {
        assertEquals("Google", SearchEngines.byId("google").name);
    }

    @Test
    public void queryGoesIntoTheChosenEngine() {
        String url = Destinations.resolve("rust lang", SearchEngines.byId("google").template);
        assertEquals("https://www.google.com/search?q=rust%20lang", url);
    }
}
