// perch-spectrum: what the Mac is playing, as frequency bands, for the Now Playing visualiser.
//
//   perch-spectrum [--bands 24] [--fps 20]    one line per frame on stdout: "v 0.12 0.40 …" (0..1, low to high)
//   perch-spectrum --selftest                 feed test tones through the same maths and print the bands
//   perch-spectrum --file song.mp3            a file through the same maths, one line per frame, as fast as it goes
//
// Listens to the system's audio output through ScreenCaptureKit (no picture is kept), so macOS asks
// for Screen & System Audio Recording once. Closing stdin stops it. Built on first use by nowplaying.py.
import Accelerate
import AppKit
import AVFoundation
import CoreMedia
import Foundation
import ScreenCaptureKit

func log(_ s: String) {
    FileHandle.standardError.write((s + "\n").data(using: .utf8)!)
}

func arg(_ name: String) -> String? {
    let a = CommandLine.arguments
    guard let i = a.firstIndex(of: name), i + 1 < a.count else { return nil }
    return a[i + 1]
}

/// Turns blocks of mono samples into smoothed, log-spaced band levels.
final class Analyser {
    let n = 4096
    let log2n = vDSP_Length(12)
    let rate: Double
    let bands: Int
    let setup: FFTSetup
    var window: [Float]
    var ring: [Float]
    var head = 0
    var edges: [(Int, Int)] = []
    var tilt: [Float] = []
    var level: [Float]
    let lock = NSLock()
    /// Loudness the display is centred on, in dB: follows the music over a few seconds, so a quiet
    /// master and a loud one both fill the bars about halfway.
    var ref: Float = -30
    var primed = false
    let follow: Float

    init(rate: Double, bands: Int, fps: Int = 20) {
        self.rate = rate
        self.bands = bands
        follow = 1 / Float(max(1, fps) * 6)
        setup = vDSP_create_fftsetup(log2n, FFTRadix(kFFTRadix2))!
        window = [Float](repeating: 0, count: n)
        vDSP_hann_window(&window, vDSP_Length(n), Int32(vDSP_HANN_NORM))
        ring = [Float](repeating: 0, count: n)
        level = [Float](repeating: 0, count: bands)
        // 40 Hz to 16 kHz, spaced evenly in octaves; every band gets at least one bin
        let (lo, hi) = (40.0, 16000.0)
        let binHz = rate / Double(n)
        var last = 0
        for b in 0..<bands {
            let f0 = lo * pow(hi / lo, Double(b) / Double(bands))
            let f1 = lo * pow(hi / lo, Double(b + 1) / Double(bands))
            let a = max(last + 1, Int(f0 / binHz))
            let z = max(a + 1, Int(f1 / binHz))
            edges.append((a, min(z, n / 2)))
            last = z - 1
            // music loses energy as it goes up: tilt the bands (+3.5 dB an octave around 250 Hz) so
            // the bass doesn't sit pinned at the top and the right side isn't always flat
            tilt.append(Float(3.5 * log2(sqrt(f0 * f1) / 250.0)))
        }
    }

    func push(_ samples: UnsafeBufferPointer<Float>) {
        lock.lock()
        for s in samples {
            ring[head] = s
            head = (head + 1) % n
        }
        lock.unlock()
    }

    /// One frame: the newest 4096 samples through a Hann window and an FFT, power averaged per band,
    /// in dB, mapped to 0..1, rising fast and falling slowly.
    func frame() -> [Float] {
        var buf = [Float](repeating: 0, count: n)
        lock.lock()
        for i in 0..<n { buf[i] = ring[(head + i) % n] }
        lock.unlock()
        vDSP_vmul(buf, 1, window, 1, &buf, 1, vDSP_Length(n))
        var re = [Float](repeating: 0, count: n / 2)
        var im = [Float](repeating: 0, count: n / 2)
        var power = [Float](repeating: 0, count: n / 2)
        re.withUnsafeMutableBufferPointer { rp in
            im.withUnsafeMutableBufferPointer { ip in
                var split = DSPSplitComplex(realp: rp.baseAddress!, imagp: ip.baseAddress!)
                buf.withUnsafeBufferPointer { bp in
                    bp.baseAddress!.withMemoryRebound(to: DSPComplex.self, capacity: n / 2) {
                        vDSP_ctoz($0, 2, &split, 1, vDSP_Length(n / 2))
                    }
                }
                vDSP_fft_zrip(setup, &split, 1, log2n, FFTDirection(FFT_FORWARD))
                vDSP_zvmags(&split, 1, &power, 1, vDSP_Length(n / 2))
            }
        }
        // zrip is 2x the textbook DFT; a full-scale sine through the Hann window peaks at (n/2)^2
        let full = Float(n / 2) * Float(n / 2)
        var dbs = [Float](repeating: -120, count: bands)
        for b in 0..<bands {
            let (a, z) = edges[b]
            var sum: Float = 0
            for k in a..<z { sum += power[k] }
            let mean = sum / Float(max(1, z - a)) / full
            dbs[b] = 10 * log10(max(mean, 1e-12)) + tilt[b]
        }
        let loud = dbs.reduce(0, +) / Float(bands)
        if loud > -75 {
            ref = primed ? ref + (loud - ref) * follow : loud
            ref = min(-12, max(-55, ref))
            primed = true
        }
        for b in 0..<bands {
            // a 33 dB window with the running loudness a little under halfway up
            let v = min(1, max(0, (dbs[b] - (ref - 15)) / 33))
            level[b] = v > level[b] ? level[b] + (v - level[b]) * 0.7 : level[b] + (v - level[b]) * 0.18
        }
        return level
    }
}

