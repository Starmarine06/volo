import UIKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        window = UIWindow(windowScene: scene)
        let browser = Browser()
        window?.rootViewController = browser
        window?.makeKeyAndVisible()
        browser.loadViewIfNeeded()
        open(options.urlContexts)
    }

    func scene(_ scene: UIScene, openURLContexts contexts: Set<UIOpenURLContext>) {
        open(contexts)
    }

    /// PDF files handed over by other apps.
    private func open(_ contexts: Set<UIOpenURLContext>) {
        guard let browser = window?.rootViewController as? Browser else { return }
        for context in contexts where context.url.isFileURL {
            browser.openCopy(of: context.url)
        }
    }
}
