// perch-grokbot: talks to your Bots in the Grok Bot desktop app through macOS Accessibility,
// for the Bots screen. Grok Bot has no public API, so this reads and uses the app's window the
// way a screen reader does: the Bot list, the conversation, the Prompt box.
//
//   perch-grokbot list                one JSON line: [{"name": "...", "pinned": true}, ...]
//   perch-grokbot peek                the open conversation's shape: authors and lengths, no text
//   perch-grokbot send <bot> <text>   picks the Bot, sends the text, then one JSON line per change:
//                                     {"text": "reply so far"} ... {"done": true} | {"error": "..."}
//
// Needs the app open and Accessibility for whoever runs this. Grok Bot only acts on input while
// it's in front, so sending brings it forward for a moment and hands focus straight back;
// reading the reply works in the background.
// (perch-hub already has it for shortcuts). Built on first use by bots.py.
import AppKit
import ApplicationServices

let BUNDLE = "com.anysphere.sand"

func out(_ obj: Any) {
    if let d = try? JSONSerialization.data(withJSONObject: obj), let s = String(data: d, encoding: .utf8) {
        print(s)
        fflush(stdout)
    }
}

func fail(_ msg: String) -> Never {
    out(["error": msg])
    exit(1)
}

func attr(_ el: AXUIElement, _ name: String) -> AnyObject? {
    var v: AnyObject?
    return AXUIElementCopyAttributeValue(el, name as CFString, &v) == .success ? v : nil
}

func str(_ el: AXUIElement, _ name: String) -> String { (attr(el, name) as? String) ?? "" }
func role(_ el: AXUIElement) -> String { str(el, "AXRole") }
func sub(_ el: AXUIElement) -> String { str(el, "AXSubrole") }
func label(_ el: AXUIElement) -> String {
    let t = str(el, "AXTitle")
    return t.isEmpty ? str(el, "AXDescription") : t
}
func kids(_ el: AXUIElement) -> [AXUIElement] { (attr(el, "AXChildren") as? [AXUIElement]) ?? [] }

/// Every element under `el` (depth first) that matches, without descending into matches.
func find(_ el: AXUIElement, _ depth: Int = 0, _ pred: (AXUIElement) -> Bool) -> [AXUIElement] {
    if depth > 60 { return [] }
    if pred(el) { return [el] }
    return kids(el).flatMap { find($0, depth + 1, pred) }
}

func firstMatch(_ el: AXUIElement, _ pred: (AXUIElement) -> Bool) -> AXUIElement? { find(el, 0, pred).first }

func appElement() -> AXUIElement {
    guard AXIsProcessTrusted() else { fail("Accessibility is off for perch-hub (System Settings › Privacy & Security › Accessibility)") }
    guard let app = NSRunningApplication.runningApplications(withBundleIdentifier: BUNDLE).first else {
        fail("Grok Bot isn't open on this Mac")
    }
    let el = AXUIElementCreateApplication(app.processIdentifier)
    // Electron builds its web accessibility tree only when asked
    AXUIElementSetAttributeValue(el, "AXManualAccessibility" as CFString, kCFBooleanTrue)
    return el
}

func window(_ app: AXUIElement) -> AXUIElement {
    for _ in 0..<20 {
        if let w = (attr(app, "AXWindows") as? [AXUIElement])?.first, firstMatch(w, { role($0) == "AXWebArea" }) != nil {
            return w
        }
        Thread.sleep(forTimeInterval: 0.25)
    }
    fail("Grok Bot has no window open")
}

func botButtons(_ win: AXUIElement) -> [(name: String, pinned: Bool, el: AXUIElement)] {
    guard let list = firstMatch(win, { label($0) == "Bot list" }) else { return [] }
    var res: [(String, Bool, AXUIElement)] = []
    for group in kids(list) {
        let pinned = firstMatch(group, { label($0) == "Pinned Bots" }) != nil
        for b in find(group, 0, { role($0) == "AXButton" }) {
            var name = label(b)
            if name.hasSuffix(", Main Bot") { name = String(name.dropLast(", Main Bot".count)) }
            if !name.isEmpty { res.append((name, pinned, b)) }
        }
    }
    return res
}

