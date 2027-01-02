import UIKit
import WebKit

final class Tab {
    let id: Int
    let secret: Bool
    var web: WKWebView? // made when the tab is first shown
    var url = "", title = "", state = "", shot = "", icon = ""
    var watching: [NSKeyValueObservation] = []
    var lastScroll: CGFloat = 0
    var reader: WKWebView? // our PDF reader, shown over the page while it is a document
    var readerPage: URL?
    var document: URL? // the PDF the reader shows
    var documentAddress: String?
    var isPDF = false

    init(id: Int, secret: Bool) {
        self.id = id
        self.secret = secret
    }
}

private let barHeight: CGFloat = 72, stripHeight: CGFloat = 30 // the bar's two states

/// Common trackers, blocked when loaded by a site that is not their own.
private let trackers = [
    "google-analytics.com", "googletagmanager.com", "doubleclick.net", "googlesyndication.com",
    "googleadservices.com", "connect.facebook.net", "scorecardresearch.com", "quantserve.com",
    "hotjar.com", "mixpanel.com", "segment.io", "criteo.com", "taboola.com", "outbrain.com",
    "adnxs.com", "amazon-adsystem.com", "adsrvr.org", "moatads.com", "chartbeat.com", "clarity.ms",
]

final class Browser: UIViewController {
    var tabs: [Tab] = []
    var current: Tab!
    var nextId = 1
    var panelOpen = false
    var barSmall = false
    var compact = false
    var barChanged = Date.distantPast
    var barReady = false

    private let holder = UIView() // the page, or the tab screen and settings
    var holderBottom: NSLayoutConstraint!
    private var barTall: NSLayoutConstraint!, barFull: NSLayoutConstraint!
    private var typing = false, typedOver = 0
    var bar: WKWebView!
    var panel: WKWebView!
    var splash: UIView?
    var privateStore: WKWebsiteDataStore?
    var rules: WKContentRuleList?
    var downloads: [ObjectIdentifier: (Purpose, URL?)] = [:]
    var pickingExtension = false
    let addButton = UIButton(type: .system) // shown on an add-on's page

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor(named: "Paper")
        compact = Core.call("compact") == "true"

