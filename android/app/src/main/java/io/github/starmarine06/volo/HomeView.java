package io.github.starmarine06.volo;

import android.app.AlertDialog;
import android.content.Context;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.HorizontalScrollView;

import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Calendar;
import java.util.Date;
import java.util.EnumMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * The new-tab home page. Widgets are placed from the saved Layout and can be added, removed, dragged and
 * resized in edit mode. Colours and wallpaper come from the Theme. Built as native views, not a web page.
 */
final class HomeView extends FrameLayout {

    /** What the home page asks the browser to do. */
    interface Host {
        /** Opens a typed address or search in the current tab, using the current engine. */
        void navigate(String typedOrUrl);
        /** Opens the Customise sheet. */
        void openCustomise();
        /** A sleeping tab was tapped: wake it in a new tab. */
        void wake(String url);
        /** The user picked a search engine on the home page. */
        void engineChosen(SearchEngines.Engine engine);
    }

    /** A bookmark or a sleeping tab. */
    static final class Item {
        final String url;
        final String title;

        Item(String url, String title) {
            this.url = url;
            this.title = title == null || title.isEmpty() ? url : title;
        }
    }

    private static final int INSET_DP = 24;
    private static final int HEADER_DP = 52;
    private static final int GRIP_DP = 16;
    private static final int MAX_BOOKMARKS = 12;

    private final Host host;
    private final float density;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Wallpaper wallpaper;
    private final Map<Layout.Widget, FrameLayout> cells = new EnumMap<>(Layout.Widget.class);
    private final Map<Layout.Widget, View> overlays = new EnumMap<>(Layout.Widget.class);

    private Theme theme = Theme.defaults();
    private Layout layout = Layout.defaults();
    private SearchEngines.Engine engine = SearchEngines.DUCKDUCKGO;
    private Palette.Colors colors;
    private Bitmap wallpaperImage;
    private boolean editing;

    private List<Item> bookmarks = new ArrayList<>();
    private List<Item> asleep = new ArrayList<>();

    private TextView timeView;
    private TextView dateView;
    private EditText searchField;
    private Button engineButton;
    private LinearLayout asleepRow;
    private TextView asleepTitle;
    private LinearLayout bookmarkList;
    private TextView bookmarkTitle;
    private LinearLayout editBar;
    private Button freeButton;
    private Button snapButton;
    private Button editButton;

    private final Runnable clockTick = new Runnable() {
        @Override
        public void run() {
            updateClock();
            long untilNextMinute = 60_000 - (System.currentTimeMillis() % 60_000) + 20;
            handler.postDelayed(this, untilNextMinute);
        }
    };

    HomeView(Context context, Host host) {
        super(context);
        this.host = host;
        this.density = context.getResources().getDisplayMetrics().density;
        this.wallpaper = new Wallpaper(density);
        setBackground(wallpaper);
        buildWidgets();
        buildHeader();
        buildEditBar();
        applyTheme();
    }

    // ---- public API -------------------------------------------------------

    void setTheme(Theme t) {
        theme = t;
        applyTheme();
    }

    void setLayout(Layout l) {
        layout = l;
        refreshVisibility();
        placeAll();
    }

    void setEngine(SearchEngines.Engine e) {
        engine = e;
        if (engineButton != null) {
            engineButton.setText(e.name);
            searchField.setHint("Search " + e.name + " or enter address");
        }
    }

    /** The decoded user image for the CUSTOM wallpaper. Null when there is none. */
    void setWallpaperImage(Bitmap image) {
        wallpaperImage = image;
        applyTheme();
    }

    void setData(List<Item> marks, List<Item> sleeping) {
        bookmarks = marks;
        asleep = sleeping;
        fillAsleep();
        fillBookmarks();
    }

    /** Starts the clock. Call when the page is shown; pair with stopClock(). */
    void startClock() {
        handler.removeCallbacks(clockTick);
        clockTick.run();
    }

    void stopClock() {
        handler.removeCallbacks(clockTick);
    }

