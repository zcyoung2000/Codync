// Bounded, non-persistent WebKit rendering of the unmodified official demo.
// Called only by official-reference-qa.py against its loopback static demo.
import AppKit
import WebKit

final class ReferenceCapture: NSObject, WKNavigationDelegate {
    let web: WKWebView
    let window: NSWindow
    let output: URL
    var finished = false
    var capturing = false
    let start = Date()

    init(url: URL, script: String, output: URL) {
        self.output = output
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.userContentController.addUserScript(WKUserScript(source: script, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        web = WKWebView(frame: NSRect(x: 0, y: 0, width: 1200, height: 800), configuration: config)
        window = NSWindow(contentRect: web.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        super.init()
        window.appearance = NSAppearance(named: .aqua)
        web.appearance = NSAppearance(named: .aqua)
        window.contentView = web
        window.isReleasedWhenClosed = false
        window.orderBack(nil)
        web.navigationDelegate = self
        web.load(URLRequest(url: url))
        DispatchQueue.main.asyncAfter(deadline: .now() + 35) { [self] in
            if !finished { finish("reference did not become ready within 35 seconds") }
        }
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { poll() }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { finish(error.localizedDescription) }

    func poll() {
        guard !finished && !capturing else { return }
        let script = """
        (()=>{const selected=(document.querySelector('.window-bar-title')?.innerText||'').trim();if(selected!=='Scout'){const row=[...document.querySelectorAll('.bot-row')].find(e=>(e.querySelector('.bot-row-text')?.innerText||'').trim().split('\\n')[0].trim()==='Scout');row?.click()}const chat=document.querySelector('.chat-view')?.innerText||'';return JSON.stringify({ready:selected==='Scout'&&chat.includes('weeklyTotals'),selectedBot:selected,chat,text:document.body.innerText.slice(0,4000),persistent:false,viewport:[innerWidth,innerHeight]})})()
        """
        web.evaluateJavaScript(script) { [self] result, error in
            if let error = error { finish(error.localizedDescription); return }
            let state = result as? String ?? ""
            try? state.write(to: output.appendingPathComponent("official-dom.json"), atomically: true, encoding: .utf8)
            if state.contains("\"ready\":true") {
                capturing = true
                DispatchQueue.main.asyncAfter(deadline: .now() + 1) { self.capture(top: true) }
            } else if Date().timeIntervalSince(start) < 33 {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { self.poll() }
            }
        }
    }

    func capture(top: Bool) {
        let position = top ? "0" : "e.scrollHeight"
        let script = "(()=>{document.getAnimations().forEach(a=>{try{a.finish()}catch{a.cancel()}});const e=[...document.querySelectorAll('*')].find(e=>e.clientHeight>200&&e.scrollHeight>e.clientHeight+20&&e.getBoundingClientRect().width>600&&['auto','scroll'].includes(getComputedStyle(e).overflowY));if(e)e.scrollTop=\(position);return !!e})()"
        web.evaluateJavaScript(script) { [self] _, error in
            if let error = error { finish(error.localizedDescription); return }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [self] in
                let config = WKSnapshotConfiguration()
                config.rect = web.bounds
                config.snapshotWidth = 1200
                config.afterScreenUpdates = true
                web.takeSnapshot(with: config) { [self] image, error in
                    guard let image = image, let tiff = image.tiffRepresentation,
                          let bitmap = NSBitmapImageRep(data: tiff),
                          let png = bitmap.representation(using: .png, properties: [:]) else {
                        finish(error?.localizedDescription ?? "WebKit snapshot was empty")
                        return
                    }
                    do {
                        let name = top ? "official-demo-story-top.png" : "official-demo-story-bottom.png"
                        try png.write(to: output.deletingLastPathComponent().appendingPathComponent("visual").appendingPathComponent(name))
                        if top { capture(top: false) } else { finish(nil) }
                    } catch { finish(error.localizedDescription) }
                }
            }
        }
    }

    func finish(_ error: String?) {
        guard !finished else { return }
        finished = true
        let report: [String: Any] = ["success": error == nil, "error": error ?? "", "engine": "WKWebView", "persistent": false, "viewport": [1200,800]]
        if let data = try? JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys]) {
            try? data.write(to: output.appendingPathComponent("webkit-reference.json"))
        }
        web.stopLoading()
        window.orderOut(nil)
        DispatchQueue.main.asyncAfter(deadline: .now() + 2) { NSApp.terminate(nil) }
        web.configuration.websiteDataStore.removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast) {
            NSApp.terminate(nil)
        }
    }
}

let environment = ProcessInfo.processInfo.environment
guard let root = environment["NSH_REFERENCE_OUTPUT"],
      let urlText = environment["NSH_REFERENCE_URL"], let url = URL(string: urlText),
      let scriptPath = environment["NSH_REFERENCE_INIT"],
      let script = try? String(contentsOfFile: scriptPath, encoding: .utf8),
      environment["HOME"]?.contains("/.nsh/validation-native/home-") == true else {
    fatalError("requires isolated reference QA environment")
}
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let capture = ReferenceCapture(url: url, script: script, output: URL(fileURLWithPath: root, isDirectory: true))
app.run()