        bar = ownPage()
        bar.scrollView.isScrollEnabled = false
        panel = ownPage()
        for part in [holder, bar as UIView] {
            part.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(part)
        }
        let safe = view.safeAreaLayoutGuide
        holderBottom = holder.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor, constant: -barHeight)
        barTall = bar.heightAnchor.constraint(equalToConstant: barHeight)
        barFull = bar.topAnchor.constraint(equalTo: safe.topAnchor)
        NSLayoutConstraint.activate([
            holder.topAnchor.constraint(equalTo: safe.topAnchor),
            holder.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            holder.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            holderBottom,
            bar.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            bar.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            bar.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor),
            barTall,
        ])
        showSplash()
        load(Core.call("bar"), in: bar)
        compileRules()
        if #available(iOS 18.4, *) {
            Extensions.shared.screen = self
            Extensions.shared.loadSaved()
            offerStoreButton()
        }
        // Asked before the tabs are restored: that saves them, and saved tabs mean an old user.
        let setup = Core.call("needsSetup") == "true"
        restoreTabs()
        dropUnusedFiles()
        if setup { showTour() }
        runDemo()
    }

    // MARK: - Web views

    /// The bar and the panels: our own pages, the only ones allowed to give the app commands.
    func ownPage() -> WKWebView {
        let web = WKWebView(frame: .zero)
        web.navigationDelegate = self
        web.isOpaque = false
        web.backgroundColor = .clear
        web.scrollView.backgroundColor = .clear
        web.scrollView.contentInsetAdjustmentBehavior = .never
        return web
    }

    func load(_ address: String, in web: WKWebView) {
        guard let url = URL(string: address) else { return }
        if url.isFileURL {
            web.loadFileURL(url, allowingReadAccessTo: Core.folder)
        } else {
            web.load(URLRequest(url: url))
        }
    }

    func configuration(secret: Bool) -> WKWebViewConfiguration {
        let configuration = WKWebViewConfiguration()
        if secret {
            // One store for all private tabs, thrown away with the last of them.
            let store = privateStore ?? .nonPersistent()
            privateStore = store
            configuration.websiteDataStore = store
        }
        configuration.allowsInlineMediaPlayback = true
        if #available(iOS 18.4, *) { configuration.webExtensionController = Extensions.shared.controller }
        let scripts = configuration.userContentController
        if let file = Bundle.main.url(forResource: "zap", withExtension: "js"),
           let source = try? String(contentsOf: file, encoding: .utf8) {
            scripts.addUserScript(WKUserScript(source: source, injectionTime: .atDocumentEnd,
                                               forMainFrameOnly: true, in: .defaultClient))
        }
        scripts.addScriptMessageHandler(self, contentWorld: .defaultClient, name: "volo")
        if let rules, Core.call("blocking") == "true" { scripts.add(rules) }
        return configuration
    }

    func attach(_ web: WKWebView, to tab: Tab) {
        tab.web = web
        web.navigationDelegate = self
        web.uiDelegate = self
        web.scrollView.delegate = self
        web.allowsBackForwardNavigationGestures = true
        web.isFindInteractionEnabled = true
        tab.watching = [
            web.observe(\.url) { [weak self, weak tab] web, _ in
                guard let self, let tab else { return }
                self.moved(tab, to: web.url?.absoluteString ?? "")
            },
            web.observe(\.title) { [weak self, weak tab] web, _ in
                guard let self, let tab else { return }
                tab.title = web.title ?? ""
                if tab === self.current { self.showState() }
                self.save()
            },
            web.observe(\.canGoBack) { [weak self] _, _ in self?.showState() },
            web.observe(\.isLoading) { [weak self] _, _ in self?.showState() },
        ]
    }

    func moved(_ tab: Tab, to url: String) {
        if url != tab.url && url != "about:blank" {
            tab.shot = ""
            if URL(string: url)?.host != URL(string: tab.url)?.host { tab.icon = "" }
        }
        tab.url = url
        if let shown = tab.documentAddress, shown.components(separatedBy: "#")[0] != url.components(separatedBy: "#")[0] {
            tab.isPDF = false
            dropReader(tab)
        }
        if #available(iOS 18.4, *) {
            let instead = Core.call("storeRedirect", url)
            if !instead.isEmpty, let web = tab.web {
                web.evaluateJavaScript("location.replace('\\(instead)')")
            }
        }
        if tab === current { showStoreButton() }
        if !tab.secret && url.hasPrefix("http") { _ = Core.call("visited", url) }
        if tab === current { showState() }
        save()
    }

    // MARK: - Tabs

    func newTab(secret: Bool = false) -> Tab {
        let tab = Tab(id: nextId, secret: secret)
        nextId += 1
        tabs.append(tab)
        return tab
    }

    func firstPage(_ tab: Tab) -> String { Core.call(tab.secret ? "private" : "start") }

    func wake(_ tab: Tab) -> WKWebView {
        if let web = tab.web { return web }
        let web = WKWebView(frame: .zero, configuration: configuration(secret: tab.secret))
        let url = tab.url, state = tab.state
        attach(web, to: tab)
        if url.hasPrefix("file:") && url.lowercased().hasSuffix(".pdf") {
            load(url, in: web)
        } else if url.hasPrefix("http"), let data = Data(base64Encoded: state) {
            web.interactionState = data // brings the back history with it
        } else if url.hasPrefix("http") {
            load(url, in: web)
        } else {
            load(firstPage(tab), in: web)
        }
        return web
    }

    func restoreTabs() {
        let saved = (try? JSONSerialization.jsonObject(with: Data(Core.call("savedTabs").utf8))) as? [[String: Any]] ?? []
        var active: Tab?
        for one in saved {
            let tab = newTab()
            tab.url = Files.rebase(one["url"] as? String ?? "")
            tab.title = one["title"] as? String ?? ""
            tab.state = one["state"] as? String ?? ""
            tab.shot = one["shot"] as? String ?? ""
            tab.icon = one["icon"] as? String ?? ""
            if one["active"] as? Bool == true { active = tab }
        }
        show(active ?? tabs.last ?? newTab())
    }

    func save() {
        guard current != nil else { return }
        let list: [[String: Any]] = tabs.filter { !$0.secret }.map { tab in
            if let data = tab.web?.interactionState as? Data { tab.state = data.base64EncodedString() }
            return ["url": tab.url, "title": tab.title, "state": tab.state, "shot": tab.shot,
                    "icon": tab.icon, "active": tab === current]
        }
        _ = Core.call("saveTabs", Core.json(list))
    }

    func put(_ web: UIView) {
        web.frame = holder.bounds
        web.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        // One screen dissolves into the next.
        UIView.transition(with: holder, duration: 0.2, options: [.transitionCrossDissolve, .allowUserInteraction]) {
            self.holder.subviews.forEach { $0.removeFromSuperview() }
            self.holder.addSubview(web)
        }
    }

    func show(_ tab: Tab) {
        setTyping(false)
        current = tab
        panelOpen = false
        let web = wake(tab)
        put(tab.reader ?? web)
        showStoreButton()
        showBar(true)
        setBarSmall(compact)
        showState()
        save()
    }

    func close(_ tab: Tab) {
        tab.watching = []
        tab.web?.configuration.userContentController.removeAllScriptMessageHandlers()
        tab.web?.removeFromSuperview()
        dropReader(tab)
        tabs.removeAll { $0 === tab }
        if !tabs.contains(where: { $0.secret }) { privateStore = nil }
        if current === tab { current = tabs.last ?? newTab() }
        _ = wake(current)
        save()
    }

    /// Takes a picture of the page for its tab card, then carries on.
    func leavePage(_ then: @escaping () -> Void) {
        guard !panelOpen, let tab = current, !tab.secret, let web = tab.reader ?? tab.web, web.window != nil else {
            then()
            return
        }
        let shot = WKSnapshotConfiguration()
        shot.snapshotWidth = 360
        web.takeSnapshot(with: shot) { image, _ in
            if let data = image?.jpegData(compressionQuality: 0.6) {
                tab.shot = "data:image/jpeg;base64," + data.base64EncodedString()
            }
            then()
        }
    }

    // MARK: - Panels

    func showPanel(_ address: String, bar visible: Bool) {
        panelOpen = true
        put(panel)
        showStoreButton()
        showBar(visible)
        if visible { setBarSmall(compact) }
        load(address, in: panel)
        showState()
    }

    func showTabs() {
        let cards: [[String: Any]] = tabs.map { tab in
            // Nothing about a private tab is written into the page.
            ["id": tab.id, "active": tab === current, "secret": tab.secret,
             "title": tab.secret ? "" : tab.title, "url": tab.secret ? "" : tab.url,
             "shot": tab.secret ? "" : tab.shot, "icon": tab.secret ? "" : tab.icon]
        }
        view.endEditing(true)
        showPanel(Core.call("tabs", Core.json(cards)), bar: false)
    }

    func showTour() {
        view.endEditing(true)
        showPanel(Core.call("tour"), bar: false) // the slides have the screen to themselves
    }

    func showSettings() {
        var extensions = "[]", flags: [String] = []
        if #available(iOS 18.4, *) {
            extensions = Core.json(Extensions.shared.list)
            flags.append("ext")
        }
        showPanel(Core.call("settings", extensions, current.url) + "#" + flags.joined(separator: ","),
                  bar: Core.call("needsSetup") != "true") // setup has the screen to itself
    }

    // MARK: - The bar

    func showBar(_ visible: Bool) {
        bar.isHidden = !visible
        holderBottom.constant = visible ? -(barSmall ? stripHeight : barHeight) : 0
    }

    /// While an address is typed the bar's page has the whole screen, its box in the middle.
    func setTyping(_ on: Bool) {
        if on == typing { return }
        typing = on
        // One of the two at a time, so they never ask for different heights.
        if on { barTall.isActive = false; barFull.isActive = true }
        else { barFull.isActive = false; barTall.isActive = true; typedOver += 1; bar.endEditing(true) }
        showState()
    }

    func setBarSmall(_ small: Bool) {
        if small == barSmall || (small && typing) { return }
        barSmall = small
        barChanged = Date()
        showState()
        // The bar page answers "slide" once it has switched. This is in case it never does.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { [weak self] in self?.slideBar() }
    }

    /// Moves the bar to where its state says, if it is not there already.
    func slideBar() {
        let target = barSmall ? CGAffineTransform(translationX: 0, y: barHeight - stripHeight) : .identity
        if bar.transform == target { return }
        barChanged = Date()
        if !bar.isHidden { holderBottom.constant = -(barSmall ? stripHeight : barHeight) }
        // The same length and curve as bar.html.
        let slide = UIViewPropertyAnimator(duration: 0.25, controlPoint1: CGPoint(x: 0.2, y: 0),
                                           controlPoint2: CGPoint(x: 0, y: 1)) {
            self.bar.transform = target
            self.view.layoutIfNeeded()
        }
        slide.startAnimation()
    }

    func showState() {
        guard barReady, let tab = current else { return }
        var state = Core.call("barState", Core.json([
            "url": tab.url, "back": panelOpen || tab.web?.canGoBack == true,
            "loading": tab.web?.isLoading == true, "tabs": tabs.count,
            "title": tab.title, "icon": tab.icon,
        ] as [String: Any]))
        if tab.secret { state += "&private=1" }
        if barSmall { state += "&small=1" }
        state += "&over=\(typedOver)"
        state += "&native=1" // the system draws its own search box
        // The core percent-encodes everything, so the state is safe inside the quotes.
        bar.evaluateJavaScript("location.replace('#\(state)')")
    }

    // MARK: - Commands

    func handle(_ address: String) {
        let action = Core.call("command", address)
        let parts = action.split(separator: " ", maxSplits: 1).map(String.init)
        let value = parts.count > 1 ? parts[1] : ""
        let chosen = tabs.first { String($0.id) == value }
        switch parts.first ?? "" {
        case "back":
            if panelOpen { show(current) } else { current.web?.goBack() }
        case "reload": dropReader(current); show(current); current.web?.reload()
        case "stop": current.web?.stopLoading()
        case "tour": showTour()
        case "typing": setTyping(value == "on")
        case "expand": setBarSmall(false)
        case "slide": slideBar()
        case "home": show(current); load(firstPage(current), in: wake(current))
        case "load": show(current); load(value, in: wake(current))
        case "tabs": leavePage { self.showTabs() }
        case "settings": showSettings()
        case "new": leavePage { self.show(self.newTab()) }
        case "new-private": show(newTab(secret: true))
        case "done": show(current)
        case "find-open":
            show(current)
            if let reader = current.reader { // the reader has its own search
                reader.evaluateJavaScript("location.hash = 'find'")
            } else {
                current.web?.findInteraction?.presentFindNavigator(showingReplace: false)
            }
        case "share", "save":
            show(current)
            if let file = current.document { share(file) } else if let url = URL(string: current.url) { share(url) }
        case "print": printDocument()
        case "open-file": show(current); pickFile([.pdf], forExtension: false)
        case "ext-file": show(current); pickFile([.zip, .data], forExtension: true)
        case "ext-remove":
            if #available(iOS 18.4, *) { Extensions.shared.remove(value); showSettings() }
        case "get-extensions":
            show(newTab())
            load("https://addons.mozilla.org/android/", in: wake(current))
        case "select": if let chosen { show(chosen) }
        case "close": if let chosen { close(chosen); showTabs() }
        case "compact": compact = value == "on"; showSettings()
        case "blocking":
            for tab in tabs {
                guard let scripts = tab.web?.configuration.userContentController, let rules else { continue }
                scripts.remove(rules)
                if value == "on" { scripts.add(rules) }
            }
            showSettings()
        case "zap", "restore":
            let call = parts[0] == "zap" ? "voloZap()" : "voloRestore()"
            show(current)
            current.web?.evaluateJavaScript(call, in: nil, in: .defaultClient, completionHandler: nil)
        case "clear-history":
            // A tab's back history goes with it: the web view is made again at the same address.
            for tab in tabs where !tab.secret {
                tab.state = ""
                tab.watching = []
                tab.web?.configuration.userContentController.removeAllScriptMessageHandlers()
                tab.web = nil
            }
            _ = wake(current)
            save()
            showSettings()
        default: break
        }
    }

    // MARK: - The add-on button

    @available(iOS 18.4, *)
    func offerStoreButton() {
        var style = UIButton.Configuration.filled()
        style.title = "Add to Volo"
        style.cornerStyle = .capsule
        style.baseBackgroundColor = UIColor(red: 0.88, green: 0.33, blue: 0.23, alpha: 1)
        addButton.configuration = style
        addButton.isHidden = true
        addButton.translatesAutoresizingMaskIntoConstraints = false
        addButton.addAction(UIAction { [weak self] _ in
            if let self { self.addFromStore(self.current.url) }
        }, for: .touchUpInside)
        view.insertSubview(addButton, belowSubview: bar)
        NSLayoutConstraint.activate([
            addButton.centerXAnchor.constraint(equalTo: holder.centerXAnchor),
            addButton.bottomAnchor.constraint(equalTo: holder.bottomAnchor, constant: -12),
        ])
    }

    func showStoreButton() {
        guard #available(iOS 18.4, *), current != nil else { return }
        addButton.isHidden = panelOpen || Self.addonName(current.url) == nil
        view.bringSubviewToFront(addButton)
        view.bringSubviewToFront(bar)
    }

    // MARK: - Blocking, splash, demo

    func compileRules() {
        let list = trackers.map { domain -> [String: Any] in
            let host = domain.replacingOccurrences(of: ".", with: "\\.")
            return ["trigger": ["url-filter": "^https?://([^/]+\\.)?\(host)[/:]", "load-type": ["third-party"]],
                    "action": ["type": "block"]]
        }
        WKContentRuleListStore.default().compileContentRuleList(
            forIdentifier: "trackers", encodedContentRuleList: Core.json(list)) { [weak self] rules, error in
            guard let self, let rules else {
                NSLog("Volo: blocking rules failed: %@", String(describing: error))
                return
            }
            self.rules = rules
            if Core.call("blocking") == "true" {
                for tab in self.tabs { tab.web?.configuration.userContentController.add(rules) }
            }
        }
    }

    func showSplash() {
        let cover = UIView(frame: view.bounds)
        cover.backgroundColor = UIColor(named: "Paper")
        cover.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        let mascot = UIImageView(image: UIImage(named: "Mascot"))
        mascot.center = cover.center
        mascot.autoresizingMask = [.flexibleTopMargin, .flexibleBottomMargin, .flexibleLeftMargin, .flexibleRightMargin]
        cover.addSubview(mascot)
        view.addSubview(cover)
        splash = cover
        // Never leave someone stuck behind it.
        DispatchQueue.main.asyncAfter(deadline: .now() + 8) { [weak self] in self?.hideSplash() }
    }

    func hideSplash() {
        splash?.removeFromSuperview()
        splash = nil
    }

    /// Debug builds only: lets CI walk through the screens, since it has no finger.
    func runDemo() {
        #if DEBUG
        if #available(iOS 18.4, *), let path = ProcessInfo.processInfo.environment["VOLO_EXT"],
           let copy = try? Extensions.unpack(URL(fileURLWithPath: path)) {
            addExtension(copy) // no one to answer the question
        }
        let steps = ProcessInfo.processInfo.environment["VOLO_OPEN"]?.split(separator: " ") ?? []
        for (number, step) in steps.enumerated() {
            DispatchQueue.main.asyncAfter(deadline: .now() + 6 * Double(number + 1)) { [weak self] in
                self?.handle("https://volo.invalid/\(step)")
            }
        }
        #endif
    }
}

