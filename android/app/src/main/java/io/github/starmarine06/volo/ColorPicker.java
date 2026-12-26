package io.github.starmarine06.volo;

import android.app.AlertDialog;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.drawable.GradientDrawable;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.MotionEvent;
import android.view.View;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;

/** A colour picker: a saturation and brightness square, a hue bar, and a hex field. */
final class ColorPicker {

    /** Receives the colour the user confirmed. */
    interface Callback {
        void picked(int rgb);
    }

    private ColorPicker() {}

    static void show(Context context, String title, int initial, Callback callback) {
        float density = context.getResources().getDisplayMetrics().density;
        LinearLayout box = new LinearLayout(context);
        box.setOrientation(LinearLayout.VERTICAL);
        int pad = Math.round(16 * density);
        box.setPadding(pad, pad, pad, 0);

        final View preview = new View(context);
        final EditText hex = new EditText(context);
        final int[] current = {initial};

        PickerView picker = new PickerView(context);
        picker.setColor(initial);
        picker.setOnChange(rgb -> {
            current[0] = rgb;
            preview.setBackground(swatch(rgb, density));
            if (!hex.hasFocus()) {
                hex.setText(ColorSpace.toHex(rgb));
            }
        });
        box.addView(picker, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT,
                Math.round(230 * density)));

        LinearLayout row = new LinearLayout(context);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(android.view.Gravity.CENTER_VERTICAL);
        preview.setBackground(swatch(initial, density));
        row.addView(preview, new LinearLayout.LayoutParams(Math.round(44 * density), Math.round(44 * density)));
        hex.setText(ColorSpace.toHex(initial));
        hex.setSingleLine(true);
        hex.setHint("#rrggbb");
        hex.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {
            }

            @Override
            public void onTextChanged(CharSequence s, int start, int before, int count) {
            }

            @Override
            public void afterTextChanged(Editable s) {
                if (!hex.hasFocus()) {
                    return;
                }
                int rgb = ColorSpace.parseHex(s.toString());
                if (rgb >= 0) {
                    current[0] = rgb;
                    picker.setColor(rgb);
                    preview.setBackground(swatch(rgb, density));
                }
            }
        });
        LinearLayout.LayoutParams hexParams = new LinearLayout.LayoutParams(0,
                LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        hexParams.leftMargin = Math.round(12 * density);
        row.addView(hex, hexParams);
        box.addView(row);

        TextView note = new TextView(context);
        note.setText("Drag in the square for brightness and strength, the bar for hue, or type a hex value.");
        note.setTextSize(12);
        box.addView(note);

        new AlertDialog.Builder(context)
                .setTitle(title)
                .setView(box)
                .setPositiveButton("Use colour", (d, which) -> callback.picked(current[0]))
                .setNegativeButton("Cancel", null)
                .show();
    }

    private static GradientDrawable swatch(int rgb, float density) {
        GradientDrawable d = new GradientDrawable();
        d.setShape(GradientDrawable.RECTANGLE);
        d.setCornerRadius(8 * density);
        d.setColor(0xff000000 | rgb);
        d.setStroke(Math.round(density), Color.argb(90, 128, 128, 128));
        return d;
    }

    /** Saturation and brightness square on top, hue bar underneath. Tracks touch and reports changes. */
    static final class PickerView extends View {

        interface Listener {
            void changed(int rgb);
        }

        private static final float BAR_FRACTION = 0.14f;
        private static final float GAP_FRACTION = 0.06f;

        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint ring = new Paint(Paint.ANTI_ALIAS_FLAG);
        private float hue;
        private float sat = 1f;
        private float val = 1f;
        private Listener listener;

        PickerView(Context context) {
            super(context);
            ring.setStyle(Paint.Style.STROKE);
            ring.setStrokeWidth(3 * context.getResources().getDisplayMetrics().density);
            ring.setColor(Color.WHITE);
        }

        void setOnChange(Listener l) {
            listener = l;
        }

        void setColor(int rgb) {
            float[] hsv = ColorSpace.rgbToHsv(rgb);
            hue = hsv[0];
            sat = hsv[1];
            val = hsv[2];
            invalidate();
        }

        int color() {
            return ColorSpace.hsvToRgb(hue, sat, val);
        }

        private RectF square() {
            float bar = getHeight() * BAR_FRACTION;
            float gap = getHeight() * GAP_FRACTION;
            return new RectF(0, 0, getWidth(), getHeight() - bar - gap);
        }

        private RectF hueBar() {
            float bar = getHeight() * BAR_FRACTION;
            float top = getHeight() - bar;
            return new RectF(0, top, getWidth(), getHeight());
        }

        @Override
        protected void onDraw(Canvas canvas) {
            if (getWidth() == 0 || getHeight() == 0) {
                return;
            }
            RectF sq = square();
            int pure = ColorSpace.hsvToRgb(hue, 1f, 1f);
            // Left to right: white to the pure hue. Top to bottom: transparent to black.
            paint.setShader(new LinearGradient(sq.left, 0, sq.right, 0, 0xffffffff, 0xff000000 | pure,
                    Shader.TileMode.CLAMP));
            canvas.drawRect(sq, paint);
            int[] stops = new int[] {0x00000000, 0xff000000};
            paint.setShader(new LinearGradient(0, sq.top, 0, sq.bottom, stops, null, Shader.TileMode.CLAMP));
            canvas.drawRect(sq, paint);

            RectF hb = hueBar();
            int[] hues = new int[7];
            for (int i = 0; i < hues.length; i++) {
                hues[i] = 0xff000000 | ColorSpace.hsvToRgb(i * 60f, 1f, 1f);
            }
            paint.setShader(new LinearGradient(hb.left, 0, hb.right, 0, hues, null, Shader.TileMode.CLAMP));
            canvas.drawRect(hb, paint);
            paint.setShader(null);

            float cx = sq.left + sat * sq.width();
            float cy = sq.top + (1f - val) * sq.height();
            canvas.drawCircle(cx, cy, 9 * getResources().getDisplayMetrics().density, ring);
            float hx = hb.left + hue / 360f * hb.width();
            canvas.drawRect(hx - 2, hb.top - 2, hx + 2, hb.bottom + 2, ring);
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            int action = e.getActionMasked();
            if (action != MotionEvent.ACTION_DOWN && action != MotionEvent.ACTION_MOVE) {
                return true;
            }
            RectF sq = square();
            RectF hb = hueBar();
            float x = Math.max(0, Math.min(getWidth(), e.getX()));
            if (e.getY() >= hb.top - 4 * getResources().getDisplayMetrics().density) {
                hue = Math.max(0, Math.min(360f, x / getWidth() * 360f));
            } else {
                sat = Math.max(0, Math.min(1f, (x - sq.left) / sq.width()));
                val = Math.max(0, Math.min(1f, 1f - (e.getY() - sq.top) / sq.height()));
            }
            invalidate();
            if (listener != null) {
                listener.changed(color());
            }
            return true;
        }
    }
}
