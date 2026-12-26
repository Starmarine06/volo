package io.github.starmarine06.volo;

import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.regex.Pattern;

/**
 * Turns what the user typed into an address, or into a search when it is not one.
 * Same rules as the desktop home page (src/home.html, destination()).
 */
public final class Destinations {

    public static final String SEARCH_TEMPLATE = "https://duckduckgo.com/?q=%s";

    private static final Pattern WEB_URL =
            Pattern.compile("^https?://\\S+$", Pattern.CASE_INSENSITIVE);
    private static final Pattern HOST_LIKE = Pattern.compile(
            "^(localhost(:\\d+)?(/\\S*)?|[^\\s/]+\\.[a-z]{2,}(:\\d+)?(/\\S*)?)$",
            Pattern.CASE_INSENSITIVE);
    private static final Pattern WHITESPACE = Pattern.compile("\\s");

    private Destinations() {}

    /** The page to open for this text, or null when the text is blank. */
    public static String resolve(String text) {
        return resolve(text, SEARCH_TEMPLATE);
    }

    public static String resolve(String text, String searchTemplate) {
        if (text == null) {
            return null;
        }
        String typed = text.trim();
        if (typed.isEmpty()) {
            return null;
        }
        if (WEB_URL.matcher(typed).matches()) {
            return typed;
        }
        if (!WHITESPACE.matcher(typed).find() && HOST_LIKE.matcher(typed).matches()) {
            return "https://" + typed;
        }
        // encodeURIComponent-style: spaces become %20, not +.
        String encoded = URLEncoder.encode(typed, StandardCharsets.UTF_8).replace("+", "%20");
        return searchTemplate.replace("%s", encoded);
    }
}
