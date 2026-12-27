package io.github.starmarine06.volo;

import android.content.Context;
import android.content.SharedPreferences;

import java.util.HashMap;
import java.util.Map;

/** Saves and loads the theme, the home layout and the search engine in one private preference file. */
final class Settings {

    private static final String FILE = "home";
    private static final String ENGINE_KEY = "search.engine";

    private Settings() {}

    static Theme loadTheme(Context context) {
        return Theme.decode(readAll(context));
    }

    static Layout loadLayout(Context context) {
        return Layout.decode(readAll(context));
    }

    static BrowseSettings loadBrowse(Context context) {
        return BrowseSettings.decode(readAll(context));
    }

    static void saveBrowse(Context context, BrowseSettings browse) {
        SharedPreferences.Editor editor = prefs(context).edit();
        for (Map.Entry<String, String> e : browse.encode().entrySet()) {
            editor.putString(e.getKey(), e.getValue());
        }
        editor.apply();
    }

    static SearchEngines.Engine loadSearchEngine(Context context) {
        return SearchEngines.byId(prefs(context).getString(ENGINE_KEY, null));
    }

    static void saveSearchEngine(Context context, SearchEngines.Engine engine) {
        prefs(context).edit().putString(ENGINE_KEY, engine.id).apply();
    }

    static void save(Context context, Theme theme, Layout layout) {
        SharedPreferences.Editor editor = prefs(context).edit();
        for (Map.Entry<String, String> e : theme.encode().entrySet()) {
            editor.putString(e.getKey(), e.getValue());
        }
        // The layout is written whole: drop old widget keys first, so removed widgets stay removed.
        for (String key : prefs(context).getAll().keySet()) {
            if (key.startsWith("widget.") || key.startsWith("layout.")) {
                editor.remove(key);
            }
        }
        for (Map.Entry<String, String> e : layout.encode().entrySet()) {
            editor.putString(e.getKey(), e.getValue());
        }
        editor.apply();
    }

    /** Forgets the saved layout, so the default page comes back. */
    static void resetLayout(Context context) {
        SharedPreferences.Editor editor = prefs(context).edit();
        for (String key : prefs(context).getAll().keySet()) {
            if (key.startsWith("widget.") || key.startsWith("layout.")) {
                editor.remove(key);
            }
        }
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
