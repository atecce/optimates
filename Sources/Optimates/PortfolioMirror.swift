import Equities
import Foundation
#if os(iOS)
import CloudKit
#endif

/// The owner's brokerage records on their devices: every transaction and
/// the latest holdings, kept in a file here and in their private iCloud
/// database (the Portfolio zone), so each device computes from them (lots,
/// wash sales: lib's lots::wash_watch) without the server. The read layers:
/// this device's file first, then iCloud's changes since it last looked,
/// and the server (the API's Transactions, owner-only) last, which also
/// sends what it returns up to iCloud. Records are keyed by the store's
/// ids, so a record sent again replaces itself. The phone only, for now:
/// the Mac app has no iCloud entitlement yet.
enum PortfolioMirror {
    /// At launch, and when the app comes back: send what's new.
    static func start() {
        #if os(iOS)
        Task.detached(priority: .background) { _ = await rows() }
        #endif
    }

    /// What to watch for wash sales today, computed here from the mirrored
    /// records; nil without them (the Mac: the server's then).
    /// One security as the owner holds it (lib's lots::position) at
    /// `price`, from the brokerage records; nil without records, or when
    /// the owner has never held or traded it. The phone reads the rows it
    /// mirrors; the Mac, with no iCloud yet, asks the server (owner-only)
    /// once a launch and keeps them in memory, never on disk.
    static func position(_ security: String, price: Double?) async -> Equities.Position? {
        #if os(iOS)
        guard let rows = await rows(), !rows.isEmpty else { return nil }
        #else
        guard let rows = await MacRows.shared.rows(), !rows.isEmpty else { return nil }
        #endif
        let today = Int32(Date.now.timeIntervalSince1970 / 86_400)
        let p = Equities.position(today: today, rows: rows, security: security.uppercased(), price: price)
        let empty = p.lots.isEmpty && p.iraShares == 0 && p.watch == nil && p.realizedShortThisYear == 0 && p.realizedLongThisYear == 0
            && p.options.isEmpty && p.optionsRealizedThisYear == 0 && p.optionsDeferred < 1
        return empty ? nil : p
    }

    /// Each account's holding of a security, the IRAs' too, with the
    /// distributions received or paid (lib's lots::holdings); nil without
    /// records.
    static func holdings(_ security: String) async -> [AccountHolding]? {
        #if os(iOS)
        guard let rows = await rows(), !rows.isEmpty else { return nil }
        #else
        guard let rows = await MacRows.shared.rows(), !rows.isEmpty else { return nil }
        #endif
        return Equities.holdings(rows: rows, security: security.uppercased())
    }

    #if !os(iOS)
    /// The Mac's rows: the server's Transactions, fetched once a launch.
    actor MacRows {
        static let shared = MacRows()
        /// One fetch, shared by every caller while it runs and after.
        private var fetch: Task<[Row]?, Never>?

        func rows() async -> [Row]? {
            if let fetch { return await fetch.value }
            let task = Task<[Row]?, Never> {
                var request = Equities_V1_TransactionsRequest()
                request.sinceEpochDay = 0
                guard let reply = try? await API.current().call(.transactions, request) else { return nil }
                return reply.transactions.filter { !$0.security.isEmpty }.sorted { ($0.epochDay, $0.id) < ($1.epochDay, $1.id) }
                    .map { Row(account: $0.account, security: $0.security, kind: $0.kind, date: $0.epochDay,
                               ty: $0.type, quantity: $0.quantity, amount: $0.amount, ira: $0.ira) }
            }
            fetch = task
            let rows = await task.value
            // Failed (offline, signed out): the next caller tries again.
            if rows == nil { fetch = nil }
            return rows
        }
    }
    #endif

    static func washWatch() async -> [Equities_V1_WashWatch]? {
        #if os(iOS)
        guard let rows = await rows(), !rows.isEmpty else { return nil }
        let today = Int32(Date.now.timeIntervalSince1970 / 86_400)
        return Equities.washWatch(today: today, rows: rows).map { w in
            var out = Equities_V1_WashWatch()
            out.security = w.security
            out.noBuyUntilEpochDay = w.noBuyUntil ?? 0
            out.recentLoss = w.recentLoss
            out.noLossSaleUntilEpochDay = w.noLossSaleUntil ?? 0
            out.boughtIn = w.boughtIn
            out.deferred = w.deferred
            out.washedThisYear = w.washedThisYear
            return out
        }
        #else
        return nil
        #endif
    }

    #if os(iOS)
    static let zone = CKRecordZone(zoneName: "Portfolio")
    /// v2 (December 2026): the server attaches cash dividends to their
    /// securities now, so every device fetches all its transactions once more.
    private static let lastDayKey = "portfolioMirror.lastEpochDay.v2"
    private static var database: CKDatabase { CKContainer(identifier: HabitMirror.container).privateCloudDatabase }
    private static let store = Store()

    /// A transaction as kept in the file: the CloudKit record's fields.
    struct Kept: Codable {
        var account, security, kind, type: String
        var epochDay: Int32
        var quantity, amount: Double
        var ira: Bool
    }

