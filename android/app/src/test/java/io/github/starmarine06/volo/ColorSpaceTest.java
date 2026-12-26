package io.github.starmarine06.volo;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

public class ColorSpaceTest {

    @Test
    public void primariesConvertToHueZeroOneTwenty() {
        assertEquals(0f, ColorSpace.rgbToHsv(0xff0000)[0], 0.01f);
        assertEquals(120f, ColorSpace.rgbToHsv(0x00ff00)[0], 0.01f);
        assertEquals(240f, ColorSpace.rgbToHsv(0x0000ff)[0], 0.01f);
    }

    @Test
    public void hsvToRgbGivesBackPrimaries() {
        assertEquals(0xff0000, ColorSpace.hsvToRgb(0f, 1f, 1f));
        assertEquals(0x00ff00, ColorSpace.hsvToRgb(120f, 1f, 1f));
        assertEquals(0x0000ff, ColorSpace.hsvToRgb(240f, 1f, 1f));
        assertEquals(0xffffff, ColorSpace.hsvToRgb(0f, 0f, 1f));
        assertEquals(0x000000, ColorSpace.hsvToRgb(200f, 1f, 0f));
    }

    @Test
    public void roundTripKeepsTheColour() {
        int[] samples = {0xffd23f, 0x5ce1ff, 0x7c5cff, 0x123456, 0xfedcba, 0x808080};
        for (int rgb : samples) {
            float[] hsv = ColorSpace.rgbToHsv(rgb);
            int back = ColorSpace.hsvToRgb(hsv[0], hsv[1], hsv[2]);
            assertEquals(rgb, back);
        }
    }

    @Test
    public void hueWrapsAroundAndClampsOutOfRangeInput() {
        assertEquals(ColorSpace.hsvToRgb(30f, 1f, 1f), ColorSpace.hsvToRgb(390f, 1f, 1f));
        assertEquals(0xff0000, ColorSpace.hsvToRgb(0f, 5f, 3f));
    }

    @Test
    public void parseHexAcceptsSixAndThreeDigitForms() {
        assertEquals(0xffd23f, ColorSpace.parseHex("#ffd23f"));
        assertEquals(0xffd23f, ColorSpace.parseHex("FFD23F"));
        assertEquals(0xffcc33, ColorSpace.parseHex("#fc3"));
        assertEquals(0x0a0f2a, ColorSpace.parseHex("  #0a0f2a "));
    }

    @Test
    public void parseHexRejectsEverythingElse() {
        assertEquals(-1, ColorSpace.parseHex(null));
        assertEquals(-1, ColorSpace.parseHex(""));
        assertEquals(-1, ColorSpace.parseHex("#ggg"));
        assertEquals(-1, ColorSpace.parseHex("#12345"));
        assertEquals(-1, ColorSpace.parseHex("gold"));
    }

    @Test
    public void toHexIsLowercaseSixDigits() {
        assertEquals("#ffd23f", ColorSpace.toHex(0xffd23f));
        assertEquals("#00000a", ColorSpace.toHex(0x0a));
    }
}
