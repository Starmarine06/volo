package io.github.starmarine06.volo;

/**
 * Colours for the home page, derived from a preset and the user's accent.
 * Port of palette() and ensureContrast() in src/home.html, so the mobile home matches the desktop design.
 * Colours are 0xRRGGBB.
 */
public final class Palette {

    /** A starting point the user can pick. Cobalt is the default (design C4, "Cobalt Flare"). */
    public static final class Preset {
        public final String id;
        public final String name;
        public final int dark;
        public final int light;
        public final int accent;
        public final int secondary;
        /** Sun, horizon and ground colours are only set on presets that have the sunset wallpaper. */
        public final Integer sun;
        public final Integer horizon;
        public final Integer ground;

        Preset(String id, String name, int dark, int light, int accent, int secondary,
               Integer sun, Integer horizon, Integer ground) {
            this.id = id;
            this.name = name;
            this.dark = dark;
            this.light = light;
            this.accent = accent;
            this.secondary = secondary;
            this.sun = sun;
            this.horizon = horizon;
            this.ground = ground;
        }
    }

    public static final Preset COBALT = new Preset("cobalt", "Cobalt Flare",
            0x061030, 0xeef3ff, 0xffd23f, 0x5ce1ff, 0xfffbd6, 0x0b1e62, 0x1b3f8f);
    public static final Preset SIGNAL = new Preset("signal", "Signal",
            0x0f1113, 0xf4f1ea, 0xf2c14e, 0x7f9cb8, null, null, null);
    public static final Preset VOLTAGE = new Preset("voltage", "Voltage",
            0x0a0e1c, 0xeef4ff, 0xc6ff3d, 0x3de3ff, null, null, null);
    public static final Preset EMBER = new Preset("ember", "Ember",
            0x140b0a, 0xfbf0ea, 0xff6b3d, 0xffb547, null, null, null);
    public static final Preset NEON = new Preset("neon", "Neon Dusk",
            0x0d0816, 0xf7eefc, 0xff3ea5, 0x29e3ff, null, null, null);
    public static final Preset OPS = new Preset("ops", "Midnight Ops",
            0x0b1020, 0xeef0ff, 0x7c5cff, 0x00d0a4, null, null, null);
    public static final Preset PAPER = new Preset("paper", "Paper",
            0x15171a, 0xf4f1ea, 0x8a5a00, 0x4e6f8e, null, null, null);

    public static final Preset[] PRESETS = {COBALT, SIGNAL, VOLTAGE, EMBER, NEON, OPS, PAPER};

    /** Every colour the home page paints with, for one mode. */
    public static final class Colors {
        public final int chrome;
        public final int card;
        public final int text;
        public final int dim;
        public final int line;
        public final int accent;
        public final int onAccent;
        public final int accentText;
        public final int focus;
        public final int sleep;
        public final int skyTop;
        public final int skyMid;
        public final int skyLow;
        public final int glow;
        public final int ground;
        public final int horizon;
        public final int sun;
        public final boolean dark;

        Colors(boolean dark, int chrome, int card, int text, int dim, int line, int accent, int onAccent,
               int accentText, int focus, int sleep, int skyTop, int skyMid, int skyLow, int glow,
               int ground, int horizon, int sun) {
            this.dark = dark;
            this.chrome = chrome;
            this.card = card;
            this.text = text;
            this.dim = dim;
            this.line = line;
            this.accent = accent;
            this.onAccent = onAccent;
            this.accentText = accentText;
            this.focus = focus;
            this.sleep = sleep;
            this.skyTop = skyTop;
            this.skyMid = skyMid;
            this.skyLow = skyLow;
            this.glow = glow;
            this.ground = ground;
            this.horizon = horizon;
            this.sun = sun;
        }
    }

    private static final int WHITE = 0xffffff;
    private static final int BLACK = 0x000000;

    private Palette() {}

    public static Colors derive(Preset preset, boolean dark, int accent, int secondary) {
        int base = dark ? preset.dark : preset.light;
        int card = dark ? mix(base, WHITE, 0.07) : WHITE;
        int text = onColor(card);
        int dim = ensureContrast(mix(text, card, 0.32), card, 4.6);
        int horizon = preset.horizon != null ? preset.horizon : mix(base, secondary, 0.3);
        int ground = preset.ground != null ? preset.ground : mix(base, secondary, 0.42);
        int sun = preset.sun != null ? preset.sun : mix(accent, WHITE, 0.55);
        int glow = mix(horizon, secondary, 0.5);
        int chrome = dark ? mix(base, BLACK, 0.28) : mix(base, BLACK, 0.07);
        int line = dark ? mix(card, WHITE, 0.14) : mix(base, BLACK, 0.14);
        return new Colors(dark, chrome, card, text, dim, line,
                accent, onColor(accent),
                ensureContrast(accent, card, 4.6),
                ensureContrast(accent, base, 3),
                ensureContrast(secondary, card, 4.6),
                base, mix(base, horizon, 0.6), mix(horizon, glow, 0.5), glow,
                ground, horizon, sun);
    }

    public static int[] rgb(int hex) {
        return new int[] {(hex >> 16) & 255, (hex >> 8) & 255, hex & 255};
    }

    public static int hex(double r, double g, double b) {
        return (clampByte(r) << 16) | (clampByte(g) << 8) | clampByte(b);
    }

    private static int clampByte(double v) {
        return (int) Math.round(Math.max(0, Math.min(255, v)));
    }

    /** Linear mix of two colours, t = 0 gives a and t = 1 gives b. */
    public static int mix(int a, int b, double t) {
        int[] A = rgb(a), B = rgb(b);
        return hex(A[0] + (B[0] - A[0]) * t, A[1] + (B[1] - A[1]) * t, A[2] + (B[2] - A[2]) * t);
    }

    public static double luminance(int hex) {
        double[] c = new double[3];
        int[] v = rgb(hex);
        for (int i = 0; i < 3; i++) {
            double x = v[i] / 255.0;
            c[i] = x <= 0.03928 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4);
        }
        return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    }

    public static double contrast(int a, int b) {
        double x = luminance(a), y = luminance(b);
        return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
    }

    /** Near-black or white, whichever reads better on the background. */
    public static int onColor(int bg) {
        int dark = 0x0b0d10;
        return contrast(dark, bg) > contrast(WHITE, bg) ? dark : WHITE;
    }

    /** Pushes fg toward black or white until it reaches the minimum contrast against bg. */
    public static int ensureContrast(int fg, int bg, double min) {
        if (contrast(fg, bg) >= min) {
            return fg;
        }
        int towardWhite = contrast(WHITE, bg) > contrast(BLACK, bg) ? WHITE : BLACK;
        for (int i = 1; i <= 50; i++) {
            int c = mix(fg, towardWhite, i * 0.02);
            if (contrast(c, bg) >= min) {
                return c;
            }
        }
        return towardWhite;
    }
}
