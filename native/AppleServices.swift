// The two Apple services that only Swift can reach: Apple Music's catalogue (MusicKit)
// and Shazam's managed session (ShazamKit). Everything else in the app is Rust.
//
// Each function answers once, through a C callback, with a status and a line of UTF-8:
// JSON when it worked, a sentence for the person when it did not. The callback may arrive
// on any thread. `src/apple.rs` is the other half.

import AVFoundation
import AudioToolbox
import Foundation
import MusicKit
import ShazamKit

public typealias Reply = @convention(c) (UnsafeMutableRawPointer, Int32, UnsafePointer<CChar>) -> Void

private enum Status {
    static let ok: Int32 = 0
    static let failed: Int32 = 1
    static let nothingFound: Int32 = 2
    static let denied: Int32 = 3
}

/// Carries the caller's pointer across threads. Rust owns what it points at, and gets it
/// back exactly once.
private struct Caller: @unchecked Sendable {
    let context: UnsafeMutableRawPointer
    let reply: Reply

    func answer(_ status: Int32, _ text: String) {
        text.withCString { reply(context, status, $0) }
    }

    func answer(_ fields: [String: String]) {
        let json = (try? JSONEncoder().encode(fields)).map { String(decoding: $0, as: UTF8.self) }
        answer(Status.ok, json ?? "{}")
    }
}

// MARK: - Apple Music

/// Finds an album's artwork in the Apple Music catalogue.
@_cdecl("vs_apple_music_artwork")
public func appleMusicArtwork(
    _ artist: UnsafePointer<CChar>,
    _ album: UnsafePointer<CChar>,
    _ edge: Int32,
    _ context: UnsafeMutableRawPointer,
    _ reply: @escaping Reply
) {
    let caller = Caller(context: context, reply: reply)
    let (artist, album) = (String(cString: artist), String(cString: album))
    Task {
        guard await MusicAuthorization.request() == .authorized else {
            return caller.answer(Status.denied, "Apple Music access is off")
        }
        do {
            var search = MusicCatalogSearchRequest(term: "\(artist) \(album)", types: [Album.self])
            search.limit = 5
            let albums = try await search.response().albums
            func same(_ a: String, _ b: String) -> Bool {
                a.compare(b, options: [.caseInsensitive, .diacriticInsensitive]) == .orderedSame
            }
            let match = albums.first { same($0.artistName, artist) && same($0.title, album) } ?? albums.first
            guard let match, let artwork = match.artwork else {
                return caller.answer(Status.nothingFound, "Not in the Apple Music catalogue")
            }
            let side = min(Int(edge), max(artwork.maximumWidth, artwork.maximumHeight))
            guard let url = artwork.url(width: side, height: side) else {
                return caller.answer(Status.nothingFound, "No artwork")
            }
            caller.answer(["url": url.absoluteString, "artist": match.artistName, "album": match.title])
        } catch {
            caller.answer(Status.failed, error.localizedDescription)
        }
    }
}

// MARK: - Shazam

/// The session that is listening, so that it can be stopped.
private actor Listener {
    static let shared = Listener()
    private var session: SHManagedSession?

    /// Listens until Shazam knows the track, something breaks, or the time is up.
    func listen(for seconds: Double) async -> (Int32, [String: String], String) {
        session?.cancel()
        let session = SHManagedSession()
        self.session = session
        let timer = Task {
            try await Task.sleep(for: .seconds(seconds))
            session.cancel()
        }
        defer {
            timer.cancel()
            session.cancel()
            if self.session === session { self.session = nil }
        }

        for await result in session.results {
            switch result {
            case .match(let match):
                guard let item = match.mediaItems.first else { continue }
                var heard = ["title": item.title ?? "", "artist": item.artist ?? ""]
                heard["page"] = item.appleMusicURL?.absoluteString
                return (Status.ok, heard, "")
            case .noMatch:
                // Needle noise or a quiet passage: keep listening until the time is up.
                continue
            case .error(let error, _):
                return (Status.failed, [:], error.localizedDescription)
            }
        }
        return (Status.nothingFound, [:], "Shazam didn’t recognise this one")
    }

    func stop() {
        session?.cancel()
        session = nil
    }
}

