package io.github.starmarine06.volo;

import static org.junit.Assert.assertEquals;

import java.util.HashMap;
import java.util.Map;
import org.junit.Test;

public class ThemeTest {

    @Test
    public void defaultsAreCobaltOnTheSunsetWallpaper() {
        Theme t = Theme.defaults();
        assertEquals("cobalt", t.presetId);
        assertEquals(0xffd23f, t.accent);
        assertEquals(0x5ce1ff, t.secondary);
        assertEquals(Theme.WallpaperKind.SUNSET, t.wallpaper);
        assertEquals(10, t.wallpaperDim);
    }

    @Test
    public void choosingAPresetAlsoChoosesItsWallpaper() {
        Theme neon = Theme.defaults().withPreset(Palette.NEON);
        assertEquals("neon", neon.presetId);
        assertEquals(0xff3ea5, neon.accent);
        assertEquals(Theme.WallpaperKind.STRIPES, neon.wallpaper);
        assertEquals(Theme.WallpaperKind.GRID, Theme.defaults().withPreset(Palette.OPS).wallpaper);
    }

    @Test
    public void wallpaperDimIsClampedToEighty() {
        assertEquals(80, Theme.defaults().withWallpaperDim(200).wallpaperDim);
        assertEquals(0, Theme.defaults().withWallpaperDim(-5).wallpaperDim);
    }

    @Test
    public void customWallpaperSetsTheUriAndSwitchesKind() {
        Theme t = Theme.defaults().withCustomWallpaper("content://media/photo/1");
        assertEquals(Theme.WallpaperKind.CUSTOM, t.wallpaper);
        assertEquals("content://media/photo/1", t.customWallpaper);
        // Going back to a built-in keeps the saved image for later.
        Theme back = t.withWallpaper(Theme.WallpaperKind.PLAIN);
        assertEquals(Theme.WallpaperKind.PLAIN, back.wallpaper);
        assertEquals("content://media/photo/1", back.customWallpaper);
    }

    @Test
    public void roundTripKeepsEveryChoice() {
        Theme t = Theme.defaults()
                .withAccent(0x7c5cff)
                .withSecondary(0x00d0a4)
                .withMode(Theme.MODE_LIGHT)
                .withPanelAlpha(70)
                .withRadius(12)
                .withWallpaper(Theme.WallpaperKind.AURORA)
                .withWallpaperDim(35)
                .withCustomWallpaper("content://x/y");
        Theme back = Theme.decode(t.encode());
        assertEquals(0x7c5cff, back.accent);
        assertEquals(0x00d0a4, back.secondary);
        assertEquals(Theme.MODE_LIGHT, back.mode);
        assertEquals(70, back.panelAlpha);
        assertEquals(12, back.radius);
        assertEquals(Theme.WallpaperKind.CUSTOM, back.wallpaper);
        assertEquals(35, back.wallpaperDim);
        assertEquals("content://x/y", back.customWallpaper);
    }

    @Test
    public void invalidStoredValuesFallBack() {
        Map<String, String> in = new HashMap<>();
        in.put("theme.preset", "no-such-preset");
        in.put("theme.mode", "purple");
        in.put("theme.accent", "gold");
        in.put("theme.panelAlpha", "3");
        in.put("theme.radius", "99");
        in.put("wall.kind", "volcano");
        in.put("wall.dim", "900");
        Theme t = Theme.decode(in);
        assertEquals("cobalt", t.presetId);
        assertEquals(Theme.MODE_DARK, t.mode);
        assertEquals(0xffd23f, t.accent);
        assertEquals(50, t.panelAlpha);
        assertEquals(16, t.radius);
        assertEquals(Theme.WallpaperKind.SUNSET, t.wallpaper);
        assertEquals(80, t.wallpaperDim);
    }

    @Test
    public void customWallpaperWithoutAnImageFallsBackToSunset() {
        Map<String, String> in = new HashMap<>();
        in.put("wall.kind", "custom");
        in.put("wall.uri", "");
        assertEquals(Theme.WallpaperKind.SUNSET, Theme.decode(in).wallpaper);
    }

    @Test
    public void wallpaperIdsAreStableAndUnique() {
        assertEquals(Theme.WallpaperKind.HALFTONE, Theme.WallpaperKind.byId("halftone"));
        assertEquals(null, Theme.WallpaperKind.byId("sun"));
        java.util.Set<String> ids = new java.util.HashSet<>();
        for (Theme.WallpaperKind k : Theme.WallpaperKind.values()) {
            assertEquals(true, ids.add(k.id));
        }
    }
}
