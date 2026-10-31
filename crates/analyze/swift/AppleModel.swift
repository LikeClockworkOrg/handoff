// Apple's on-device language model (macOS 26 and later, Apple silicon, Apple Intelligence on),
// for Handoff's Rust code through three C functions. Everything runs on this Mac: the framework
// has no network fallback. Built by crates/analyze/build.rs only when the SDK has the framework.

import Foundation
// Weakly: every program that links this bridge then loads the framework only where macOS has it,
// so Handoff still opens on macOS before 26.
@_weakLinked import FoundationModels

/// 0 available; 1 this Mac cannot run it; 2 Apple Intelligence is off; 3 the model is still
/// downloading or getting ready; 4 unavailable for another reason; 5 macOS is older than 26.
@_cdecl("handoff_apple_model_status")
public func handoffAppleModelStatus() -> Int32 {
    guard #available(macOS 26.0, *) else { return 5 }
    switch SystemLanguageModel.default.availability {
    case .available:
        return 0
    case .unavailable(let reason):
        switch reason {
        case .deviceNotEligible: return 1
        case .appleIntelligenceNotEnabled: return 2
        case .modelNotReady: return 3
        @unknown default: return 4
        }
    }
}

private final class Outcome: @unchecked Sendable {
    var text = ""
    var failed = true
}

/// Answer `prompt` under `system`'s instructions. Blocks until done. Returns 0 with the answer in
/// `out`, or another value with the error there; `out` is freed with handoff_apple_model_free.
@_cdecl("handoff_apple_model_respond")
public func handoffAppleModelRespond(
    _ system: UnsafePointer<CChar>,
    _ prompt: UnsafePointer<CChar>,
    _ temperature: Double,
    _ out: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>
) -> Int32 {
    let instructions = String(cString: system)
    let request = String(cString: prompt)
    guard #available(macOS 26.0, *) else {
        out.pointee = strdup("Apple's on-device model needs macOS 26 or later.")
        return 1
    }
    let outcome = Outcome()
    let done = DispatchSemaphore(value: 0)
    Task.detached {
        do {
            let session = LanguageModelSession(instructions: instructions)
            let answer = try await session.respond(to: request, options: GenerationOptions(temperature: temperature))
            outcome.text = answer.content
            outcome.failed = false
        } catch {
            outcome.text = "\(error)"
        }
        done.signal()
    }
    done.wait()
    out.pointee = strdup(outcome.text)
    return outcome.failed ? 2 : 0
}

@_cdecl("handoff_apple_model_free")
public func handoffAppleModelFree(_ p: UnsafeMutablePointer<CChar>?) {
    free(p)
}
