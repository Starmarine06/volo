package io.github.starmarine06.volo;

import java.util.ArrayList;
import java.util.Collection;
import java.util.EnumMap;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * Which home widgets are on the page and where. Positions are fractions of the stage, so a layout fits
 * any window. Widgets can be added and removed; only the ones present are stored.
 */
public final class Layout {

    public static final int COLS = 12;
    public static final int ROWS = 24;
    private static final double MIN_FRACTION = 0.01;
    private static final String SET_MARKER = "layout.set";

    public enum Widget {
        //            label            minW minH  col row  cols rows   (default cell on the 12 x 24 grid)
        CLOCK("Clock", 220, 110, 3, 1, 6, 5),
        SEARCH("Search", 260, 84, 3, 7, 6, 3),
        BOOKMARKS("Bookmarks", 260, 120, 2, 11, 8, 9),
        ASLEEP("Asleep tabs", 260, 96, 2, 21, 8, 3);

        public final String label;
        public final int minW;
        public final int minH;
        final int col;
        final int row;
        final int cols;
        final int rows;

        Widget(String label, int minW, int minH, int col, int row, int cols, int rows) {
            this.label = label;
            this.minW = minW;
            this.minH = minH;
            this.col = col;
            this.row = row;
            this.cols = cols;
            this.rows = rows;
        }
    }

    /** x, y, w, h as fractions of the stage, each in [0, 1]. */
    public static final class Rect {
        public final double x;
        public final double y;
        public final double w;
        public final double h;

        public Rect(double x, double y, double w, double h) {
            this.x = x;
            this.y = y;
            this.w = w;
            this.h = h;
        }

        @Override
        public boolean equals(Object o) {
            if (!(o instanceof Rect)) {
                return false;
            }
            Rect r = (Rect) o;
            return x == r.x && y == r.y && w == r.w && h == r.h;
        }

        @Override
        public int hashCode() {
            return Double.hashCode(x) * 31 * 31 * 31 + Double.hashCode(y) * 31 * 31
                    + Double.hashCode(w) * 31 + Double.hashCode(h);
        }

        @Override
        public String toString() {
            return String.format(Locale.ROOT, "%.4f,%.4f,%.4f,%.4f", x, y, w, h);
        }
    }

    private final boolean snapToGrid;
    private final Map<Widget, Rect> rects;

    private Layout(boolean snapToGrid, Map<Widget, Rect> rects) {
        this.snapToGrid = snapToGrid;
        this.rects = rects;
    }

    /** The starting page: clock, search, bookmarks and asleep tabs, each at its default cell. */
    public static Layout defaults() {
        Map<Widget, Rect> rects = new EnumMap<>(Widget.class);
        for (Widget w : Widget.values()) {
            rects.put(w, defaultRect(w));
        }
        return new Layout(true, rects);
    }

    private static Rect defaultRect(Widget w) {
        return new Rect((double) w.col / COLS, (double) w.row / ROWS, (double) w.cols / COLS, (double) w.rows / ROWS);
    }

    public boolean isSnapToGrid() {
        return snapToGrid;
    }

    public boolean isPresent(Widget w) {
        return rects.containsKey(w);
    }

    /** Rectangle of a widget that is on the page, or null when it has been removed. */
    public Rect get(Widget w) {
        return rects.get(w);
    }

    /** Widgets on the page, in their fixed order. */
    public List<Widget> present() {
        List<Widget> out = new ArrayList<>();
        for (Widget w : Widget.values()) {
            if (rects.containsKey(w)) {
                out.add(w);
            }
        }
        return out;
    }

    public Layout withMode(boolean grid) {
        Map<Widget, Rect> next = new EnumMap<>(Widget.class);
        for (Map.Entry<Widget, Rect> e : rects.entrySet()) {
            next.put(e.getKey(), grid ? snap(e.getValue()) : e.getValue());
        }
        return new Layout(grid, next);
    }

    /** A copy with one widget moved or resized. Ignored when the widget is not on the page. */
    public Layout with(Widget w, Rect r) {
        if (!rects.containsKey(w)) {
            return this;
        }
        Map<Widget, Rect> next = new EnumMap<>(rects);
        next.put(w, clamp(snapToGrid ? snap(r) : r));
        return new Layout(snapToGrid, next);
    }

    /** A copy with the widget added at the first free spot, or at its default cell if the page is full. */
    public Layout add(Widget w) {
        if (rects.containsKey(w)) {
            return this;
        }
        Map<Widget, Rect> next = new EnumMap<>(rects);
        next.put(w, snapToGrid ? freeSpot(w, rects.values()) : defaultRect(w));
        return new Layout(snapToGrid, next);
    }

    public Layout remove(Widget w) {
        if (!rects.containsKey(w)) {
            return this;
        }
        Map<Widget, Rect> next = new EnumMap<>(rects);
        next.remove(w);
        return new Layout(snapToGrid, next);
    }

