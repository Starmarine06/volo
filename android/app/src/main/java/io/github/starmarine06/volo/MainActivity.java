package io.github.starmarine06.volo;

import android.app.Activity;
import android.app.AlertDialog;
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

import java.io.ByteArrayOutputStream;
import java.util.ArrayList;
import java.util.List;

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
        restoreTabs();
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
        if (small == barSmall) return;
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
        if (tab.pending) load(tab);
        if (current != null) current.session.setActive(false);
        current = tab;
        panelOpen = false;
        showBar(true);
        setBarSmall(compact);
        showInPage(tab.session);
        tab.session.setActive(true);
        showState();
        save();
    }

    private void close(Tab tab) {
        tabs.remove(tab);
        if (tab == current) current = null;
        page.releaseSession();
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
            }
        });
        tab.session.setScrollDelegate(new GeckoSession.ScrollDelegate() {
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
        });
        tab.session.setContentBlockingDelegate(new ContentBlocking.Delegate() {
            @Override
            public void onContentBlocked(GeckoSession s, ContentBlocking.BlockEvent event) {
                trackerBlocked(dir);
            }
        });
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
            case "reload": show(current); current.session.reload(); break;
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

    // ---- Back ----

    private void goBack() {
        if (panelOpen) show(current);
        else current.session.goBack();
    }

    private void showState() {
        boolean canGoBack = panelOpen || current.back;
        takeBack(canGoBack);
        if (barUrl == null) return;
        String state = barState(current.url, canGoBack, current.loading, tabs.size(), current.title, current.icon)
                + (current.secret ? "&private=1" : "") + (barSmall ? "&small=1" : "");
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
        if (panelOpen || current.back) goBack();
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
        for (Tab tab : tabs) tab.session.close();
        bar.close();
        panel.close();
        super.onDestroy();
    }
}
