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