func heading(_ win: AXUIElement) -> String {
    firstMatch(win, { str($0, "AXDOMIdentifier") == "sand-conversation-heading" }).map(label) ?? ""
}

/// The conversation: (author, text) per message, oldest first.
func transcript(_ win: AXUIElement) -> [(author: String, text: String)] {
    guard let log = firstMatch(win, { sub($0) == "AXApplicationLog" }) else { return [] }
    let time = try! NSRegularExpression(pattern: "\\s+\\d{1,2}:\\d{2}(:\\d{2})?(\\s?[AP]M)?$")
    var res: [(String, String)] = []
    for art in find(log, 0, { sub($0) == "AXDocumentArticle" }) {
        let t = label(art)
        let author = time.stringByReplacingMatches(in: t, range: NSRange(t.startIndex..., in: t), withTemplate: "")
        // the words, without the name and time label each message carries
        func words(_ el: AXUIElement, _ depth: Int = 0) -> [String] {
            if depth > 40 || sub(el) == "AXTimeGroup" { return [] }
            if role(el) == "AXStaticText" { return [str(el, "AXValue")] }
            return kids(el).flatMap { words($0, depth + 1) }
        }
        var w = words(art).filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
        if let first = w.first, first.trimmingCharacters(in: .whitespaces) == author { w.removeFirst() }
        res.append((author, w.joined(separator: " ").replacingOccurrences(of: "  ", with: " ")))
    }
    return res
}

func press(_ el: AXUIElement) -> Bool { AXUIElementPerformAction(el, kAXPressAction as CFString) == .success }

func list() {
    let win = window(appElement())
    out(botButtons(win).map { ["name": $0.name, "pinned": $0.pinned] as [String: Any] })
}

/// Bring Grok Bot forward (handing focus back afterwards) and open `bot` in it.
func openBot(_ win: AXUIElement, _ bot: String) -> () -> Void {
    let front = NSWorkspace.shared.frontmostApplication
    let grok = NSRunningApplication.runningApplications(withBundleIdentifier: BUNDLE).first
    grok?.activate()
    Thread.sleep(forTimeInterval: 0.5)
    let giveBack = {
        if let f = front, f.bundleIdentifier != BUNDLE { f.activate() }
    }
    if heading(win) != bot {
        guard let b = botButtons(win).first(where: { $0.name == bot }) else { giveBack(); fail("No Bot called \(bot) in Grok Bot") }
        _ = press(b.el)
        var ok = false
        for _ in 0..<40 where !ok {
            Thread.sleep(forTimeInterval: 0.15)
            ok = heading(win) == bot
        }
        if !ok { giveBack(); fail("Couldn't open \(bot) in Grok Bot") }
        Thread.sleep(forTimeInterval: 0.6)
    }
    return giveBack
}

/// The button that ends a voice chat, while one is on.
func hangUpButton(_ win: AXUIElement) -> AXUIElement? {
    let words = ["end voice", "stop voice", "leave voice", "end call", "hang up", "end chat", "leave call"]
    return firstMatch(win, { el in
        let l = label(el).lowercased()
        return role(el) == "AXButton" && words.contains(where: { l.hasPrefix($0) })
    })
}

/// Start a voice chat with `bot`: Grok Bot's own Start voice chat button, so you talk to the Bot
/// through the Mac's microphone and speakers.
func call(_ bot: String) {
    let win = window(appElement())
    let giveBack = openBot(win, bot)
    guard let btn = firstMatch(win, { role($0) == "AXButton" && label($0).lowercased() == "start voice chat" }) else {
        giveBack(); fail("Grok Bot has no Start voice chat button for \(bot)")
    }
    if !press(btn) { giveBack(); fail("Grok Bot didn't start the voice chat") }
    Thread.sleep(forTimeInterval: 1.5)
    giveBack()
    out(["calling": true, "end": hangUpButton(win).map(label) ?? ""])
}

func hangUp() {
    let win = window(appElement())
    restoreMacMic()
    guard let btn = hangUpButton(win) else { fail("No voice chat to end in Grok Bot") }
    _ = press(btn)
    out(["ended": true])
}

