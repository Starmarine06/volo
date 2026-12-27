package io.github.starmarine06.volo;

import android.app.AlertDialog;
import android.content.Context;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;


/**
 * The Customise sheet: preset, mode, accent and secondary colour, wallpaper and its dimming, panel opacity,
 * corner radius, and the search engine. Widgets are added and removed from the home page itself.
 */
final class CustomiseDialog {

    /** What the sheet asks the browser to do. */
    interface Host {
        void themeChanged(Theme theme);
        void engineChosen(SearchEngines.Engine engine);
        void barBottomChosen(boolean bottom);
        void blockLevelChosen(BrowseSettings.BlockLevel level);
        /** Opens the system image picker. The callback gets the chosen content URI. */
        void pickWallpaperImage(ImagePicked callback);
    }

    interface ImagePicked {
        void picked(String uri);
    }

    // Quick accent choices: the design's gold and cyan first, then the other presets' accents.
    private static final int[] QUICK_COLOURS = {0xffd23f, 0x5ce1ff, 0xc6ff3d, 0xff6b3d, 0xff3ea5, 0x7c5cff};

    private CustomiseDialog() {}

    static void show(Context context, Theme start, BrowseSettings browse, Host host) {
        final Theme[] current = {start};
        final float density = context.getResources().getDisplayMetrics().density;

        LinearLayout box = new LinearLayout(context);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(density, 20), dp(density, 8), dp(density, 20), dp(density, 8));

        // Preset
        box.addView(heading(context, density, "Preset"));
        LinearLayout presets = row(context);
        for (Palette.Preset p : Palette.PRESETS) {
            Button b = choice(context, density, p.name, () -> {
                current[0] = current[0].withPreset(p);
                host.themeChanged(current[0]);
            });
            presets.addView(b);
        }
        box.addView(scrollRow(context, presets));

        // Mode
        box.addView(heading(context, density, "Mode"));
        LinearLayout modes = row(context);
        modes.addView(choice(context, density, "Dark", () -> set(host, current, current[0].withMode(Theme.MODE_DARK))));
        modes.addView(choice(context, density, "Light", () -> set(host, current, current[0].withMode(Theme.MODE_LIGHT))));
        modes.addView(choice(context, density, "System", () -> set(host, current, current[0].withMode(Theme.MODE_SYSTEM))));
        box.addView(modes);

        // Colours
        box.addView(heading(context, density, "Accent colour"));
        box.addView(colourRow(context, density, host, current, true));
        box.addView(heading(context, density, "Secondary colour"));
        box.addView(colourRow(context, density, host, current, false));

        // Wallpaper
        box.addView(heading(context, density, "Wallpaper"));
        LinearLayout walls = row(context);
        for (Theme.WallpaperKind kind : Theme.WallpaperKind.values()) {
            if (kind == Theme.WallpaperKind.CUSTOM) {
                continue;
            }
            Button b = choice(context, density, kind.label, () -> set(host, current, current[0].withWallpaper(kind)));
            walls.addView(b);
        }
        Button image = choice(context, density, Theme.WallpaperKind.CUSTOM.label, () ->
                host.pickWallpaperImage(uri -> set(host, current, current[0].withCustomWallpaper(uri))));
        walls.addView(image);
        box.addView(scrollRow(context, walls));
        box.addView(slider(context, density, "Dim the wallpaper", 0, 80, current[0].wallpaperDim,
                v -> set(host, current, current[0].withWallpaperDim(v))));

        // Panels
        box.addView(heading(context, density, "Panels"));
        box.addView(slider(context, density, "Panel opacity", 50, 100, current[0].panelAlpha,
                v -> set(host, current, current[0].withPanelAlpha(v))));
        box.addView(slider(context, density, "Corner radius", 0, 16, current[0].radius,
                v -> set(host, current, current[0].withRadius(v))));

        // Browsing: toolbar position (one-handed use) and tracking protection
        box.addView(heading(context, density, "Toolbar position: " + (browse.barBottom ? "Bottom" : "Top")));
        LinearLayout bars = row(context);
        bars.addView(choice(context, density, "Top", () -> host.barBottomChosen(false)));
        bars.addView(choice(context, density, "Bottom (one-handed)", () -> host.barBottomChosen(true)));
        box.addView(scrollRow(context, bars));
        box.addView(heading(context, density, "Ad and tracker blocking: " + browse.blockLevel.label));
        LinearLayout blocks = row(context);
        for (BrowseSettings.BlockLevel level : BrowseSettings.BlockLevel.values()) {
            blocks.addView(choice(context, density, level.label, () -> host.blockLevelChosen(level)));
        }
        box.addView(scrollRow(context, blocks));

