package io.github.starmarine06.volo;

import java.util.EnumMap;
import java.util.HashMap;
import java.util.Map;

/**
 * What the user chose in Customise: preset, mode, accent, sun and stripes, panel opacity, and which
 * home widgets are shown. Stored as flat string pairs so it needs no JSON library.
 */
public final class Theme {

    public static final String MODE_DARK = "dark";
    public static final String MODE_LIGHT = "light";
    public static final String MODE_SYSTEM = "system";

    public final String presetId;
    public final String mode;
    public final int accent;
    public final int secondary;
    /** Panel opacity in percent, 50 to 100. */
    public final int panelAlpha;
    /** The sun is only ever part of the background, never a widget. */
    public final boolean sunOn;
    public final boolean stripesOn;
    public final int radius;
    private final Map<Layout.Widget, Boolean> shown;

    private Theme(String presetId, String mode, int accent, int secondary, int panelAlpha,
                  boolean sunOn, boolean stripesOn, int radius, Map<Layout.Widget, Boolean> shown) {
        this.presetId = presetId;
        this.mode = mode;
        this.accent = accent;
        this.secondary = secondary;
        this.panelAlpha = panelAlpha;
        this.sunOn = sunOn;
        this.stripesOn = stripesOn;
        this.radius = radius;
        this.shown = shown;
    }

    public static Theme defaults() {
        Map<Layout.Widget, Boolean> shown = new EnumMap<>(Layout.Widget.class);
        for (Layout.Widget w : Layout.Widget.values()) {
            shown.put(w, Boolean.TRUE);
        }
        Palette.Preset cobalt = Palette.COBALT;
        return new Theme(cobalt.id, MODE_DARK, cobalt.accent, cobalt.secondary, 100,
                cobalt.sun != null, cobalt.horizon != null, 8, shown);
    }

    public Palette.Preset preset() {
        for (Palette.Preset p : Palette.PRESETS) {
            if (p.id.equals(presetId)) {
                return p;
            }
        }
        return Palette.COBALT;
    }

    public boolean isShown(Layout.Widget w) {
        return shown.get(w);
    }

    public Theme withPreset(Palette.Preset preset) {
        return new Theme(preset.id, mode, preset.accent, preset.secondary, panelAlpha,
                preset.sun != null, preset.horizon != null, radius, shown);
    }

    public Theme withMode(String newMode) {
        return copy().mode(newMode).build();
    }

    public Theme withAccent(int newAccent) {
        return copy().accent(newAccent).build();
    }

    public Theme withSecondary(int newSecondary) {
        return copy().secondary(newSecondary).build();
    }

    public Theme withPanelAlpha(int alpha) {
        return copy().panelAlpha(clamp(alpha, 50, 100)).build();
    }

    public Theme withSun(boolean on) {
        return copy().sun(on).build();
    }

    public Theme withStripes(boolean on) {
        return copy().stripes(on).build();
    }

    public Theme withRadius(int r) {
        return copy().radius(clamp(r, 0, 16)).build();
    }

    public Theme withShown(Layout.Widget w, boolean on) {
        Map<Layout.Widget, Boolean> next = new EnumMap<>(shown);
        next.put(w, on);
        return new Theme(presetId, mode, accent, secondary, panelAlpha, sunOn, stripesOn, radius, next);
    }

    /** Stores the theme as flat key and value pairs. */
    public Map<String, String> encode() {
        Map<String, String> out = new HashMap<>();
        out.put("theme.preset", presetId);
        out.put("theme.mode", mode);
        out.put("theme.accent", hexText(accent));
        out.put("theme.secondary", hexText(secondary));
        out.put("theme.panelAlpha", Integer.toString(panelAlpha));
        out.put("theme.sun", Boolean.toString(sunOn));
        out.put("theme.stripes", Boolean.toString(stripesOn));
        out.put("theme.radius", Integer.toString(radius));
        for (Layout.Widget w : Layout.Widget.values()) {
            out.put("show." + w.name(), Boolean.toString(shown.get(w)));
        }
        return out;
    }

    /** Reads what encode() wrote. Missing or invalid values fall back to the defaults. */
    public static Theme decode(Map<String, String> in) {
        Theme d = defaults();
        Palette.Preset preset = presetById(in.get("theme.preset"));
        String mode = in.get("theme.mode");
        if (!MODE_DARK.equals(mode) && !MODE_LIGHT.equals(mode) && !MODE_SYSTEM.equals(mode)) {
            mode = d.mode;
        }
        Map<Layout.Widget, Boolean> shown = new EnumMap<>(Layout.Widget.class);
        for (Layout.Widget w : Layout.Widget.values()) {
            String v = in.get("show." + w.name());
            shown.put(w, v == null ? Boolean.TRUE : Boolean.valueOf(v));
        }
        return new Theme(
                preset.id,
                mode,
                parseHex(in.get("theme.accent"), preset.accent),
                parseHex(in.get("theme.secondary"), preset.secondary),
                clamp(parseInt(in.get("theme.panelAlpha"), 100), 50, 100),
                parseBool(in.get("theme.sun"), preset.sun != null),
                parseBool(in.get("theme.stripes"), preset.horizon != null),
                clamp(parseInt(in.get("theme.radius"), 8), 0, 16),
                shown);
    }

    private Builder copy() {
        return new Builder(this);
    }

    private static Palette.Preset presetById(String id) {
        for (Palette.Preset p : Palette.PRESETS) {
            if (p.id.equals(id)) {
                return p;
            }
        }
        return Palette.COBALT;
    }

    private static int parseInt(String text, int fallback) {
        if (text == null) {
            return fallback;
        }
        try {
            return Integer.parseInt(text.trim());
        } catch (NumberFormatException e) {
            return fallback;
        }
    }

    private static boolean parseBool(String text, boolean fallback) {
        if ("true".equals(text)) {
            return true;
        }
        if ("false".equals(text)) {
            return false;
        }
        return fallback;
    }

    private static int parseHex(String text, int fallback) {
        if (text == null || !text.matches("#[0-9a-fA-F]{6}")) {
            return fallback;
        }
        return Integer.parseInt(text.substring(1), 16);
    }

    static String hexText(int rgb) {
        return String.format("#%06x", rgb & 0xffffff);
    }

    private static int clamp(int v, int lo, int hi) {
        return Math.max(lo, Math.min(hi, v));
    }

    /** Mutable copy used by the with* methods, so each one only changes its own field. */
    private static final class Builder {
        private String presetId;
        private String mode;
        private int accent;
        private int secondary;
        private int panelAlpha;
        private boolean sunOn;
        private boolean stripesOn;
        private int radius;
        private final Map<Layout.Widget, Boolean> shown;

        Builder(Theme t) {
            presetId = t.presetId;
            mode = t.mode;
            accent = t.accent;
            secondary = t.secondary;
            panelAlpha = t.panelAlpha;
            sunOn = t.sunOn;
            stripesOn = t.stripesOn;
            radius = t.radius;
            shown = new EnumMap<>(t.shown);
        }

        Builder mode(String v) { mode = v; return this; }
        Builder accent(int v) { accent = v; return this; }
        Builder secondary(int v) { secondary = v; return this; }
        Builder panelAlpha(int v) { panelAlpha = v; return this; }
        Builder sun(boolean v) { sunOn = v; return this; }
        Builder stripes(boolean v) { stripesOn = v; return this; }
        Builder radius(int v) { radius = v; return this; }

        Theme build() {
            return new Theme(presetId, mode, accent, secondary, panelAlpha, sunOn, stripesOn, radius, shown);
        }
    }
}