func line(_ v: [Float]) -> String {
    "v " + v.map { String(format: "%.2f", $0) }.joined(separator: " ")
}

/// System audio from ScreenCaptureKit, mixed to mono, into the analyser.
final class Listener: NSObject, SCStreamOutput, SCStreamDelegate {
    let an: Analyser
    var stream: SCStream?

    init(_ an: Analyser) {
        self.an = an
    }

    func start() async {
        if !CGPreflightScreenCaptureAccess() { log("asking: screen") }
        guard CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() else {
            log("denied: screen")
            exit(4)
        }
        let content: SCShareableContent
        do {
            content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
        } catch {
            log("denied: screen \(error.localizedDescription)")
            exit(4)
        }
        guard let display = content.displays.first else {
            log("nothing: no display")
            exit(5)
        }
        let cfg = SCStreamConfiguration()
        cfg.capturesAudio = true
        cfg.excludesCurrentProcessAudio = true
        cfg.sampleRate = Int(an.rate)
        cfg.channelCount = 2
        // the picture is required but unused: as small and as rare as it goes
        cfg.width = 2
        cfg.height = 2
        cfg.minimumFrameInterval = CMTime(value: 1, timescale: 1)
        cfg.queueDepth = 3
        cfg.showsCursor = false
        let s = SCStream(filter: SCContentFilter(display: display, excludingWindows: []), configuration: cfg, delegate: self)
        do {
            try s.addStreamOutput(self, type: .audio, sampleHandlerQueue: DispatchQueue(label: "audio"))
            try s.addStreamOutput(self, type: .screen, sampleHandlerQueue: DispatchQueue(label: "screen"))
            try await s.startCapture()
        } catch {
            log("failed: \(error.localizedDescription)")
            exit(1)
        }
        stream = s
        log("source: system audio")
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .audio, sb.isValid else { return }
        let frames = CMSampleBufferGetNumSamples(sb)
        guard frames > 0,
              let fmt = CMSampleBufferGetFormatDescription(sb),
              let asbd = CMAudioFormatDescriptionGetStreamBasicDescription(fmt)?.pointee,
              asbd.mFormatFlags & kAudioFormatFlagIsFloat != 0, asbd.mBitsPerChannel == 32 else { return }
        var size = 0
        CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sb, bufferListSizeNeededOut: &size, bufferListOut: nil, bufferListSize: 0,
            blockBufferAllocator: nil, blockBufferMemoryAllocator: nil, flags: 0, blockBufferOut: nil)
        guard size > 0 else { return }
        let raw = UnsafeMutableRawPointer.allocate(byteCount: size, alignment: 16)
        defer { raw.deallocate() }
        let list = raw.bindMemory(to: AudioBufferList.self, capacity: 1)
        var block: CMBlockBuffer?
        guard CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sb, bufferListSizeNeededOut: nil, bufferListOut: list, bufferListSize: size,
            blockBufferAllocator: nil, blockBufferMemoryAllocator: nil,
            flags: kCMSampleBufferFlag_AudioBufferList_Assure16ByteAlignment, blockBufferOut: &block) == noErr else { return }
        let bufs = UnsafeMutableAudioBufferListPointer(list)
        var mono = [Float](repeating: 0, count: frames)
        if bufs.count > 1 {
            // one buffer per channel
            for b in bufs {
                guard let d = b.mData?.assumingMemoryBound(to: Float.self) else { continue }
                let cnt = min(frames, Int(b.mDataByteSize) / 4)
                vDSP_vadd(mono, 1, d, 1, &mono, 1, vDSP_Length(cnt))
            }
            var k = 1 / Float(bufs.count)
            vDSP_vsmul(mono, 1, &k, &mono, 1, vDSP_Length(frames))
        } else if let b = bufs.first, let d = b.mData?.assumingMemoryBound(to: Float.self) {
            let ch = max(1, Int(b.mNumberChannels))
            let cnt = min(frames, Int(b.mDataByteSize) / 4 / ch)
            for i in 0..<cnt {
                var s: Float = 0
                for c in 0..<ch { s += d[i * ch + c] }
                mono[i] = s / Float(ch)
            }
        }
        mono.withUnsafeBufferPointer { an.push($0) }
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        log("stopped: \(error.localizedDescription)")
        exit(6)
    }
}

