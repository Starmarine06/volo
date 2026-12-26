package io.github.starmarine06.volo;

import java.util.EnumMap;
import java.util.Locale;
import java.util.Map;

/**
 * Where each home widget sits. Positions are fractions of the stage, so a layout fits any window.
 * Same model as the desktop home page (defaultLayout, snap, clampPx, normaliseLayout in src/home.html).
 */
public final class Layout {

    public static final int COLS = 12;
    public static final int ROWS = 24;
    private static final double MIN_FRACTION = 0.01;

    public enum Widget {
        //            label          minW minH  col row  w  h   (default cell on the 12 x 24 grid)
        CLOCK("Clock", 220, 110, 3, 1, 6, 5),
        SEARCH("Search", 260, 84, 3, 7, 6, 3),
        TOP_SITES("Top sites", 300, 150, 2, 11, 8, 9),
        ASLEEP("Asleep tabs", 260, 96, 2, 21, 3, 3),
        BOOKMARKS("Bookmarks", 260, 72, 6, 21, 4, 3);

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
            return Double.hashCode(x) * 31 * 31 + Double.hashCode(y) * 31 + Double.hashCode(w) * 31 + Double.hashCode(h);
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

    public static Layout defaults() {
        Map<Widget, Rect> rects = new EnumMap<>(Widget.class);
        for (Widget w : Widget.values()) {
            rects.put(w, new Rect((double) w.col / COLS, (double) w.row / ROWS,
                    (double) w.cols / COLS, (double) w.rows / ROWS));
        }
        return new Layout(true, rects);
    }

    public boolean isSnapToGrid() {
        return snapToGrid;
    }

    public Rect get(Widget w) {
        return rects.get(w);
    }

    public Layout withMode(boolean grid) {
        Map<Widget, Rect> next = new EnumMap<>(Widget.class);
        for (Widget w : Widget.values()) {
            Rect r = rects.get(w);
            next.put(w, grid ? snap(r) : r);
        }
        return new Layout(grid, next);
    }

    /** A copy with one widget moved or resized. The rectangle is snapped in grid mode and kept on the stage. */
    public Layout with(Widget w, Rect r) {
        Map<Widget, Rect> next = new EnumMap<>(rects);
        Rect fitted = clamp(snapToGrid ? snap(r) : r);
        next.put(w, fitted);
        return new Layout(snapToGrid, next);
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
     * Pixel rectangle for a widget on a stage of the given size. It is clamped to the stage and never
     * shrinks below the widget's minimum, or below the stage when the window is smaller than that minimum.
     * Returns {x, y, w, h} in pixels.
     */
    public static double[] clampPx(Widget widget, double x, double y, double w, double h,
                                   double stageW, double stageH) {
        double minW = Math.min(widget.minW, stageW);
        double minH = Math.min(widget.minH, stageH);
        double outW = clampD(w, minW, stageW);
        double outH = clampD(h, minH, stageH);
        return new double[] {clampD(x, 0, stageW - outW), clampD(y, 0, stageH - outH), outW, outH};
    }

    /** Stores as one "x,y,w,h" string per widget, plus the placement mode. */
    public Map<String, String> encode() {
        Map<String, String> out = new java.util.HashMap<>();
        out.put("layout.mode", snapToGrid ? "grid" : "free");
        for (Widget w : Widget.values()) {
            out.put("widget." + w.name(), rects.get(w).toString());
        }
        return out;
    }

    /** Reads what encode() wrote. Anything missing or malformed falls back to the default for that widget. */
    public static Layout decode(Map<String, String> in) {
        Layout base = defaults();
        boolean grid = !"free".equals(in.get("layout.mode"));
        Map<Widget, Rect> rects = new EnumMap<>(Widget.class);
        for (Widget w : Widget.values()) {
            Rect parsed = parse(in.get("widget." + w.name()));
            Rect r = parsed != null ? clamp(parsed) : base.rects.get(w);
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