// MARK: - WebKit

extension Browser: WKNavigationDelegate {
    func webView(_ web: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard let url = action.request.url else { return decisionHandler(.cancel) }
        let scheme = url.scheme?.lowercased() ?? ""
        if web === bar || web === panel || tabs.contains(where: { $0.reader === web }) {
            if url.isFileURL { return decisionHandler(.allow) }
            decisionHandler(.cancel)
            handle(url.absoluteString)
        } else if url.host == "volo.invalid" {
            decisionHandler(.cancel) // websites do not get to command the app
        } else if ["http", "https", "about", "data", "blob", "file"].contains(scheme) {
            decisionHandler(.allow)
        } else {
            decisionHandler(.cancel)
            UIApplication.shared.open(url) // mail, phone and other apps' links
        }
    }

    func webView(_ web: WKWebView, decidePolicyFor response: WKNavigationResponse,
                 decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void) {
        guard let tab = tabs.first(where: { $0.web === web }) else { return decisionHandler(.allow) }
        let http = response.response as? HTTPURLResponse
        let attachment = http?.value(forHTTPHeaderField: "Content-Disposition")?
            .lowercased().hasPrefix("attachment") == true
        if attachment || !response.canShowMIMEType { return decisionHandler(.download) }
        if response.isForMainFrame {
            tab.isPDF = response.response.mimeType == "application/pdf"
        }
        decisionHandler(.allow)
    }

