import UIKit
import WebKit

/// Browser extensions, run by WebKit itself. Needs iOS 18.4.
@available(iOS 18.4, *)
final class Extensions: NSObject, WKWebExtensionControllerDelegate {
    static let shared = Extensions()
    static let folder = Core.folder.appendingPathComponent("extensions", isDirectory: true)

    let controller = WKWebExtensionController()
    private(set) var loaded: [String: WKWebExtensionContext] = [:] // by file name
    weak var screen: UIViewController?

    override init() {
        super.init()
        controller.delegate = self
        try? FileManager.default.createDirectory(at: Self.folder, withIntermediateDirectories: true)
    }

    var list: [[String: String]] {
        loaded.map { ["id": $0.key, "name": $0.value.webExtension.displayName ?? $0.key] }
    }

    func loadSaved() {
        let files = (try? FileManager.default.contentsOfDirectory(at: Self.folder, includingPropertiesForKeys: nil)) ?? []
        Task { @MainActor in
            for file in files {
                do { try await self.start(file) } catch { NSLog("Volo: extension failed: %@", String(describing: error)) }
            }
        }
    }

    @MainActor
    func start(_ file: URL) async throws {
        let found = try await WKWebExtension(resourceBaseURL: file)
        let context = WKWebExtensionContext(for: found)
        context.uniqueIdentifier = file.deletingPathExtension().lastPathComponent
        // The user agreed to these when adding it. Private tabs stay closed to extensions.
        for permission in found.requestedPermissions {
            context.setPermissionStatus(.grantedExplicitly, for: permission)
        }
        for pattern in found.allRequestedMatchPatterns {
            context.setPermissionStatus(.grantedExplicitly, for: pattern)
        }
        try controller.load(context)
        loaded[file.lastPathComponent] = context
    }

    func remove(_ name: String) {
        guard let context = loaded.removeValue(forKey: name) else { return }
        try? controller.unload(context)
        try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(name))
    }

    /// .xpi and .zip are zip files; .crx is a zip behind a signature header, which is cut off.
    static func unpack(_ file: URL) throws -> URL {
        var data = try Data(contentsOf: file)
        if data.starts(with: Array("Cr24".utf8)), let start = data.range(of: Data([0x50, 0x4B, 0x03, 0x04])) {
            data = data.subdata(in: start.lowerBound..<data.endIndex)
        }
        let name = file.deletingPathExtension().lastPathComponent
        let copy = folder.appendingPathComponent(name.isEmpty ? UUID().uuidString : name).appendingPathExtension("zip")
        try data.write(to: copy, options: .atomic)
        return copy
    }
}

extension Browser {
    /// Asks first, naming what the extension wants.
    @available(iOS 18.4, *)
    func offerExtension(_ file: URL) {
        Task { @MainActor in
            do {
                let copy = try Extensions.unpack(file)
                let found = try await WKWebExtension(resourceBaseURL: copy)
                let wants = found.requestedPermissions.map(\.rawValue)
                    + found.allRequestedMatchPatterns.map(\.description)
                let alert = UIAlertController(title: "Add \(found.displayName ?? "this extension")?",
                                              message: "It asks for:\n" + wants.sorted().joined(separator: "\n"),
                                              preferredStyle: .alert)
                alert.addAction(UIAlertAction(title: "Cancel", style: .cancel) { _ in
                    if Extensions.shared.loaded[copy.lastPathComponent] == nil {
                        try? FileManager.default.removeItem(at: copy)
                    }
                })
                alert.addAction(UIAlertAction(title: "Add", style: .default) { _ in
                    self.addExtension(copy)
                })
                present(alert, animated: true)
            } catch {
                NSLog("Volo: not an extension: %@", String(describing: error))
                tell("This file is not an extension Volo can use.")
            }
        }
    }

    @available(iOS 18.4, *)
    func addExtension(_ copy: URL) {
        Task { @MainActor in
            do {
                if Extensions.shared.loaded[copy.lastPathComponent] != nil { return } // already running
                try await Extensions.shared.start(copy)
                current.web?.reload()
            } catch {
                tell("Volo could not start this extension.")
            }
        }
    }

    /// On an add-on's page at addons.mozilla.org, fetch the file its own button would not offer here.
    @available(iOS 18.4, *)
    func addFromStore(_ page: String) {
        guard let slug = Self.addonName(page),
              let about = URL(string: "https://addons.mozilla.org/api/v5/addons/addon/\(slug)/") else { return }
        Task { @MainActor in
            do {
                let session = URLSession(configuration: .ephemeral)
                let (data, _) = try await session.data(from: about)
                guard let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
                      let version = json["current_version"] as? [String: Any],
                      let file = version["file"] as? [String: Any],
                      let address = (file["url"] as? String).flatMap(URL.init(string:)),
                      address.host == "addons.mozilla.org"
                else { return tell("The add-on site did not offer a file.") }
                let (got, _) = try await session.download(from: address)
                let named = Files.place(slug + ".xpi", in: Files.temporary)
                try FileManager.default.moveItem(at: got, to: named)
                offerExtension(named)
            } catch {
                tell("Could not get the add-on.")
            }
        }
    }

    static func addonName(_ page: String) -> String? {
        guard let url = URL(string: page), url.host == "addons.mozilla.org" else { return nil }
        let parts = url.pathComponents
        guard let at = parts.firstIndex(of: "addon"), parts.count > at + 1 else { return nil }
        return parts[at + 1]
    }
}
