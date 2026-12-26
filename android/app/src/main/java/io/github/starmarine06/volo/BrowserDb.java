package io.github.starmarine06.volo;

import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.sqlite.SQLiteDatabase;
import android.database.sqlite.SQLiteOpenHelper;

import java.util.ArrayList;
import java.util.List;

/** Visit history and bookmarks, in one private SQLite file. Only web pages are recorded. */
final class BrowserDb extends SQLiteOpenHelper {

    private static final String FILE = "browser.db";
    private static final int VERSION = 1;

    BrowserDb(Context context) {
        super(context, FILE, null, VERSION);
    }

    @Override
    public void onCreate(SQLiteDatabase db) {
        db.execSQL("CREATE TABLE history (url TEXT PRIMARY KEY, title TEXT, visits INTEGER NOT NULL, last INTEGER NOT NULL)");
        db.execSQL("CREATE TABLE bookmarks (url TEXT PRIMARY KEY, title TEXT, added INTEGER NOT NULL)");
    }

    @Override
    public void onUpgrade(SQLiteDatabase db, int oldVersion, int newVersion) {
        // Version 1 is the first schema. Add migrations here when the schema changes.
    }

    static boolean isWebPage(String url) {
        return url != null && (url.startsWith("http://") || url.startsWith("https://"));
    }

    void recordVisit(String url, String title) {
        if (!isWebPage(url)) {
            return;
        }
        SQLiteDatabase db = getWritableDatabase();
        long now = System.currentTimeMillis();
        db.execSQL("UPDATE history SET visits = visits + 1, last = ? WHERE url = ?", new Object[] {now, url});
        Cursor c = db.rawQuery("SELECT 1 FROM history WHERE url = ?", new String[] {url});
        boolean exists = c.moveToFirst();
        c.close();
        if (!exists) {
            ContentValues row = new ContentValues();
            row.put("url", url);
            row.put("title", title == null ? url : title);
            row.put("visits", 1);
            row.put("last", now);
            db.insert("history", null, row);
        }
        if (title != null && !title.isEmpty()) {
            updateTitle(url, title);
        }
    }

    void updateTitle(String url, String title) {
        if (!isWebPage(url) || title == null || title.isEmpty()) {
            return;
        }
        getWritableDatabase().execSQL("UPDATE history SET title = ? WHERE url = ?", new Object[] {title, url});
        getWritableDatabase().execSQL("UPDATE bookmarks SET title = ? WHERE url = ?", new Object[] {title, url});
    }

    /** Most visited pages, for the top-sites tiles. */
    List<HomeView.Item> topSites(int limit) {
        return query("SELECT url, title FROM history ORDER BY visits DESC, last DESC LIMIT " + limit);
    }

    /** Bookmarks, newest first. */
    List<HomeView.Item> bookmarks() {
        return query("SELECT url, title FROM bookmarks ORDER BY added DESC");
    }

    boolean isBookmarked(String url) {
        if (!isWebPage(url)) {
            return false;
        }
        Cursor c = getReadableDatabase().rawQuery("SELECT 1 FROM bookmarks WHERE url = ?", new String[] {url});
        boolean found = c.moveToFirst();
        c.close();
        return found;
    }

    /** Adds or removes a bookmark. Returns the new state. */
    boolean toggleBookmark(String url, String title) {
        if (!isWebPage(url)) {
            return false;
        }
        if (isBookmarked(url)) {
            getWritableDatabase().execSQL("DELETE FROM bookmarks WHERE url = ?", new Object[] {url});
            return false;
        }
        ContentValues row = new ContentValues();
        row.put("url", url);
        row.put("title", title == null || title.isEmpty() ? url : title);
        row.put("added", System.currentTimeMillis());
        getWritableDatabase().insert("bookmarks", null, row);
        return true;
    }

    private List<HomeView.Item> query(String sql) {
        List<HomeView.Item> out = new ArrayList<>();
        Cursor c = getReadableDatabase().rawQuery(sql, null);
        try {
            while (c.moveToNext()) {
                out.add(new HomeView.Item(c.getString(0), c.getString(1)));
            }
        } finally {
            c.close();
        }
        return out;
    }
}