    func webView(_ web: WKWebView, navigationResponse: WKNavigationResponse, didBecome download: WKDownload) {
        if let tab = tabs.first(where: { $0.web === web }) { take(download, for: .save(tab)) }
    }

    func webView(_ web: WKWebView, didCommit navigation: WKNavigation!) {
        if web === current?.web { setBarSmall(compact) }
    }

    func webView(_ web: WKWebView, didFinish navigation: WKNavigation!) {
        if web === bar {
            barReady = true
            showState()
        } else {
            if let tab = tabs.first(where: { $0.web === web }), tab.isPDF { readDocument(tab) }
            if web === current?.web {
                hideSplash()
                save()
            }
        }
    }

    func webView(_ web: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        let error = error as NSError
        // Stopping a page or starting a download is not a failure.
        if error.code == NSURLErrorCancelled || (error.domain == "WebKitErrorDomain" && error.code == 102) { return }
        hideSplash()
        guard web !== bar, web !== panel,
              let url = error.userInfo[NSURLErrorFailingURLErrorKey] as? URL,
              let html = Core.call("errorPage").split(separator: ",", maxSplits: 1).last?.removingPercentEncoding
        else { return }
        web.loadSimulatedRequest(URLRequest(url: url), responseHTML: html)
    }

    func webViewWebContentProcessDidTerminate(_ web: WKWebView) {
        web.reload()
    }
}

