package io.github.starmarine06.volo;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.DatePickerDialog;
import android.app.TimePickerDialog;
import android.content.Intent;
import android.database.Cursor;
import android.provider.OpenableColumns;
import android.util.Log;
import android.net.Uri;
import android.text.InputType;
import android.widget.EditText;
import android.widget.LinearLayout;

import org.mozilla.geckoview.GeckoResult;
import org.mozilla.geckoview.GeckoSession;
import org.mozilla.geckoview.GeckoSession.PermissionDelegate.ContentPermission;
import org.mozilla.geckoview.GeckoSession.PermissionDelegate.MediaSource;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.AlertPrompt;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.AuthPrompt;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.BasePrompt;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.BeforeUnloadPrompt;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.ButtonPrompt;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.ChoicePrompt;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.DateTimePrompt;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.FilePrompt;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.PromptResponse;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.RepostConfirmPrompt;
import org.mozilla.geckoview.GeckoSession.PromptDelegate.TextPrompt;
import org.mozilla.geckoview.AllowOrDeny;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.Calendar;
import java.util.List;
import java.util.Locale;
import java.util.function.BooleanSupplier;

/**
 * What a web page may ask of the user: messages, menus, files, and use of the camera, microphone and
 * location. GeckoView does nothing for any of these unless the app answers.
 */
final class Prompts implements GeckoSession.PromptDelegate, GeckoSession.PermissionDelegate {
    static final int PICK_UPLOAD = 2, ASK_ANDROID = 3;

    private final Activity activity;
    private final BooleanSupplier onScreen; // a tab in the background does not get to interrupt
    private FilePrompt file;
    private GeckoResult<PromptResponse> picked;
    private static Prompts picking; // whose file chooser is open
    private static Callback waiting; // for Android's own permission dialog

    Prompts(Activity activity, BooleanSupplier onScreen) {
        this.activity = activity;
        this.onScreen = onScreen;
    }

    private static String host(String url) {
        String host = url == null ? null : Uri.parse(url).getHost();
        return host == null ? "This page" : host;
    }

    // ---- Dialogs ----

    private interface Fill {
        void in(AlertDialog.Builder dialog, GeckoResult<PromptResponse> answer);
    }

    /** Shows a dialog that always answers: closing it any other way dismisses the prompt. */
    private GeckoResult<PromptResponse> ask(BasePrompt prompt, String title, Fill fill) {
        if (!onScreen.getAsBoolean()) return GeckoResult.fromValue(prompt.dismiss());
        GeckoResult<PromptResponse> answer = new GeckoResult<>();
        AlertDialog.Builder dialog = new AlertDialog.Builder(activity).setTitle(title);
        fill.in(dialog, answer);
        dialog.setOnDismissListener(d -> {
            if (!prompt.isComplete()) answer.complete(prompt.dismiss());
        });
        dialog.show();
        return answer;
    }

    @Override
    public GeckoResult<PromptResponse> onAlertPrompt(GeckoSession s, AlertPrompt prompt) {
        return ask(prompt, prompt.title, (dialog, answer) -> dialog.setMessage(prompt.message)
                .setPositiveButton("OK", null));
    }

    @Override
    public GeckoResult<PromptResponse> onButtonPrompt(GeckoSession s, ButtonPrompt prompt) {
        return ask(prompt, prompt.title, (dialog, answer) -> dialog.setMessage(prompt.message)
                .setPositiveButton("OK",
                        (d, w) -> answer.complete(prompt.confirm(ButtonPrompt.Type.POSITIVE)))
                .setNegativeButton("Cancel",
                        (d, w) -> answer.complete(prompt.confirm(ButtonPrompt.Type.NEGATIVE))));
    }

    @Override
    public GeckoResult<PromptResponse> onTextPrompt(GeckoSession s, TextPrompt prompt) {
        EditText text = new EditText(activity);
        text.setText(prompt.defaultValue);
        return ask(prompt, prompt.title, (dialog, answer) -> dialog.setMessage(prompt.message)
                .setView(text)
                .setPositiveButton("OK",
                        (d, w) -> answer.complete(prompt.confirm(text.getText().toString())))
                .setNegativeButton("Cancel", null));
    }

