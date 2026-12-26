package io.github.starmarine06.volo;

import java.util.HashMap;
import java.util.Map;

/**
 * What the user chose in Customise: preset, mode, accent and secondary colour, wallpaper, panel opacity
 * and corner radius. Stored as flat string pairs so it needs no JSON library.
 */
public final class Theme {

    public static final String MODE_DARK = "dark";
    public static final String MODE_LIGHT = "light";
    public static final String MODE_SYSTEM = "system";

    /** Built-in wallpapers, plus a user image. */
    public enum WallpaperKind {
        SUNSET("sunset", "Sunset"),
        PLAIN("plain", "Plain"),
        GRID("grid", "Grid"),
        AURORA("aurora", "Aurora"),
        HALFTONE("halftone", "Halftone"),
        STRIPES("stripes", "Stripes"),
        CUSTOM("custom", "Your image");

        public final String id;
        public final String label;

        WallpaperKind(String id, String label) {
            this.id = id;
            this.label = label;
        }

        public static WallpaperKind byId(String id) {
            for (WallpaperKind k : values()) {
                if (k.id.equals(id)) {
                    return k;
                }
            }
            return null;
        }
    }

    public final String presetId;
    public final String mode;
    public final int accent;
    public final int secondary;
    /** Panel opacity in percent, 50 to 100. */
    public final int panelAlpha;
    /** Corner radius in dp, 0 to 16. */
    public final int radius;
    public final WallpaperKind wallpaper;
    /** Darkening over the wallpaper in percent, 0 to 80. */
    public final int wallpaperDim;
    /** Content URI of the user's image. Empty unless the wallpaper is CUSTOM. */
    public final String customWallpaper;

    private Theme(String presetId, String mode, int accent, int secondary, int panelAlpha, int radius,
                  WallpaperKind wallpaper, int wallpaperDim, String customWallpaper) {
        this.presetId = presetId;
        this.mode = mode;
        this.accent = accent;
        this.secondary = secondary;
        this.panelAlpha = panelAlpha;
        this.radius = radius;
        this.wallpaper = wallpaper;
        this.wallpaperDim = wallpaperDim;
        this.customWallpaper = customWallpaper;
    }

    public static Theme defaults() {
        Palette.Preset cobalt = Palette.COBALT;
        return new Theme(cobalt.id, MODE_DARK, cobalt.accent, cobalt.secondary, 100, 8,
                WallpaperKind.SUNSET, 10, "");
    }

    public Palette.Preset preset() {
        for (Palette.Preset p : Palette.PRESETS) {
            if (p.id.equals(presetId)) {
                return p;
            }
        }
        return Palette.COBALT;
    }

    /** The wallpaper a preset starts with. */
    static WallpaperKind presetWallpaper(String presetId) {
        switch (presetId) {
            case "signal":
            case "ops":
                return WallpaperKind.GRID;
            case "voltage":
                return WallpaperKind.AURORA;
            case "ember":
                return WallpaperKind.HALFTONE;
            case "neon":
                return WallpaperKind.STRIPES;
            case "paper":
                return WallpaperKind.PLAIN;
            default:
                return WallpaperKind.SUNSET;
        }
    }

    /** Choosing a preset also sets its wallpaper, and takes its accent and secondary colour. */
    public Theme withPreset(Palette.Preset p) {
        return new Theme(p.id, mode, p.accent, p.secondary, panelAlpha, radius,
                presetWallpaper(p.id), wallpaperDim, customWallpaper);
    }

    public Theme withMode(String newMode) {
        return new Theme(presetId, newMode, accent, secondary, panelAlpha, radius,
                wallpaper, wallpaperDim, customWallpaper);
    }

    public Theme withAccent(int newAccent) {
        return new Theme(presetId, mode, newAccent, secondary, panelAlpha, radius,
                wallpaper, wallpaperDim, customWallpaper);
    }

    public Theme withSecondary(int newSecondary) {
        return new Theme(presetId, mode, accent, newSecondary, panelAlpha, radius,
                wallpaper, wallpaperDim, customWallpaper);
    }

    public Theme withPanelAlpha(int alpha) {
        return new Theme(presetId, mode, accent, secondary, clamp(alpha, 50, 100), radius,
                wallpaper, wallpaperDim, customWallpaper);
    }

    public Theme withRadius(int r) {
        return new Theme(presetId, mode, accent, secondary, panelAlpha, clamp(r, 0, 16),
                wallpaper, wallpaperDim, customWallpaper);
    }

    /** Picks a built-in wallpaper. Choosing CUSTOM keeps the current image, if any. */
    public Theme withWallpaper(WallpaperKind kind) {
        return new Theme(presetId, mode, accent, secondary, panelAlpha, radius,
                kind, wallpaperDim, customWallpaper);
    }

    public Theme withWallpaperDim(int dim) {
        return new Theme(presetId, mode, accent, secondary, panelAlpha, radius,
                wallpaper, clamp(dim, 0, 80), customWallpaper);
    }

    /** Sets a user image and switches the wallpaper to it. */
    public Theme withCustomWallpaper(String uri) {
        return new Theme(presetId, mode, accent, secondary, panelAlpha, radius,
                WallpaperKind.CUSTOM, wallpaperDim, uri == null ? "" : uri);
    }

    /** Stores the theme as flat key and value pairs. */
    public Map<String, String> encode() {
        Map<String, String> out = new HashMap<>();
        out.put("theme.preset", presetId);
        out.put("theme.mode", mode);
        out.put("theme.accent", ColorSpace.toHex(accent));
        out.put("theme.secondary", ColorSpace.toHex(secondary));
        out.put("theme.panelAlpha", Integer.toString(panelAlpha));
        out.put("theme.radius", Integer.toString(radius));
        out.put("wall.kind", wallpaper.id);
        out.put("wall.dim", Integer.toString(wallpaperDim));
        out.put("wall.uri", customWallpaper);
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
        WallpaperKind kind = WallpaperKind.byId(in.get("wall.kind"));
        if (kind == null) {
            kind = presetWallpaper(preset.id);
        }
        String uri = in.get("wall.uri");
        if (kind == WallpaperKind.CUSTOM && (uri == null || uri.isEmpty())) {
            kind = WallpaperKind.SUNSET;
        }
        return new Theme(
                preset.id,
                mode,
                parseHex(in.get("theme.accent"), preset.accent),
                parseHex(in.get("theme.secondary"), preset.secondary),
                clamp(parseInt(in.get("theme.panelAlpha"), 100), 50, 100),
                clamp(parseInt(in.get("theme.radius"), 8), 0, 16),
                kind,
                clamp(parseInt(in.get("wall.dim"), 10), 0, 80),
                uri == null ? "" : uri);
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

    private static int parseHex(String text, int fallback) {
        int v = ColorSpace.parseHex(text);
        return v < 0 ? fallback : v;
    }

    private static int clamp(int v, int lo, int hi) {
        return Math.max(lo, Math.min(hi, v));
    }
}