/// The Mac's own microphone level, for when Grok Bot's mute control can't be found: muting sets
/// the input volume to 0 and remembers what it was; unmuting puts it back.
let MIC_SAVE = (NSHomeDirectory() as NSString).appendingPathComponent(".config/perch/grokbot-mic.json")

func osa(_ script: String) -> String {
    let p = Process()
    p.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
    p.arguments = ["-e", script]
    let pipe = Pipe()
    p.standardOutput = pipe
    p.standardError = Pipe()
    do { try p.run() } catch { return "" }
    p.waitUntilExit()
    return String(data: pipe.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
}

/// Mac mic muted by us? Then put it back. Returns true if it did.
@discardableResult
func restoreMacMic() -> Bool {
    guard let d = FileManager.default.contents(atPath: MIC_SAVE),
          let o = try? JSONSerialization.jsonObject(with: d) as? [String: Any], let v = o["volume"] as? Int else { return false }
    _ = osa("set volume input volume \(v)")
    try? FileManager.default.removeItem(atPath: MIC_SAVE)
    return true
}

func muteMacMic() -> Bool {
    let v = Int(osa("input volume of (get volume settings)")) ?? 75
    guard let d = try? JSONSerialization.data(withJSONObject: ["volume": max(v, 1)]) else { return false }
    FileManager.default.createFile(atPath: MIC_SAVE, contents: d)
    _ = osa("set volume input volume 0")
    return true
}

/// The control that turns your mic off in the voice chat: next to the End button, a button, toggle
/// or checkbox whose name says mute or microphone (not the speaker, not the composer's voice input).
func muteControl(_ win: AXUIElement, near: AXUIElement) -> AXUIElement? {
    let roles = ["AXButton", "AXCheckBox", "AXToggle", "AXSwitch"]
    let says = { (e: AXUIElement) -> Bool in
        let l = (label(e) + " " + str(e, "AXHelp")).lowercased()
        let mic = l.contains("mute") || l.contains("microphone") || l.contains(" mic") || l.hasPrefix("mic")
        let other = ["speaker", "sound", "volume", "audio output", "voice input", "deafen"].contains(where: { l.contains($0) })
        return mic && !other
    }
    // look in the End button's neighbourhood first, a level further each time
    var el: AXUIElement? = near
    for _ in 0..<6 {
        guard let cur = el else { break }
        if let m = find(cur, 0, { roles.contains(role($0)) && says($0) }).first(where: { !CFEqual($0, near) }) { return m }
        el = attr(cur, "AXParent").map { $0 as! AXUIElement }
    }
    return find(win, 0, { roles.contains(role($0)) && says($0) }).first
}

/// What the call's controls are called (no conversation text), kept for working out a new app version.
func noteCallControls(_ near: AXUIElement) {
    var el: AXUIElement? = near
    for _ in 0..<3 { el = el.flatMap { attr($0, "AXParent").map { $0 as! AXUIElement } } }
    guard let box = el else { return }
    let ctl = find(box, 0, { ["AXButton", "AXCheckBox", "AXToggle", "AXSwitch", "AXPopUpButton"].contains(role($0)) })
        .map { ["role": role($0), "label": label($0), "help": str($0, "AXHelp")] }
    let path = (NSHomeDirectory() as NSString).appendingPathComponent(".config/perch/grokbot-call.json")
    if let d = try? JSONSerialization.data(withJSONObject: ctl, options: [.prettyPrinted]) { FileManager.default.createFile(atPath: path, contents: d) }
}

/// Your microphone in the voice chat, on or off: Grok Bot's own control when it has one, otherwise
/// the Mac's microphone level (put back when you unmute or hang up).
func toggleMute() {
    let win = window(appElement())
    guard let end = hangUpButton(win) else {
        if restoreMacMic() { out(["muted": false, "via": "mac"]); return }
        fail("No voice chat on in Grok Bot")
    }
    // muted through the Mac last time: unmute the same way
    if restoreMacMic() { out(["muted": false, "via": "mac"]); return }
    noteCallControls(end)
    if let btn = muteControl(win, near: end) {
        let before = label(btn), val = attr(btn, "AXValue") as? Int
        if press(btn) {
            Thread.sleep(forTimeInterval: 0.35)
            let after = muteControl(win, near: end) ?? btn
            let l = label(after).lowercased()
            var muted: Bool
            if l.contains("unmute") || l.contains("turn on") || l.contains("muted") { muted = true }
            else if l.contains("mute") || l.contains("turn off") { muted = false }
            else if let v = attr(after, "AXValue") as? Int, let v0 = val, v != v0 { muted = v == 1 }
            else { muted = !before.lowercased().contains("unmute") }
            out(["muted": muted, "via": "grok", "button": label(after)])
            return
        }
    }
    // no control we can press: the Mac's mic instead
    if muteMacMic() { out(["muted": true, "via": "mac"]) } else { fail("Couldn't mute the mic") }
}

/// Is a voice chat on, and with whom?
func callState() {
    let win = window(appElement())
    let b = hangUpButton(win)
    out(["calling": b != nil, "bot": heading(win), "end": b.map(label) ?? ""])
}

func send(_ bot: String, _ text: String) {
    let win = window(appElement())
    let giveBack = openBot(win, bot)
    let before = transcript(win).count
    guard let prompt = firstMatch(win, { role($0) == "AXTextArea" && label($0) == "Prompt" }) else { giveBack(); fail("Grok Bot's Prompt box isn't there") }
    AXUIElementSetAttributeValue(prompt, kAXFocusedAttribute as CFString, kCFBooleanTrue)
    AXUIElementSetAttributeValue(prompt, kAXValueAttribute as CFString, text as CFString)
    Thread.sleep(forTimeInterval: 0.4)
    // send: the Send button when it shows, else Return straight to the app
    let form = firstMatch(win, { sub($0) == "AXLandmarkForm" }) ?? win
    var sent = false
    if let btn = firstMatch(form, { role($0) == "AXButton" && ["send", "send message", "submit"].contains(label($0).lowercased()) }) {
        sent = press(btn)
    }
    if !sent, let app = NSRunningApplication.runningApplications(withBundleIdentifier: BUNDLE).first {
        let src = CGEventSource(stateID: .hidSystemState)
        for down in [true, false] {
            CGEvent(keyboardEventSource: src, virtualKey: 0x24, keyDown: down)?.postToPid(app.processIdentifier)
        }
        sent = true
    }
    // our message should land in the conversation within a few seconds
    var landed = false
    for _ in 0..<40 where !landed {
        Thread.sleep(forTimeInterval: 0.25)
        landed = transcript(win).dropFirst(before).contains { $0.author == "You" }
    }
    giveBack()
    if !landed { fail("The message didn't go through: check the Grok Bot window") }
    out(["sent": true])
    // then the Bot's answer: everything it posts after ours, until it's been quiet a while
    var last = "", quietSince = Date(), started = Date()
    while Date().timeIntervalSince(started) < 1800 {
        Thread.sleep(forTimeInterval: 1.0)
        let msgs = transcript(win).dropFirst(before)
        guard let mine = msgs.lastIndex(where: { $0.author == "You" }) else { continue }
        let reply = msgs[(mine + 1)...].filter { $0.author != "You" }.map(\.text).joined(separator: "\n\n")
        if reply != last {
            last = reply
            quietSince = Date()
            out(["text": reply])
        } else if !last.isEmpty && Date().timeIntervalSince(quietSince) > 12 {
            break
        }
    }
    out(["done": true])
}

func peek() {
    let win = window(appElement())
    let t = transcript(win)
    out(["bot": heading(win), "messages": t.count, "last": t.suffix(6).map { ["author": $0.author, "chars": $0.text.count] as [String: Any] }])
}

let args = CommandLine.arguments
switch args.count > 1 ? args[1] : "" {
case "list": list()
case "peek": peek()
case "send" where args.count > 3: send(args[2], args[3])
case "call" where args.count > 2: call(args[2])
case "hangup": hangUp()
case "callstate": callState()
case "mute": toggleMute()
default:
    print("usage: perch-grokbot list | send <bot> <text> | call <bot> | hangup | callstate | mute")
    exit(2)
}
