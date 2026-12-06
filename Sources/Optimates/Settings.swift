import Foundation
import Security
import SwiftUI

/// Where the equities API is and how to get through Cloudflare Access to it,
/// kept in the Keychain.
///
/// A person signs in to Access with their email (accessToken, from
/// AccessLoginView). The Mac and scripts use Access's service token instead:
/// set here, or from the environment (CF_ACCESS_CLIENT_ID and
/// CF_ACCESS_CLIENT_SECRET, as simulator.sh passes them). EQUITIES_API in the
/// environment points the app at another address, such as a local
/// `equities-api --no-access`.
struct ServerSettings: Equatable {
    var url = ""
    var accessClientId = ""
    var accessClientSecret = ""
    var accessToken = ""

    /// Through Cloudflare, from anywhere.
    static let cloudflareURL = "https://api.atec.pub"

    private static let environment = ProcessInfo.processInfo.environment

    /// The API's address: the one set here, else EQUITIES_API, else Cloudflare's.
    var serverURL: URL {
        for candidate in [url, Self.environment["EQUITIES_API"] ?? ""] {
            if let u = URL(string: candidate.trimmingCharacters(in: .whitespacesAndNewlines)), u.host != nil { return u }
        }
        return URL(string: Self.cloudflareURL)!
    }

    var session: AccessSession? { accessToken.isEmpty ? nil : AccessSession(token: accessToken) }

    /// The service token set here, else the environment's.
    var serviceToken: (id: String, secret: String)? {
        let trim = { (s: String) in s.trimmingCharacters(in: .whitespacesAndNewlines) }
        if !trim(accessClientId).isEmpty, !trim(accessClientSecret).isEmpty {
            return (trim(accessClientId), trim(accessClientSecret))
        }
        if let id = Self.environment["CF_ACCESS_CLIENT_ID"], let secret = Self.environment["CF_ACCESS_CLIENT_SECRET"],
           !id.isEmpty, !secret.isEmpty {
            return (id, secret)
        }
        return nil
    }

    static func load() -> ServerSettings {
        // Before the API, the app read InfluxDB directly: its address, its
        // token and the Access session for influx.atec.pub are no use now.
        for old in ["url", "token", "accessToken"] where Keychain.get(old) != nil {
            Keychain.set(old, "")
        }
        return ServerSettings(
            url: Keychain.get("apiURL") ?? "",
            accessClientId: Keychain.get("accessClientId") ?? "",
            accessClientSecret: Keychain.get("accessClientSecret") ?? "",
            accessToken: Keychain.get("apiAccessToken") ?? "")
    }

    func save() {
        Keychain.set("apiURL", url)
        Keychain.set("accessClientId", accessClientId)
        Keychain.set("accessClientSecret", accessClientSecret)
        Keychain.set("apiAccessToken", accessToken)
    }
}

/// Strings in the Keychain: this device's only, unless set `synced`
/// (through iCloud Keychain, to the user's other devices).
enum Keychain {
    private static let service = "pub.atec.optimates"

    /// Matches a key whether synced or not.
    private static func query(_ key: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: key,
         kSecAttrSynchronizable as String: kSecAttrSynchronizableAny]
    }

    static func get(_ key: String) -> String? {
        var q = query(key)
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var item: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &item) == errSecSuccess,
              let data = item as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func set(_ key: String, _ value: String, synced: Bool = false) {
        SecItemDelete(query(key) as CFDictionary)
        guard !value.isEmpty else { return }
        var q = query(key)
        q[kSecValueData as String] = Data(value.utf8)
        q[kSecAttrSynchronizable as String] = synced
        q[kSecAttrAccessible as String] = synced ? kSecAttrAccessibleAfterFirstUnlock : kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemAdd(q as CFDictionary, nil)
    }
}

/// The owner's keys to the sources ("tiingo", "edinet"), in iCloud
/// Keychain: synced to every device on the owner's Apple account, in the
/// group the phone and Mac apps share (the phone app's own). Apple holds
/// them, whatever wrote them: atec.pub (Credentials), Keybase, the Mac app
/// (`--set-key`). An app without the group's entitlement (the Mac app
/// before its profile) keeps them in this device's Keychain instead.
enum ServiceKeys {
    static let group = "Y82E2K77P5.pub.atec.optimates"
    private static let service = "pub.atec.optimates.keys"

    private static func query(_ name: String, group: String?) -> [String: Any] {
        var q: [String: Any] = [kSecClass as String: kSecClassGenericPassword,
                                kSecAttrService as String: service,
                                kSecAttrAccount as String: name,
                                kSecAttrSynchronizable as String: true,
                                kSecUseDataProtectionKeychain as String: true]
        if let group { q[kSecAttrAccessGroup as String] = group }
        return q
    }

    /// The key, synced, else as kept on this device before.
    static func get(_ name: String) -> String? {
        var q = query(name, group: nil)
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var item: CFTypeRef?
        if SecItemCopyMatching(q as CFDictionary, &item) == errSecSuccess, let data = item as? Data,
           let key = String(data: data, encoding: .utf8), !key.isEmpty {
            return key
        }
        return Keychain.get("\(name)Key")
    }