        // Search engine
        box.addView(heading(context, density, "Search engine"));
        LinearLayout engines = row(context);
        for (SearchEngines.Engine e : SearchEngines.ALL) {
            Button b = choice(context, density, e.name, () -> {
                host.engineChosen(e);
            });
            engines.addView(b);
        }
        box.addView(scrollRow(context, engines));

        TextView note = new TextView(context);
        note.setText("Add, remove, move and resize widgets with Edit layout on the home page.");
        note.setTextSize(12);
        note.setPadding(0, dp(density, 12), 0, 0);
        box.addView(note);

        ScrollView scroll = new ScrollView(context);
        scroll.addView(box);
        new AlertDialog.Builder(context)
                .setTitle("Customise")
                .setView(scroll)
                .setPositiveButton("Done", null)
                .show();
    }

    private static void set(Host host, Theme[] current, Theme next) {
        current[0] = next;
        host.themeChanged(next);
    }

    /** Accent or secondary: quick swatches, plus a full colour picker. */
    private static View colourRow(Context context, float density, Host host, Theme[] current, boolean accent) {
        LinearLayout column = new LinearLayout(context);
        column.setOrientation(LinearLayout.VERTICAL);
        LinearLayout swatches = row(context);
        for (int colour : QUICK_COLOURS) {
            swatches.addView(swatch(context, density, colour, () -> {
                set(host, current, accent ? current[0].withAccent(colour) : current[0].withSecondary(colour));
            }));
        }
        column.addView(scrollRow(context, swatches));
        Button custom = choice(context, density, "Pick a colour", () -> {
            int start = accent ? current[0].accent : current[0].secondary;
            ColorPicker.show(context, accent ? "Accent colour" : "Secondary colour", start, rgb ->
                    set(host, current, accent ? current[0].withAccent(rgb) : current[0].withSecondary(rgb)));
        });
        column.addView(custom);
        return column;
    }

    // ---- small controls ----------------------------------------------------

    private interface Action {
        void run();
    }

    private interface IntAction {
        void run(int value);
    }

    private static TextView heading(Context context, float density, String label) {
        TextView t = new TextView(context);
        t.setText(label);
        t.setTextSize(13);
        t.setTypeface(null, android.graphics.Typeface.BOLD);
        t.setPadding(0, dp(density, 16), 0, dp(density, 6));
        return t;
    }

    private static LinearLayout row(Context context) {
        LinearLayout row = new LinearLayout(context);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        return row;
    }

    /** Lets a long row of choices scroll sideways instead of running off the sheet. */
    private static View scrollRow(Context context, LinearLayout row) {
        HorizontalScrollView scroll = new HorizontalScrollView(context);
        scroll.setHorizontalScrollBarEnabled(false);
        scroll.addView(row);
        return scroll;
    }

    private static Button choice(Context context, float density, String label, Action action) {
        Button b = new Button(context);
        b.setAllCaps(false);
        b.setText(label);
        b.setOnClickListener(v -> action.run());
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.setMargins(0, 0, dp(density, 6), 0);
        b.setLayoutParams(lp);
        return b;
    }

    private static View swatch(Context context, float density, int colour, Action action) {
        View v = new View(context);
        GradientDrawable d = new GradientDrawable();
        d.setShape(GradientDrawable.OVAL);
        d.setColor(0xff000000 | colour);
        v.setBackground(d);
        v.setOnClickListener(x -> action.run());
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(density, 36), dp(density, 36));
        lp.setMargins(0, 0, dp(density, 10), 0);
        v.setLayoutParams(lp);
        return v;
    }

    private static LinearLayout slider(Context context, float density, String label, int min, int max,
                                       int value, IntAction action) {
        LinearLayout box = new LinearLayout(context);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(0, dp(density, 6), 0, 0);
        TextView caption = new TextView(context);
        caption.setText(label + ": " + value);
        box.addView(caption);
        SeekBar bar = new SeekBar(context);
        bar.setMax(max - min);
        bar.setProgress(value - min);
        bar.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar s, int progress, boolean fromUser) {
                if (fromUser) {
                    caption.setText(label + ": " + (progress + min));
                    action.run(progress + min);
                }
            }

            @Override
            public void onStartTrackingTouch(SeekBar s) {
            }

            @Override
            public void onStopTrackingTouch(SeekBar s) {
            }
        });
        box.addView(bar);
        return box;
    }

    private static int dp(float density, int value) {
        return Math.round(value * density);
    }
}