/// How loud it is at the microphone, for something to be seen while it listens. Shazam keeps
/// what it hears to itself. This keeps nothing: it only asks macOS for the level. An audio
/// queue has nothing to do with cameras, which a capture session wakes up even for sound.
private final class Meter: @unchecked Sendable {
    static let shared = Meter()
    private let work = DispatchQueue(label: "app.vinyl-scrobbler.meter")
    private let sound = DispatchQueue(label: "app.vinyl-scrobbler.meter.sound")
    private let lock = NSLock()
    private var queue: AudioQueueRef?
    /// How many are listening: one can start before the last has quite stopped.
    private var wanted = 0

    func start() {
        work.async { [self] in
            wanted += 1
            guard lock.withLock({ queue == nil }) else { return }
            var format = AudioStreamBasicDescription(
                mSampleRate: 44_100, mFormatID: kAudioFormatLinearPCM,
                mFormatFlags: kLinearPCMFormatFlagIsSignedInteger | kLinearPCMFormatFlagIsPacked,
                mBytesPerPacket: 2, mFramesPerPacket: 1, mBytesPerFrame: 2,
                mChannelsPerFrame: 1, mBitsPerChannel: 16, mReserved: 0)
            var made: AudioQueueRef?
            // It has to have somewhere to put the sound, which is written over straight away.
            let again: AudioQueueInputCallbackBlock = { queue, buffer, _, _, _ in
                AudioQueueEnqueueBuffer(queue, buffer, 0, nil)
            }
            guard AudioQueueNewInputWithDispatchQueue(&made, &format, 0, sound, again) == noErr,
                let made
            else { return }
            var on: UInt32 = 1
            AudioQueueSetProperty(
                made, kAudioQueueProperty_EnableLevelMetering, &on,
                UInt32(MemoryLayout<UInt32>.size))
            for _ in 0..<3 {
                var buffer: AudioQueueBufferRef?
                if AudioQueueAllocateBuffer(made, 4096, &buffer) == noErr, let buffer {
                    AudioQueueEnqueueBuffer(made, buffer, 0, nil)
                }
            }
            guard AudioQueueStart(made, nil) == noErr else {
                AudioQueueDispose(made, true)
                return
            }
            lock.withLock { queue = made }
        }
    }

    func stop() {
        work.async { [self] in
            wanted -= 1
            guard wanted == 0 else { return }
            let last = lock.withLock {
                defer { queue = nil }
                return queue
            }
            if let last { AudioQueueDispose(last, true) }
        }
    }

    /// In decibels, where 0 is as loud as can be.
    var loudness: Float {
        lock.withLock {
            guard let queue else { return -160 }
            var level = AudioQueueLevelMeterState()
            var size = UInt32(MemoryLayout<AudioQueueLevelMeterState>.size)
            let asked = AudioQueueGetProperty(
                queue, kAudioQueueProperty_CurrentLevelMeterDB, &level, &size)
            return asked == noErr ? level.mAveragePower : -160
        }
    }
}

@_cdecl("vs_loudness")
public func loudness() -> Float { Meter.shared.loudness }

/// Listens through the microphone and names the track that is playing.
@_cdecl("vs_listen")
public func listen(_ seconds: Double, _ context: UnsafeMutableRawPointer, _ reply: @escaping Reply) {
    let caller = Caller(context: context, reply: reply)
    Task {
        guard await AVCaptureDevice.requestAccess(for: .audio) else {
            return caller.answer(Status.denied, "Vinyl Scrobbler can’t use the microphone")
        }
        Meter.shared.start()
        let (status, fields, message) = await Listener.shared.listen(for: seconds)
        Meter.shared.stop()
        if status == Status.ok {
            caller.answer(fields)
        } else {
            caller.answer(status, message)
        }
    }
}

@_cdecl("vs_stop_listening")
public func stopListening() {
    Task { await Listener.shared.stop() }
}
