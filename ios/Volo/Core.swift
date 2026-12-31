import Foundation

/// The Rust core: every page, command and remembered thing lives there.
enum Core {
    static let folder: URL = {
        let folder = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("volo", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }()

    static func call(_ name: String, _ a: String = "", _ b: String = "") -> String {
        guard let out = volo_call(name, folder.path, a, b) else { return "" }
        defer { volo_free(out) }
        return String(cString: out)
    }

    static func json(_ value: Any) -> String {
        guard let data = try? JSONSerialization.data(withJSONObject: value) else { return "[]" }
        return String(decoding: data, as: UTF8.self)
    }
}
