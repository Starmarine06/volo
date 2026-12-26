package io.github.starmarine06.volo;

import org.mozilla.geckoview.GeckoSession;

/** One browser tab: its GeckoView session and what the address bar and tab strip show for it. */
final class Tab {
    final GeckoSession session = new GeckoSession();
    /** Empty until the tab has a real page. */
    String url = "";
    String title = "New tab";
    boolean canGoBack;
    boolean canGoForward;
}
