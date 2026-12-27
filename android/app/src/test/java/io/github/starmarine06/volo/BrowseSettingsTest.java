package io.github.starmarine06.volo;

import org.junit.Test;

import java.util.HashMap;
import java.util.Map;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

public class BrowseSettingsTest {

    @Test
    public void defaultsAreTopBarAndStandardBlocking() {
        BrowseSettings d = BrowseSettings.defaults();
        assertFalse(d.barBottom);
        assertEquals(BrowseSettings.BlockLevel.STANDARD, d.blockLevel);
    }

    @Test
    public void trackingMasksMatchEngineValues() {
        assertEquals(0, BrowseSettings.BlockLevel.OFF.trackingMask);
        assertEquals(46, BrowseSettings.BlockLevel.STANDARD.trackingMask);
        assertEquals(766, BrowseSettings.BlockLevel.STRICT.trackingMask);
    }

    @Test
    public void roundTripKeepsEveryChoice() {
        BrowseSettings s = BrowseSettings.defaults()
                .withBarBottom(true)
                .withBlockLevel(BrowseSettings.BlockLevel.STRICT);
        BrowseSettings back = BrowseSettings.decode(s.encode());
        assertTrue(back.barBottom);
        assertEquals(BrowseSettings.BlockLevel.STRICT, back.blockLevel);
    }

    @Test
    public void barChoiceCanBeTurnedBackOff() {
        BrowseSettings s = BrowseSettings.defaults().withBarBottom(true).withBarBottom(false);
        assertFalse(BrowseSettings.decode(s.encode()).barBottom);
    }

    @Test
    public void emptyStoreGivesDefaults() {
        BrowseSettings s = BrowseSettings.decode(new HashMap<String, String>());
        assertFalse(s.barBottom);
        assertEquals(BrowseSettings.BlockLevel.STANDARD, s.blockLevel);
    }

    @Test
    public void unknownBlockLevelFallsBackToStandard() {
        Map<String, String> values = new HashMap<>();
        values.put("block.level", "maximum-please");
        assertEquals(BrowseSettings.BlockLevel.STANDARD, BrowseSettings.decode(values).blockLevel);
    }

    @Test
    public void offIsKeptAsOff() {
        Map<String, String> values = new HashMap<>();
        values.put("block.level", "off");
        assertEquals(BrowseSettings.BlockLevel.OFF, BrowseSettings.decode(values).blockLevel);
    }
}
