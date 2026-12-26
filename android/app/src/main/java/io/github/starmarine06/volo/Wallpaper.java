package io.github.starmarine06.volo;

import android.content.ContentResolver;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.LinearGradient;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.PixelFormat;
import android.graphics.RadialGradient;
import android.graphics.Rect;
import android.graphics.Shader;
import android.graphics.drawable.Drawable;
import android.net.Uri;

import java.io.IOException;
import java.io.InputStream;

/**
 * The home page background. Built-in wallpapers are drawn from the palette, so they follow the accent
 * and mode. A user image is drawn cover-fit. There is no sun: the sunset is a sky gradient only.
 */
final class Wallpaper extends Drawable {

    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final float density;
    private Palette.Colors colors;
    private Theme.WallpaperKind kind = Theme.WallpaperKind.SUNSET;
    private int dimPercent = 10;
    private Bitmap image;

    Wallpaper(float density) {
        this.density = density;
    }

    /** Sets what to draw. The image is only used when the kind is CUSTOM. */
    void update(Palette.Colors palette, Theme.WallpaperKind wallpaperKind, int dim, Bitmap userImage) {
        this.colors = palette;
        this.kind = wallpaperKind;
        this.dimPercent = dim;
        this.image = userImage;
        invalidateSelf();
    }

    @Override
    public void draw(Canvas canvas) {
        if (colors == null) {
            return;
        }
        Rect b = getBounds();
        Theme.WallpaperKind shown = kind;
        if (shown == Theme.WallpaperKind.CUSTOM && image != null) {
            drawImage(canvas, b);
        } else {
            if (shown == Theme.WallpaperKind.CUSTOM) {
                shown = Theme.WallpaperKind.SUNSET;
            }
            switch (shown) {
                case PLAIN:
                    fill(canvas, b, colors.chrome);
                    break;
                case GRID:
                    drawGrid(canvas, b);
                    break;
                case AURORA:
                    drawAurora(canvas, b);
                    break;
                case HALFTONE:
                    drawHalftone(canvas, b);
                    break;
                case STRIPES:
                    drawStripes(canvas, b);
                    break;
                case SUNSET:
                default:
                    drawSunset(canvas, b);
                    break;
            }
        }
        if (dimPercent > 0) {
            paint.setShader(null);
            paint.setColor(alpha(0x000000, dimPercent * 255 / 100));
            canvas.drawRect(b, paint);
        }
    }

    private void drawSunset(Canvas canvas, Rect b) {
        int[] sky = {colors.skyTop, colors.skyMid, colors.skyLow, colors.glow, colors.ground, colors.ground};
        float[] stops = {0f, 0.30f, 0.48f, 0.62f, 0.70f, 1f};
        paint.setShader(new LinearGradient(0, b.top, 0, b.bottom, sky, stops, Shader.TileMode.CLAMP));
        canvas.drawRect(b, paint);
        paint.setShader(null);
    }

    private void drawGrid(Canvas canvas, Rect b) {
        fill(canvas, b, colors.chrome);
        float step = 48 * density;
        paint.setShader(null);
        paint.setColor(alpha(colors.line, 255));
        paint.setStrokeWidth(Math.max(1f, density));
        paint.setStyle(Paint.Style.STROKE);
        for (float x = b.left; x < b.right; x += step) {
            canvas.drawLine(x, b.top, x, b.bottom, paint);
        }
        for (float y = b.top; y < b.bottom; y += step) {
            canvas.drawLine(b.left, y, b.right, y, paint);
        }
        paint.setStyle(Paint.Style.FILL);
    }

    private void drawAurora(Canvas canvas, Rect b) {
        fill(canvas, b, colors.chrome);
        float w = b.width(), h = b.height();
        glow(canvas, b.left + w * 0.12f, b.top + h * 0.15f, Math.max(w, h) * 0.7f, colors.accent, 0x66);
        glow(canvas, b.left + w * 0.92f, b.top + h * 0.9f, Math.max(w, h) * 0.6f, colors.skyLow, 0x66);
    }

    private void glow(Canvas canvas, float cx, float cy, float radius, int rgb, int alphaValue) {
        paint.setShader(new RadialGradient(cx, cy, radius,
                new int[] {alpha(rgb, alphaValue), alpha(rgb, 0)}, null, Shader.TileMode.CLAMP));
        canvas.drawRect(cx - radius, cy - radius, cx + radius, cy + radius, paint);
        paint.setShader(null);
    }

    private void drawHalftone(Canvas canvas, Rect b) {
        fill(canvas, b, colors.chrome);
        float step = 18 * density;
        float r = 1.3f * density;
        paint.setShader(null);
        paint.setColor(alpha(colors.accent, 0x8c));
        for (float y = b.top + step / 2; y < b.bottom; y += step) {
            for (float x = b.left + step / 2; x < b.right; x += step) {
                canvas.drawCircle(x, y, r, paint);
            }
        }
    }

    private void drawStripes(Canvas canvas, Rect b) {
        fill(canvas, b, colors.chrome);
        float period = 30 * density;
        paint.setShader(null);
        paint.setColor(alpha(colors.accent, 0x2e));
        paint.setStrokeWidth(4 * density);
        paint.setStyle(Paint.Style.STROKE);
        float h = b.height();
        for (float x = b.left - h; x < b.right; x += period) {
            canvas.drawLine(x, b.bottom, x + h, b.top, paint);
        }
        paint.setStyle(Paint.Style.FILL);
    }

    private void drawImage(Canvas canvas, Rect b) {
        float scale = Math.max((float) b.width() / image.getWidth(), (float) b.height() / image.getHeight());
        float dx = b.left + (b.width() - image.getWidth() * scale) / 2f;
        float dy = b.top + (b.height() - image.getHeight() * scale) / 2f;
        Matrix m = new Matrix();
        m.setScale(scale, scale);
        m.postTranslate(dx, dy);
        paint.setShader(null);
        canvas.drawBitmap(image, m, paint);
    }

    private void fill(Canvas canvas, Rect b, int rgb) {
        paint.setShader(null);
        paint.setColor(alpha(rgb, 255));
        canvas.drawRect(b, paint);
    }

    private static int alpha(int rgb, int a) {
        return (a << 24) | (rgb & 0xffffff);
    }

    /**
     * Decodes a user image, sampled down so its longest side is at most maxSide pixels.
     * Returns null when the file cannot be read.
     */
    static Bitmap decode(ContentResolver resolver, Uri uri, int maxSide) {
        try {
            BitmapFactory.Options bounds = new BitmapFactory.Options();
            bounds.inJustDecodeBounds = true;
            try (InputStream in = resolver.openInputStream(uri)) {
                BitmapFactory.decodeStream(in, null, bounds);
            }
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) {
                return null;
            }
            BitmapFactory.Options opts = new BitmapFactory.Options();
            int sample = 1;
            while (Math.max(bounds.outWidth, bounds.outHeight) / (sample * 2) >= maxSide) {
                sample *= 2;
            }
            opts.inSampleSize = sample;
            try (InputStream in = resolver.openInputStream(uri)) {
                return BitmapFactory.decodeStream(in, null, opts);
            }
        } catch (IOException | SecurityException e) {
            return null;
        }
    }

    @Override
    public void setAlpha(int a) {
        paint.setAlpha(a);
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
