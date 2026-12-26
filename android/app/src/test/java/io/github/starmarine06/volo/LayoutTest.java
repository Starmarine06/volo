package io.github.starmarine06.volo;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.util.HashMap;
import java.util.Map;
import org.junit.Test;

public class LayoutTest {

    private static final double EPS = 1e-9;

    @Test
    public void defaultsMatchTheDesktopGrid() {
        Layout d = Layout.defaults();
        // Clock sits at column 3, row 1, six columns wide and five rows tall (home.html WIDGETS).
        Layout.Rect clock = d.get(Layout.Widget.CLOCK);
        assertEquals(3.0 / 12, clock.x, EPS);
        assertEquals(1.0 / 24, clock.y, EPS);
        assertEquals(6.0 / 12, clock.w, EPS);
        assertEquals(5.0 / 24, clock.h, EPS);
    }

    @Test
    public void snapRoundsToWholeCellsAndStaysInside() {
        Layout.Rect s = Layout.snap(new Layout.Rect(0.26, 0.04, 0.49, 0.2));
        assertEquals(3.0 / 12, s.x, EPS);
        assertEquals(1.0 / 24, s.y, EPS);
        assertEquals(6.0 / 12, s.w, EPS);
        assertEquals(5.0 / 24, s.h, EPS);

        // A widget dragged past the right edge is pulled back so it still fits.
        Layout.Rect far = Layout.snap(new Layout.Rect(0.9, 0.0, 0.3, 0.1));
        assertEquals(1.0, far.x + far.w, EPS);
    }

    @Test
    public void clampKeepsFractionsOnStageWithAMinimumSize() {
        Layout.Rect c = Layout.clamp(new Layout.Rect(0.8, 1.2, 0.5, 0.0));
        assertTrue(c.x + c.w <= 1 + EPS);
        assertTrue(c.y + c.h <= 1 + EPS);
        assertTrue(c.h >= 0.01 - EPS);
    }

    @Test
    public void pixelRectangleRespectsMinimumAndStage() {
        // Stage 800 x 600. Clock minimum is 220 x 110. A request for 50 x 40 is raised to the minimum.
        double[] r = Layout.clampPx(Layout.Widget.CLOCK, 700, 580, 50, 40, 800, 600);
        assertEquals(220, r[2], EPS);
        assertEquals(110, r[3], EPS);
        assertEquals(800 - 220, r[0], EPS);
        assertEquals(600 - 110, r[1], EPS);
    }

    @Test
    public void tinyWindowFillsTheStageInsteadOfGrowingPastIt() {
        double[] r = Layout.clampPx(Layout.Widget.TOP_SITES, 0, 0, 900, 900, 200, 120);
        assertEquals(200, r[2], EPS);
        assertEquals(120, r[3], EPS);
    }

    @Test
    public void encodeThenDecodeGivesTheSameLayout() {
        Layout moved = Layout.defaults().with(Layout.Widget.SEARCH, new Layout.Rect(0.5, 0.5, 0.25, 0.1));
        Layout back = Layout.decode(moved.encode());
        for (Layout.Widget w : Layout.Widget.values()) {
            assertEquals(moved.get(w), back.get(w));
        }
        assertEquals(moved.isSnapToGrid(), back.isSnapToGrid());
    }

    @Test
    public void badStoredValuesFallBackToDefaultsForThatWidget() {
        Map<String, String> in = new HashMap<>();
        in.put("widget.CLOCK", "not,a,number,here");
        in.put("widget.SEARCH", "0.1,0.2");
        in.put("widget.TOP_SITES", "NaN,0,0.5,0.5");
        Layout l = Layout.decode(in);
        assertEquals(Layout.defaults().get(Layout.Widget.CLOCK), l.get(Layout.Widget.CLOCK));
        assertEquals(Layout.defaults().get(Layout.Widget.SEARCH), l.get(Layout.Widget.SEARCH));
        assertEquals(Layout.defaults().get(Layout.Widget.TOP_SITES), l.get(Layout.Widget.TOP_SITES));
    }

    @Test
    public void freeModeKeepsExactFractions() {
        Layout free = Layout.defaults().withMode(false).with(Layout.Widget.CLOCK, new Layout.Rect(0.333, 0.1, 0.4, 0.2));
        assertEquals(0.333, free.get(Layout.Widget.CLOCK).x, EPS);
        assertEquals(0.1, free.get(Layout.Widget.CLOCK).y, EPS);
    }
}
