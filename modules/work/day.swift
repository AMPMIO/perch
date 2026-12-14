// perch-day: what the Work module needs from macOS, as JSON on stdout.
//
//   perch-day events [hours]     your calendar from now on (today and `hours` ahead, default 16):
//                                title, start, end, calendar, location, a join link if there is one
//   perch-day reminders [n]      open reminders, overdue and due soonest first
//   perch-day complete <id>      tick one off
//   perch-day presence           seconds since you last touched the Mac, and whether you're on a call
//
// Calendar and Reminders ask for access the first time (macOS shows who's asking: perch-hub).
// Built by work.py with swiftc; nothing here writes to your calendar.
import AppKit
import CoreAudio
import EventKit

func out(_ obj: Any) {
    if let d = try? JSONSerialization.data(withJSONObject: obj), let s = String(data: d, encoding: .utf8) {
        print(s)
    }
}

func fail(_ msg: String) -> Never {
    out(["error": msg])
    exit(1)
}

let store = EKEventStore()

func access(_ type: EKEntityType) -> Bool {
    let status = EKEventStore.authorizationStatus(for: type)
    switch status {
    case .fullAccess, .authorized: return true
    case .notDetermined:
        let sem = DispatchSemaphore(value: 0)
        var ok = false
        let done: (Bool, Error?) -> Void = { granted, _ in ok = granted; sem.signal() }
        if type == .event { store.requestFullAccessToEvents(completion: done) } else { store.requestFullAccessToReminders(completion: done) }
        _ = sem.wait(timeout: .now() + 120)
        return ok
    default: return false
    }
}

/// A Zoom, Meet, Teams or Webex link in the event, wherever it was put.
func joinLink(_ e: EKEvent) -> String {
    let hay = [e.url?.absoluteString ?? "", e.location ?? "", e.notes ?? ""].joined(separator: "\n")
    let pattern = #"https://[^\s<>"]*(zoom\.us/j|meet\.google\.com|teams\.microsoft\.com/l/meetup-join|teams\.live\.com|webex\.com/meet|whereby\.com|meet\.jit\.si)[^\s<>"]*"#
    if let r = hay.range(of: pattern, options: .regularExpression) { return String(hay[r]) }
    return ""
}

func events(_ hours: Double) {
    guard access(.event) else { fail("Calendar access is off: System Settings › Privacy & Security › Calendars › perch-hub") }
    let now = Date()
    let end = max(Calendar.current.startOfDay(for: now).addingTimeInterval(86400), now.addingTimeInterval(hours * 3600))
    let pred = store.predicateForEvents(withStart: Calendar.current.startOfDay(for: now), end: end, calendars: nil)
    let list = store.events(matching: pred)
        .filter { $0.status != .canceled }
        .sorted { $0.startDate < $1.startDate }
        .map { e -> [String: Any] in
            let declined = e.attendees?.first(where: { $0.isCurrentUser })?.participantStatus == .declined
            return ["title": e.title ?? "", "start": e.startDate.timeIntervalSince1970, "end": e.endDate.timeIntervalSince1970,
                    "all_day": e.isAllDay, "calendar": e.calendar?.title ?? "", "location": e.location ?? "",
                    "join": joinLink(e), "declined": declined]
        }
    out(["events": list])
}

func reminders(_ n: Int) {
    guard access(.reminder) else { fail("Reminders access is off: System Settings › Privacy & Security › Reminders › perch-hub") }
    let sem = DispatchSemaphore(value: 0)
    var found: [EKReminder] = []
    store.fetchReminders(matching: store.predicateForIncompleteReminders(withDueDateStarting: nil, ending: nil, calendars: nil)) { r in
        found = r ?? []
        sem.signal()
    }
    _ = sem.wait(timeout: .now() + 20)
    let due = { (r: EKReminder) -> Double in r.dueDateComponents?.date?.timeIntervalSince1970 ?? .infinity }
    let list = found.sorted { (due($0), $0.priority == 0 ? 10 : $0.priority) < (due($1), $1.priority == 0 ? 10 : $1.priority) }
        .prefix(n)
        .map { r -> [String: Any] in
            let d = due(r)
            return ["id": r.calendarItemIdentifier, "title": r.title ?? "", "due": d.isFinite ? d : 0, "list": r.calendar?.title ?? "", "priority": r.priority]
        }
    out(["reminders": Array(list)])
}

func complete(_ id: String) {
    guard access(.reminder) else { fail("Reminders access is off") }
    guard let r = store.calendarItem(withIdentifier: id) as? EKReminder else { fail("That reminder isn't there any more") }
    r.isCompleted = true
    do { try store.save(r, commit: true) } catch { fail("Couldn't tick it off: \(error.localizedDescription)") }
    out(["done": true])
}

/// Which apps are using a microphone right now (macOS 14.2+: Core Audio's process objects).
func micApps() -> [String] {
    func get<T>(_ obj: AudioObjectID, _ sel: AudioObjectPropertySelector, _ value: inout T) -> Bool {
        var addr = AudioObjectPropertyAddress(mSelector: sel, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        var size = UInt32(MemoryLayout<T>.size)
        return AudioObjectGetPropertyData(obj, &addr, 0, nil, &size, &value) == noErr
    }
    var addr = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyProcessObjectList, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
    var size: UInt32 = 0
    guard AudioObjectGetPropertyDataSize(AudioObjectID(kAudioObjectSystemObject), &addr, 0, nil, &size) == noErr else { return [] }
    var procs = [AudioObjectID](repeating: 0, count: Int(size) / MemoryLayout<AudioObjectID>.size)
    guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &addr, 0, nil, &size, &procs) == noErr else { return [] }
    var out: [String] = []
    for p in procs {
        var running: UInt32 = 0
        guard get(p, kAudioProcessPropertyIsRunningInput, &running), running != 0 else { continue }
        var bundle: CFString = "" as CFString
        if get(p, kAudioProcessPropertyBundleID, &bundle) { out.append(bundle as String) }
    }
    return out
}

/// Seconds since the last keyboard or mouse input, and whether a call is on: a call or meeting
/// app (or a browser, for Meet) is using the microphone. Dictation apps that keep a mic open all
/// day don't count.
func presence() {
    let idle = CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!)
    let callers = ["us.zoom.xos", "com.microsoft.teams2", "com.microsoft.teams", "com.apple.FaceTime", "com.cisco.webexmeetingsapp",
                   "com.hnc.Discord", "com.tinyspeck.slackmacgap", "com.google.Chrome", "com.apple.Safari", "company.thebrowser.Browser",
                   "org.mozilla.firefox", "com.brave.Browser", "com.microsoft.edgemac", "com.apple.TelephonyUtilities"]
    let using = micApps()
    let call = using.filter { b in callers.contains(where: { b.hasPrefix($0) }) }
    out(["idle": idle, "mic_apps": using, "on_call": !call.isEmpty])
}

let args = CommandLine.arguments
switch args.count > 1 ? args[1] : "" {
case "events": events(args.count > 2 ? Double(args[2]) ?? 16 : 16)
case "reminders": reminders(args.count > 2 ? Int(args[2]) ?? 6 : 6)
case "complete" where args.count > 2: complete(args[2])
case "presence": presence()
default:
    print("usage: perch-day events [hours] | reminders [n] | complete <id> | presence")
    exit(2)
}