    @Override
    public GeckoResult<PromptResponse> onAuthPrompt(GeckoSession s, AuthPrompt prompt) {
        boolean passwordOnly = (prompt.authOptions.flags & AuthPrompt.AuthOptions.Flags.ONLY_PASSWORD) != 0;
        EditText name = new EditText(activity), password = new EditText(activity);
        name.setHint("User name");
        name.setText(prompt.authOptions.username);
        password.setHint("Password");
        password.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        LinearLayout fields = new LinearLayout(activity);
        fields.setOrientation(LinearLayout.VERTICAL);
        if (!passwordOnly) fields.addView(name);
        fields.addView(password);
        return ask(prompt, "Sign in", (dialog, answer) -> dialog.setMessage(prompt.message)
                .setView(fields)
                .setPositiveButton("Sign in", (d, w) -> answer.complete(passwordOnly
                        ? prompt.confirm(password.getText().toString())
                        : prompt.confirm(name.getText().toString(), password.getText().toString())))
                .setNegativeButton("Cancel", null));
    }

    /** A page's drop-down menu. Groups are shown as their entries, one list. */
    @Override
    public GeckoResult<PromptResponse> onChoicePrompt(GeckoSession s, ChoicePrompt prompt) {
        List<ChoicePrompt.Choice> all = new ArrayList<>();
        flatten(prompt.choices, all);
        CharSequence[] labels = new CharSequence[all.size()];
        boolean[] on = new boolean[all.size()];
        int chosen = -1;
        for (int i = 0; i < all.size(); i++) {
            labels[i] = all.get(i).label;
            on[i] = all.get(i).selected;
            if (on[i]) chosen = i;
        }
        int selected = chosen;
        return ask(prompt, prompt.title, (dialog, answer) -> {
            if (prompt.type == ChoicePrompt.Type.MULTIPLE) {
                dialog.setMultiChoiceItems(labels, on, (d, i, now) -> on[i] = now)
                        .setPositiveButton("OK", (d, w) -> {
                            List<String> ids = new ArrayList<>();
                            for (int i = 0; i < on.length; i++) if (on[i]) ids.add(all.get(i).id);
                            answer.complete(prompt.confirm(ids.toArray(new String[0])));
                        })
                        .setNegativeButton("Cancel", null);
            } else {
                dialog.setSingleChoiceItems(labels, selected, (d, i) -> {
                    if (all.get(i).disabled) return;
                    answer.complete(prompt.confirm(all.get(i).id));
                    d.dismiss();
                });
            }
        });
    }

    private static void flatten(ChoicePrompt.Choice[] from, List<ChoicePrompt.Choice> to) {
        for (ChoicePrompt.Choice choice : from) {
            if (choice.items != null) flatten(choice.items, to);
            else if (!choice.separator) to.add(choice);
        }
    }

    /** Dates and times, answered in the forms HTML uses. Months and weeks are picked as a date. */
    @Override
    public GeckoResult<PromptResponse> onDateTimePrompt(GeckoSession s, DateTimePrompt prompt) {
        if (!onScreen.getAsBoolean()) return GeckoResult.fromValue(prompt.dismiss());
        GeckoResult<PromptResponse> answer = new GeckoResult<>();
        Calendar now = Calendar.getInstance();
        if (prompt.type == DateTimePrompt.Type.TIME) {
            pickTime(prompt, answer, "");
            return answer;
        }
        DatePickerDialog date = new DatePickerDialog(activity, (v, year, month, day) -> {
            Calendar picked = Calendar.getInstance(Locale.ROOT);
            picked.setMinimalDaysInFirstWeek(4);
            picked.setFirstDayOfWeek(Calendar.MONDAY);
            picked.set(year, month, day);
            String text = String.format(Locale.ROOT, "%04d-%02d-%02d", year, month + 1, day);
            if (prompt.type == DateTimePrompt.Type.MONTH) text = text.substring(0, 7);
            else if (prompt.type == DateTimePrompt.Type.WEEK) {
                text = String.format(Locale.ROOT, "%04d-W%02d", picked.getWeekYear(),
                        picked.get(Calendar.WEEK_OF_YEAR));
            }
            if (prompt.type == DateTimePrompt.Type.DATETIME_LOCAL) pickTime(prompt, answer, text + "T");
            else answer.complete(prompt.confirm(text));
        }, now.get(Calendar.YEAR), now.get(Calendar.MONTH), now.get(Calendar.DAY_OF_MONTH));
        date.setOnCancelListener(d -> answer.complete(prompt.dismiss()));
        date.show();
        return answer;
    }

