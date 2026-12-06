import Equities
import Foundation
#if os(iOS)
import CloudKit
#endif

/// The device's habits (its visits and marks, by ticker) mirrored in the
/// owner's private iCloud database, so every device keeps the same
/// companies: lib's merge (equities::lru::merge_habits) decides, the store
/// applies (apple/src/habits.rs), CloudKit's sync engine carries them. A
/// company marked to keep on another device is fetched here too. The phone
/// only, for now: the Mac app has no iCloud entitlement yet.
enum Habits {
    /// After the company's habit changed here (a visit, a mark).
    static func changed(_ ticker: String) {
        #if os(iOS)
        HabitMirror.shared?.changed(ticker)
        #endif
    }

    /// At launch, and when the app comes back: start, or catch up.
    static func start() {
        #if os(iOS)
        guard let mirror = HabitMirror.shared else { return }
        Task { await mirror.fetch() }
        #endif
    }
}

#if os(iOS)
final class HabitMirror: CKSyncEngineDelegate, @unchecked Sendable {
    static let container = "iCloud.pub.atec.optimates"
    static let zone = CKRecordZone(zoneName: "Habits")
    static let recordType = "Habit"

    static let shared: HabitMirror? = LocalCompanies.store.map(HabitMirror.init)

    private let store: LocalStore
    private let stateFile: URL
    private var engine: CKSyncEngine!
    /// The records as iCloud last had them (their change tags), by ticker.
    private var known: [String: CKRecord] = [:]
    private let lock = NSLock()

    private init(store: LocalStore) {
        self.store = store
        stateFile = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("habits-sync-state.json")
        let state = (try? Data(contentsOf: stateFile)).flatMap { try? JSONDecoder().decode(CKSyncEngine.State.Serialization.self, from: $0) }
        let database = CKContainer(identifier: Self.container).privateCloudDatabase
        engine = CKSyncEngine(CKSyncEngine.Configuration(database: database, stateSerialization: state, delegate: self))
        if state == nil {
            // The first time: the zone, and every habit here.
            engine.state.add(pendingDatabaseChanges: [.saveZone(Self.zone)])
            let all = (try? store.habits()) ?? []
            engine.state.add(pendingRecordZoneChanges: all.map { .saveRecord(Self.recordID($0.ticker)) })
        }
    }

    static func recordID(_ ticker: String) -> CKRecord.ID {
        CKRecord.ID(recordName: ticker.uppercased(), zoneID: zone.zoneID)
    }

    func changed(_ ticker: String) {
        engine.state.add(pendingRecordZoneChanges: [.saveRecord(Self.recordID(ticker))])
    }

    func fetch() async {
        try? await engine.fetchChanges()
        try? await engine.sendChanges()
    }

    private func remember(_ record: CKRecord) {
        lock.lock(); defer { lock.unlock() }
        known[record.recordID.recordName] = record
    }

    private func record(for habit: Habit) -> CKRecord {
        lock.lock()
        let record = known[habit.ticker] ?? CKRecord(recordType: Self.recordType, recordID: Self.recordID(habit.ticker))
        lock.unlock()
        record["visits"] = habit.visits as [Int64]
        record["mark"] = habit.mark.map { $0 ? 1 : 0 } ?? -1
        record["markedAt"] = habit.markedAt
        return record
    }

    static func habit(_ record: CKRecord) -> Habit? {
        guard record.recordType == recordType else { return nil }
        let mark = (record["mark"] as? Int64).flatMap { $0 < 0 ? nil : $0 == 1 }
        return Habit(ticker: record.recordID.recordName, visits: record["visits"] as? [Int64] ?? [],
                     mark: mark, markedAt: record["markedAt"] as? Int64 ?? 0)
    }

    /// Others' habits merged in; companies marked to keep elsewhere fetched.
    private func apply(_ records: [CKRecord]) async {
        records.forEach(remember)
        let habits = records.compactMap(Self.habit)
        guard !habits.isEmpty else { return }
        let wanted = (try? store.applyHabits(habits: habits)) ?? []
        for ticker in wanted { await LocalCompanies.fetch(ticker) }
    }

    func handleEvent(_ event: CKSyncEngine.Event, syncEngine: CKSyncEngine) async {
        switch event {
        case .stateUpdate(let update):
            try? JSONEncoder().encode(update.stateSerialization).write(to: stateFile, options: .atomic)
        case .fetchedRecordZoneChanges(let changes):
            await apply(changes.modifications.map(\.record))
        case .sentRecordZoneChanges(let sent):
            sent.savedRecords.forEach(remember)
            for failure in sent.failedRecordSaves {
                let ticker = failure.record.recordID.recordName
                switch failure.error.code {
                case .serverRecordChanged:
                    // Theirs merged into ours, and ours sent again.
                    if let server = failure.error.serverRecord { await apply([server]) }
                    changed(ticker)
                case .zoneNotFound:
                    syncEngine.state.add(pendingDatabaseChanges: [.saveZone(Self.zone)])
                    changed(ticker)
                default:
                    print("habits: \(ticker): \(failure.error.code.rawValue)")
                }
            }
        case .accountChange(let change):
            if case .signIn = change.changeType {
                syncEngine.state.add(pendingDatabaseChanges: [.saveZone(Self.zone)])
                let all = (try? store.habits()) ?? []
                syncEngine.state.add(pendingRecordZoneChanges: all.map { .saveRecord(Self.recordID($0.ticker)) })
            }
        default:
            break
        }
    }

    func nextRecordZoneChangeBatch(_ context: CKSyncEngine.SendChangesContext, syncEngine: CKSyncEngine) async -> CKSyncEngine.RecordZoneChangeBatch? {
        let pending = syncEngine.state.pendingRecordZoneChanges.filter { context.options.scope.contains($0) }
        return await CKSyncEngine.RecordZoneChangeBatch(pendingChanges: pending) { id in
            guard let habit = try? self.store.habit(ticker: id.recordName) else {
                syncEngine.state.remove(pendingRecordZoneChanges: [.saveRecord(id)])
                return nil
            }
            return self.record(for: habit)
        }
    }
}
#endif
