// perch-capture: live frames for Perch's camera module, as back-to-back JPEGs on stdout
// (800x480, cover-cropped). The camera module compiles this on first use (needs Xcode's
// command line tools): swiftc -O -parse-as-library -o perch-capture capture.swift
//
//   perch-capture list                                     cameras and call windows, as JSON
//   perch-capture camera [--device <name|index>] [--fps 12] [--mirror] [--zoom 1.0]
//   perch-capture window [--app "zoom.us,FaceTime"] [--fps 12] [--zoom 1.0]
//
// Commands on stdin, one per line: "zoom 1.4", "mirror 1", "quit". Closing stdin stops it,
// so the camera light goes off as soon as the module lets go.
// Exit codes: 3 camera not allowed, 4 screen recording not allowed, 5 nothing to capture.
import AppKit
import AVFoundation
import CoreImage
import Foundation
import ScreenCaptureKit

let W = 800.0
let H = 480.0
let ctx = CIContext()
let srgb = CGColorSpace(name: CGColorSpace.sRGB)!
// Call apps, and window titles that only a call has (browser tabs, Slack huddles).
let callApps = ["zoom.us", "FaceTime", "Microsoft Teams", "Webex", "Whereby"]
let callTitles = ["Zoom Meeting", "Google Meet", "Meet - ", "Meet – ", "Huddle", "Microsoft Teams meeting", "Jitsi Meet"]

final class Shared: @unchecked Sendable {
    let lock = NSLock()
    var zoom = 1.0
    var mirror = false
    var interval = 1.0 / 12
    var last = Date.distantPast
}

let shared = Shared()
let debug = ProcessInfo.processInfo.environment["PERCH_CAPTURE_DEBUG"] != nil

func log(_ s: String) {
    FileHandle.standardError.write((s + "\n").data(using: .utf8)!)
}

func arg(_ name: String) -> String? {
    let a = CommandLine.arguments
    guard let i = a.firstIndex(of: name), i + 1 < a.count else { return nil }
    return a[i + 1]
}

func emit(_ frame: CIImage) {
    shared.lock.lock()
    let now = Date()
    if now.timeIntervalSince(shared.last) < shared.interval * 0.9 {
        shared.lock.unlock()
        return
    }
    shared.last = now
    let zoom = shared.zoom
    let mirror = shared.mirror
    shared.lock.unlock()

    let e = frame.extent
    let s = max(W / e.width, H / e.height) * zoom
    let img = frame
        .transformed(by: CGAffineTransform(translationX: -e.midX, y: -e.midY))
        .transformed(by: CGAffineTransform(scaleX: mirror ? -s : s, y: s))
        .transformed(by: CGAffineTransform(translationX: W / 2, y: H / 2))
        .cropped(to: CGRect(x: 0, y: 0, width: W, height: H))
    let q = kCGImageDestinationLossyCompressionQuality as CIImageRepresentationOption
    guard let jpg = ctx.jpegRepresentation(of: img, colorSpace: srgb, options: [q: 0.6]) else {
        if debug { log("debug: jpeg encode failed for \(e)") }
        return
    }
    FileHandle.standardOutput.write(jpg)
}

func cameras() -> [AVCaptureDevice] {
    AVCaptureDevice.DiscoverySession(
        deviceTypes: [.external, .builtInWideAngleCamera, .continuityCamera],
        mediaType: .video, position: .unspecified
    ).devices
}

func isVirtual(_ d: AVCaptureDevice) -> Bool {
    ["OBS", "Virtual", "Snap Camera", "mmhmm", "Camo", "NDI"].contains { d.localizedName.contains($0) }
}

