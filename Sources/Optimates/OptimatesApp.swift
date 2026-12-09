import Equities
import SwiftUI
#if os(macOS)
import AppKit
#endif

@main
struct OptimatesApp: App {
    init() {
        #if os(macOS)
        // `--set-key`, `--check-key`: done before any window.
        if let status = ServiceKeys.commandLine(CommandLine.arguments) { exit(status) }
        if let status = KeybaseKeys.commandLine(CommandLine.arguments) { exit(status) }
        // Run from `swift run` there is no app bundle: make it a regular app
        // with a Dock icon and a window that takes focus.
        NSApplication.shared.setActivationPolicy(.regular)
        NSApplication.shared.activate(ignoringOtherApps: true)
        #endif
        // The habits' iCloud mirror: what other devices did, here.
        Habits.start()
        PortfolioMirror.start()
        Notifications.start()
    }

    var body: some Scene {
        WindowGroup("Optimates") {
            #if os(macOS)
            // EQUITIES_REPORT=INTU: a company's report as the whole window
            // (to look at it, beside EQUITIES_TICKER's company).
            if let t = ProcessInfo.processInfo.environment["EQUITIES_REPORT"], let r = report(ticker: t) {
                NavigationStack { ReportView(report: r) }.frame(minWidth: 500, minHeight: 600)
            } else {
                ContentView().frame(minWidth: 900, minHeight: 600)
            }
            #else
            ContentView()
            #endif
        }
    }
}