extension Browser: WKUIDelegate {
    /// A link that asks for a new window gets a new tab.
    func webView(_ web: WKWebView, createWebViewWith configuration: WKWebViewConfiguration,
                 for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        let tab = newTab(secret: tabs.first { $0.web === web }?.secret ?? false)
        let opened = WKWebView(frame: .zero, configuration: configuration)
        attach(opened, to: tab)
        show(tab)
        return opened
    }

    func webViewDidClose(_ web: WKWebView) {
        if let tab = tabs.first(where: { $0.web === web }) {
            close(tab)
            show(current)
        }
    }

    func ask(_ message: String, _ web: WKWebView, _ fill: (UIAlertController) -> Void, otherwise: () -> Void) {
        guard presentedViewController == nil else { return otherwise() }
        let alert = UIAlertController(title: web.url?.host, message: message, preferredStyle: .alert)
        fill(alert)
        present(alert, animated: true)
    }

    func webView(_ web: WKWebView, runJavaScriptAlertPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo, completionHandler done: @escaping () -> Void) {
        ask(message, web, { alert in
            alert.addAction(UIAlertAction(title: "OK", style: .default) { _ in done() })
        }, otherwise: done)
    }

    func webView(_ web: WKWebView, runJavaScriptConfirmPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo, completionHandler done: @escaping (Bool) -> Void) {
        ask(message, web, { alert in
            alert.addAction(UIAlertAction(title: "Cancel", style: .cancel) { _ in done(false) })
            alert.addAction(UIAlertAction(title: "OK", style: .default) { _ in done(true) })
        }, otherwise: { done(false) })
    }

