//! Blocks requests to known advertising and tracking hosts.

use std::collections::HashSet;
use std::path::Path;

/// A short starter list. `blocklist.txt` in the profile folder adds to it.
const BUILT_IN: &str = "
doubleclick.net googlesyndication.com googleadservices.com google-analytics.com googletagservices.com
googletagmanager.com adservice.google.com amazon-adsystem.com adnxs.com adsrvr.org adform.net
rubiconproject.com pubmatic.com openx.net casalemedia.com criteo.com criteo.net taboola.com
outbrain.com scorecardresearch.com quantserve.com quantcount.com moatads.com adsafeprotected.com
doubleverify.com bluekai.com demdex.net everesttech.net krxd.net mathtag.com rlcdn.com agkn.com
bidswitch.net smartadserver.com sharethrough.com triplelift.com 3lift.com yieldmo.com media.net
ads-twitter.com analytics.twitter.com connect.facebook.net an.facebook.com hotjar.com mouseflow.com
fullstory.com mixpanel.com segment.io segment.com chartbeat.com chartbeat.net newrelic.com
nr-data.net branch.io appsflyer.com adjust.com onesignal.com pushengage.com popads.net popcash.net
propellerads.com revcontent.com mgid.com zedo.com serving-sys.com flashtalking.com teads.tv
spotxchange.com spotx.tv indexww.com contextweb.com gumgum.com sonobi.com 33across.com lijit.com
sovrn.com exelator.com eyeota.net crwdcntrl.net tapad.com addthis.com sharethis.com
";

#[derive(Default)]
pub struct Blocker {
    hosts: HashSet<String>,
}

impl Blocker {
    pub fn load(extra: &Path) -> Self {
        let mut blocker = Self::default();
        blocker.add(BUILT_IN);
        if let Ok(text) = std::fs::read_to_string(extra) {
            blocker.add(&text);
        }
        blocker
    }

    /// Accepts plain host names, hosts-file lines and `||host^` filter lines.
    pub fn add(&mut self, text: &str) {
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with(['#', '!', '[', '@']) {
                continue;
            }
            if let Some(rule) = line.strip_prefix("||") {
                if let Some(host) = rule.strip_suffix('^') {
                    self.insert(host);
                }
                continue;
            }
            let mut words = line.split_whitespace().peekable();
            if matches!(words.peek(), Some(&"0.0.0.0" | &"127.0.0.1")) {
                words.next();
            }
            for word in words {
                if word.starts_with('#') {
                    break;
                }
                self.insert(word);
            }
        }
    }

    fn insert(&mut self, host: &str) {
        if host.contains('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c)) {
            self.hosts.insert(host.to_ascii_lowercase());
        }
    }

    pub fn blocks(&self, host: &str) -> bool {
        let mut rest = host;
        loop {
            if self.hosts.contains(rest) {
                return true;
            }
            match rest.split_once('.') {
                Some((_, parent)) => rest = parent,
                None => return false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_host_and_subdomains_only() {
        let mut blocker = Blocker::default();
        blocker.add("ads.test\n0.0.0.0 track.test\n||filter.test^\n! comment.test\nlocalhost");
        for host in ["ads.test", "a.b.ads.test", "track.test", "filter.test"] {
            assert!(blocker.blocks(host), "{host}");
        }
        for host in ["notads.test", "test", "comment.test", "localhost"] {
            assert!(!blocker.blocks(host), "{host}");
        }
    }
}
