// Records a CSS-animated SVG (docs/how-it-works.svg, docs/whats-new.svg) as an H.264 MP4, frame
// by frame: WebKit draws the SVG with every animation paused at each frame's time, and
// AVFoundation encodes the frames. For sharing the README's animations where SVG does not play.
//
//   swiftc -O -o /tmp/svg-to-mp4 scripts/svg-to-mp4.swift
//   /tmp/svg-to-mp4 docs/whats-new.svg whats-new.mp4 [width] [fps]
//
// The loop length is read from the SVG (its animations' duration); the video is one loop.
import AppKit
import AVFoundation
import WebKit

let args = CommandLine.arguments
guard args.count >= 3 else {
    FileHandle.standardError.write("usage: svg-to-mp4 <in.svg> <out.mp4> [width] [fps]\n".data(using: .utf8)!)
    exit(2)
}
let svgURL = URL(fileURLWithPath: args[1])
let outURL = URL(fileURLWithPath: args[2])
let outW = args.count > 3 ? Int(args[3])! : 1600
let fps = args.count > 4 ? Int(args[4])! : 30

let svg = try String(contentsOf: svgURL, encoding: .utf8)
// The SVG's own size, and its loop: the first "animation:aN <T>s infinite".
func number(after key: String) -> Double? {
    guard let r = svg.range(of: key) else { return nil }
    let rest = svg[r.upperBound...]
    return Double(rest.prefix { "0123456789.".contains($0) })
}
let svgW = number(after: "width=\"") ?? 1000
let svgH = number(after: "height=\"") ?? 640
let loop: Double = {
    guard let r = svg.range(of: #"animation:a1 ([0-9.]+)s infinite"#, options: .regularExpression) else { return 60 }
    let m = svg[r]
    return Double(m.split(separator: " ")[1].dropLast()) ?? 60
}()
let outH = Int((Double(outW) * svgH / svgW).rounded() / 2) * 2
let frames = Int(loop * Double(fps))

let html = """
<!doctype html><html><head><meta charset="utf-8"><style>html,body{margin:0;background:#141416;overflow:hidden}
svg{display:block;width:\(Int(svgW))px;height:\(Int(svgH))px}</style></head><body>\(svg)</body></html>
"""

NSApplication.shared.setActivationPolicy(.prohibited)
let window = NSWindow(contentRect: NSRect(x: -4000, y: -4000, width: svgW, height: svgH), styleMask: [.borderless], backing: .buffered, defer: false)
let web = WKWebView(frame: NSRect(x: 0, y: 0, width: svgW, height: svgH))
window.contentView = web
window.orderBack(nil)

let writer = try AVAssetWriter(outputURL: outURL, fileType: .mp4)
try? FileManager.default.removeItem(at: outURL)
let input = AVAssetWriterInput(mediaType: .video, outputSettings: [
    AVVideoCodecKey: AVVideoCodecType.h264,
    AVVideoWidthKey: outW,
    AVVideoHeightKey: outH,
    AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: 6_000_000, AVVideoProfileLevelKey: AVVideoProfileLevelH264HighAutoLevel],
])
input.expectsMediaDataInRealTime = false
let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
    kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA, kCVPixelBufferWidthKey as String: outW, kCVPixelBufferHeightKey as String: outH,
])
writer.add(input)

final class Loader: NSObject, WKNavigationDelegate {
    var done: (() -> Void)?
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { done?() }
}
let loader = Loader()
web.navigationDelegate = loader

@MainActor
func frame(_ i: Int) async throws {
    let t = Double(i) / Double(fps) * 1000
    _ = try await web.evaluateJavaScript("document.getAnimations().forEach(a=>{a.pause();a.currentTime=\(t)}); 0")
    let config = WKSnapshotConfiguration()
    config.snapshotWidth = NSNumber(value: Double(outW) / (NSScreen.main?.backingScaleFactor ?? 1))
    let image = try await web.takeSnapshot(configuration: config)
    var rect = NSRect(x: 0, y: 0, width: outW, height: outH)
    guard let cg = image.cgImage(forProposedRect: &rect, context: nil, hints: nil) else { throw NSError(domain: "snapshot", code: 1) }
    var buffer: CVPixelBuffer?
    CVPixelBufferPoolCreatePixelBuffer(nil, adaptor.pixelBufferPool!, &buffer)
    guard let pb = buffer else { throw NSError(domain: "buffer", code: 1) }
    CVPixelBufferLockBaseAddress(pb, [])
    let ctx = CGContext(data: CVPixelBufferGetBaseAddress(pb), width: outW, height: outH, bitsPerComponent: 8,
                        bytesPerRow: CVPixelBufferGetBytesPerRow(pb), space: CGColorSpaceCreateDeviceRGB(),
                        bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)!
    ctx.draw(cg, in: CGRect(x: 0, y: 0, width: outW, height: outH))
    CVPixelBufferUnlockBaseAddress(pb, [])
    while !input.isReadyForMoreMediaData { try await Task.sleep(nanoseconds: 2_000_000) }
    adaptor.append(pb, withPresentationTime: CMTime(value: CMTimeValue(i), timescale: CMTimeScale(fps)))
}

loader.done = {
    Task { @MainActor in
        do {
            writer.startWriting()
            writer.startSession(atSourceTime: .zero)
            for i in 0..<frames {
                try await frame(i)
                if i % (fps * 5) == 0 { print("frame \(i) of \(frames)") }
            }
            input.markAsFinished()
            await writer.finishWriting()
            print("wrote \(outURL.path): \(outW)x\(outH), \(fps) fps, \(String(format: "%.1f", loop)) s")
            exit(writer.status == .completed ? 0 : 1)
        } catch {
            FileHandle.standardError.write("failed: \(error)\n".data(using: .utf8)!)
            exit(1)
        }
    }
}
web.loadHTMLString(html, baseURL: nil)
RunLoop.main.run()