    func webView(_ web: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String, defaultText: String?,
                 initiatedByFrame frame: WKFrameInfo, completionHandler done: @escaping (String?) -> Void) {
        ask(prompt, web, { alert in
            alert.addTextField { $0.text = defaultText }
            alert.addAction(UIAlertAction(title: "Cancel", style: .cancel) { _ in done(nil) })
            alert.addAction(UIAlertAction(title: "OK", style: .default) { _ in done(alert.textFields?.first?.text) })
        }, otherwise: { done(nil) })
    }
}

extension Browser: UIScrollViewDelegate {
    func scrollViewDidScroll(_ scroll: UIScrollView) {
        guard !panelOpen, scroll === (current?.reader ?? current?.web)?.scrollView, scroll.isDragging || scroll.isDecelerating else { return }
        let y = scroll.contentOffset.y + scroll.adjustedContentInset.top
        let moved = y - current.lastScroll
        if y > 0 && abs(moved) < 24 { return } // wait for a real movement
        if y > scroll.contentSize.height - scroll.bounds.height { return } // the bounce at the end
        current.lastScroll = y
        // Resizing the page scrolls it a little: ignore that echo.
        if Date().timeIntervalSince(barChanged) > 0.4 { setBarSmall(compact || (y > 0 && moved > 0)) }
    }
}

