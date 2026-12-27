package io.github.starmarine06.volo;

import java.util.HashMap;
import java.util.Map;

/**
 * Browsing choices that are not about looks: where the toolbar sits (one-handed use) and how much
 * tracking is blocked. Stored as flat string pairs in the same preference file as the theme.
 */
public final class BrowseSettings {

    private static final String KEY_BAR_BOTTOM = "bar.bottom";
    private static final String KEY_BLOCK_LEVEL = "block.level";

    /**
     * Tracking protection levels. The masks are the GeckoView ContentBlocking.AntiTracking values
     * (NONE 0, DEFAULT 46, STRICT 766), kept as plain numbers so this class needs no engine to test.
     */
    public enum BlockLevel {
        OFF("off", "Off", 0),
        STANDARD("standard", "Standard", 46),
        STRICT("strict", "Strict", 766);

        public final String id;
        public final String label;
        /** GeckoView anti-tracking mask for this level. */
        public final int trackingMask;

        BlockLevel(String id, String label, int trackingMask) {
            this.id = id;
            this.label = label;
            this.trackingMask = trackingMask;
        }

        /** Unknown or missing ids get Standard, the safe default. */
        public static BlockLevel byId(String id) {
            for (BlockLevel level : values()) {
                if (level.id.equals(id)) {
                    return level;
                }
            }
            return STANDARD;
        }
    }

    public final boolean barBottom;
    public final BlockLevel blockLevel;

    private BrowseSettings(boolean barBottom, BlockLevel blockLevel) {
        this.barBottom = barBottom;
        this.blockLevel = blockLevel;
    }

    /** Toolbar at the top, Standard tracking protection. */
    public static BrowseSettings defaults() {
        return new BrowseSettings(false, BlockLevel.STANDARD);
    }

    public static BrowseSettings decode(Map<String, String> values) {
        boolean bottom = "1".equals(values.get(KEY_BAR_BOTTOM));
        BlockLevel level = BlockLevel.byId(values.get(KEY_BLOCK_LEVEL));
        return new BrowseSettings(bottom, level);
    }

    public Map<String, String> encode() {
        Map<String, String> out = new HashMap<>();
        out.put(KEY_BAR_BOTTOM, barBottom ? "1" : "0");
        out.put(KEY_BLOCK_LEVEL, blockLevel.id);
        return out;
    }

    public BrowseSettings withBarBottom(boolean bottom) {
        return new BrowseSettings(bottom, blockLevel);
    }

    public BrowseSettings withBlockLevel(BlockLevel level) {
        return new BrowseSettings(barBottom, level);
    }
}
