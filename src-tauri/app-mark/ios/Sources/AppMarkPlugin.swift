import Tauri
import WebKit

/// The iOS app's mark (the maintainer's call, 2026-12-09): the apps' word
/// added to the webview's user agent, by which the site draws itself as the
/// app's (`data-app`, its text following Dynamic Type, no pinch).
/// Android's MainActivity.kt does the same. No Bold text word: WebKit draws
/// the system font's text bolder by itself (decisions.md, 2026-12-07).
///
/// WebKit's own agent is read from the page by the in-page `agent`
/// (src-tauri/in-page/agent.js), which the app hands in at its start
/// (`mark`), never a script written here; the word goes after it
/// (`customUserAgent`). Apple's `applicationNameForUserAgent` adds a word
/// too, but only before the webview is made, which wry does. Tauri hands
/// the webview here after the start page's load has begun, so the start
/// page waits for the word before it opens the site (offline/start.js,
/// `named`).
///
/// Its second: what the app keeps on the phone kept out of its backup
/// ([`keepOutOfBackup`]), as Android's is.
class AppMarkPlugin: Plugin {
  /// The apps' word, the site's `APP_AGENT` (src/views/layout.rs; a test in
  /// tests/one_job.rs holds the copies the same).
  private static let appAgent = " oxisle-app"

  /// The webview, once Tauri has made it.
  private weak var webview: WKWebView?
  /// The in-page `agent`, until it has run.
  private var agent: String?

  override init() {
    super.init()
    DispatchQueue.global(qos: .utility).async { AppMarkPlugin.keepOutOfBackup() }
  }

  /// What the app keeps kept out of the phone's backup and its transfer to
  /// a new phone, as Android's is (`allowBackup` off): the standard
  /// defaults and the webview's store and cookies (the session). Defaults
  /// have no key of their own to exclude, and their plist is written anew
  /// at a save, which drops a file's flag (Apple's "Optimizing your app's
  /// data for iCloud Backup"), so the folders holding them are marked, made
  /// first where none is yet, at every start, off the main thread (a sister
  /// project's, `/alignment` guards 162, 2026-12-14).
  private static func keepOutOfBackup() {
    let files = FileManager.default
    guard let library = files.urls(for: .libraryDirectory, in: .userDomainMask).first else {
      return
    }
    let folders = ["Preferences", "WebKit", "Cookies"].map {
      library.appendingPathComponent($0, isDirectory: true)
    }
    for var folder in folders {
      do {
        try files.createDirectory(at: folder, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
      } catch {
        NSLog("app-mark: %@ not kept out of the backup: %@", folder.path, "\(error)")
      }
    }
  }

  /// The webview, once Tauri has made it: named when the script is here.
  override func load(webview: WKWebView) {
    self.webview = webview
    name()
  }

  /// The in-page `agent`, handed in by the app at its start.
  @objc public func mark(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(MarkArgs.self)
    invoke.resolve()
    DispatchQueue.main.async { [weak self] in
      self?.agent = args.script
      self?.name()
    }
  }

  /// The word added once both the webview and the script are here, in
  /// whichever order they came; the one place a script runs here.
  private func name() {
    guard let webview = webview, let script = agent else { return }
    agent = nil
    webview.evaluateJavaScript("\(script)()") { [weak webview] value, _ in
      guard let webview = webview, let own = value as? String,
        !own.contains(AppMarkPlugin.appAgent)
      else { return }
      webview.customUserAgent = own + AppMarkPlugin.appAgent
    }
  }
}

/// `mark`'s arguments: the in-page script, an expression whose value is
/// its function (the app's src/in_page.rs).
class MarkArgs: Decodable {
  let script: String
}

@_cdecl("init_plugin_app_mark")
func initPlugin() -> Plugin {
  AppMarkPlugin()
}
