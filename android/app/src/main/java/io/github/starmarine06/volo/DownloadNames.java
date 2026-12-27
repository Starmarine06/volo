package io.github.starmarine06.volo;

import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;

/**
 * Works out a safe file name for a download from the response headers and the URL. The name is
 * used as a file name in the Downloads folder, so path separators and control characters are removed.
 */
final class DownloadNames {

    private static final int MAX_LENGTH = 120;
    private static final String FALLBACK = "download";

    private static final Map<String, String> EXTENSIONS = new HashMap<>();

    static {
        EXTENSIONS.put("application/pdf", ".pdf");
        EXTENSIONS.put("application/zip", ".zip");
        EXTENSIONS.put("image/jpeg", ".jpg");
        EXTENSIONS.put("image/png", ".png");
        EXTENSIONS.put("image/gif", ".gif");
        EXTENSIONS.put("image/webp", ".webp");
        EXTENSIONS.put("text/plain", ".txt");
        EXTENSIONS.put("audio/mpeg", ".mp3");
        EXTENSIONS.put("video/mp4", ".mp4");
    }

    private DownloadNames() {}

    /** A file name for the download. Never empty and never contains a path. */
    static String fileName(String url, String contentDisposition, String contentType) {
        String name = fromDisposition(contentDisposition);
        if (name == null) {
            name = fromUrl(url);
        }
        name = sanitize(name);
        if (name.indexOf('.') < 0) {
            String ext = EXTENSIONS.get(mimeType(contentType));
            if (ext != null) {
                name = name + ext;
            }
        }
        return truncate(name);
    }

    /** The bare type of a Content-Type header, without parameters such as charset. */
    static String mimeType(String contentType) {
        if (contentType == null) {
            return "";
        }
        int semi = contentType.indexOf(';');
        String type = semi < 0 ? contentType : contentType.substring(0, semi);
        return type.trim().toLowerCase();
    }

    /** Header lookup that ignores case, since engines do not agree on it. */
    static String header(Map<String, String> headers, String name) {
        if (headers == null) {
            return null;
        }
        for (Map.Entry<String, String> e : headers.entrySet()) {
            if (e.getKey() != null && e.getKey().equalsIgnoreCase(name)) {
                return e.getValue();
            }
        }
        return null;
    }

    /** The filename from Content-Disposition, preferring the RFC 5987 filename* form. */
    static String fromDisposition(String value) {
        if (value == null) {
            return null;
        }
        String star = parameter(value, "filename*");
        if (star != null) {
            int q = star.indexOf("''");
            String encoded = q >= 0 ? star.substring(q + 2) : star;
            String decoded = percentDecode(encoded);
            if (!decoded.isEmpty()) {
                return decoded;
            }
        }
        String plain = parameter(value, "filename");
        return (plain == null || plain.isEmpty()) ? null : plain;
    }

    private static String parameter(String value, String key) {
        for (String part : value.split(";")) {
            String p = part.trim();
            int eq = p.indexOf('=');
            if (eq < 0) {
                continue;
            }
            if (p.substring(0, eq).trim().equalsIgnoreCase(key)) {
                String v = p.substring(eq + 1).trim();
                if (v.length() >= 2 && v.startsWith("\"") && v.endsWith("\"")) {
                    v = v.substring(1, v.length() - 1);
                }
                return v;
            }
        }
        return null;
    }

    private static String fromUrl(String url) {
        if (url == null) {
            return FALLBACK;
        }
        String path = url;
        int cut = path.indexOf('?');
        if (cut >= 0) {
            path = path.substring(0, cut);
        }
        cut = path.indexOf('#');
        if (cut >= 0) {
            path = path.substring(0, cut);
        }
        int slash = path.lastIndexOf('/');
        String last = slash >= 0 ? path.substring(slash + 1) : path;
        String decoded = percentDecode(last);
        return decoded.isEmpty() ? FALLBACK : decoded;
    }

    /** Replaces unsafe characters, drops leading dots and spaces, and falls back to "download". */
    static String sanitize(String raw) {
        String name = raw == null ? "" : raw.replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]", "_");
        name = name.trim();
        int start = 0;
        while (start < name.length() && (name.charAt(start) == '.' || name.charAt(start) == ' ')) {
            start++;
        }
        name = name.substring(start).trim();
        return name.isEmpty() ? FALLBACK : name;
    }

    private static String truncate(String name) {
        if (name.length() <= MAX_LENGTH) {
            return name;
        }
        int dot = name.lastIndexOf('.');
        if (dot > 0 && name.length() - dot <= 10) {
            String ext = name.substring(dot);
            return name.substring(0, MAX_LENGTH - ext.length()) + ext;
        }
        return name.substring(0, MAX_LENGTH);
    }

    /** Decodes %XX escapes as UTF-8. A '+' stays a '+', because this is a path, not a form. */
    static String percentDecode(String s) {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        StringBuilder plain = new StringBuilder();
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c == '%' && i + 2 < s.length()
                    && isHex(s.charAt(i + 1)) && isHex(s.charAt(i + 2))) {
                flush(out, plain);
                out.write(Integer.parseInt(s.substring(i + 1, i + 3), 16));
                i += 2;
            } else {
                plain.append(c);
            }
        }
        flush(out, plain);
        return new String(out.toByteArray(), StandardCharsets.UTF_8);
    }

    private static void flush(ByteArrayOutputStream out, StringBuilder plain) {
        byte[] bytes = plain.toString().getBytes(StandardCharsets.UTF_8);
        out.write(bytes, 0, bytes.length);
        plain.setLength(0);
    }

    private static boolean isHex(char c) {
        return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
    }
}