final class Camera: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    let session = AVCaptureSession()

    func start(_ want: String?) {
        let all = cameras()
        var dev: AVCaptureDevice?
        if let want, !want.isEmpty {
            if let i = Int(want), i < all.count { dev = all[i] }
            dev = dev ?? all.first { $0.localizedName.localizedCaseInsensitiveContains(want) }
        }
        dev = dev ?? all.first { !isVirtual($0) } ?? all.first
        guard let dev else {
            log("nothing: no camera")
            exit(5)
        }
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized:
            break
        case .notDetermined:
            log("asking: camera")
            let done = DispatchSemaphore(value: 0)
            var ok = false
            AVCaptureDevice.requestAccess(for: .video) { granted in
                ok = granted
                done.signal()
            }
            done.wait()
            if !ok {
                log("denied: camera")
                exit(3)
            }
        default:
            log("denied: camera")
            exit(3)
        }
        do {
            session.beginConfiguration()
            if session.canSetSessionPreset(.hd1280x720) { session.sessionPreset = .hd1280x720 }
            let input = try AVCaptureDeviceInput(device: dev)
            guard session.canAddInput(input) else { throw NSError(domain: "perch", code: 1) }
            session.addInput(input)
            let output = AVCaptureVideoDataOutput()
            output.alwaysDiscardsLateVideoFrames = true
            output.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA]
            output.setSampleBufferDelegate(self, queue: DispatchQueue(label: "camera"))
            guard session.canAddOutput(output) else { throw NSError(domain: "perch", code: 2) }
            session.addOutput(output)
            session.commitConfiguration()
        } catch {
            log("failed: \(error.localizedDescription)")
            exit(1)
        }
        log("source: \(dev.localizedName)")
        session.startRunning()
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput sb: CMSampleBuffer, from c: AVCaptureConnection) {
        guard let pb = CMSampleBufferGetImageBuffer(sb) else { return }
        emit(CIImage(cvPixelBuffer: pb))
    }
}

/// Windows that look like a video call, best first: a call-only title beats a call app's
/// other windows, then bigger wins. `want` (from --app) matches app names and titles alike.
func callWindows(_ content: SCShareableContent, _ want: [String]) -> [SCWindow] {
    let apps = want.isEmpty ? callApps : want
    let titles = want.isEmpty ? callTitles : want
    func score(_ w: SCWindow) -> Int {
        guard let app = w.owningApplication, w.windowLayer == 0,
              w.frame.width >= 320, w.frame.height >= 200 else { return 0 }
        let title = w.title ?? ""
        let byTitle = titles.contains { title.localizedCaseInsensitiveContains($0) }
        let byApp = apps.contains {
            app.applicationName.localizedCaseInsensitiveContains($0) || app.bundleIdentifier.localizedCaseInsensitiveContains($0)
        }
        return (byTitle ? 2 : 0) + (byApp ? 1 : 0)
    }
    func area(_ w: SCWindow) -> Double { Double(w.frame.width * w.frame.height) }
    let scored: [(win: SCWindow, score: Int)] = content.windows.map { (win: $0, score: score($0)) }
    let hits = scored.filter { $0.score > 0 }
    let best = hits.sorted { a, b in a.score != b.score ? a.score > b.score : area(a.win) > area(b.win) }
    return best.map { $0.win }
}

final class Window: NSObject, SCStreamOutput, SCStreamDelegate {
    var stream: SCStream?

