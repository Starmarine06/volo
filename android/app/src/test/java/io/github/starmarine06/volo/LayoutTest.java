package io.github.starmarine06.volo;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import org.junit.Test;

public class LayoutTest {

    private static final double EPS = 1e-9;

    @Test
    public void defaultPageHasFourWidgetsAtTheirDefaultCells() {
        Layout d = Layout.defaults();
        assertEquals(4, d.present().size());
        assertFalse(containsLabel(d, "Top sites"));
        Layout.Rect clock = d.get(Layout.Widget.CLOCK);
        assertEquals(3.0 / 12, clock.x, EPS);
        assertEquals(1.0 / 24, clock.y, EPS);
        assertEquals(6.0 / 12, clock.w, EPS);
        assertEquals(5.0 / 24, clock.h, EPS);
    }

    private static boolean containsLabel(Layout l, String label) {
        for (Layout.Widget w : l.present()) {
            if (w.label.equals(label)) {
                return true;
            }
        }
        return false;
    }

    @Test
    public void removingAWidgetTakesItOffThePage() {
        Layout l = Layout.defaults().remove(Layout.Widget.SEARCH);
        assertFalse(l.isPresent(Layout.Widget.SEARCH));
        assertNull(l.get(Layout.Widget.SEARCH));
        assertEquals(3, l.present().size());
        // Moving an absent widget does nothing.
        Layout same = l.with(Layout.Widget.SEARCH, new Layout.Rect(0, 0, 0.5, 0.1));
        assertFalse(same.isPresent(Layout.Widget.SEARCH));
    }

    @Test
    public void addingAWidgetPlacesItInAFreeSpot() {
        Layout l = Layout.defaults().remove(Layout.Widget.ASLEEP);
        Layout added = l.add(Layout.Widget.ASLEEP);
        assertTrue(added.isPresent(Layout.Widget.ASLEEP));
        Layout.Rect spot = added.get(Layout.Widget.ASLEEP);
        // The new widget must not overlap any widget already on the page.
        for (Layout.Widget w : l.present()) {
            Layout.Rect r = l.get(w);
            assertFalse("overlaps " + w, overlaps(spot, r));
        }
        // Adding an already present widget changes nothing.
        assertEquals(added.get(Layout.Widget.ASLEEP), added.add(Layout.Widget.ASLEEP).get(Layout.Widget.ASLEEP));
    }

    @Test
    public void addFallsBackToTheDefaultCellWhenThePageIsFull() {
        // A widget covering the whole grid leaves no room, so the default cell is used.
        List<Layout.Rect> full = new ArrayList<>();
        full.add(new Layout.Rect(0, 0, 1, 1));
        Layout.Rect spot = Layout.freeSpot(Layout.Widget.CLOCK, full);
        Layout.Rect def = Layout.defaults().get(Layout.Widget.CLOCK);
        assertEquals(def.x, spot.x, EPS);
        assertEquals(def.y, spot.y, EPS);
    }

    @Test
    public void freeSpotStartsAtTheTopLeftWhenNothingIsThere() {
        Layout.Rect spot = Layout.freeSpot(Layout.Widget.SEARCH, new ArrayList<Layout.Rect>());
        assertEquals(0.0, spot.x, EPS);
        assertEquals(0.0, spot.y, EPS);
    }

    @Test
    public void snapRoundsToWholeCellsAndStaysInside() {
        Layout.Rect s = Layout.snap(new Layout.Rect(0.26, 0.04, 0.49, 0.2));
        assertEquals(3.0 / 12, s.x, EPS);
        assertEquals(1.0 / 24, s.y, EPS);
        assertEquals(6.0 / 12, s.w, EPS);
        assertEquals(5.0 / 24, s.h, EPS);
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
        double[] r = Layout.clampPx(Layout.Widget.CLOCK, 700, 580, 50, 40, 800, 600);
        assertEquals(220, r[2], EPS);
        assertEquals(110, r[3], EPS);
        assertEquals(800 - 220, r[0], EPS);
        assertEquals(600 - 110, r[1], EPS);
    }

    @Test
    public void tinyWindowFillsTheStageInsteadOfGrowingPastIt() {
        double[] r = Layout.clampPx(Layout.Widget.BOOKMARKS, 0, 0, 900, 900, 200, 120);
        assertEquals(200, r[2], EPS);
        assertEquals(120, r[3], EPS);
    }

    @Test
    public void encodeThenDecodeKeepsPresenceAndPositions() {
        Layout l = Layout.defaults()
                .remove(Layout.Widget.BOOKMARKS)
                .with(Layout.Widget.SEARCH, new Layout.Rect(0.5, 0.5, 0.25, 0.1));
        Layout back = Layout.decode(l.encode());
        assertFalse(back.isPresent(Layout.Widget.BOOKMARKS));
        for (Layout.Widget w : l.present()) {
            assertEquals(l.get(w), back.get(w));
        }
        assertEquals(l.isSnapToGrid(), back.isSnapToGrid());
    }

    @Test
    public void noSavedLayoutGivesTheDefaultPage() {
        Layout l = Layout.decode(new HashMap<String, String>());
        assertEquals(4, l.present().size());
    }

    @Test
    public void badStoredRectanglesFallBackToTheDefaultCellOfThatWidget() {
        Map<String, String> in = new HashMap<>();
        in.put("layout.set", "1");
        in.put("widget.CLOCK", "not,a,number,here");
        in.put("widget.SEARCH", "0.1,0.2");
        in.put("widget.ASLEEP", "NaN,0,0.5,0.5");
        Layout l = Layout.decode(in);
        assertEquals(Layout.defaults().get(Layout.Widget.CLOCK), l.get(Layout.Widget.CLOCK));
        assertEquals(Layout.defaults().get(Layout.Widget.SEARCH), l.get(Layout.Widget.SEARCH));
        assertEquals(Layout.defaults().get(Layout.Widget.ASLEEP), l.get(Layout.Widget.ASLEEP));
        // Widgets with no key are off the page.
        assertFalse(l.isPresent(Layout.Widget.BOOKMARKS));
    }

    @Test
    public void freeModeKeepsExactFractions() {
        Layout free = Layout.defaults().withMode(false)
                .with(Layout.Widget.CLOCK, new Layout.Rect(0.333, 0.1, 0.4, 0.2));
        assertEquals(0.333, free.get(Layout.Widget.CLOCK).x, EPS);
        assertEquals(0.1, free.get(Layout.Widget.CLOCK).y, EPS);
    }

    private static boolean overlaps(Layout.Rect a, Layout.Rect b) {
        double ax = a.x * Layout.COLS, ay = a.y * Layout.ROWS, aw = a.w * Layout.COLS, ah = a.h * Layout.ROWS;
        double bx = b.x * Layout.COLS, by = b.y * Layout.ROWS, bw = b.w * Layout.COLS, bh = b.h * Layout.ROWS;
        return ax < bx + bw - EPS && bx < ax + aw - EPS && ay < by + bh - EPS && by < ay + ah - EPS;
    }
}
