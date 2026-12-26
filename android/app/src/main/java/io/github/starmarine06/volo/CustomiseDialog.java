package io.github.starmarine06.volo;

import android.app.AlertDialog;
import android.content.Context;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.CompoundButton;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;

/** The Customise sheet: preset, mode, accent, sun and stripes, panel opacity, radius, and widget switches. */
final class CustomiseDialog {

    interface Listener {
        void themeChanged(Theme theme);
    }

    // Accent choices: the design's gold and cyan first, then the other presets' accents.
    private static final int[] ACCENTS = {0xffd23f, 0x5ce1ff, 0xc6ff3d, 0xff6b3d, 0xff3ea5, 0x7c5cff};

    private CustomiseDialog() {}

    static void show(Context context, Theme start, Listener listener) {
        final Theme[] current = {start};
        final float density = context.getResources().getDisplayMetrics().density;

        LinearLayout box = new LinearLayout(context);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(density, 20), dp(density, 8), dp(density, 20), dp(density, 8));

        // Presets
        box.addView(heading(context, density, "Preset"));
        LinearLayout presets = row(context, density);
        for (Palette.Preset p : Palette.PRESETS) {
            presets.addView(choice(context, density, p.name, () -> {
                current[0] = current[0].withPreset(p);
                listener.themeChanged(current[0]);
            }));
        }
        box.addView(scrollRow(context, presets));

        // Mode
        box.addView(heading(context, density, "Mode"));
        LinearLayout modes = row(context, density);
        modes.addView(choice(context, density, "Dark", () -> set(listener, current, current[0].withMode(Theme.MODE_DARK))));
        modes.addView(choice(context, density, "Light", () -> set(listener, current, current[0].withMode(Theme.MODE_LIGHT))));
        modes.addView(choice(context, density, "System", () -> set(listener, current, current[0].withMode(Theme.MODE_SYSTEM))));
        box.addView(modes);

        // Accent swatches
        box.addView(heading(context, density, "Accent"));
        LinearLayout swatches = row(context, density);
        for (int colour : ACCENTS) {
            swatches.addView(swatch(context, density, colour,
                    () -> set(listener, current, current[0].withAccent(colour))));
        }
        box.addView(swatches);

        // Wallpaper
        box.addView(heading(context, density, "Wallpaper"));
        box.addView(check(context, "Sun in the sky", current[0].sunOn,
                on -> set(listener, current, current[0].withSun(on))));
        box.addView(check(context, "Dark stripes at the bottom", current[0].stripesOn,
                on -> set(listener, current, current[0].withStripes(on))));

        // Panels
        box.addView(heading(context, density, "Panels"));
        box.addView(slider(context, density, "Panel opacity", 50, 100, current[0].panelAlpha,
                v -> set(listener, current, current[0].withPanelAlpha(v))));
        box.addView(slider(context, density, "Corner radius", 0, 16, current[0].radius,
                v -> set(listener, current, current[0].withRadius(v))));

        // Widgets
        box.addView(heading(context, density, "Show on home"));
        for (Layout.Widget w : Layout.Widget.values()) {
            box.addView(check(context, w.label, current[0].isShown(w),
                    on -> set(listener, current, current[0].withShown(w, on))));
        }

        ScrollView scroll = new ScrollView(context);
        scroll.addView(box);
        new AlertDialog.Builder(context)
                .setTitle("Customise")
                .setView(scroll)
                .setPositiveButton("Done", null)
                .show();
    }

    private static void set(Listener listener, Theme[] current, Theme next) {
        current[0] = next;
        listener.themeChanged(next);
    }

    // ---- small controls ----------------------------------------------------

    private interface Action {
        void run();
    }

    private interface BoolAction {
        void run(boolean value);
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

    private static LinearLayout row(Context context, float density) {
        LinearLayout row = new LinearLayout(context);
        row.setOrientation(LinearLayout.HORIZONTAL);
        return row;
    }

    /** Wraps a row so a long list of presets scrolls sideways instead of wrapping off-screen. */
    private static View scrollRow(Context context, LinearLayout row) {
        android.widget.HorizontalScrollView scroll = new android.widget.HorizontalScrollView(context);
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

    private static CheckBox check(Context context, String label, boolean on, BoolAction action) {
        CheckBox c = new CheckBox(context);
        c.setText(label);
        c.setChecked(on);
        c.setOnCheckedChangeListener((CompoundButton b, boolean checked) -> action.run(checked));
        return c;
    }

    private static LinearLayout slider(Context context, float density, String label, int min, int max,
                                       int value, IntAction action) {
        LinearLayout box = new LinearLayout(context);
        box.setOrientation(LinearLayout.VERTICAL);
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