    /**
     * Scans the grid from the top left for a cell block of the widget's default size that overlaps nothing.
     * Falls back to the widget's default cell when there is no room.
     */
    public static Rect freeSpot(Widget w, Collection<Rect> taken) {
        int cw = w.cols;
        int ch = w.rows;
        for (int y = 0; y + ch <= ROWS; y++) {
            for (int x = 0; x + cw <= COLS; x++) {
                if (!overlapsAny(x, y, cw, ch, taken)) {
                    return new Rect((double) x / COLS, (double) y / ROWS, (double) cw / COLS, (double) ch / ROWS);
                }
            }
        }
        return defaultRect(w);
    }

    private static boolean overlapsAny(int x, int y, int w, int h, Collection<Rect> taken) {
        for (Rect r : taken) {
            int rx = (int) Math.round(r.x * COLS);
            int ry = (int) Math.round(r.y * ROWS);
            int rw = (int) Math.round(r.w * COLS);
            int rh = (int) Math.round(r.h * ROWS);
            boolean apart = x + w <= rx || rx + rw <= x || y + h <= ry || ry + rh <= y;
            if (!apart) {
                return true;
            }
        }
        return false;
    }

    /** Keeps the rectangle inside the stage with a minimum size. Returns fractions. */
    public static Rect clamp(Rect f) {
        double w = clampD(f.w, MIN_FRACTION, 1);
        double h = clampD(f.h, MIN_FRACTION, 1);
        return new Rect(clampD(f.x, 0, 1 - w), clampD(f.y, 0, 1 - h), w, h);
    }

    /** Snaps to whole grid cells: at least one cell, inside the 12 x 24 grid. */
    public static Rect snap(Rect f) {
        long w = clampL(Math.round(f.w * COLS), 1, COLS);
        long h = clampL(Math.round(f.h * ROWS), 1, ROWS);
        long x = clampL(Math.round(f.x * COLS), 0, COLS - w);
        long y = clampL(Math.round(f.y * ROWS), 0, ROWS - h);
        return new Rect((double) x / COLS, (double) y / ROWS, (double) w / COLS, (double) h / ROWS);
    }

    /**
     * Pixel rectangle for a widget on a stage of the given size, clamped to the stage and never below
     * the widget's minimum (or below the stage when the window is smaller). Returns {x, y, w, h}.
     */
    public static double[] clampPx(Widget widget, double x, double y, double w, double h,
                                   double stageW, double stageH) {
        double minW = Math.min(widget.minW, stageW);
        double minH = Math.min(widget.minH, stageH);
        double outW = clampD(w, minW, stageW);
        double outH = clampD(h, minH, stageH);
        return new double[] {clampD(x, 0, stageW - outW), clampD(y, 0, stageH - outH), outW, outH};
    }

    /** Stores the layout as flat pairs. Only widgets on the page get a key. */
    public Map<String, String> encode() {
        Map<String, String> out = new HashMap<>();
        out.put(SET_MARKER, "1");
        out.put("layout.mode", snapToGrid ? "grid" : "free");
        for (Map.Entry<Widget, Rect> e : rects.entrySet()) {
            out.put("widget." + e.getKey().name(), e.getValue().toString());
        }
        return out;
    }

    /**
     * Reads what encode() wrote. With no saved layout the default page is used. A widget whose stored
     * rectangle is malformed is put back at its default cell; a widget with no key is off the page.
     */
    public static Layout decode(Map<String, String> in) {
        if (!"1".equals(in.get(SET_MARKER))) {
            return defaults();
        }
        boolean grid = !"free".equals(in.get("layout.mode"));
        Map<Widget, Rect> rects = new EnumMap<>(Widget.class);
        for (Widget w : Widget.values()) {
            String key = "widget." + w.name();
            if (!in.containsKey(key)) {
                continue;
            }
            Rect parsed = parse(in.get(key));
            Rect r = parsed != null ? clamp(parsed) : defaultRect(w);
            rects.put(w, grid ? snap(r) : r);
        }
        return new Layout(grid, rects);
    }

    private static Rect parse(String text) {
        if (text == null) {
            return null;
        }
        String[] parts = text.split(",");
        if (parts.length != 4) {
            return null;
        }
        try {
            double x = Double.parseDouble(parts[0]);
            double y = Double.parseDouble(parts[1]);
            double w = Double.parseDouble(parts[2]);
            double h = Double.parseDouble(parts[3]);
            if (Double.isNaN(x) || Double.isNaN(y) || Double.isNaN(w) || Double.isNaN(h)) {
                return null;
            }
            return new Rect(x, y, w, h);
        } catch (NumberFormatException e) {
            return null;
        }
    }

    private static double clampD(double v, double lo, double hi) {
        return Math.max(lo, Math.min(hi, v));
    }

    private static long clampL(long v, long lo, long hi) {
        return Math.max(lo, Math.min(hi, v));
    }
}
