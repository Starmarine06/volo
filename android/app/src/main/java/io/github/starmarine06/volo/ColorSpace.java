package io.github.starmarine06.volo;

import java.util.Locale;

/** RGB and HSV conversion, and hex text, for the colour picker. Colours are 0xRRGGBB. */
public final class ColorSpace {

    private ColorSpace() {}

    /** Hue in degrees [0, 360), saturation and value in [0, 1]. */
    public static float[] rgbToHsv(int rgb) {
        float r = ((rgb >> 16) & 255) / 255f;
        float g = ((rgb >> 8) & 255) / 255f;
        float b = (rgb & 255) / 255f;
        float max = Math.max(r, Math.max(g, b));
        float min = Math.min(r, Math.min(g, b));
        float delta = max - min;
        float h;
        if (delta == 0) {
            h = 0;
        } else if (max == r) {
            h = 60f * (((g - b) / delta) % 6f);
        } else if (max == g) {
            h = 60f * ((b - r) / delta + 2f);
        } else {
            h = 60f * ((r - g) / delta + 4f);
        }
        if (h < 0) {
            h += 360f;
        }
        float s = max == 0 ? 0 : delta / max;
        return new float[] {h, s, max};
    }

    public static int hsvToRgb(float hue, float saturation, float value) {
        float h = ((hue % 360f) + 360f) % 360f;
        float s = clamp01(saturation);
        float v = clamp01(value);
        float c = v * s;
        float x = c * (1 - Math.abs((h / 60f) % 2 - 1));
        float m = v - c;
        float r, g, b;
        if (h < 60) {
            r = c; g = x; b = 0;
        } else if (h < 120) {
            r = x; g = c; b = 0;
        } else if (h < 180) {
            r = 0; g = c; b = x;
        } else if (h < 240) {
            r = 0; g = x; b = c;
        } else if (h < 300) {
            r = x; g = 0; b = c;
        } else {
            r = c; g = 0; b = x;
        }
        return (channel(r + m) << 16) | (channel(g + m) << 8) | channel(b + m);
    }

    /** Accepts "#rrggbb", "rrggbb", "#rgb" or "rgb", in any case. Returns -1 when the text is not a colour. */
    public static int parseHex(String text) {
        if (text == null) {
            return -1;
        }
        String t = text.trim();
        if (t.startsWith("#")) {
            t = t.substring(1);
        }
        if (t.length() == 3) {
            t = "" + t.charAt(0) + t.charAt(0) + t.charAt(1) + t.charAt(1) + t.charAt(2) + t.charAt(2);
        }
        if (!t.matches("[0-9a-fA-F]{6}")) {
            return -1;
        }
        return Integer.parseInt(t, 16);
    }

    public static String toHex(int rgb) {
        return String.format(Locale.ROOT, "#%06x", rgb & 0xffffff);
    }

    private static int channel(float v) {
        return Math.round(clamp01(v) * 255f);
    }

    private static float clamp01(float v) {
        return Math.max(0f, Math.min(1f, v));
    }
}
