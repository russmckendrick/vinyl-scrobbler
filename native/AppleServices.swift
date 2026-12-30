// The two Apple services that only Swift can reach: Apple Music's catalogue (MusicKit)
// and Shazam's managed session (ShazamKit). Everything else in the app is Rust.
//
// Each function answers once, through a C callback, with a status and a line of UTF-8:
// JSON when it worked, a sentence for the person when it did not. The callback may arrive
// on any thread. `src/apple.rs` is the other half.

import AVFoundation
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
                return (Status.ok, ["title": item.title ?? "", "artist": item.artist ?? ""], "")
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
/// what it hears to itself. This keeps nothing: it only asks macOS for the level.
private final class Meter: NSObject, AVCaptureAudioDataOutputSampleBufferDelegate, @unchecked Sendable {
    static let shared = Meter()
    private let queue = DispatchQueue(label: "app.vinyl-scrobbler.meter")
    private let lock = NSLock()
    private var session: AVCaptureSession?
    /// How many are listening: one can start before the last has quite stopped.
    private var wanted = 0
    private var channel: AVCaptureAudioChannel?

    func start() {
        queue.async { [self] in
            wanted += 1
            guard session == nil,
                let microphone = AVCaptureDevice.default(for: .audio),
                let input = try? AVCaptureDeviceInput(device: microphone)
            else { return }
            let session = AVCaptureSession()
            // It has to be given somewhere to send the sound, which goes no further.
            let output = AVCaptureAudioDataOutput()
            output.setSampleBufferDelegate(self, queue: queue)
            guard session.canAddInput(input), session.canAddOutput(output) else { return }
            session.addInput(input)
            session.addOutput(output)
            session.startRunning()
            self.session = session
            lock.withLock { channel = output.connections.first?.audioChannels.first }
        }
    }

    func stop() {
        queue.async { [self] in
            wanted -= 1
            guard wanted == 0 else { return }
            lock.withLock { channel = nil }
            session?.stopRunning()
            session = nil
        }
    }

    /// In decibels, where 0 is as loud as can be.
    var loudness: Float { lock.withLock { channel?.averagePowerLevel ?? -160 } }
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