    /// Keeps the key, synced if this app may; whether it is synced.
    @discardableResult
    static func set(_ name: String, _ value: String) -> Bool {
        let value = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty else { return false }
        SecItemDelete(query(name, group: group) as CFDictionary)
        var q = query(name, group: group)
        q[kSecValueData as String] = Data(value.utf8)
        q[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        if SecItemAdd(q as CFDictionary, nil) == errSecSuccess {
            // The copy kept on this device before, now superseded.
            Keychain.set("\(name)Key", "")
            return true
        }
        Keychain.set("\(name)Key", value)
        return false
    }

    #if os(macOS)
    /// `Optimates --set-key NAME < key` keeps a key (into iCloud Keychain,
    /// to every device); `--check-key NAME < key` says whether the kept one
    /// is the same, showing neither. The exit status, if either was asked.
    static func commandLine(_ arguments: [String]) -> Int32? {
        for (flag, check) in [("--set-key", false), ("--check-key", true)] {
            guard let i = arguments.firstIndex(of: flag) else { continue }
            guard i + 1 < arguments.count else {
                FileHandle.standardError.write(Data("usage: Optimates \(flag) NAME < key\n".utf8))
                return 2
            }
            let name = arguments[i + 1]
            let given = String(decoding: FileHandle.standardInput.readDataToEndOfFile(), as: UTF8.self)
                .trimmingCharacters(in: .whitespacesAndNewlines)
            let say = { (s: String) in FileHandle.standardError.write(Data("\(name): \(s)\n".utf8)) }
            if check {
                let same = get(name) == given && !given.isEmpty
                say(same ? "the same" : "not the same")
                return same ? 0 : 1
            }
            guard !given.isEmpty else { say("nothing on standard input"); return 2 }
            say(set(name, given) ? "kept in iCloud Keychain, for every device" : "kept on this Mac only (no keychain group yet)")
            return 0
        }
        return nil
    }
    #endif
}

/// The owner's keys, into ServiceKeys: from Keybase (KeybaseKeys) once a
/// paper key is there, else from atec.pub (its Credentials call: read from
/// the owner's Keybase there, served only to them, the paper key among
/// them); atec.pub asked at most once a day, and not at all once every key
/// is there.
enum Credentials {
    private static let fetchedKey = "credentialsFetched"

    static func refresh() async {
        if await KeybaseKeys.refresh() { return }
        if ["tiingo", "edinet", "keybase"].allSatisfy({ ServiceKeys.get($0) != nil }) { return }
        let last = UserDefaults.standard.double(forKey: fetchedKey)
        guard Date().timeIntervalSince1970 - last > 86_400 else { return }
        guard let reply = try? await API.current().call(.credentials, Equities_V1_CredentialsRequest()) else { return }
        for c in reply.credentials where !c.key.isEmpty { ServiceKeys.set(c.service, c.key) }
        UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: fetchedKey)
    }
}

/// The owner's Tiingo key, for prices read on the device: ServiceKeys',
/// else TIINGO_API_KEY.
enum TiingoKey {
    static var value: String? {
        let key = ServiceKeys.get("tiingo") ?? ProcessInfo.processInfo.environment["TIINGO_API_KEY"] ?? ""
        let trimmed = key.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }
}

struct SettingsView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var settings = ServerSettings.load()
    @State private var signingIn = false
    /// The flag Panel reads: vectorized charts (iOS 18), off by default.
    @AppStorage("vectorizedCharts") private var vectorizedCharts = false
    /// Called after saving, to load again.
    let onSave: () -> Void

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    if let session = settings.session, !session.isExpired {
                        LabeledContent("Signed in as", value: session.email ?? "unknown")
                        if let expires = session.expires {
                            LabeledContent("Until", value: expires.formatted(date: .abbreviated, time: .shortened))
                        }
                        Button("Sign out", role: .destructive) {
                            settings.accessToken = ""
                            ReplyCache.shared.clear()
                        }
                    } else {
                        Button(settings.session == nil ? "Sign in with email" : "Session expired: sign in again") {
                            signingIn = true
                        }
                    }
                } header: {
                    Text("Cloudflare Access")
                } footer: {
                    Text("Your email and a one-time code from Cloudflare, for \(settings.serverURL.host ?? "the server").")
                }
                Section {
                    TextField(ServerSettings.cloudflareURL, text: $settings.url)
                        .autocorrectionDisabled()
                        #if os(iOS)
                        .textInputAutocapitalization(.never)
                        .keyboardType(.URL)
                        #endif
                    DisclosureGroup("Service token (Mac and scripts)") {
                        TextField("client ID", text: $settings.accessClientId)
                            .autocorrectionDisabled()
                            #if os(iOS)
                            .textInputAutocapitalization(.never)
                            #endif
                        SecureField("client secret", text: $settings.accessClientSecret)
                    }
                } header: {
                    Text("Server")
                } footer: {
                    Text("Empty address: \(ServerSettings.cloudflareURL). The service token, instead of signing in: equities-app, in ~/.cloudflared/equities-app.env on the Mac.")
                }
                Section {
                    // Takes effect at once, without Save: the flag is the
                    // phone's, not the server's.
                    Toggle("Vectorized charts (iOS 18)", isOn: $vectorizedCharts)
                } header: {
                    Text("Experimental")
                } footer: {
                    Text("Draws each line as one plot instead of a mark per point: faster with long price series. New and not yet seen right on a device; if a chart looks wrong, turn it off.")
                }
            }
            .navigationTitle("Server")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        settings.save()
                        onSave()
                        dismiss()
                    }
                }
            }
            .sheet(isPresented: $signingIn) {
                AccessLoginView(url: settings.serverURL.appendingPathComponent("health")) { token in
                    // Kept at once: a sign-in shouldn't be lost to Cancel.
                    settings.accessToken = token
                    Keychain.set("apiAccessToken", token)
                    onSave()
                }
            }
        }
        #if os(macOS)
        .frame(minWidth: 460, minHeight: 420)
        #endif
    }
}

/// The owner's EDINET key, for Tokyo listings read on the device:
/// ServiceKeys', else EDINET_API_KEY.
enum EdinetKey {
    static var value: String? {
        let key = ServiceKeys.get("edinet") ?? ProcessInfo.processInfo.environment["EDINET_API_KEY"] ?? ""
        let trimmed = key.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }
}