    private void pickTime(DateTimePrompt prompt, GeckoResult<PromptResponse> answer, String before) {
        Calendar now = Calendar.getInstance();
        TimePickerDialog time = new TimePickerDialog(activity, (v, hour, minute) -> answer.complete(
                prompt.confirm(before + String.format(Locale.ROOT, "%02d:%02d", hour, minute))),
                now.get(Calendar.HOUR_OF_DAY), now.get(Calendar.MINUTE), true);
        time.setOnCancelListener(d -> answer.complete(prompt.dismiss()));
        time.show();
    }

    @Override
    public GeckoResult<PromptResponse> onBeforeUnloadPrompt(GeckoSession s, BeforeUnloadPrompt prompt) {
        return ask(prompt, "Leave this page?", (dialog, answer) -> dialog
                .setMessage("Changes you made may not be saved.")
                .setPositiveButton("Leave", (d, w) -> answer.complete(prompt.confirm(AllowOrDeny.ALLOW)))
                .setNegativeButton("Stay", (d, w) -> answer.complete(prompt.confirm(AllowOrDeny.DENY))));
    }

    @Override
    public GeckoResult<PromptResponse> onRepostConfirmPrompt(GeckoSession s, RepostConfirmPrompt prompt) {
        return ask(prompt, "Send the form again?", (dialog, answer) -> dialog
                .setMessage("Loading this page again repeats what you sent.")
                .setPositiveButton("Send", (d, w) -> answer.complete(prompt.confirm(AllowOrDeny.ALLOW)))
                .setNegativeButton("Cancel", (d, w) -> answer.complete(prompt.confirm(AllowOrDeny.DENY))));
    }

    // ---- Uploading files ----