/// Known signals through the same maths: a check that low notes land left and high notes right.
func selftest(_ bands: Int) {
    let rate = 48000.0
    let tests: [(String, (Int) -> Float)] = [
        ("silence", { _ in 0 }),
        ("100 Hz at -6 dB", { i in 0.5 * sinf(Float(2 * Double.pi * 100 * Double(i) / rate)) }),
        ("1 kHz at -12 dB", { i in 0.25 * sinf(Float(2 * Double.pi * 1000 * Double(i) / rate)) }),
        ("8 kHz at -20 dB", { i in 0.1 * sinf(Float(2 * Double.pi * 8000 * Double(i) / rate)) }),
        ("noise at -20 dB", { _ in Float.random(in: -0.1...0.1) }),
    ]
    for (name, f) in tests {
        let an = Analyser(rate: rate, bands: bands)
        var v: [Float] = []
        for step in 0..<12 {
            let chunk = (0..<2400).map { f(step * 2400 + $0) }
            chunk.withUnsafeBufferPointer { an.push($0) }
            v = an.frame()
        }
        print(name.padding(toLength: 18, withPad: " ", startingAt: 0), line(v))
    }
}

/// A file instead of the live output: for tuning the levels without making a sound.
func analyseFile(_ path: String, bands: Int, fps: Int) {
    guard let file = try? AVAudioFile(forReading: URL(fileURLWithPath: path)) else {
        log("failed: can't read \(path)")
        exit(1)
    }
    let fmt = file.processingFormat
    let an = Analyser(rate: fmt.sampleRate, bands: bands, fps: fps)
    let hop = AVAudioFrameCount(fmt.sampleRate / Double(fps))
    guard let buf = AVAudioPCMBuffer(pcmFormat: fmt, frameCapacity: hop) else { exit(1) }
    while (try? file.read(into: buf, frameCount: hop)) != nil, buf.frameLength > 0 {
        let frames = Int(buf.frameLength), ch = Int(fmt.channelCount)
        var mono = [Float](repeating: 0, count: frames)
        if let data = buf.floatChannelData {
            for c in 0..<ch {
                for i in 0..<frames { mono[i] += data[c][i] / Float(ch) }
            }
        }
        mono.withUnsafeBufferPointer { an.push($0) }
        print(line(an.frame()))
    }
}

var keep: [AnyObject] = []

@main
struct PerchSpectrum {
    static func main() {
        signal(SIGPIPE, SIG_DFL)
        setvbuf(stdout, nil, _IOLBF, 0)
        let bands = min(64, max(4, Int(arg("--bands") ?? "24") ?? 24))
        let fps = min(30, max(5, Int(arg("--fps") ?? "20") ?? 20))
        if let path = arg("--file") {
            analyseFile(path, bands: bands, fps: fps)
            exit(0)
        }
        if CommandLine.arguments.contains("--selftest") {
            selftest(bands)
            exit(0)
        }
        NSApplication.shared.setActivationPolicy(.prohibited)
        let an = Analyser(rate: 48000, bands: bands, fps: fps)
        let listener = Listener(an)
        keep.append(listener)
        Task { await listener.start() }
        Thread.detachNewThread {
            while readLine() != nil {}
            exit(0)
        }
        let timer = DispatchSource.makeTimerSource(queue: DispatchQueue(label: "tick"))
        timer.schedule(deadline: .now() + 0.25, repeating: 1.0 / Double(fps))
        timer.setEventHandler { print(line(an.frame())) }
        timer.resume()
        keep.append(timer)
        RunLoop.main.run()
    }
}
