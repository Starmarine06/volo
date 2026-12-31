package io.github.starmarine06.volo;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ContentValues;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.CancellationSignal;
import android.os.Environment;
import android.os.ParcelFileDescriptor;
import android.print.PageRange;
import android.print.PrintAttributes;
import android.print.PrintDocumentAdapter;
import android.print.PrintDocumentInfo;
import android.print.PrintManager;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.text.InputType;
import android.view.inputmethod.InputMethodManager;
import android.webkit.URLUtil;
import android.widget.EditText;
import android.graphics.Bitmap;
import android.os.Build;
import android.os.Bundle;
import android.util.Base64;
import android.util.Log;
import android.view.View;
import android.view.WindowInsets;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.Toast;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.mozilla.geckoview.AllowOrDeny;
import org.mozilla.geckoview.ContentBlocking;
import org.mozilla.geckoview.GeckoResult;
import org.mozilla.geckoview.GeckoRuntime;
import org.mozilla.geckoview.GeckoRuntimeSettings;
import org.mozilla.geckoview.GeckoSession;
import org.mozilla.geckoview.GeckoSessionSettings;
import org.mozilla.geckoview.GeckoView;
import org.mozilla.geckoview.WebExtension;
import org.mozilla.geckoview.WebExtensionController;
import org.mozilla.geckoview.WebRequestError;
import org.mozilla.geckoview.WebResponse;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;

/** Android glue only: owns the views and sessions and passes events to Rust. No browser rules here. */
public final class MainActivity extends Activity {
    static { System.loadLibrary("volo"); }

    private static native String startPage(String dir);
    private static native String barPage(String dir);
    private static native String tabsPage(String dir, String tabs);
    private static native String settingsPage(String dir, String extensions, String url);
    private static native String barState(String url, boolean back, boolean loading, int tabs,
            String title, String icon);
    private static native String command(String dir, String address);
    private static native boolean blocking(String dir);
    private static native void visited(String dir, String url);
    private static native void trackerBlocked(String dir);
    private static native void saveTabs(String dir, String tabs);
    private static native String savedTabs(String dir);
    private static native String storeRedirect(String address);
    private static native String privatePage(String dir);
    private static native boolean hidesLookups(String dir);
    private static native boolean keepsBarSmall(String dir);
    private static native String errorPage(String dir);
    private static native String readerPage(String dir, int tab, String path, String name, boolean secret);

    private static final String ZAPPER = "zapper@volo";

    // A process may hold only one runtime.
    private static GeckoRuntime runtime;

    private static final class Tab {
        int id;
        GeckoSession session;
        String url = "", title = "", state = "";
        boolean pending; // restored from the last run and not loaded yet
        String shot = ""; // picture for the tab screen, a data: address
        String icon = ""; // the site's favicon, a data: address
        int scrollY;
        boolean back, loading;
        boolean secret; // private: nothing about it is written to disk
        GeckoSession reader; // our PDF reader, shown over the page while it is a document
        String readerUrl;
        File document; // the PDF the reader shows
        int reading; // counts documents, so that a slow one cannot land on a later page
        WebExtension.Port port;
    }

    private final List<Tab> tabs = new ArrayList<>();
    private Tab current;
    private int nextId = 1;
    private final GeckoSession bar = new GeckoSession();
    private final GeckoSession panel = new GeckoSession();
    private GeckoView page, toolbar;
    private View splash; // shown until the first screen has something on it
    private boolean panelOpen, backTaken, barSmall;
    private boolean findOpen; // the bar is a search box
    private String hits = ""; // "3/17", while searching
    private static final int PICK_FILE = 1;
    private boolean compact; // setting: the bar stays small until tapped
    private static final int BAR = 72, STRIP = 30; // heights of the bar's two states, in dp
    private long barChanged;
    private String dir, barUrl;
    private WebExtension zapper;
    private OnBackInvokedCallback backCallback;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        dir = getFilesDir().getAbsolutePath();
        if (runtime == null) runtime = GeckoRuntime.create(getApplicationContext(),
                new GeckoRuntimeSettings.Builder()
                        // Lets addons.mozilla.org offer its "Add to Firefox" button.
                        .extensionsWebAPIEnabled(true)
                        .contentBlocking(new ContentBlocking.Settings.Builder()
                                .antiTracking(ContentBlocking.AntiTracking.DEFAULT)
                                .enhancedTrackingProtectionLevel(ContentBlocking.EtpLevel.DEFAULT)
                                .build())
                        .build());
        hideLookups(hidesLookups(dir));
        compact = keepsBarSmall(dir);
        askBeforeInstalling();
        // Gecko starts listening for install requests only after some extension call, such as this.
        runtime.getWebExtensionController()
                .ensureBuiltIn("resource://android/assets/zapper/", ZAPPER)
                .accept(extension -> {
                    zapper = extension;
                    runtime.getWebExtensionController().setAllowedInPrivateBrowsing(extension, true);
                    for (Tab tab : tabs) listen(tab);
                });