    func start(_ apps: [String], fps: Int) async {
        if !CGPreflightScreenCaptureAccess() { log("asking: screen") }
        guard CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() else {
            log("denied: screen")
            exit(4)
        }
        let content: SCShareableContent
        do {
            content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        } catch {
            log("denied: screen \(error.localizedDescription)")
            exit(4)
        }
        guard let win = callWindows(content, apps).first else {
            log("nothing: no call window")
            exit(5)
        }
        let cfg = SCStreamConfiguration()
        let scale = min(2.0, max(W / win.frame.width, H / win.frame.height) * 1.5)
        cfg.width = Int(win.frame.width * scale)
        cfg.height = Int(win.frame.height * scale)
        cfg.minimumFrameInterval = CMTime(value: 1, timescale: CMTimeScale(max(1, fps)))
        cfg.pixelFormat = kCVPixelFormatType_32BGRA
        cfg.showsCursor = false
        cfg.queueDepth = 3
        let s = SCStream(filter: SCContentFilter(desktopIndependentWindow: win), configuration: cfg, delegate: self)
        do {
            try s.addStreamOutput(self, type: .screen, sampleHandlerQueue: DispatchQueue(label: "window"))
            try await s.startCapture()
        } catch {
            log("failed: \(error.localizedDescription)")
            exit(1)
        }
        stream = s
        let app = win.owningApplication?.applicationName ?? "window"
        log("source: \(app)\(win.title.map { $0.isEmpty ? "" : " · " + $0 } ?? "")")
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of type: SCStreamOutputType) {
        if debug { log("debug: sample type=\(type.rawValue) valid=\(sb.isValid) image=\(sb.imageBuffer != nil)") }
        guard type == .screen, sb.isValid, let pb = sb.imageBuffer else { return }
        if let info = CMSampleBufferGetSampleAttachmentsArray(sb, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]],
           let raw = info.first?[.status] as? Int, let status = SCFrameStatus(rawValue: raw), status != .complete {
            return
        }
        emit(CIImage(cvPixelBuffer: pb))
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        log("stopped: \(error.localizedDescription)")
        exit(6)
    }
}

func listJSON() async {
    var out: [String: Any] = ["cameras": cameras().map { ["name": $0.localizedName, "virtual": isVirtual($0)] }]
    if CGPreflightScreenCaptureAccess(),
       let content = try? await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true) {
        out["windows"] = callWindows(content, []).map {
            ["app": $0.owningApplication?.applicationName ?? "", "title": $0.title ?? ""]
        }
    } else {
        out["windows"] = NSNull()
    }
    let data = try! JSONSerialization.data(withJSONObject: out, options: [.sortedKeys])
    print(String(data: data, encoding: .utf8)!)
}

func readCommands() {
    Thread.detachNewThread {
        while let line = readLine() {
            let p = line.split(separator: " ")
            guard let cmd = p.first else { continue }
            shared.lock.lock()
            switch cmd {
            case "zoom":
                if p.count > 1, let z = Double(p[1]) { shared.zoom = min(4, max(1, z)) }
            case "mirror":
                shared.mirror = p.count > 1 && p[1] == "1"
            case "quit":
                exit(0)
            default:
                break
            }
            shared.lock.unlock()
        }
        exit(0)
    }
}

var keep: [AnyObject] = []

@main
struct PerchCapture {
    static func main() {
        signal(SIGPIPE, SIG_DFL)
        // a window-server connection and a running main run loop: window capture needs both
        NSApplication.shared.setActivationPolicy(.prohibited)
        let mode = CommandLine.arguments.dropFirst().first ?? "list"
        switch mode {
        case "list":
            Task {
                await listJSON()
                exit(0)
            }
        case "camera", "window":
            shared.interval = 1.0 / Double(max(1, Int(arg("--fps") ?? "12") ?? 12))
            shared.zoom = min(4, max(1, Double(arg("--zoom") ?? "1") ?? 1))
            shared.mirror = CommandLine.arguments.contains("--mirror")
            readCommands()
            if mode == "camera" {
                let cam = Camera()
                keep.append(cam)
                DispatchQueue.global().async { cam.start(arg("--device")) }
            } else {
                let apps = (arg("--app") ?? "").split(separator: ",")
                    .map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
                let win = Window()
                keep.append(win)
                Task { await win.start(apps, fps: Int(arg("--fps") ?? "12") ?? 12) }
            }
        default:
            log("usage: perch-capture list | camera [--device X] [--fps N] [--mirror] [--zoom Z] | window [--app A,B] [--fps N]")
            exit(2)
        }
        RunLoop.main.run()
    }
}
