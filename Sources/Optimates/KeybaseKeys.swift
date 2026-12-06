import Equities
import Foundation
import Keybase

/// The source keys from Keybase: logged in as the apps' service account
/// (atec_secretary) with its paper key (ServiceKeys' "keybase", delivered
/// once by atec.pub and kept in iCloud Keychain), read from the folder it
/// shares with the owner, into ServiceKeys. At most once a day, so a
/// rotated key arrives; Keybase is one way in, iCloud Keychain keeps them.
enum KeybaseKeys {
    static let account = "atec_secretary"
    static let folder = "/keybase/private/atec,atec_secretary"
    static let services = ["tiingo", "edinet"]
    private static let readAt = "keybaseKeysRead"

    /// Whether the keys were read from Keybase now.
    static func refresh() async -> Bool {
        guard let paperKey = ServiceKeys.get("keybase") else { return false }
        let last = UserDefaults.standard.double(forKey: readAt)
        guard Date().timeIntervalSince1970 - last > 86_400 else { return false }
        do {
            let keybase = Keybase(transport: try InProcessKeybase.shared())
            try await keybase.loginOneshot(username: account, paperKey: paperKey)
            for service in services {
                let data = try await keybase.readFile(path: "\(folder)/\(service)/key")
                ServiceKeys.set(service, String(decoding: data, as: UTF8.self))
            }
            UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: readAt)
            return true
        } catch {
            // Its code and description: never a key.
            print("keybase: \(error)")
            return false
        }
    }

    #if os(macOS)
    /// `Optimates --keybase-read NAME < paper-key > key`: the key as the
    /// phone reads it (this process's Keybase, the service account), to
    /// standard output; the exit status, if asked.
    static func commandLine(_ arguments: [String]) -> Int32? {
        guard let i = arguments.firstIndex(of: "--keybase-read") else { return nil }
        guard i + 1 < arguments.count else { return 2 }
        let name = arguments[i + 1]
        let paperKey = String(decoding: FileHandle.standardInput.readDataToEndOfFile(), as: UTF8.self)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let done = DispatchSemaphore(value: 0)
        let status = Status()
        Task.detached {
            do {
                let keybase = Keybase(transport: try InProcessKeybase.shared())
                try await keybase.loginOneshot(username: account, paperKey: paperKey)
                FileHandle.standardError.write(Data("logged in as \(account)\n".utf8))
                FileHandle.standardOutput.write(try await keybase.readFile(path: "\(folder)/\(name)/key"))
                status.value = 0
            } catch {
                FileHandle.standardError.write(Data("keybase: \(error)\n".utf8))
            }
            done.signal()
        }
        done.wait()
        return status.value
    }

    private final class Status: @unchecked Sendable { var value: Int32 = 1 }
    #endif
}

/// Keybase's service in this process (KeybaseLibrary, its go/bind), as lib's
/// client reads and writes it: started the first time it is asked for, once.
final class InProcessKeybase: KeybaseTransport, @unchecked Sendable {
    private static let lock = NSLock()
    private static var started: Result<InProcessKeybase, Error>?

    static func shared() throws -> InProcessKeybase {
        lock.lock()
        defer { lock.unlock() }
        if let started { return try started.get() }
        let result = Result { () throws -> InProcessKeybase in
            let home = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
                .appendingPathComponent("Optimates", isDirectory: true).appendingPathComponent("Keybase", isDirectory: true)
            try FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
            #if os(iOS)
            let isIOS = true
            #else
            let isIOS = false
            #endif
            var error: NSError?
            guard KeybaseInit(home.path, home.path, home.appendingPathComponent("keybase.log").path, "prod", false,
                              nil, nil, ProcessInfo.processInfo.operatingSystemVersionString, false, nil, isIOS, nil, &error) else {
                throw KeybaseError.Transport(message: error?.localizedDescription ?? "Keybase did not start")
            }
            // ReadArr waits for this (in Keybase's app, its UI being ready).
            KeybaseNotifyJSReady()
            return InProcessKeybase()
        }
        started = result
        return try result.get()
    }

    private init() {}

    func write(bytes: Data) async throws {
        var error: NSError?
        guard KeybaseWriteArr(bytes, &error) else {
            throw KeybaseError.Transport(message: error?.localizedDescription ?? "Keybase took no bytes")
        }
    }

    /// Blocks in Go until bytes come: on a thread of its own, not Swift's.
    func read() async throws -> Data {
        try await withCheckedThrowingContinuation { continuation in
            Thread.detachNewThread {
                var error: NSError?
                let data = KeybaseReadArr(&error)
                if let error { continuation.resume(throwing: KeybaseError.Transport(message: error.localizedDescription)) }
                // Nothing yet is no bytes, not an error.
                else { continuation.resume(returning: data ?? Data()) }
            }
        }
    }
}