    @Override
    public GeckoResult<PromptResponse> onFilePrompt(GeckoSession s, FilePrompt prompt) {
        if (!onScreen.getAsBoolean() || picking != null) return GeckoResult.fromValue(prompt.dismiss());
        Intent intent = new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType("*/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, prompt.type == FilePrompt.Type.MULTIPLE);
        // Only whole types narrow the chooser; ".csv" and the like would leave it empty.
        List<String> types = new ArrayList<>();
        if (prompt.mimeTypes != null) {
            for (String type : prompt.mimeTypes) if (type.contains("/")) types.add(type);
        }
        if (types.size() == 1) intent.setType(types.get(0));
        else if (!types.isEmpty() && types.size() == prompt.mimeTypes.length) {
            intent.putExtra(Intent.EXTRA_MIME_TYPES, types.toArray(new String[0]));
        }
        file = prompt;
        picked = new GeckoResult<>();
        picking = this;
        GeckoResult<PromptResponse> answer = picked;
        activity.startActivityForResult(intent, PICK_UPLOAD);
        return answer;
    }

    static void filesPicked(int result, Intent data) {
        Prompts from = picking;
        picking = null;
        if (from == null || from.file.isComplete()) return;
        List<Uri> uris = new ArrayList<>();
        if (result == Activity.RESULT_OK && data != null) {
            if (data.getClipData() != null) {
                for (int i = 0; i < data.getClipData().getItemCount(); i++) {
                    uris.add(data.getClipData().getItemAt(i).getUri());
                }
            } else if (data.getData() != null) uris.add(data.getData());
        }
        // Only what another app hands out: a file: address could name Volo's own data.
        uris.removeIf(uri -> !"content".equals(uri.getScheme()));
        if (uris.isEmpty()) from.picked.complete(from.file.dismiss());
        else new Thread(() -> from.hand(uris)).start();
    }

    /** The engine reads only real files, so what was picked is copied in first. */
    private void hand(List<Uri> picks) {
        List<Uri> copies = new ArrayList<>();
        File uploads = new File(activity.getCacheDir(), "uploads");
        try {
            for (Uri pick : picks) {
                // A folder each, so that two files of one name do not overwrite each other.
                File folder = new File(uploads, System.nanoTime() + "");
                if (!folder.mkdirs()) throw new IOException("No room for the copy");
                File copy = new File(folder, name(pick));
                try (InputStream in = activity.getContentResolver().openInputStream(pick);
                        OutputStream out = new FileOutputStream(copy)) {
                    if (in == null) throw new IOException("Nothing to read");
                    byte[] block = new byte[65536];
                    for (int n; (n = in.read(block)) > 0; ) out.write(block, 0, n);
                }
                copies.add(Uri.fromFile(copy));
            }
        } catch (IOException | SecurityException error) {
            Log.w("Volo", "Could not read the file", error);
            copies.clear();
        }
        activity.runOnUiThread(() -> {
            if (file.isComplete()) return;
            picked.complete(copies.isEmpty() ? file.dismiss()
                    : file.confirm(activity, copies.toArray(new Uri[0])));
        });
    }

    private String name(Uri from) {
        String name = null;
        try (Cursor about = activity.getContentResolver().query(from,
                new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (about != null && about.moveToFirst()) name = about.getString(0);
        }
        // Another app chose this name: it must stay one plain file name.
        name = name == null ? "" : name.replaceAll("[/\\\\\u0000]", "_");
        return name.isEmpty() || name.equals(".") || name.equals("..") ? "file" : name;
    }

    /** Copies made for uploads are not kept past the run that made them. */
    static void forget(File folder) {
        File[] inside = folder.listFiles();
        if (inside != null) for (File one : inside) forget(one);
        folder.delete();
    }

    // ---- Camera, microphone and location ----

    /** Android's own permission, which comes after the site's. */
    @Override
    public void onAndroidPermissionsRequest(GeckoSession s, String[] permissions, Callback callback) {
        if (waiting != null || permissions == null) {
            callback.reject();
            return;
        }
        waiting = callback;
        activity.requestPermissions(permissions, ASK_ANDROID);
    }

    static void androidAnswered(int[] results) {
        Callback callback = waiting;
        waiting = null;
        if (callback == null) return;
        boolean any = false; // approximate location alone is enough
        for (int result : results) any |= result == android.content.pm.PackageManager.PERMISSION_GRANTED;
        if (any) callback.grant();
        else callback.reject();
    }

    @Override
    public GeckoResult<Integer> onContentPermissionRequest(GeckoSession s, ContentPermission wanted) {
        String what = wanted.permission == PERMISSION_GEOLOCATION ? "know where you are"
                : wanted.permission == PERMISSION_PERSISTENT_STORAGE ? "keep data on this phone"
                : wanted.permission == PERMISSION_MEDIA_KEY_SYSTEM_ACCESS ? "play protected video"
                : null;
        // Notifications are not built, and sound that starts by itself stays off.
        if (what == null || !onScreen.getAsBoolean()) {
            return GeckoResult.fromValue(ContentPermission.VALUE_DENY);
        }
        GeckoResult<Integer> answer = new GeckoResult<>();
        boolean[] done = {false};
        new AlertDialog.Builder(activity)
                .setMessage(host(wanted.uri) + " wants to " + what + ".")
                .setPositiveButton("Allow", (d, w) -> {
                    done[0] = true;
                    answer.complete(ContentPermission.VALUE_ALLOW);
                })
                .setNegativeButton("Block", null)
                .setOnDismissListener(d -> {
                    if (!done[0]) answer.complete(ContentPermission.VALUE_DENY);
                })
                .show();
        return answer;
    }

    @Override
    public void onMediaPermissionRequest(GeckoSession s, String uri, MediaSource[] video,
            MediaSource[] audio, MediaCallback callback) {
        if (!onScreen.getAsBoolean()) {
            callback.reject();
            return;
        }
        String what = video == null ? "your microphone"
                : audio == null ? "your camera" : "your camera and microphone";
        boolean[] done = {false};
        new AlertDialog.Builder(activity)
                .setMessage(host(uri) + " wants to use " + what + ".")
                .setPositiveButton("Allow", (d, w) -> {
                    done[0] = true;
                    callback.grant(video == null ? null : video[0], audio == null ? null : audio[0]);
                })
                .setNegativeButton("Block", null)
                .setOnDismissListener(d -> {
                    if (!done[0]) callback.reject();
                })
                .show();
    }
}
