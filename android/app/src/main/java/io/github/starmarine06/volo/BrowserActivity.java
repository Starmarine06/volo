package io.github.starmarine06.volo;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.text.InputType;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.mozilla.geckoview.ContentBlocking;
import org.mozilla.geckoview.GeckoRuntime;
import org.mozilla.geckoview.GeckoRuntimeSettings;
import org.mozilla.geckoview.WebResponse;
import android.app.DownloadManager;
import android.os.Environment;
import android.widget.Toast;
import org.mozilla.geckoview.GeckoSession;
import org.mozilla.geckoview.GeckoView;

import java.util.ArrayList;
import java.util.List;

/**
 * Browser shell: tabs, an address bar, back, forward, reload, bookmarks and sleeping tabs, all on GeckoView.
 * A blank tab shows the home page.
 */
public final class BrowserActivity extends Activity {

    private static final int REQUEST_IMAGE = 42;

    // One engine per process. Sessions survive configuration changes because the runtime does.
    private static GeckoRuntime runtime;

    // Colours from the desktop design (C4 "Cobalt Flare").
    private static final int COBALT = Color.rgb(6, 16, 48);
    private static final int BAR = Color.rgb(11, 21, 52);
    private static final int TAB = Color.rgb(19, 32, 74);
    private static final int GOLD = Color.rgb(255, 210, 63);
    private static final int INK = Color.rgb(242, 246, 255);
    private static final int INK_DIM = Color.rgb(184, 200, 242);
    private static final int ON_GOLD = Color.rgb(10, 15, 42);

    private final List<Tab> tabs = new ArrayList<>();
    /** Sleeping tabs: their session is closed, the page is kept here until the user wakes it. */
    private final List<HomeView.Item> asleep = new ArrayList<>();
    private Tab current;

    private LinearLayout tabStrip;
    private LinearLayout root;
    private View toolbarBar;
    private View stripBar;
    private View contentArea;
    private BrowseSettings browse;
    private EditText address;
    private Button backButton;
    private Button forwardButton;
    private Button starButton;
    private GeckoView geckoView;
    private HomeView home;
    private BrowserDb db;
    private Theme theme;
    private Layout layout;
    private SearchEngines.Engine engine;
    private Bitmap wallpaperImage;
    private String loadedWallpaper = "";
    private CustomiseDialog.ImagePicked pendingImage;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        browse = Settings.loadBrowse(this);
        if (runtime == null) {
            GeckoRuntimeSettings engineSettings = new GeckoRuntimeSettings.Builder()
                    .contentBlocking(new ContentBlocking.Settings.Builder()
                            .antiTracking(browse.blockLevel.trackingMask)
                            .build())
                    .build();
            runtime = GeckoRuntime.create(getApplicationContext(), engineSettings);
        }
        db = new BrowserDb(this);
        theme = Settings.loadTheme(this);
        layout = Settings.loadLayout(this);
        engine = Settings.loadSearchEngine(this);
        loadWallpaperImage();

        root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(COBALT);

        // Toolbar: back, forward, reload, address field, bookmark, new tab.
        LinearLayout toolbar = new LinearLayout(this);
        toolbar.setOrientation(LinearLayout.HORIZONTAL);
        toolbar.setGravity(Gravity.CENTER_VERTICAL);
        toolbar.setBackgroundColor(BAR);
        toolbar.setPadding(dp(6), dp(4), dp(6), dp(4));

        backButton = toolbarButton("<", v -> current.session.goBack());
        forwardButton = toolbarButton(">", v -> current.session.goForward());
        Button reload = toolbarButton("R", v -> current.session.reload());
        toolbar.addView(backButton);
        toolbar.addView(forwardButton);
        toolbar.addView(reload);

        address = new EditText(this);
        address.setSingleLine(true);
        address.setTextColor(INK);
        address.setHintTextColor(INK_DIM);
        address.setHint("Search or enter address");
        address.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        address.setImeOptions(EditorInfo.IME_ACTION_GO);
        address.setBackground(roundRect(COBALT, dp(18)));
        address.setPadding(dp(14), 0, dp(14), 0);
        address.setOnEditorActionListener((v, actionId, event) -> {
            if (actionId == EditorInfo.IME_ACTION_GO || actionId == EditorInfo.IME_ACTION_DONE) {
                navigate(address.getText().toString());
                return true;
            }
            return false;
        });
        LinearLayout.LayoutParams addressParams = new LinearLayout.LayoutParams(0, dp(40), 1f);
        addressParams.setMargins(dp(6), 0, dp(6), 0);
        toolbar.addView(address, addressParams);