    /// The file and iCloud's change token, one reader and writer at a time.
    actor Store {
        private let file = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("portfolio-transactions.json")
        private let tokenFile = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("portfolio-zone-token")
        private var kept: [String: Kept]?

        func all() -> [String: Kept] {
            if let kept { return kept }
            let read = (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode([String: Kept].self, from: $0) } ?? [:]
            kept = read
            return read
        }

        func merge(_ new: [String: Kept], deleting: [String] = []) {
            var all = all()
            all.merge(new) { _, n in n }
            deleting.forEach { all[$0] = nil }
            kept = all
            try? JSONEncoder().encode(all).write(to: file, options: [.atomic, .completeFileProtection])
        }

        var token: CKServerChangeToken? {
            (try? Data(contentsOf: tokenFile)).flatMap { try? NSKeyedUnarchiver.unarchivedObject(ofClass: CKServerChangeToken.self, from: $0) }
        }

        func setToken(_ token: CKServerChangeToken) {
            if let data = try? NSKeyedArchiver.archivedData(withRootObject: token, requiringSecureCoding: true) {
                try? data.write(to: tokenFile, options: .atomic)
            }
        }
    }

    /// The transactions as lib's rows: this device's, caught up from
    /// iCloud, else fetched from the server (and sent up to iCloud).
    static func rows() async -> [Row]? {
        await catchUp()
        if await store.all().isEmpty { await fromServer() }
        let all = await store.all()
        guard !all.isEmpty else { return nil }
        return all.sorted { ($0.value.epochDay, $0.key) < ($1.value.epochDay, $1.key) }
            .filter { !$0.value.security.isEmpty }
            .map { Row(account: $0.value.account, security: $0.value.security, kind: $0.value.kind, date: $0.value.epochDay,
                       ty: $0.value.type, quantity: $0.value.quantity, amount: $0.value.amount, ira: $0.value.ira) }
    }

    /// iCloud's changes to the Portfolio zone since this device last looked.
    private static func catchUp() async {
        var token = await store.token
        do {
            while true {
                let changes = try await database.recordZoneChanges(inZoneWith: zone.zoneID, since: token)
                var new: [String: Kept] = [:]
                for (id, result) in changes.modificationResultsByID {
                    guard case .success(let m) = result, m.record.recordType == "Transaction", let k = kept(m.record) else { continue }
                    new[id.recordName] = k
                }
                await store.merge(new, deleting: changes.deletions.map(\.recordID.recordName))
                token = changes.changeToken
                await store.setToken(changes.changeToken)
                if !changes.moreComing { break }
            }
        } catch {
            // No zone yet (nothing mirrored), or offline: the file stands.
            print("portfolio catch-up: \(error)")
        }
        // The server's newer transactions, up to iCloud and into the file.
        if await !store.all().isEmpty { await fromServer() }
    }

    private static func kept(_ r: CKRecord) -> Kept? {
        guard let account = r["account"] as? String, let security = r["security"] as? String, let day = r["epochDay"] as? Int64 else { return nil }
        return Kept(account: account, security: security, kind: r["kind"] as? String ?? "", type: r["type"] as? String ?? "",
                    epochDay: Int32(day), quantity: r["quantity"] as? Double ?? 0, amount: r["amount"] as? Double ?? 0,
                    ira: (r["ira"] as? Int64 ?? 0) != 0)
    }

    /// From the server: since a week before the last day mirrored
    /// (corrections arrive late), into the file and up to iCloud.
    private static func fromServer() async {
        let last = UserDefaults.standard.integer(forKey: lastDayKey)
        var request = Equities_V1_TransactionsRequest()
        request.sinceEpochDay = Int32(max(0, last - 7))
        guard let reply = try? await API.current().call(.transactions, request) else { return }
        await store.merge(Dictionary(reply.transactions.map {
            ("t." + $0.id, Kept(account: $0.account, security: $0.security, kind: $0.kind, type: $0.type, epochDay: $0.epochDay,
                                quantity: $0.quantity, amount: $0.amount, ira: $0.ira))
        }, uniquingKeysWith: { _, b in b }))
        do {
            _ = try await database.modifyRecordZones(saving: [zone], deleting: [])
            let records = reply.transactions.map(record(for:)) + reply.holdings.map(record(for:))
            for start in stride(from: 0, to: records.count, by: 400) {
                let batch = Array(records[start..<min(start + 400, records.count)])
                _ = try await database.modifyRecords(saving: batch, deleting: [], savePolicy: .changedKeys, atomically: false)
            }
            if let newest = reply.transactions.map(\.epochDay).max() {
                UserDefaults.standard.set(Int(newest), forKey: lastDayKey)
            }
        } catch {
            print("portfolio mirror: \(error)")
        }
    }

    private static func record(for t: Equities_V1_PortfolioTransaction) -> CKRecord {
        let r = CKRecord(recordType: "Transaction", recordID: CKRecord.ID(recordName: "t." + t.id, zoneID: zone.zoneID))
        r["account"] = t.account
        r["security"] = t.security
        r["kind"] = t.kind
        r["epochDay"] = Int64(t.epochDay)
        r["type"] = t.type
        r["subtype"] = t.subtype
        r["quantity"] = t.quantity
        r["price"] = t.price
        r["amount"] = t.amount
        r["ira"] = t.ira ? 1 : 0 as Int64
        return r
    }

    private static func record(for h: Equities_V1_PortfolioHolding) -> CKRecord {
        let name = "h.\(h.account).\(h.security).\(h.asOfEpochDay)".replacingOccurrences(of: "/", with: "_")
        let r = CKRecord(recordType: "Holding", recordID: CKRecord.ID(recordName: name, zoneID: zone.zoneID))
        r["account"] = h.account
        r["security"] = h.security
        r["kind"] = h.kind
        r["asOfEpochDay"] = Int64(h.asOfEpochDay)
        r["quantity"] = h.quantity
        r["price"] = h.price
        return r
    }
    #endif
}