extension Browser: WKScriptMessageHandlerWithReply {
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler reply: @escaping (Any?, String?) -> Void) {
        guard let tab = tabs.first(where: { $0.web === message.webView }),
              let body = message.body as? [String: Any],
              let host = message.frameInfo.request.url?.host else { return reply(nil, nil) }
        var removed = UserDefaults.standard.dictionary(forKey: "removed") as? [String: [String]] ?? [:]
        if body["load"] != nil {
            return reply(removed[host] ?? [], nil)
        }
        if let chosen = body["save"] as? [String] {
            // In a private tab the choice lasts only as long as the page: storing it would record the site.
            if !tab.secret {
                removed[host] = chosen.isEmpty ? nil : chosen
                UserDefaults.standard.set(removed, forKey: "removed")
            }
        }
        if let address = body["icon"] as? String, !tab.secret { fetchIcon(address, for: tab) }
        reply(nil, nil)
    }

    func fetchIcon(_ address: String, for tab: Tab) {
        guard let url = URL(string: address), url.scheme == "https" else { return }
        URLSession(configuration: .ephemeral).dataTask(with: url) { [weak self] data, response, _ in
            guard let data, data.count <= 60000, let type = response?.mimeType, type.hasPrefix("image/") else { return }
            DispatchQueue.main.async {
                tab.icon = "data:\(type);base64," + data.base64EncodedString()
                if tab === self?.current { self?.showState() }
                self?.save()
            }
        }.resume()
    }
}
