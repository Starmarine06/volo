package io.github.starmarine06.volo;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;

/** Hands one document from the cache to the app it is shared with, without copying it to Downloads. */
public final class SharedFile extends ContentProvider {
    static File folder(Context context) { return new File(context.getCacheDir(), "share"); }

    static Uri address(Context context, File file) {
        return new Uri.Builder().scheme("content").authority(context.getPackageName() + ".share")
                .appendPath(file.getName()).build();
    }

    private File file(Uri uri) throws FileNotFoundException {
        String name = uri.getLastPathSegment();
        // A name only: nothing outside the share folder can be asked for.
        if (name == null || name.contains("/") || name.startsWith(".")) throw new FileNotFoundException();
        File file = new File(folder(getContext()), name);
        if (!file.isFile()) throw new FileNotFoundException(name);
        return file;
    }

    @Override public boolean onCreate() { return true; }

    @Override public String getType(Uri uri) { return "application/pdf"; }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        return ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Cursor query(Uri uri, String[] columns, String where, String[] args, String order) {
        try {
            File file = file(uri);
            MatrixCursor about = new MatrixCursor(new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE});
            about.addRow(new Object[] {file.getName(), file.length()});
            return about;
        } catch (FileNotFoundException gone) {
            return null;
        }
    }

    @Override public Uri insert(Uri uri, ContentValues values) { throw new UnsupportedOperationException(); }
    @Override public int delete(Uri uri, String where, String[] args) { throw new UnsupportedOperationException(); }
    @Override public int update(Uri uri, ContentValues v, String where, String[] args) { throw new UnsupportedOperationException(); }
}
