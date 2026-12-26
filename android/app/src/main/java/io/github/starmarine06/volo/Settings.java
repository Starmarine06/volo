package io.github.starmarine06.volo;

import android.content.Context;
import android.content.SharedPreferences;

import java.util.HashMap;
import java.util.Map;

/** Saves and loads the theme and the home layout in one private preference file. */
final class Settings {

    private static final String FILE = "home";

    private Settings() {}

    static Theme loadTheme(Context context) {
        return Theme.decode(readAll(context));
    }

    static Layout loadLayout(Context context) {
        return Layout.decode(readAll(context));
    }

    static void save(Context context, Theme theme, Layout layout) {
        SharedPreferences.Editor editor = prefs(context).edit();
        for (Map.Entry<String, String> e : theme.encode().entrySet()) {
            editor.putString(e.getKey(), e.getValue());
        }
        for (Map.Entry<String, String> e : layout.encode().entrySet()) {
            editor.putString(e.getKey(), e.getValue());
        }
        editor.apply();
    }

    static void resetLayout(Context context) {
        SharedPreferences.Editor editor = prefs(context).edit();
        for (Layout.Widget w : Layout.Widget.values()) {
            editor.remove("widget." + w.name());
        }
        editor.remove("layout.mode");
        editor.apply();
    }

    private static Map<String, String> readAll(Context context) {
        Map<String, String> out = new HashMap<>();
        for (Map.Entry<String, ?> e : prefs(context).getAll().entrySet()) {
            if (e.getValue() instanceof String) {
                out.put(e.getKey(), (String) e.getValue());
            }
        }
        return out;
    }

    private static SharedPreferences prefs(Context context) {
        return context.getSharedPreferences(FILE, Context.MODE_PRIVATE);
    }
}
