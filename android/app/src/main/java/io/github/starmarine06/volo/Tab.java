package io.github.starmarine06.volo;

import org.mozilla.geckoview.GeckoSession;
import org.mozilla.geckoview.GeckoSessionSettings;

/**
 * One browser tab: its GeckoView session and what the address bar and tab strip show for it.
 * A secret tab runs its session in private mode, so the engine keeps no history or cookies for it.
 */
final class Tab {
    final boolean secret;
    final GeckoSession session;
    /** Empty until the tab has a real page. */
    String url = "";
    String title = "New tab";
    boolean canGoBack;
    boolean canGoForward;

    Tab(boolean secret) {
        this.secret = secret;
        this.session = secret
                ? new GeckoSession(new GeckoSessionSettings.Builder().usePrivateMode(true).build())
                : new GeckoSession();
    }
}