        starButton = toolbarButton("Save", v -> toggleBookmark());
        toolbar.addView(starButton);
        Button plus = toolbarButton("+", v -> {
            openTab(null, false);
            address.requestFocus();
        });
        // Long-press opens a secret tab: private engine session, nothing written to history or bookmarks.
        plus.setOnLongClickListener(v -> {
            openTab(null, true);
            Toast.makeText(this, "Secret tab: not saved to history or bookmarks", Toast.LENGTH_SHORT).show();
            address.requestFocus();
            return true;
        });
        toolbar.addView(plus);

        // Tab strip: one chip per tab, scrolls sideways. Long-press a chip to put that tab to sleep.
        HorizontalScrollView stripScroll = new HorizontalScrollView(this);
        stripScroll.setBackgroundColor(COBALT);
        stripScroll.setHorizontalScrollBarEnabled(false);
        tabStrip = new LinearLayout(this);
        tabStrip.setOrientation(LinearLayout.HORIZONTAL);
        tabStrip.setPadding(dp(6), dp(6), dp(6), dp(6));
        stripScroll.addView(tabStrip);

        // Content: the engine view, or the home page for a blank tab.
        FrameLayout content = new FrameLayout(this);
        geckoView = new GeckoView(this);
        content.addView(geckoView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        home = new HomeView(this, new HomeView.Host() {
            @Override
            public void navigate(String typedOrUrl) {
                BrowserActivity.this.navigate(typedOrUrl);
            }

            @Override
            public void openCustomise() {
                openCustomiseSheet();
            }

            @Override
            public void wake(String url) {
                asleep.removeIf(item -> item.url.equals(url));
                openTab(url, false);
            }

            @Override
            public void engineChosen(SearchEngines.Engine chosen) {
                chooseEngine(chosen);
            }
        });
        home.setTheme(theme);
        home.setLayout(layout);
        home.setEngine(engine);
        home.setWallpaperImage(wallpaperImage);
        content.addView(home, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        toolbarBar = toolbar;
        stripBar = stripScroll;
        contentArea = content;
        arrangeChrome();
        setContentView(root);

        openTab(null, false);
    }

    /** Puts the toolbar at the top or the bottom. Bottom is easier to reach one-handed. */
    private void arrangeChrome() {
        root.removeAllViews();
        if (browse.barBottom) {
            root.addView(stripBar, wrapParams());
            root.addView(contentArea, fillParams());
            root.addView(toolbarBar, wrapParams());
        } else {
            root.addView(toolbarBar, wrapParams());
            root.addView(stripBar, wrapParams());
            root.addView(contentArea, fillParams());
        }
    }

    private static LinearLayout.LayoutParams wrapParams() {
        return new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
    }

    private static LinearLayout.LayoutParams fillParams() {
        return new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f);
    }

