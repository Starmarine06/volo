package io.github.starmarine06.volo;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import java.util.HashMap;
import java.util.Map;
import org.junit.Test;

public class ThemeTest {

    @Test
    public void defaultsAreCobaltWithSunAndStripesOn() {
        Theme t = Theme.defaults();
        assertEquals("cobalt", t.presetId);
        assertEquals(0xffd23f, t.accent);
        assertEquals(0x5ce1ff, t.secondary);
        assertTrue(t.sunOn);
        assertTrue(t.stripesOn);
        assertTrue(t.isShown(Layout.Widget.SEARCH));
    }

    @Test
    public void choosingAPresetResetsSunAndStripesFromThatPreset() {
        Theme t = Theme.defaults().withPreset(Palette.NEON);
        assertEquals("neon", t.presetId);
        assertEquals(0xff3ea5, t.accent);
        assertFalse(t.sunOn);
        assertFalse(t.stripesOn);
    }

    @Test
    public void roundTripKeepsEveryChoice() {
        Theme t = Theme.defaults()
                .withAccent(0x7c5cff)
                .withMode(Theme.MODE_LIGHT)
                .withPanelAlpha(70)
                .withSun(false)
                .withRadius(12)
                .withShown(Layout.Widget.BOOKMARKS, false);
        Theme back = Theme.decode(t.encode());
        assertEquals(0x7c5cff, back.accent);
        assertEquals(Theme.MODE_LIGHT, back.mode);
        assertEquals(70, back.panelAlpha);
        assertFalse(back.sunOn);
        assertEquals(12, back.radius);
        assertFalse(back.isShown(Layout.Widget.BOOKMARKS));
    }

    @Test
    public void invalidStoredValuesFallBack() {
        Map<String, String> in = new HashMap<>();
        in.put("theme.preset", "no-such-preset");
        in.put("theme.mode", "purple");
        in.put("theme.accent", "gold");
        in.put("theme.panelAlpha", "3");
        in.put("theme.radius", "99");
        Theme t = Theme.decode(in);
        assertEquals("cobalt", t.presetId);
        assertEquals(Theme.MODE_DARK, t.mode);
        assertEquals(0xffd23f, t.accent);
        assertEquals(50, t.panelAlpha);
        assertEquals(16, t.radius);
    }

    @Test
    public void hexTextIsSixDigits() {
        assertEquals("#ffd23f", Theme.hexText(0xffd23f));
        assertEquals("#00000a", Theme.hexText(0x0a));
    }
}
