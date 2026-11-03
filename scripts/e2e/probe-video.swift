// Reads a video with AVFoundation and prints what the end-to-end checks need, one per line:
// codec, width, height, frames per second, duration in seconds. Usage: probe-video <file>
// With <seconds> <out.png>, also saves that frame; with a fourth argument "text", also prints the
// words on it (Vision text recognition), one line each as "text <line>".
import AVFoundation
import Foundation
import Vision

let url = URL(fileURLWithPath: CommandLine.arguments[1])
let asset = AVURLAsset(url: url)
guard let track = asset.tracks(withMediaType: .video).first else {
    FileHandle.standardError.write("no video track\n".data(using: .utf8)!)
    exit(1)
}
let format = track.formatDescriptions.first as! CMFormatDescription
let fourcc = CMFormatDescriptionGetMediaSubType(format)
let codec = String(bytes: [24, 16, 8, 0].map { UInt8((fourcc >> $0) & 0xff) }, encoding: .ascii) ?? "?"
let size = track.naturalSize
print("codec \(codec)")
print("width \(Int(size.width))")
print("height \(Int(size.height))")
print("fps \(Int(track.nominalFrameRate.rounded()))")
print(String(format: "duration %.2f", CMTimeGetSeconds(asset.duration)))

// probe-video <file> <seconds> <out.png>: also save the frame at that time.
if CommandLine.arguments.count >= 4, let t = Double(CommandLine.arguments[2]) {
    let gen = AVAssetImageGenerator(asset: asset)
    gen.requestedTimeToleranceBefore = .zero
    gen.requestedTimeToleranceAfter = .zero
    let image = try gen.copyCGImage(at: CMTime(seconds: t, preferredTimescale: 600), actualTime: nil)
    let out = URL(fileURLWithPath: CommandLine.arguments[3])
    let dest = CGImageDestinationCreateWithURL(out as CFURL, "public.png" as CFString, 1, nil)!
    CGImageDestinationAddImage(dest, image, nil)
    CGImageDestinationFinalize(dest)
    if CommandLine.arguments.count == 5 && CommandLine.arguments[4] == "text" {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        try VNImageRequestHandler(cgImage: image).perform([request])
        for o in request.results ?? [] {
            if let t = o.topCandidates(1).first?.string { print("text \(t)") }
        }
    }
}

// probe-video <file> <seconds> <out.png> pixel <x> <y>: also print that pixel of the frame as
// "pixel R G B", in the frame's own pixels (1280x720).
if CommandLine.arguments.count == 7 && CommandLine.arguments[4] == "pixel",
   let x = Int(CommandLine.arguments[5]), let y = Int(CommandLine.arguments[6]) {
    let gen = AVAssetImageGenerator(asset: asset)
    gen.requestedTimeToleranceBefore = .zero
    gen.requestedTimeToleranceAfter = .zero
    let image = try gen.copyCGImage(at: CMTime(seconds: Double(CommandLine.arguments[2])!, preferredTimescale: 600), actualTime: nil)
    let ctx = CGContext(data: nil, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
                        space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    ctx.draw(image, in: CGRect(x: -x, y: y - image.height + 1, width: image.width, height: image.height))
    let p = ctx.data!.assumingMemoryBound(to: UInt8.self)
    print("pixel \(p[0]) \(p[1]) \(p[2])")
}
