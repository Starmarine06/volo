package io.github.starmarine06.volo;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class PaletteTest {

    @Test
    public void cobaltDarkUsesDesignBaseAndAccent() {
        Palette.Colors c = Palette.derive(Palette.COBALT, true, Palette.COBALT.accent, Palette.COBALT.secondary);
        // The design's gold accent and cyan secondary, and light text on the dark card.
        assertEquals(0xffd23f, c.accent);
        assertEquals(0x061030, c.skyTop);
        assertEquals(0xffffff, c.text);
        // The darkened bottom uses the preset horizon and ground, not derived colours.
        assertEquals(0x0b1e62, c.horizon);
        assertEquals(0x1b3f8f, c.ground);
        assertEquals(0xfffbd6, c.sun);
    }

    @Test
    public void textAndDimTextMeetContrastOnTheCard() {
        for (Palette.Preset p : Palette.PRESETS) {
            for (boolean dark : new boolean[] {true, false}) {
                Palette.Colors c = Palette.derive(p, dark, p.accent, p.secondary);
                assertTrue(p.id + " text", Palette.contrast(c.text, c.card) >= 4.5);
                assertTrue(p.id + " dim", Palette.contrast(c.dim, c.card) >= 4.6);
                assertTrue(p.id + " accent text", Palette.contrast(c.accentText, c.card) >= 4.6);
                assertTrue(p.id + " sleep chip", Palette.contrast(c.sleep, c.card) >= 4.6);
            }
        }
    }

    @Test
    public void userAccentIsStillReadable() {
        // A dark blue accent on the dark card would be unreadable without the contrast push.
        Palette.Colors c = Palette.derive(Palette.COBALT, true, 0x1a2a6a, Palette.COBALT.secondary);
        assertTrue(Palette.contrast(c.accentText, c.card) >= 4.6);
        assertEquals(0x1a2a6a, c.accent);
    }

    @Test
    public void onColourPicksDarkTextOnGoldAndLightTextOnNavy() {
        assertEquals(0x0b0d10, Palette.onColor(0xffd23f));
        assertEquals(0xffffff, Palette.onColor(0x061030));
    }

    @Test
    public void ensureContrastReturnsColourThatMeetsTheMinimum() {
        int fixed = Palette.ensureContrast(0x333333, 0x000000, 4.5);
        assertTrue(Palette.contrast(fixed, 0x000000) >= 4.5);
        // A colour that already passes is returned unchanged.
        assertEquals(0xffffff, Palette.ensureContrast(0xffffff, 0x000000, 4.5));
    }

    @Test
    public void mixAtEndsGivesEndpoints() {
        assertEquals(0x102030, Palette.mix(0x102030, 0xffffff, 0));
        assertEquals(0xffffff, Palette.mix(0x102030, 0xffffff, 1));
    }
}
