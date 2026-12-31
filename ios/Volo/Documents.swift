import UIKit
import UniformTypeIdentifiers
import WebKit

/// Files the app copied in. Those in `opened` are what tabs can show again after a restart.
enum Files {
    static let opened = Core.folder.appendingPathComponent("opened", isDirectory: true)
    static let temporary = FileManager.default.temporaryDirectory.appendingPathComponent("volo", isDirectory: true)

    /// A new, empty place for a file with this name.
    static func place(_ name: String, in folder: URL) -> URL {
        let safe = (name as NSString).lastPathComponent.replacingOccurrences(of: "#", with: "_")
        let own = folder.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: own, withIntermediateDirectories: true)
        return own.appendingPathComponent(safe.isEmpty ? "document" : safe)
    }

    /// The app's folder moves when the app is updated, so saved addresses are rebuilt around it.
    static func rebase(_ address: String) -> String {
        guard address.hasPrefix("file:"), let old = URL(string: address), old.pathComponents.count > 2 else { return address }
        let parts = old.pathComponents.suffix(2)
        return opened.appendingPathComponent(parts.joined(separator: "/")).absoluteString
    }
}

/// What a download is for.
enum Purpose {
    case read(Tab) // the PDF a tab is showing
    case save(Tab) // a file a website sent
}

extension Browser: WKDownloadDelegate {
    /// PDFs are shown by our reader, so fetch the document a tab has just loaded.
    func readDocument(_ tab: Tab) {
        guard let web = tab.web, let url = web.url, tab.documentAddress != url.absoluteString else { return }
        tab.documentAddress = url.absoluteString
        if url.isFileURL {
            install(url, address: url.absoluteString, in: tab)
        } else {
            web.startDownload(using: URLRequest(url: url, cachePolicy: .returnCacheDataElseLoad)) { [weak self] download in
                self?.take(download, for: .read(tab))
            }
        }
    }

    func take(_ download: WKDownload, for purpose: Purpose) {
        download.delegate = self
        downloads[ObjectIdentifier(download)] = (purpose, nil)
    }

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse, suggestedFilename: String,
                  completionHandler: @escaping (URL?) -> Void) {
        let file = Files.place(suggestedFilename, in: Files.temporary)
        downloads[ObjectIdentifier(download)]?.1 = file
        completionHandler(file)
    }

    func downloadDidFinish(_ download: WKDownload) {
        guard let (purpose, file) = downloads.removeValue(forKey: ObjectIdentifier(download)), let file else { return }
        switch purpose {
        case .read(let tab):
            if tabs.contains(where: { $0 === tab }) { install(file, address: tab.url, in: tab) }
        case .save(let tab):
            let kind = file.pathExtension.lowercased()
            if kind == "pdf" {
                openCopy(of: file, secret: tab.secret)
            } else if ["xpi", "crx", "zip"].contains(kind), #available(iOS 18.4, *) {
                offerExtension(file)
            } else {
                share(file)
            }
        }
    }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        downloads[ObjectIdentifier(download)] = nil
        tell("The download did not finish.")
    }

    /// Puts the reader over the page.
    func install(_ file: URL, address: String, in tab: Tab) {
        var name = file.lastPathComponent
        if !name.lowercased().hasSuffix(".pdf") { name += ".pdf" }
        let made = Core.call("reader", Core.json(["tab": tab.id, "path": file.path, "name": name,
                                                  "private": tab.secret] as [String: Any]))
        // Too large for the reader: the web view keeps showing its own rendering.
        guard let page = URL(string: made), tab.documentAddress == address else { return }
        let reader = ownPage()
        reader.scrollView.isScrollEnabled = true
        reader.scrollView.delegate = self
        reader.loadFileURL(page, allowingReadAccessTo: Core.folder)
        tab.reader = reader
        tab.readerPage = page
        tab.document = file
        tab.title = name
        if tab === current && !panelOpen {
            put(reader)
            setBarSmall(compact)
            showState()
        }
        save()
    }

    func dropReader(_ tab: Tab) {
        tab.documentAddress = nil
        guard tab.reader != nil else { return }
        tab.reader = nil
        tab.document = nil
        for name in ["data-\(tab.id).js", "index-\(tab.id).html"] {
            try? FileManager.default.removeItem(at: Core.folder.appendingPathComponent("reader/\(name)"))
        }
        if tab === current && !panelOpen, let web = tab.web { put(web) }
    }

    func printDocument() {
        guard let file = current.document else { return }
        let printing = UIPrintInteractionController.shared
        printing.printingItem = file
        printing.present(animated: true)
    }

    func tell(_ message: String) {
        let alert = UIAlertController(title: nil, message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "OK", style: .default))
        if presentedViewController == nil { present(alert, animated: true) }
    }

    /// The system sheet: send it, print it or save it to Files.
    func share(_ item: Any) {
        let sheet = UIActivityViewController(activityItems: [item], applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = bar // iPad needs a place to point at
        if presentedViewController == nil { present(sheet, animated: true) }
    }

    /// Shows a PDF from the phone or a download in a new tab.
    func openCopy(of source: URL, secret: Bool = false) {
        let scoped = source.startAccessingSecurityScopedResource()
        defer { if scoped { source.stopAccessingSecurityScopedResource() } }
        // A private tab's file goes where it is thrown away.
        let copy = Files.place(source.lastPathComponent, in: secret ? Files.temporary : Files.opened)
        do {
            try FileManager.default.copyItem(at: source, to: copy)
        } catch {
            return tell("Could not open the file.")
        }
        let tab = newTab(secret: secret)
        tab.url = copy.absoluteString
        show(tab)
    }

    /// Copies of opened files are kept only while a tab shows them.
    func dropUnusedFiles() {
        try? FileManager.default.removeItem(at: Files.temporary)
        let kept = Set(tabs.compactMap { URL(string: $0.url)?.deletingLastPathComponent().lastPathComponent })
        let folders = (try? FileManager.default.contentsOfDirectory(at: Files.opened, includingPropertiesForKeys: nil)) ?? []
        for folder in folders where !kept.contains(folder.lastPathComponent) {
            try? FileManager.default.removeItem(at: folder)
        }
    }
}

extension Browser: UIDocumentPickerDelegate {
    func pickFile(_ types: [UTType], forExtension: Bool) {
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: types, asCopy: true)
        picker.delegate = self
        pickingExtension = forExtension
        present(picker, animated: true)
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard let url = urls.first else { return }
        if !pickingExtension {
            openCopy(of: url)
        } else if #available(iOS 18.4, *) {
            offerExtension(url)
        }
    }
}
