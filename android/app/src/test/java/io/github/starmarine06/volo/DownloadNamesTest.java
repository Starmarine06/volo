package io.github.starmarine06.volo;

import org.junit.Test;

import java.util.HashMap;
import java.util.Map;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

public class DownloadNamesTest {

    @Test
    public void usesQuotedDispositionName() {
        assertEquals("report.pdf", DownloadNames.fileName(
                "https://example.com/get?id=7", "attachment; filename=\"report.pdf\"", null));
    }

    @Test
    public void prefersRfc5987FilenameStar() {
        assertEquals("na\u00efve.txt", DownloadNames.fileName(
                "https://example.com/x", "attachment; filename=\"plain.txt\"; filename*=UTF-8''na%C3%AFve.txt",
                null));
    }

    @Test
    public void fallsBackToUrlPathWithoutQuery() {
        assertEquals("archive.zip", DownloadNames.fileName(
                "https://example.com/files/archive.zip?token=abc#top", null, null));
    }

    @Test
    public void decodesPercentEscapesInUrlPathButKeepsPlus() {
        assertEquals("a b+c.txt", DownloadNames.fileName("https://example.com/a%20b+c.txt", null, null));
    }

    @Test
    public void stripsPathSeparatorsSoNamesCannotEscapeFolder() {
        String name = DownloadNames.fileName("https://example.com/x", "attachment; filename=\"../../etc/passwd\"", null);
        assertTrue(!name.contains("/") && !name.contains("\\"));
        assertEquals("_.._etc_passwd", name);
    }

    @Test
    public void dropsLeadingDotsSoFilesAreNotHidden() {
        assertEquals("notes.txt", DownloadNames.sanitize("...notes.txt"));
    }

    @Test
    public void emptyOrMissingNameBecomesDownload() {
        assertEquals("download", DownloadNames.fileName("https://example.com/", null, null));
        assertEquals("download", DownloadNames.sanitize("   "));
        assertEquals("download", DownloadNames.sanitize(null));
    }

    @Test
    public void addsExtensionFromKnownMimeTypeWhenMissing() {
        assertEquals("photo.jpg", DownloadNames.fileName("https://example.com/photo", null, "image/jpeg; q=1"));
    }

    @Test
    public void keepsUnknownMimeWithoutExtension() {
        assertEquals("blob", DownloadNames.fileName("https://example.com/blob", null, "application/x-foo"));
    }

    @Test
    public void truncatesLongNameButKeepsExtension() {
        StringBuilder long1 = new StringBuilder();
        for (int i = 0; i < 200; i++) {
            long1.append('a');
        }
        String name = DownloadNames.fileName("https://example.com/x",
                "attachment; filename=\"" + long1 + ".pdf\"", null);
        assertEquals(120, name.length());
        assertTrue(name.endsWith(".pdf"));
    }

    @Test
    public void mimeTypeDropsParameters() {
        assertEquals("text/html", DownloadNames.mimeType("text/html; charset=utf-8"));
        assertEquals("", DownloadNames.mimeType(null));
    }

    @Test
    public void headerLookupIgnoresCase() {
        Map<String, String> headers = new HashMap<>();
        headers.put("Content-Disposition", "attachment");
        assertEquals("attachment", DownloadNames.header(headers, "content-disposition"));
        assertEquals(null, DownloadNames.header(null, "content-type"));
    }
}
