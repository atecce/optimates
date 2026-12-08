import Foundation
#if os(iOS)
import CloudKit
#endif

/// The owner's brokerage records mirrored into their private iCloud database
/// (the Portfolio zone): every transaction and the latest holdings, as the
/// store keeps them (the API's Transactions, owner-only), so every device of
/// theirs has them and computes from them (lots, wash sales) without the
/// server. One way, from the store: records keyed by the store's ids, so
/// sending one again updates it. The phone only, for now: the Mac app has
/// no iCloud entitlement yet.
enum PortfolioMirror {
    /// At launch, and when the app comes back: send what's new.
    static func start() {
        #if os(iOS)
        Task.detached(priority: .background) { await mirror() }
        #endif
    }

    #if os(iOS)
    static let zone = CKRecordZone(zoneName: "Portfolio")
    private static let lastDayKey = "portfolioMirror.lastEpochDay"

    private static func mirror() async {
        let database = CKContainer(identifier: HabitMirror.container).privateCloudDatabase
        // Since a week before the last mirrored day: corrections arrive late.
        let last = UserDefaults.standard.integer(forKey: lastDayKey)
        var request = Equities_V1_TransactionsRequest()
        request.sinceEpochDay = Int32(max(0, last - 7))
        guard let reply = try? await API.current().call(.transactions, request) else { return }
        do {
            _ = try await database.modifyRecordZones(saving: [zone], deleting: [])
            let transactions = reply.transactions.map(record(for:))
            let holdings = reply.holdings.map(record(for:))
            for batch in stride(from: 0, to: transactions.count + holdings.count, by: 400).map({ Array((transactions + holdings)[$0..<min($0 + 400, transactions.count + holdings.count)]) }) {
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
