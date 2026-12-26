package io.github.starmarine06.volo;

import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ColorFilter;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.RadialGradient;
import android.graphics.Shader;
import android.graphics.drawable.Drawable;

/**
 * The home page background: the sunset sky with the sun and the darkened stripes at the bottom.
 * It is only ever background. The sun is never a widget and nothing is placed on top of it by this class.
 * Stops match the desktop design: sky 0 to 70 percent, ground after that, the sun at 90 percent across and 20 down.
 */
final class Wallpaper extends Drawable {

    private static final float SUN_X = 0.90f;
    private static final float SUN_Y = 0.20f;
    private static final float SUN_DIAMETER_DP = 280f;
    private static final float STRIPE_HEIGHT = 0.24f;
    private static final float STRIPE_PERIOD_DP = 30f;
    private static final float STRIPE_GAP_DP = 14f;

    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final float density;
    private Palette.Colors colors;
    private boolean sunOn = true;
    private boolean stripesOn = true;

    Wallpaper(float density) {
        this.density = density;
    }

    /** Sets the colours and which decorations are shown. Redraws on the next pass. */
    void update(Palette.Colors palette, boolean sun, boolean stripes) {
        this.colors = palette;
        this.sunOn = sun;
        this.stripesOn = stripes;
        invalidateSelf();
    }

    @Override
    public void draw(Canvas canvas) {
        if (colors == null) {
            return;
        }
        android.graphics.Rect b = getBounds();
        float top = b.top;
        float bottom = b.bottom;
        int[] sky = {colors.skyTop, colors.skyMid, colors.skyLow, colors.glow, colors.ground, colors.ground};
        float[] stops = {0f, 0.30f, 0.48f, 0.62f, 0.70f, 1f};
        paint.setShader(new LinearGradient(0, top, 0, bottom, sky, stops, Shader.TileMode.CLAMP));
        canvas.drawRect(b, paint);

        if (sunOn) {
            float radius = SUN_DIAMETER_DP * density / 2f;
            float cx = b.left + b.width() * SUN_X;
            float cy = top + b.height() * SUN_Y;
            // Edge is the accent pushed toward orange, as sunEdge is in home.html.
            int[] sunColors = {colors.sun, colors.sun, colors.accent,
                    Palette.mix(colors.accent, 0xff6a2b, 0.5)};
            float[] sunStops = {0f, 0.42f, 0.8f, 1f};
            paint.setShader(new RadialGradient(cx, cy, radius, sunColors, sunStops, Shader.TileMode.CLAMP));
            canvas.drawCircle(cx, cy, radius, paint);
        }

        if (stripesOn) {
            float stripeTop = bottom - b.height() * STRIPE_HEIGHT;
            float period = STRIPE_PERIOD_DP * density;
            float gap = STRIPE_GAP_DP * density;
            float band = period - gap;
            paint.setShader(null);
            paint.setColor(0xff000000 | colors.horizon);
            for (float y = stripeTop + gap; y < bottom; y += period) {
                canvas.drawRect(b.left, y, b.right, Math.min(bottom, y + band), paint);
            }
        }
    }

    @Override
    public void setAlpha(int alpha) {
        paint.setAlpha(alpha);
    }

    @Override
    public void setColorFilter(ColorFilter colorFilter) {
        paint.setColorFilter(colorFilter);
    }

    @Override
    public int getOpacity() {
        return PixelFormat.OPAQUE;
    }
}