    // ---- layout -----------------------------------------------------------

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        super.onSizeChanged(w, h, oldw, oldh);
        placeAll();
    }

    private int stageLeft() {
        return dp(INSET_DP);
    }

    private int stageTop() {
        return dp(HEADER_DP);
    }

    private int stageW() {
        return Math.max(1, getWidth() - 2 * dp(INSET_DP));
    }

    private int stageH() {
        return Math.max(1, getHeight() - dp(HEADER_DP) - dp(INSET_DP));
    }

    private void placeAll() {
        if (getWidth() == 0) {
            return;
        }
        for (Layout.Widget w : layout.present()) {
            place(w, pixelRect(w));
        }
    }

    private double[] pixelRect(Layout.Widget w) {
        Layout.Rect f = layout.get(w);
        double sw = stageW(), sh = stageH();
        return Layout.clampPx(w, f.x * sw, f.y * sh, f.w * sw, f.h * sh, sw, sh);
    }

    private void place(Layout.Widget w, double[] r) {
        FrameLayout cell = cells.get(w);
        LayoutParams lp = (LayoutParams) cell.getLayoutParams();
        lp.leftMargin = stageLeft() + (int) Math.round(r[0]);
        lp.topMargin = stageTop() + (int) Math.round(r[1]);
        lp.width = (int) Math.round(r[2]);
        lp.height = (int) Math.round(r[3]);
        lp.gravity = Gravity.TOP | Gravity.START;
        cell.setLayoutParams(lp);
    }

    /** Pixel coordinates to fractions of the stage, then stored in the layout. */
    private void commit(Layout.Widget w, double[] r) {
        double sw = stageW(), sh = stageH();
        layout = layout.with(w, new Layout.Rect(r[0] / sw, r[1] / sh, r[2] / sw, r[3] / sh));
        place(w, pixelRect(w));
        save();
    }

    private void save() {
        Settings.save(getContext(), theme, layout);
    }

    // ---- widgets ----------------------------------------------------------

    private void buildWidgets() {
        for (Layout.Widget w : Layout.Widget.values()) {
            FrameLayout cell = new FrameLayout(getContext());
            cells.put(w, cell);
            cell.addView(bodyFor(w), new FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
            addView(cell, new LayoutParams(0, 0));
        }
    }

    private View bodyFor(Layout.Widget w) {
        switch (w) {
            case CLOCK:
                return clockBody();
            case SEARCH:
                return searchBody();
            case BOOKMARKS:
                return bookmarksBody();
            case ASLEEP:
                return asleepBody();
            default:
                throw new IllegalStateException(w.name());
        }
    }

    private View clockBody() {
        LinearLayout box = new LinearLayout(getContext());
        box.setOrientation(LinearLayout.VERTICAL);
        box.setGravity(Gravity.CENTER);
        timeView = text(56, true);
        timeView.setGravity(Gravity.CENTER);
        dateView = text(15, false);
        dateView.setGravity(Gravity.CENTER);
        box.addView(timeView, wrap());
        box.addView(dateView, wrap());
        return box;
    }

    private View searchBody() {
        LinearLayout row = new LinearLayout(getContext());
        row.setGravity(Gravity.CENTER_VERTICAL);
        searchField = new EditText(getContext());
        searchField.setSingleLine(true);
        searchField.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        searchField.setImeOptions(EditorInfo.IME_ACTION_GO);
        searchField.setBackground(null);
        searchField.setPadding(dp(14), 0, dp(8), 0);
        searchField.setOnEditorActionListener((v, actionId, event) -> {
            if (actionId == EditorInfo.IME_ACTION_GO || actionId == EditorInfo.IME_ACTION_DONE) {
                host.navigate(searchField.getText().toString());
                return true;
            }
            return false;
        });
        row.addView(searchField, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));

        engineButton = new Button(getContext());
        engineButton.setAllCaps(false);
        engineButton.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        engineButton.setSingleLine(true);
        engineButton.setEllipsize(TextUtils.TruncateAt.END);
        engineButton.setMaxWidth(dp(150));
        engineButton.setBackground(round(0x00000000, dp(14)));
        engineButton.setOnClickListener(v -> chooseEngine());
        row.addView(engineButton, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        return row;
    }

    /** Quick engine switch from the search bar. */
    private void chooseEngine() {
        String[] names = new String[SearchEngines.ALL.length];
        int checked = 0;
        for (int i = 0; i < names.length; i++) {
            names[i] = SearchEngines.ALL[i].name;
            if (SearchEngines.ALL[i].id.equals(engine.id)) {
                checked = i;
            }
        }
        new AlertDialog.Builder(getContext())
                .setTitle("Search with")
                .setSingleChoiceItems(names, checked, (dialog, which) -> {
                    dialog.dismiss();
                    host.engineChosen(SearchEngines.ALL[which]);
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    private View bookmarksBody() {
        LinearLayout box = new LinearLayout(getContext());
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(14), dp(12), dp(14), dp(12));
        bookmarkTitle = sectionTitle("Bookmarks");
        box.addView(bookmarkTitle, wrap());
        bookmarkList = new LinearLayout(getContext());
        bookmarkList.setOrientation(LinearLayout.VERTICAL);
        ScrollView scroll = new ScrollView(getContext());
        scroll.addView(bookmarkList);
        box.addView(scroll, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        return box;
    }

    private View asleepBody() {
        LinearLayout box = new LinearLayout(getContext());
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(14), dp(12), dp(14), dp(12));
        asleepTitle = sectionTitle("Asleep tabs");
        box.addView(asleepTitle, wrap());
        HorizontalScrollView scroll = new HorizontalScrollView(getContext());
        scroll.setHorizontalScrollBarEnabled(false);
        asleepRow = new LinearLayout(getContext());
        asleepRow.setGravity(Gravity.CENTER_VERTICAL);
        scroll.addView(asleepRow);
        box.addView(scroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        return box;
    }

    private void fillAsleep() {
        if (asleepRow == null) {
            return;
        }
        asleepRow.removeAllViews();
        if (asleep.isEmpty()) {
            asleepTitle.setText("Asleep tabs");
            TextView none = text(13, false);
            none.setText("No sleeping tabs. Long-press a tab to put it to sleep.");
            asleepRow.addView(none, wrap());
            return;
        }
        asleepTitle.setText(asleep.size() + " asleep. Open one to wake it.");
        for (Item item : asleep) {
            TextView chip = text(13, false);
            chip.setText(item.title);
            chip.setSingleLine(true);
            chip.setEllipsize(TextUtils.TruncateAt.END);
            chip.setMaxWidth(dp(200));
            chip.setGravity(Gravity.CENTER_VERTICAL);
            chip.setPadding(dp(14), 0, dp(14), 0);
            chip.setBackground(round(colors == null ? 0xff18295e : colors.card, dp(17)));
            chip.setOnClickListener(v -> host.wake(item.url));
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(34));
            lp.setMargins(0, 0, dp(8), 0);
            asleepRow.addView(chip, lp);
        }
    }

    private void fillBookmarks() {
        if (bookmarkList == null) {
            return;
        }
        bookmarkList.removeAllViews();
        bookmarkTitle.setText(bookmarks.isEmpty() ? "Bookmarks" : "Bookmarks (" + bookmarks.size() + ")");
        if (bookmarks.isEmpty()) {
            TextView none = text(13, false);
            none.setText("No bookmarks yet. Press Save in the address bar to keep a page.");
            bookmarkList.addView(none, wrap());
            return;
        }
        for (Item item : bookmarks.subList(0, Math.min(MAX_BOOKMARKS, bookmarks.size()))) {
            TextView row = text(14, false);
            row.setText(item.title);
            row.setSingleLine(true);
            row.setEllipsize(TextUtils.TruncateAt.END);
            row.setPadding(dp(6), dp(8), dp(6), dp(8));
            row.setOnClickListener(v -> host.navigate(item.url));
            bookmarkList.addView(row, new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        }
    }

    /** Shows the cells of widgets on the page, and hides the rest. */
    private void refreshVisibility() {
        for (Layout.Widget w : Layout.Widget.values()) {
            boolean on = layout.isPresent(w);
            cells.get(w).setVisibility(on ? VISIBLE : GONE);
            View overlay = overlays.get(w);
            if (overlay != null) {
                overlay.setVisibility(on ? VISIBLE : GONE);
            }
        }
    }

    // ---- header, edit bar, add and remove ---------------------------------

    private void buildHeader() {
        LinearLayout header = new LinearLayout(getContext());
        header.setGravity(Gravity.CENTER_VERTICAL);
        editButton = pill("Edit layout", v -> setEditing(!editing));
        header.addView(editButton, wrap());
        header.addView(pill("Customise", v -> host.openCustomise()), wrap());
        LayoutParams lp = new LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.gravity = Gravity.TOP | Gravity.END;
        lp.topMargin = dp(10);
        lp.rightMargin = dp(18);
        addView(header, lp);
    }

    private void buildEditBar() {
        editBar = new LinearLayout(getContext());
        editBar.setGravity(Gravity.CENTER_VERTICAL);
        editBar.setVisibility(GONE);
        freeButton = pill("Free", v -> setSnap(false));
        snapButton = pill("Snap grid", v -> setSnap(true));
        editBar.addView(freeButton, wrap());
        editBar.addView(snapButton, wrap());
        editBar.addView(pill("Add widget", v -> chooseWidgetToAdd()), wrap());
        editBar.addView(pill("Reset layout", v -> resetLayout()), wrap());
        editBar.addView(pill("Done", v -> setEditing(false)), wrap());
        LayoutParams lp = new LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.gravity = Gravity.TOP | Gravity.START;
        lp.topMargin = dp(10);
        lp.leftMargin = dp(18);
        addView(editBar, lp);
    }

    private void setEditing(boolean on) {
        editing = on;
        editBar.setVisibility(on ? VISIBLE : GONE);
        editButton.setText(on ? "Editing" : "Edit layout");
        for (Layout.Widget w : Layout.Widget.values()) {
            if (on) {
                addEditOverlay(w);
            } else {
                removeEditOverlay(w);
            }
            styleCell(w);
        }
        refreshEditBar();
    }

    private void setSnap(boolean grid) {
        layout = layout.withMode(grid);
        save();
        placeAll();
        refreshEditBar();
    }

    private void resetLayout() {
        Settings.resetLayout(getContext());
        layout = Layout.defaults();
        save();
        refreshVisibility();
        placeAll();
        refreshEditBar();
    }

    private void chooseWidgetToAdd() {
        List<Layout.Widget> missing = new ArrayList<>();
        for (Layout.Widget w : Layout.Widget.values()) {
            if (!layout.isPresent(w)) {
                missing.add(w);
            }
        }
        if (missing.isEmpty()) {
            new AlertDialog.Builder(getContext())
                    .setMessage("Every widget is already on the page.")
                    .setPositiveButton("OK", null)
                    .show();
            return;
        }
        String[] labels = new String[missing.size()];
        for (int i = 0; i < labels.length; i++) {
            labels[i] = missing.get(i).label;
        }
        new AlertDialog.Builder(getContext())
                .setTitle("Add widget")
                .setItems(labels, (dialog, which) -> {
                    layout = layout.add(missing.get(which));
                    save();
                    refreshVisibility();
                    placeAll();
                    if (!editing) {
                        setEditing(true);
                    }
                })
                .setNegativeButton("Cancel", null)
                .show();
    }

    private void removeWidget(Layout.Widget w) {
        layout = layout.remove(w);
        save();
        refreshVisibility();
    }

    private void refreshEditBar() {
        freeButton.setAlpha(layout.isSnapToGrid() ? 0.6f : 1f);
        snapButton.setAlpha(layout.isSnapToGrid() ? 1f : 0.6f);
    }

    /**
     * In edit mode each widget gets a transparent layer that takes the drag, a grip that resizes it,
     * and a remove button in the top corner.
     */
    private void addEditOverlay(Layout.Widget w) {
        if (overlays.containsKey(w)) {
            return;
        }
        FrameLayout cell = cells.get(w);
        FrameLayout layer = new FrameLayout(getContext());
        layer.setOnTouchListener(new Gesture(w, false));
        cell.addView(layer, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        View grip = new View(getContext());
        grip.setBackground(gripDrawable());
        grip.setOnTouchListener(new Gesture(w, true));
        FrameLayout.LayoutParams gp = new FrameLayout.LayoutParams(dp(GRIP_DP), dp(GRIP_DP));
        gp.gravity = Gravity.BOTTOM | Gravity.END;
        cell.addView(grip, gp);

        Button remove = new Button(getContext());
        remove.setText("x");
        remove.setAllCaps(false);
        remove.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        remove.setMinWidth(0);
        remove.setMinimumWidth(0);
        remove.setMinHeight(0);
        remove.setMinimumHeight(0);
        remove.setPadding(dp(8), 0, dp(8), 0);
        remove.setTextColor(colors == null ? Color.WHITE : colors.text);
        remove.setBackground(round(colors == null ? 0xff16275a : colors.card, dp(12)));
        remove.setOnClickListener(v -> removeWidget(w));
        FrameLayout.LayoutParams rp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, dp(26));
        rp.gravity = Gravity.TOP | Gravity.END;
        rp.setMargins(0, dp(6), dp(6), 0);
        cell.addView(remove, rp);

        overlays.put(w, layer);
        layer.setTag(new View[] {grip, remove});
    }

    private void removeEditOverlay(Layout.Widget w) {
        View layer = overlays.remove(w);
        if (layer == null) {
            return;
        }
        FrameLayout cell = cells.get(w);
        Object extras = layer.getTag();
        if (extras instanceof View[]) {
            for (View v : (View[]) extras) {
                cell.removeView(v);
            }
        }
        cell.removeView(layer);
    }

    private GradientDrawable gripDrawable() {
        GradientDrawable d = new GradientDrawable();
        d.setColor(Color.TRANSPARENT);
        d.setStroke(dp(2), colors == null ? 0xffffd23f : colors.accent);
        return d;
    }

    /** Drags a widget by its body, or resizes it from the grip. */
    private final class Gesture implements View.OnTouchListener {
        private final Layout.Widget widget;
        private final boolean resize;
        private float startX;
        private float startY;
        private double[] origin;
        private double[] current;

        Gesture(Layout.Widget widget, boolean resize) {
            this.widget = widget;
            this.resize = resize;
        }

        @Override
        public boolean onTouch(View v, MotionEvent e) {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    startX = e.getRawX();
                    startY = e.getRawY();
                    origin = pixelRect(widget);
                    current = origin;
                    return true;
                case MotionEvent.ACTION_MOVE: {
                    double dx = e.getRawX() - startX;
                    double dy = e.getRawY() - startY;
                    double sw = stageW(), sh = stageH();
                    current = resize
                            ? Layout.clampPx(widget, origin[0], origin[1], origin[2] + dx, origin[3] + dy, sw, sh)
                            : Layout.clampPx(widget, origin[0] + dx, origin[1] + dy, origin[2], origin[3], sw, sh);
                    place(widget, current);
                    return true;
                }
                case MotionEvent.ACTION_UP:
                    commit(widget, current);
                    return true;
                case MotionEvent.ACTION_CANCEL:
                    place(widget, pixelRect(widget));
                    return true;
                default:
                    return false;
            }
        }
    }

    // ---- theme ------------------------------------------------------------

    private void applyTheme() {
        boolean dark = Theme.MODE_DARK.equals(theme.mode)
                || (Theme.MODE_SYSTEM.equals(theme.mode) && isNightMode());
        colors = Palette.derive(theme.preset(), dark, theme.accent, theme.secondary);
        wallpaper.update(colors, theme.wallpaper, theme.wallpaperDim, wallpaperImage);
        for (Layout.Widget w : Layout.Widget.values()) {
            styleCell(w);
        }
        if (timeView != null) {
            timeView.setTextColor(colors.text);
            dateView.setTextColor(colors.dim);
        }
        if (searchField != null) {
            searchField.setTextColor(colors.text);
            searchField.setHintTextColor(colors.dim);
            engineButton.setTextColor(colors.accentText);
        }
        if (editBar != null) {
            editBar.setBackground(round(colors.card, dp(20)));
        }
        fillAsleep();
        fillBookmarks();
    }

    private boolean isNightMode() {
        int mode = getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
        return mode == Configuration.UI_MODE_NIGHT_YES;
    }

    /** Panel behind each widget. The clock sits on the wallpaper with no panel. */
    private void styleCell(Layout.Widget w) {
        FrameLayout cell = cells.get(w);
        if (cell == null || colors == null) {
            return;
        }
        int alpha = (theme.panelAlpha * 255 / 100) << 24;
        GradientDrawable bg = new GradientDrawable();
        bg.setCornerRadius(dp(theme.radius + 4));
        if (w == Layout.Widget.CLOCK) {
            bg.setColor(Color.TRANSPARENT);
        } else {
            bg.setColor(alpha | (colors.card & 0xffffff));
        }
        if (editing) {
            bg.setStroke(dp(1), (colors.accent & 0xffffff) | 0x66000000, dp(6), dp(4));
        }
        cell.setBackground(bg);
    }

    // ---- helpers ----------------------------------------------------------

    private void updateClock() {
        Date date = Calendar.getInstance().getTime();
        timeView.setText(new SimpleDateFormat("HH:mm", Locale.getDefault()).format(date));
        dateView.setText(new SimpleDateFormat("EEEE d MMMM", Locale.getDefault()).format(date));
    }

    private TextView text(int sp, boolean bold) {
        TextView t = new TextView(getContext());
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(colors == null ? Color.WHITE : colors.text);
        if (bold) {
            t.setTypeface(null, android.graphics.Typeface.BOLD);
        }
        return t;
    }

    private TextView sectionTitle(String label) {
        TextView t = text(13, true);
        t.setText(label);
        t.setPadding(dp(4), 0, 0, dp(8));
        return t;
    }

    private Button pill(String label, View.OnClickListener onClick) {
        Button b = new Button(getContext());
        b.setAllCaps(false);
        b.setText(label);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        b.setTextColor(colors == null ? Color.WHITE : colors.text);
        b.setBackground(round(colors == null ? 0xff16275a : colors.card, dp(16)));
        b.setPadding(dp(12), 0, dp(12), 0);
        b.setMinHeight(dp(32));
        b.setMinimumHeight(dp(32));
        b.setOnClickListener(onClick);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(32));
        lp.setMargins(dp(4), 0, dp(4), 0);
        b.setLayoutParams(lp);
        return b;
    }

    private GradientDrawable round(int color, int radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(radius);
        return d;
    }

    private static LinearLayout.LayoutParams wrap() {
        return new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
    }

    private int dp(int value) {
        return Math.round(value * density);
    }
}
