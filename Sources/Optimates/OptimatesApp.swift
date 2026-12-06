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
    }

    var body: some Scene {
        WindowGroup("Optimates") {
            #if os(macOS)
            ContentView().frame(minWidth: 900, minHeight: 600)
            #else
            ContentView()
            #endif
        }
    }
}