        watchPages(bar);
        watchPages(panel);
        bar.open(runtime);
        setContentView(withSplash(layout()));
        bar.setContentDelegate(new GeckoSession.ContentDelegate() {
            @Override
            public void onFirstContentfulPaint(GeckoSession s) {
                // A restored website may be slow to arrive: do not keep the splash up for it.
                if (current.url.startsWith("http")) hideSplash();
            }
        });
        barUrl = barPage(dir);
        bar.loadUri(barUrl);
        clearReader();
        restoreTabs();
        dropUnusedFiles();
        if (state == null) open(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        open(intent);
    }

    // Encrypted name lookups with no fallback to the provider's, and HTTPS pages only.
    private static void hideLookups(boolean on) {
        GeckoRuntimeSettings settings = runtime.getSettings();
        settings.setTrustedRecursiveResolverUri("https://mozilla.cloudflare-dns.com/dns-query");
        settings.setTrustedRecursiveResolverMode(on
                ? GeckoRuntimeSettings.TRR_MODE_ONLY : GeckoRuntimeSettings.TRR_MODE_OFF);
        settings.setAllowInsecureConnections(on
                ? GeckoRuntimeSettings.HTTPS_ONLY : GeckoRuntimeSettings.ALLOW_ALL);
    }

    private View withSplash(View content) {
        ImageView mascot = new ImageView(this);
        mascot.setImageResource(R.drawable.mascot_splash);
        mascot.setScaleType(ImageView.ScaleType.CENTER);
        mascot.setBackgroundColor(getResources().getColor(R.color.paper, getTheme()));
        mascot.setClickable(true); // taps must not reach what is still hidden
        splash = mascot;
        FrameLayout all = new FrameLayout(this);
        all.addView(content);
        all.addView(mascot);
        // Never leave someone stuck behind it.
        mascot.postDelayed(this::hideSplash, 8000);
        return all;
    }

    private void hideSplash() {
        if (splash == null) return;
        ((FrameLayout) splash.getParent()).removeView(splash);
        splash = null;
        reportFullyDrawn(); // logs how long the start took
    }