    @Override
    protected void onPause() {
        super.onPause();
        home.stopClock();
        if (current != null) {
            current.session.setActive(false);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (current != null) {
            current.session.setActive(true);
            if (current.url.isEmpty()) {
                home.startClock();
            }
        }
    }

    @Override
    protected void onDestroy() {
        for (Tab tab : tabs) {
            tab.session.close();
        }
        tabs.clear();
        db.close();
        super.onDestroy();
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQUEST_IMAGE || pendingImage == null) {
            return;
        }
        CustomiseDialog.ImagePicked callback = pendingImage;
        pendingImage = null;
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            return;
        }
        Uri uri = data.getData();
        try {
            getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
        } catch (SecurityException e) {
            // Some providers grant no persistable access. The image still works until the app restarts.
        }
        callback.picked(uri.toString());
    }

    // ---- customise, engine and wallpaper ----------------------------------

    /** Hands a file the page offered to Android's download manager, which shows progress in the notifications. */
    private void startDownload(WebResponse response) {
        String type = DownloadNames.header(response.headers, "content-type");
        String name = DownloadNames.fileName(
                response.uri, DownloadNames.header(response.headers, "content-disposition"), type);
        try {
            DownloadManager.Request request = new DownloadManager.Request(Uri.parse(response.uri));
            request.setTitle(name);
            request.setDescription("Volo download");
            request.setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED);
            request.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name);
            String mime = DownloadNames.mimeType(type);
            if (!mime.isEmpty()) {
                request.setMimeType(mime);
            }
            DownloadManager manager = (DownloadManager) getSystemService(DOWNLOAD_SERVICE);
            manager.enqueue(request);
            Toast.makeText(this, "Downloading " + name, Toast.LENGTH_SHORT).show();
        } catch (IllegalArgumentException e) {
            Toast.makeText(this, "This file cannot be downloaded", Toast.LENGTH_SHORT).show();
        }
    }

    /** Moves the toolbar and applies the tracking level live; the engine takes the new mask at once. */
    private void setBarBottom(boolean bottom) {
        browse = browse.withBarBottom(bottom);
        Settings.saveBrowse(this, browse);
        arrangeChrome();
    }

    private void setBlockLevel(BrowseSettings.BlockLevel level) {
        browse = browse.withBlockLevel(level);
        Settings.saveBrowse(this, browse);
        runtime.getSettings().getContentBlocking().setAntiTracking(level.trackingMask);
        Toast.makeText(this, "Ad and tracker blocking: " + level.label, Toast.LENGTH_SHORT).show();
    }

    private void openCustomiseSheet() {
        CustomiseDialog.show(this, theme, browse, new CustomiseDialog.Host() {
            @Override
            public void themeChanged(Theme updated) {
                applyTheme(updated);
            }

            @Override
            public void barBottomChosen(boolean bottom) {
                setBarBottom(bottom);
            }

            @Override
            public void blockLevelChosen(BrowseSettings.BlockLevel level) {
                setBlockLevel(level);
            }

            @Override
            public void engineChosen(SearchEngines.Engine chosen) {
                chooseEngine(chosen);
            }

            @Override
            public void pickWallpaperImage(CustomiseDialog.ImagePicked callback) {
                pendingImage = callback;
                Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                pick.addCategory(Intent.CATEGORY_OPENABLE);
                pick.setType("image/*");
                startActivityForResult(pick, REQUEST_IMAGE);
            }
        });
    }

    private void applyTheme(Theme updated) {
        theme = updated;
        loadWallpaperImage();
        home.setTheme(theme);
        home.setWallpaperImage(wallpaperImage);
        Settings.save(this, theme, layout);
    }

    private void chooseEngine(SearchEngines.Engine chosen) {
        engine = chosen;
        Settings.saveSearchEngine(this, chosen);
        home.setEngine(chosen);
    }

    /** Decodes the user's wallpaper image when it changes. Built-in wallpapers need no image. */
    private void loadWallpaperImage() {
        if (theme == null || theme.wallpaper != Theme.WallpaperKind.CUSTOM) {
            wallpaperImage = null;
            loadedWallpaper = "";
            return;
        }
        if (theme.customWallpaper.equals(loadedWallpaper) && wallpaperImage != null) {
            return;
        }
        wallpaperImage = Wallpaper.decode(getContentResolver(), Uri.parse(theme.customWallpaper), 1600);
        loadedWallpaper = theme.customWallpaper;
    }

    // ---- tabs -------------------------------------------------------------

    private void openTab(String url, boolean secret) {
        Tab tab = new Tab(secret);
        Delegates delegates = new Delegates(tab);
        tab.session.setNavigationDelegate(delegates);
        tab.session.setProgressDelegate(delegates);
        tab.session.setContentDelegate(delegates);
        tab.session.open(runtime);
        tabs.add(tab);
        selectTab(tab);
        if (url != null) {
            navigate(url);
        }
    }

    private void selectTab(Tab tab) {
        current = tab;
        boolean blank = tab.url.isEmpty();
        if (blank) {
            geckoView.releaseSession();
            geckoView.setVisibility(View.GONE);
            home.setData(db.bookmarks(), asleep);
            home.setVisibility(View.VISIBLE);
            home.startClock();
        } else {
            home.stopClock();
            home.setVisibility(View.GONE);
            geckoView.setSession(tab.session);
            geckoView.setVisibility(View.VISIBLE);
        }
        address.setText(tab.url);
        refreshChrome();
        refreshTabStrip();
    }

    private void closeTab(Tab tab) {
        int index = tabs.indexOf(tab);
        tabs.remove(tab);
        tab.session.close();
        if (tabs.isEmpty()) {
            openTab(null, false);
            return;
        }
        if (tab == current) {
            selectTab(tabs.get(Math.max(0, index - 1)));
        } else {
            refreshTabStrip();
        }
    }

    /** Closes the tab's engine session but keeps its page on the home page under Asleep tabs. */
    private void sleepTab(Tab tab) {
        // Secret tabs are closed, not kept: a page kept on the home page would outlive the private session.
        if (tab.url.isEmpty() || tab.secret) {
            closeTab(tab);
            return;
        }
        asleep.add(0, new HomeView.Item(tab.url, tab.title));
        closeTab(tab);
    }

    private void navigate(String typed) {
        String target = Destinations.resolve(typed, engine.template);
        if (target == null) {
            return;
        }
        current.url = target;
        current.session.loadUri(target);
        selectTab(current);
        address.clearFocus();
    }

    private void toggleBookmark() {
        if (current.secret) {
            Toast.makeText(this, "Secret tabs do not save bookmarks", Toast.LENGTH_SHORT).show();
            return;
        }
        if (current.url.isEmpty()) {
            return;
        }
        db.toggleBookmark(current.url, current.title);
        refreshChrome();
    }

    private void refreshChrome() {
        backButton.setEnabled(current.canGoBack);
        forwardButton.setEnabled(current.canGoForward);
        boolean starred = db.isBookmarked(current.url);
        starButton.setText(starred ? "Saved" : "Save");
        starButton.setEnabled(!current.url.isEmpty() && !current.secret);
    }

    private void refreshTabStrip() {
        tabStrip.removeAllViews();
        for (Tab tab : tabs) {
            boolean active = tab == current;
            LinearLayout chip = new LinearLayout(this);
            chip.setOrientation(LinearLayout.HORIZONTAL);
            chip.setGravity(Gravity.CENTER_VERTICAL);
            chip.setBackground(roundRect(active ? GOLD : TAB, dp(12)));
            chip.setPadding(dp(12), 0, dp(4), 0);

            TextView label = new TextView(this);
            label.setText((tab.secret ? "Secret: " : "") + tab.title);
            label.setSingleLine(true);
            label.setEllipsize(TextUtils.TruncateAt.END);
            label.setMaxWidth(dp(160));
            label.setTextColor(active ? ON_GOLD : INK);
            label.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
            label.setOnClickListener(v -> selectTab(tab));
            label.setOnLongClickListener(v -> {
                sleepTab(tab);
                return true;
            });
            chip.addView(label, new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, dp(30)));

            Button close = toolbarButton("x", v -> closeTab(tab));
            close.setTextColor(active ? ON_GOLD : INK_DIM);
            chip.addView(close, new LinearLayout.LayoutParams(dp(32), dp(30)));

            LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, dp(30));
            params.setMargins(0, 0, dp(6), 0);
            tabStrip.addView(chip, params);
        }
    }

    // ---- helpers ----------------------------------------------------------

    private Button toolbarButton(String label, View.OnClickListener onClick) {
        Button b = new Button(this);
        b.setText(label);
        b.setAllCaps(false);
        b.setTextColor(INK);
        b.setBackgroundColor(Color.TRANSPARENT);
        b.setMinWidth(dp(36));
        b.setMinimumWidth(dp(36));
        b.setPadding(0, 0, 0, 0);
        b.setOnClickListener(onClick);
        return b;
    }

    private GradientDrawable roundRect(int color, int radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(radius);
        return d;
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    /** Receives engine callbacks for one tab and writes them into that tab's state. */
    private final class Delegates implements GeckoSession.NavigationDelegate,
            GeckoSession.ProgressDelegate, GeckoSession.ContentDelegate {

        private final Tab tab;

        Delegates(Tab tab) {
            this.tab = tab;
        }

        @Override
        public void onLocationChange(GeckoSession session, String url,
                List<GeckoSession.PermissionDelegate.ContentPermission> permissions,
                Boolean hasUserGesture) {
            tab.url = (url == null || "about:blank".equals(url)) ? "" : url;
            if (!tab.url.isEmpty() && !tab.secret) {
                db.recordVisit(tab.url, tab.title);
            }
            if (tab == current && !address.hasFocus()) {
                address.setText(tab.url);
            }
            refreshChrome();
            refreshTabStrip();
        }

        @Override
        public void onCanGoBack(GeckoSession session, boolean canGoBack) {
            tab.canGoBack = canGoBack;
            if (tab == current) {
                refreshChrome();
            }
        }

        @Override
        public void onCanGoForward(GeckoSession session, boolean canGoForward) {
            tab.canGoForward = canGoForward;
            if (tab == current) {
                refreshChrome();
            }
        }

        @Override
        public void onPageStart(GeckoSession session, String url) {
            // Loading state is not shown yet.
        }

        @Override
        public void onPageStop(GeckoSession session, boolean success) {
            // See onPageStart.
        }

        @Override
        public void onTitleChange(GeckoSession session, String title) {
            tab.title = (title == null || title.isEmpty()) ? tab.url : title;
            if (!tab.secret) {
                db.updateTitle(tab.url, title);
            }
            refreshTabStrip();
        }

        @Override
        public void onExternalResponse(GeckoSession session, WebResponse response) {
            // Responses meant for another app (such as a mail link) are not downloads.
            if (!response.requestExternalApp) {
                startDownload(response);
            }
        }
    }
}