    private static String host(String url) {
        String host = android.net.Uri.parse(url).getHost();
        return host == null ? "" : host;
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    // The small state is a slim strip with the icon and title. The bar slides over a page that keeps
    // its size (resizing the engine's view flashes), and Gecko is told how much of it is covered.
    private void setBarSmall(boolean small) {
        if (small == barSmall || (small && findOpen)) return;
        barSmall = small;
        barChanged = System.currentTimeMillis();
        toolbar.animate().translationY(small ? dp(BAR - STRIP) : 0).setDuration(220)
                .setUpdateListener(a -> page.setVerticalClipping(-Math.round(toolbar.getTranslationY())));
        showState();
    }

    // The tab screen has no bar, so there its page gets the whole height.
    private void showBar(boolean visible) {
        toolbar.setVisibility(visible ? View.VISIBLE : View.GONE);
        FrameLayout.LayoutParams size = (FrameLayout.LayoutParams) page.getLayoutParams();
        size.bottomMargin = visible ? dp(STRIP) : 0;
        page.setLayoutParams(size);
        page.setDynamicToolbarMaxHeight(visible ? dp(BAR - STRIP) : 0);
        page.setVerticalClipping(visible ? -Math.round(toolbar.getTranslationY()) : 0);
    }

    private void showInPage(GeckoSession session) {
        page.releaseSession();
        page.setSession(session);
        // Swapping the page's surface can leave the bar over it unpainted (black): attach it afresh.
        toolbar.post(() -> {
            toolbar.releaseSession();
            toolbar.setSession(bar);
        });
    }

    private String firstPage(Tab tab) { return tab.secret ? privatePage(dir) : startPage(dir); }

    private FrameLayout layout() {
        int paper = getResources().getColor(R.color.paper, getTheme());
        page = new GeckoView(this);
        page.coverUntilFirstPaint(paper);
        toolbar = new GeckoView(this);
        // A texture view, so that it can slide over the page's own surface.
        toolbar.setViewBackend(GeckoView.BACKEND_TEXTURE_VIEW);
        toolbar.coverUntilFirstPaint(paper);
        toolbar.setSession(bar);
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(paper);
        root.addView(page, new FrameLayout.LayoutParams(-1, -1));
        root.addView(toolbar, new FrameLayout.LayoutParams(-1, dp(BAR), android.view.Gravity.BOTTOM));
        showBar(true);
        if (Build.VERSION.SDK_INT >= 30) {
            // Keeps the bar above the navigation bar and the keyboard.
            root.setOnApplyWindowInsetsListener((view, insets) -> {
                android.graphics.Insets i = insets.getInsets(
                        WindowInsets.Type.systemBars() | WindowInsets.Type.ime());
                view.setPadding(i.left, i.top, i.right, i.bottom);
                return WindowInsets.CONSUMED;
            });
        } else {
            root.setFitsSystemWindows(true);
        }
        return root;
    }

    // ---- Tabs ----

    /** Adds a tab. With open false the session is left for Gecko to open (a link's new window). */
    private Tab newTab(boolean open) { return newTab(open, false); }

    private Tab newTab(boolean open, boolean secret) {
        Tab tab = new Tab();
        tab.id = nextId++;
        tab.secret = secret;
        tab.session = new GeckoSession(
                new GeckoSessionSettings.Builder().useTrackingProtection(blocking(dir))
                        .usePrivateMode(secret).build());
        watch(tab);
        listen(tab);
        tabs.add(tab);
        if (open) {
            tab.session.open(runtime);
            tab.session.loadUri(firstPage(tab));
        }
        return tab;
    }

    /** Brings back the last run's tabs. Each one loads only when it is first shown. */
    private void restoreTabs() {
        startPage(dir); // a restored tab may be showing it
        Tab active = null;
        try {
            JSONArray saved = new JSONArray(savedTabs(dir));
            for (int i = 0; i < saved.length(); i++) {
                JSONObject one = saved.getJSONObject(i);
                Tab tab = newTab(false);
                tab.url = one.optString("url");
                tab.title = one.optString("title");
                tab.state = one.optString("state");
                tab.icon = one.optString("icon");
                tab.shot = one.optString("shot");
                tab.pending = true;
                if (one.optBoolean("active")) active = tab;
            }
        } catch (JSONException broken) {
            throw new IllegalStateException(broken); // Rust only hands over a list of objects
        }
        if (tabs.isEmpty()) show(newTab(true));
        else show(active != null ? active : tabs.get(tabs.size() - 1));
    }

    private void load(Tab tab) {
        tab.pending = false;
        tab.session.open(runtime);
        GeckoSession.SessionState state = tab.state.isEmpty()
                ? null : GeckoSession.SessionState.fromString(tab.state);
        // The state brings the tab's back history and scroll position with it.
        if (state != null) tab.session.restoreState(state);
        else tab.session.loadUri(tab.url.isEmpty() ? startPage(dir) : tab.url);
    }

    private void save() {
        if (current == null) return; // still restoring, or closing the last tab
        JSONArray list = new JSONArray();
        try {
            for (Tab tab : tabs) {
                if (tab.secret) continue;
                list.put(new JSONObject().put("url", tab.url).put("title", tab.title)
                        .put("state", tab.state).put("shot", tab.shot).put("icon", tab.icon)
                        .put("active", tab == current));
            }
        } catch (JSONException impossible) {
            throw new IllegalStateException(impossible);
        }
        saveTabs(dir, list.toString());
    }

    private void show(Tab tab) {
        if (findOpen) closeFind();
        if (tab.pending) load(tab);
        if (current != null) shown(current).setActive(false);
        current = tab;
        panelOpen = false;
        showBar(true);
        setBarSmall(compact);
        showInPage(shown(tab));
        shown(tab).setActive(true);
        showState();
        save();
    }

    private void close(Tab tab) {
        tabs.remove(tab);
        if (tab == current) current = null;
        page.releaseSession();
        dropReader(tab);
        tab.session.close();
        if (tabs.isEmpty()) newTab(true);
        if (current == null) current = tabs.get(tabs.size() - 1);
        if (current.pending) load(current);
        save();
    }

    private Tab find(String id) {
        for (Tab tab : tabs) if (String.valueOf(tab.id).equals(id)) return tab;
        return null;
    }

    private void watch(Tab tab) {
        tab.session.setNavigationDelegate(new GeckoSession.NavigationDelegate() {
            @Override
            public void onCanGoBack(GeckoSession s, boolean value) {
                tab.back = value;
                if (tab == current) showState();
            }

            @Override
            public void onLocationChange(GeckoSession s, String to,
                    List<GeckoSession.PermissionDelegate.ContentPermission> p, Boolean gesture) {
                String next = to == null ? "" : to;
                // A picture of the page that was here before would be wrong. A restored tab keeps
                // its saved one while it loads the same address.
                if (!next.equals(tab.url) && !next.equals("about:blank")) {
                    tab.shot = "";
                    if (!host(next).equals(host(tab.url))) tab.icon = "";
                }
                if (!noFragment(next).equals(noFragment(tab.url))) dropReader(tab);
                tab.url = next;
                // Checked here, not on load requests: the stores change pages without loading.
                String instead = storeRedirect(next);
                if (!instead.isEmpty()) {
                    Toast.makeText(MainActivity.this, R.string.firefox_instead, Toast.LENGTH_LONG).show();
                    // Replacing the store's history entry keeps Back from bouncing off it.
                    tab.session.load(new GeckoSession.Loader().uri(instead)
                            .flags(GeckoSession.LOAD_FLAGS_REPLACE_HISTORY));
                    return;
                }
                if (!tab.secret) visited(dir, tab.url);
                if (tab == current) showState();
                save();
            }

            @Override
            public GeckoResult<String> onLoadError(GeckoSession s, String uri, WebRequestError error) {
                return GeckoResult.fromValue(errorPage(dir));
            }

            @Override
            public GeckoResult<GeckoSession> onNewSession(GeckoSession s, String uri) {
                Tab opened = newTab(false, tab.secret);
                // After this returns, so Gecko has the session before it is put on screen.
                page.post(() -> show(opened));
                return GeckoResult.fromValue(opened.session);
            }
        });
        tab.session.setContentDelegate(new GeckoSession.ContentDelegate() {
            @Override
            public void onFirstContentfulPaint(GeckoSession s) {
                if (tab == current) hideSplash();
            }

            @Override
            public void onExternalResponse(GeckoSession s, WebResponse response) {
                download(tab, response);
            }

            @Override
            public void onTitleChange(GeckoSession s, String title) {
                tab.title = title == null ? "" : title;
                if (tab == current) showState();
                save();
            }
        });
        tab.session.setProgressDelegate(new GeckoSession.ProgressDelegate() {
            @Override
            public void onPageStart(GeckoSession s, String to) {
                tab.loading = true;
                if (tab == current) {
                    setBarSmall(compact);
                    showState();
                }
            }

            @Override
            public void onSessionStateChange(GeckoSession s, GeckoSession.SessionState state) {
                String text = state.toString();
                tab.state = text == null ? "" : text;
                save();
            }

            @Override
            public void onPageStop(GeckoSession s, boolean ok) {
                tab.loading = false;
                if (tab == current) showState();
                tab.session.isPdfJs().accept(pdf -> {
                    if (Boolean.TRUE.equals(pdf)) read(tab);
                });
            }
        });
        tab.session.setScrollDelegate(scrolls(tab));
        tab.session.setContentBlockingDelegate(new ContentBlocking.Delegate() {
            @Override
            public void onContentBlocked(GeckoSession s, ContentBlocking.BlockEvent event) {
                trackerBlocked(dir);
            }
        });
    }

    private GeckoSession.ScrollDelegate scrolls(Tab tab) {
        return new GeckoSession.ScrollDelegate() {
            @Override
            public void onScrollChanged(GeckoSession s, int x, int y) {
                int moved = y - tab.scrollY;
                if (y > 0 && Math.abs(moved) < 24) return; // wait for a real movement
                tab.scrollY = y;
                // Resizing the bar resizes the page, which scrolls it a little: ignore that echo.
                if (tab == current && !panelOpen && System.currentTimeMillis() - barChanged > 400) {
                    setBarSmall(compact || (y > 0 && moved > 0));
                }
            }
        };
    }

    /** Gives the element remover in this tab a line to the app. */
    private void listen(Tab tab) {
        if (zapper == null) return;
        tab.session.getWebExtensionController().setMessageDelegate(zapper, new WebExtension.MessageDelegate() {
            @Override
            public void onConnect(WebExtension.Port port) {
                tab.port = port;
                port.setDelegate(new WebExtension.PortDelegate() {
                    @Override
                    public void onPortMessage(Object message, WebExtension.Port from) {
                        String icon = message instanceof JSONObject ? ((JSONObject) message).optString("icon") : "";
                        if (!icon.startsWith("data:image/") || icon.length() > 90000) return;
                        tab.icon = icon;
                        if (tab == current) showState();
                        save();
                    }

                    @Override
                    public void onDisconnect(WebExtension.Port gone) {
                        if (tab.port == gone) tab.port = null;
                    }
                });
            }
        }, "volo");
    }

    private void tellPage(String action) {
        show(current);
        if (current.port == null) return;
        try {
            current.port.postMessage(new JSONObject().put("action", action));
        } catch (JSONException impossible) {
            throw new IllegalStateException(impossible);
        }
    }

    // ---- The toolbar and the panels are pages; their taps arrive as load requests ----

    private void watchPages(GeckoSession own) {
        own.setNavigationDelegate(new GeckoSession.NavigationDelegate() {
            @Override
            public GeckoResult<AllowOrDeny> onLoadRequest(GeckoSession s, LoadRequest request) {
                if (request.uri.startsWith("file:")) return GeckoResult.allow();
                act(command(dir, request.uri));
                return GeckoResult.deny();
            }
        });
    }

    private void act(String action) {
        String[] parts = action.split(" ", 2);
        String value = parts.length > 1 ? parts[1] : "";
        switch (parts[0]) {
            case "back": goBack(); break;
            case "find-open":
                if (panelOpen) show(current);
                if (current.reader != null) { // the reader has its own search
                    current.reader.loadUri(current.readerUrl + "#find");
                    break;
                }
                findOpen = true;
                setBarSmall(false);
                toolbar.requestFocus();
                showState();
                break;
            case "find": find(value, 0); break;
            case "find-next": find(null, 0); break;
            case "find-prev": find(null, GeckoSession.FINDER_FIND_BACKWARDS); break;
            case "find-close": closeFind(); break;
            case "share": share(); break;
            case "save": saveDocument(); break;
            case "print": printDocument(); break;
            case "open-file":
                startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT)
                        .addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf"), PICK_FILE);
                break;
            case "reload": dropReader(current); show(current); current.session.reload(); break;
            case "expand": setBarSmall(false); break;
            case "stop": current.session.stop(); break;
            case "home": show(current); current.session.loadUri(firstPage(current)); break;
            case "load": show(current); current.session.loadUri(value); break;
            case "tabs": leavePage(this::showTabs); break;
            case "settings": showSettings(); break;
            case "new": leavePage(() -> show(newTab(true))); break;
            case "new-private": show(newTab(true, true)); break;
            case "done": show(current); break;
            case "select": {
                Tab tab = find(value);
                if (tab != null) show(tab);
                break;
            }
            case "close": {
                Tab tab = find(value);
                if (tab != null) {
                    close(tab);
                    showTabs();
                }
                break;
            }
            case "blocking":
                for (Tab tab : tabs) tab.session.getSettings().setUseTrackingProtection(value.equals("on"));
                showSettings();
                break;
            case "hide":
                hideLookups(value.equals("on"));
                showSettings();
                break;
            case "compact":
                compact = value.equals("on");
                showSettings();
                break;
            case "zap": case "restore": tellPage(parts[0]); break;
            case "ext-remove": remove(value); break;
            case "clear-history":
                // The tabs' own back history is saved with them, so it goes too.
                for (Tab tab : tabs) {
                    tab.state = "";
                    if (!tab.pending) tab.session.purgeHistory();
                }
                save();
                showSettings();
                break;
            case "privacy-policy":
                show(newTab(true));
                current.session.loadUri("https://devnambiar.in/volo/android/privacy");
                break;
            case "get-extensions":
                show(newTab(true));
                current.session.loadUri("https://addons.mozilla.org/android/");
                break;
            default: break;
        }
    }

    private void showPanel(String uri) {
        panelOpen = true;
        setBarSmall(compact);
        // Opened on first use, so starting up does not wait for it.
        if (!panel.isOpen()) panel.open(runtime);
        showInPage(panel);
        panel.loadUri(uri);
        showState();
    }

    /** Takes a picture of the page on screen for its tab card, then carries on. */
    private void leavePage(Runnable then) {
        if (panelOpen) {
            then.run();
            return;
        }
        Tab shown = current;
        page.capturePixels().accept(bitmap -> {
            if (bitmap != null) {
                shown.shot = picture(bitmap);
                save();
            }
            then.run();
        }, failed -> {
            Log.w("Volo", "No picture of the tab", failed);
            then.run();
        });
    }

    private static String picture(Bitmap full) {
        // Drop the black band a capture has when the keyboard was closing: that part is not drawn yet.
        int drawn = full.getHeight();
        while (drawn > 1 && full.getPixel(2, drawn - 1) == 0xFF000000
                && full.getPixel(full.getWidth() / 2, drawn - 1) == 0xFF000000
                && full.getPixel(full.getWidth() - 3, drawn - 1) == 0xFF000000) drawn--;
        full = Bitmap.createBitmap(full, 0, 0, full.getWidth(), drawn);
        int width = 360, height = Math.max(1, full.getHeight() * width / full.getWidth());
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        Bitmap.createScaledBitmap(full, width, height, true).compress(Bitmap.CompressFormat.JPEG, 70, bytes);
        return "data:image/jpeg;base64," + Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP);
    }

    private void showTabs() {
        JSONArray list = new JSONArray();
        try {
            for (Tab tab : tabs) {
                JSONObject card = new JSONObject().put("id", tab.id).put("active", tab == current);
                // The tab screen is a file on disk, so a private tab's card says nothing about it.
                if (tab.secret) card.put("secret", true).put("url", "").put("title", "");
                else card.put("title", tab.title).put("url", tab.url).put("shot", tab.shot).put("icon", tab.icon);
                list.put(card);
            }
        } catch (JSONException impossible) {
            throw new IllegalStateException(impossible);
        }
        showBar(false); // the tab screen has its own buttons
        showPanel(tabsPage(dir, list.toString()));
    }

    private void showSettings() {
        runtime.getWebExtensionController().list().accept(extensions -> {
            JSONArray list = new JSONArray();
            try {
                for (WebExtension e : extensions) {
                    if (!ZAPPER.equals(e.id)) list.put(new JSONObject().put("id", e.id).put("name", e.metaData.name));
                }
            } catch (JSONException impossible) {
                throw new IllegalStateException(impossible);
            }
            showPanel(settingsPage(dir, list.toString(), current.url));
        });
    }

    private void remove(String id) {
        runtime.getWebExtensionController().list().accept(extensions -> {
            for (WebExtension e : extensions) {
                if (e.id.equals(id) && !ZAPPER.equals(id)) {
                    runtime.getWebExtensionController().uninstall(e).accept(done -> showSettings());
                }
            }
        });
    }

    // ---- Documents: search, pages, saving, sharing and opening ----

    private void find(String text, int flags) {
        GeckoSession searched = current.session;
        searched.getFinder().setDisplayFlags(GeckoSession.FINDER_DISPLAY_HIGHLIGHT_ALL);
        if (text != null && text.isEmpty()) {
            searched.getFinder().clear();
            return;
        }
        searched.getFinder().find(text, flags).accept(result -> {
            if (!findOpen || searched != current.session || result == null) return;
            // The viewer may not know the total; say what it does know.
            hits = !result.found ? "0" : result.total > 0 ? result.current + "/" + result.total : "";
            showState();
        });
    }

    private void closeFind() {
        findOpen = false;
        hits = "";
        current.session.getFinder().clear();
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(toolbar.getWindowToken(), 0);
        showState();
    }

    private static String noFragment(String url) {
        int at = url.indexOf('#');
        return at < 0 ? url : url.substring(0, at);
    }

    // Our reader takes the place of the engine's bare viewer: the engine hands over the document,
    // and the core writes a reader page around it.
    private GeckoSession shown(Tab tab) { return tab.reader != null ? tab.reader : tab.session; }

    private File readerFile(Tab tab, String name) { return new File(dir, "reader/" + name + tab.id); }

    private void read(Tab tab) {
        if (tab.reader != null) return;
        int turn = ++tab.reading;
        String name = fileName(tab);
        File folder = new File(dir, "reader");
        folder.mkdirs();
        File document = readerFile(tab, "doc-");
        tab.session.getPdfFileSaver().save().accept(response -> {
            if (response == null || response.body == null) return; // the engine's viewer stays
            new Thread(() -> {
                try (InputStream in = response.body; OutputStream out = new FileOutputStream(document)) {
                    copy(in, out);
                } catch (IOException error) {
                    Log.w("Volo", "Could not read the document", error);
                    return;
                }
                String url = readerPage(dir, tab.id, document.getPath(), name, tab.secret);
                if (!url.isEmpty()) runOnUiThread(() -> showReader(tab, turn, url, document));
            }).start();
        }, error -> Log.w("Volo", "Could not read the document", error));
    }

    private void showReader(Tab tab, int turn, String url, File document) {
        if (turn != tab.reading || !tabs.contains(tab) || tab.reader != null) return;
        GeckoSession reader = new GeckoSession(new GeckoSessionSettings.Builder().usePrivateMode(tab.secret).build());
        watchPages(reader);
        reader.setScrollDelegate(scrolls(tab));
        reader.setContentDelegate(new GeckoSession.ContentDelegate() {
            @Override
            public void onFirstContentfulPaint(GeckoSession s) {
                if (tab == current) hideSplash();
            }
        });
        reader.open(runtime);
        reader.loadUri(url);
        tab.reader = reader;
        tab.readerUrl = url;
        tab.document = document;
        if (tab == current && !panelOpen) {
            showInPage(reader);
            tab.session.setActive(false);
            reader.setActive(true);
        }
    }

    private void dropReader(Tab tab) {
        tab.reading++;
        GeckoSession reader = tab.reader;
        if (reader == null) return;
        tab.reader = null;
        tab.document = null;
        if (tab == current && !panelOpen) {
            showInPage(tab.session);
            tab.session.setActive(true);
        }
        reader.close();
        readerFile(tab, "doc-").delete();
        new File(dir, "reader/data-" + tab.id + ".js").delete();
        new File(dir, "reader/index-" + tab.id + ".html").delete();
    }

    /** Documents left over from the last run are not kept. */
    private void clearReader() {
        File[] files = new File(dir, "reader").listFiles();
        if (files != null) for (File file : files) file.delete();
    }

    private void share() {
        show(current);
        if (current.document == null) {
            startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND)
                    .setType("text/plain").putExtra(Intent.EXTRA_TEXT, current.url), null));
            return;
        }
        File from = current.document;
        String name = fileName(current);
        File folder = SharedFile.folder(this);
        folder.mkdirs();
        for (File old : folder.listFiles()) old.delete();
        File file = new File(folder, name);
        new Thread(() -> {
            try (InputStream in = new FileInputStream(from); OutputStream out = new FileOutputStream(file)) {
                copy(in, out);
            } catch (IOException error) {
                runOnUiThread(() -> failed("Could not share the document", error));
                return;
            }
            Uri uri = SharedFile.address(this, file);
            Intent send = new Intent(Intent.ACTION_SEND).setType("application/pdf")
                    .putExtra(Intent.EXTRA_STREAM, uri)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            send.setClipData(ClipData.newRawUri(name, uri)); // lets the share sheet show the name
            runOnUiThread(() -> startActivity(Intent.createChooser(send, null)));
        }).start();
    }

    private static String fileName(Tab tab) {
        String name = URLUtil.guessFileName(noFragment(tab.url), null, "application/pdf");
        // ".../pdf/1706.03762" looks as if it already had an ending.
        return name.toLowerCase(java.util.Locale.ROOT).endsWith(".pdf") ? name : name + ".pdf";
    }

    private void saveDocument() {
        show(current);
        if (current.document == null) return;
        try {
            store(new FileInputStream(current.document), fileName(current), "application/pdf", uri -> {});
        } catch (IOException gone) {
            failed("Could not save the document", gone);
        }
    }

    private void printDocument() {
        show(current);
        File document = current.document;
        if (document == null) return;
        String name = fileName(current);
        getSystemService(PrintManager.class).print(name, new PrintDocumentAdapter() {
            @Override
            public void onLayout(PrintAttributes old, PrintAttributes now, CancellationSignal cancel,
                    LayoutResultCallback done, Bundle extras) {
                done.onLayoutFinished(new PrintDocumentInfo.Builder(name)
                        .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).build(), true);
            }

            @Override
            public void onWrite(PageRange[] pages, ParcelFileDescriptor to, CancellationSignal cancel,
                    WriteResultCallback done) {
                try (InputStream in = new FileInputStream(document);
                        OutputStream out = new FileOutputStream(to.getFileDescriptor())) {
                    copy(in, out);
                    done.onWriteFinished(new PageRange[] {PageRange.ALL_PAGES});
                } catch (IOException error) {
                    done.onWriteFailed(error.getMessage());
                }
            }
        }, null);
    }

    /** A link or button that sends a file instead of a page. */
    private void download(Tab tab, WebResponse response) {
        if (response.body == null) return;
        String type = response.headers.get("Content-Type");
        String name = URLUtil.guessFileName(response.uri, response.headers.get("Content-Disposition"), type);
        boolean pdf = name.toLowerCase(java.util.Locale.ROOT).endsWith(".pdf")
                || (type != null && type.startsWith("application/pdf"));
        String mime = pdf ? "application/pdf"
                : type == null ? "application/octet-stream" : type.split(";")[0].trim();
        store(response.body, name, mime, uri -> {
            if (!pdf || tab.reader != null || Build.VERSION.SDK_INT < 29) return;
            new AlertDialog.Builder(this).setTitle(name).setMessage("Saved to Downloads.")
                    .setPositiveButton("Open", (d, w) -> openDocument(uri))
                    .setNegativeButton("Close", null)
                    .show();
        });
    }

    /** Writes a file to Downloads off the main thread, then hands back its address. */
    private void store(InputStream from, String name, String mime, Consumer<Uri> then) {
        new Thread(() -> {
            try (InputStream in = from) {
                Uri saved;
                if (Build.VERSION.SDK_INT >= 29) {
                    ContentValues row = new ContentValues();
                    row.put(MediaStore.Downloads.DISPLAY_NAME, name);
                    row.put(MediaStore.Downloads.MIME_TYPE, mime);
                    row.put(MediaStore.Downloads.IS_PENDING, 1);
                    saved = getContentResolver().insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, row);
                    if (saved == null) throw new IOException("Downloads refused the file");
                    try (OutputStream out = getContentResolver().openOutputStream(saved)) {
                        copy(in, out);
                    } catch (IOException broken) {
                        getContentResolver().delete(saved, null, null); // no half files
                        throw broken;
                    }
                    row.clear();
                    row.put(MediaStore.Downloads.IS_PENDING, 0);
                    getContentResolver().update(saved, row, null, null);
                } else {
                    // Before Android 10 the shared folder needs a permission; this one does not.
                    File file = free(getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), name);
                    try (OutputStream out = new FileOutputStream(file)) {
                        copy(in, out);
                    }
                    saved = Uri.fromFile(file);
                }
                Uri done = saved;
                runOnUiThread(() -> {
                    Toast.makeText(this, "Saved " + name, Toast.LENGTH_SHORT).show();
                    then.accept(done);
                });
            } catch (IOException error) {
                runOnUiThread(() -> failed("Could not save " + name, error));
            }
        }).start();
    }

    private void failed(String message, Throwable why) {
        Log.w("Volo", message, why);
        Toast.makeText(this, message, Toast.LENGTH_LONG).show();
    }

    private static void copy(InputStream in, OutputStream out) throws IOException {
        byte[] block = new byte[65536];
        for (int n; (n = in.read(block)) > 0; ) out.write(block, 0, n);
    }

    private static File free(File folder, String name) {
        File file = new File(folder, name);
        int dot = name.lastIndexOf('.') < 0 ? name.length() : name.lastIndexOf('.');
        for (int i = 2; file.exists(); i++) {
            file = new File(folder, name.substring(0, dot) + " (" + i + ")" + name.substring(dot));
        }
        return file;
    }

    /** Something another app, or the system, asked this one to show. */
    private void open(Intent intent) {
        Uri data = intent == null ? null : intent.getData();
        if (data == null || !Intent.ACTION_VIEW.equals(intent.getAction())) return;
        String scheme = data.getScheme() == null ? "" : data.getScheme();
        if (scheme.equals("http") || scheme.equals("https")) openAddress(data.toString());
        else if (scheme.equals("content")) openDocument(data); // never file:, which could name our own
    }

    private void openAddress(String url) {
        Tab tab = newTab(false);
        tab.url = url;
        tab.pending = true;
        leavePage(() -> show(tab)); // the tab being left keeps a picture for its card
    }

    /** Copies a PDF in, because permission to read the original ends with this run. */
    private void openDocument(Uri from) {
        String name = "document.pdf";
        try (Cursor about = getContentResolver().query(from,
                new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (about != null && about.moveToFirst() && about.getString(0) != null) name = about.getString(0);
        } catch (SecurityException refused) {
            failed("Could not open the file", refused);
            return;
        }
        name = name.replaceAll("[^\\p{L}\\p{N} ._()-]", "_");
        if (!name.toLowerCase(java.util.Locale.ROOT).endsWith(".pdf")) name += ".pdf";
        File folder = new File(dir, "opened");
        folder.mkdirs();
        File copy = free(folder, name);
        new Thread(() -> {
            try (InputStream in = getContentResolver().openInputStream(from);
                    OutputStream out = new FileOutputStream(copy)) {
                if (in == null) throw new IOException("Nothing to read");
                copy(in, out);
                runOnUiThread(() -> openAddress(Uri.fromFile(copy).toString()));
            } catch (IOException | SecurityException error) {
                copy.delete();
                runOnUiThread(() -> failed("Could not open the file", error));
            }
        }).start();
    }

    /** Copies of opened files are kept only while a tab shows them. */
    private void dropUnusedFiles() {
        File[] files = new File(dir, "opened").listFiles();
        if (files == null) return;
        for (File file : files) {
            String address = Uri.fromFile(file).toString();
            boolean used = false;
            for (Tab tab : tabs) used |= noFragment(tab.url).equals(address);
            if (!used) file.delete();
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        if (request == PICK_FILE && result == RESULT_OK && data != null && data.getData() != null) {
            openDocument(data.getData());
        }
    }

    // ---- Back ----

    private void goBack() {
        if (findOpen) closeFind();
        else if (panelOpen) show(current);
        else current.session.goBack();
    }

    private void showState() {
        boolean canGoBack = panelOpen || current.back;
        takeBack(canGoBack || findOpen);
        if (barUrl == null) return;
        String state = barState(current.url, canGoBack, current.loading, tabs.size(), current.title, current.icon)
                + (current.secret ? "&private=1" : "") + (barSmall ? "&small=1" : "")
                + (findOpen ? "&find=1&hits=" + Uri.encode(hits) : "");
        // Replacing keeps the bar from piling up a history entry, icon and all, for every change.
        bar.load(new GeckoSession.Loader().uri(barUrl + "#" + state).flags(GeckoSession.LOAD_FLAGS_REPLACE_HISTORY));
    }

    // Android 13 and later: take the back gesture only while there is somewhere to go back to.
    private void takeBack(boolean wanted) {
        if (Build.VERSION.SDK_INT < 33 || wanted == backTaken) return;
        backTaken = wanted;
        if (backCallback == null) backCallback = this::goBack;
        if (wanted) getOnBackInvokedDispatcher()
                .registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, backCallback);
        else getOnBackInvokedDispatcher().unregisterOnBackInvokedCallback(backCallback);
    }

    // Android 12 and earlier.
    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (findOpen || panelOpen || current.back) goBack();
        else super.onBackPressed();
    }

    // Without this delegate GeckoView refuses every extension install.
    private void askBeforeInstalling() {
        runtime.getWebExtensionController().setPromptDelegate(new WebExtensionController.PromptDelegate() {
            @Override
            public GeckoResult<WebExtension.PermissionPromptResponse> onInstallPromptRequest(
                    WebExtension extension, String[] permissions, String[] origins, String[] data) {
                GeckoResult<WebExtension.PermissionPromptResponse> answer = new GeckoResult<>();
                String wants = String.join("\n", permissions) + "\n" + String.join("\n", origins);
                new AlertDialog.Builder(MainActivity.this)
                        .setTitle("Add " + extension.metaData.name + "?")
                        .setMessage("It asks for:\n" + wants.trim())
                        .setPositiveButton("Add", (d, w) -> answer.complete(allow(true)))
                        .setNegativeButton("Cancel", (d, w) -> answer.complete(allow(false)))
                        .setOnCancelListener(d -> answer.complete(allow(false)))
                        .show();
                return answer;
            }
        });
    }

    // Private browsing and data collection stay off until the user turns them on.
    private static WebExtension.PermissionPromptResponse allow(boolean yes) {
        return new WebExtension.PermissionPromptResponse(yes, false, false);
    }

    @Override
    protected void onDestroy() {
        for (Tab tab : tabs) {
            if (tab.reader != null) tab.reader.close();
            tab.session.close();
        }
        bar.close();
        panel.close();
        super.onDestroy();
    }
}
