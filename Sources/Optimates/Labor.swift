import Equities
import Foundation
import SwiftUI

// The labor market, from FRED (fred/labor.txt): how much slack there is,
// who works, how often people are hired, quit and are let go, what pay does
// against prices, where the jobs are (software's beside all), and how much
// of what's made goes to labor. The companies' own headcounts and pay are
// on their pages (the 10-Ks' and proxies' labor readings).

struct LaborView: View {
    /// The sidebar's tag for this screen.
    static let tag = "★ labor"

    var body: some View {
        FREDScreen(title: "Labor", cacheKey: "labor",
                   series: ["UNRATE", "U6RATE", "NROU", "LNS14027662",
                            "CIVPART", "LNS12300060",
                            "JTSJOL", "UNEMPLOY", "JTSHIR", "JTSQUR", "JTSLDR", "ICSA", "CCSA",
                            "CES0500000003", "ECIWAG", "CPIAUCSL",
                            "PAYEMS", "USINFO", "CES6054150001", "IHLIDXUS", "IHLIDXUSTPSOFTDEVE",
                            "OPHNFB", "ULCNFB", "PRS85006173"],
                   source: "BLS (the household and establishment surveys, JOLTS, the ECI, productivity), the Department of Labor (claims), CBO, Indeed Hiring Lab") { d in
            let s = { (id: String) in d[id] ?? [] }
            // A chart a question each.
            return [
                // How much slack: the headline rate against CBO's natural
                // rate, the broad measure, and the college-educated.
                FREDPanel(title: "how many can't find work (%)", lines: [
                    Series(name: "unemployment", points: s("UNRATE")),
                    Series(name: "natural rate (CBO)", points: s("NROU")),
                    Series(name: "U-6: with the discouraged and involuntary part-time", points: s("U6RATE")),
                    Series(name: "bachelor's and higher", points: s("LNS14027662")),
                ]),
                FREDPanel(title: "who works (%)", lines: [
                    Series(name: "employed, of those 25–54", points: s("LNS12300060")),
                    Series(name: "in the labor force, of all 16+", points: s("CIVPART")),
                ]),
                // More openings than people looking: a tight market.
                FREDPanel(title: "openings against the unemployed (thousands)", lines: [
                    Series(name: "job openings", points: s("JTSJOL")),
                    Series(name: "unemployed", points: s("UNEMPLOY")),
                ], format: .ratio),
                // People quit when they're sure of the next job.
                FREDPanel(title: "turnover, of employment each month (%)", lines: [
                    Series(name: "hires", points: s("JTSHIR")),
                    Series(name: "quits", points: s("JTSQUR")),
                    Series(name: "layoffs and discharges", points: s("JTSLDR")),
                ]),
                FREDPanel(title: "unemployment claims (weekly)", lines: [
                    Series(name: "initial", points: s("ICSA")),
                    Series(name: "continued", points: s("CCSA")),
                ], format: .ratio),
                FREDPanel(title: "pay against prices, over a year (%)", lines: [
                    Series(name: "average hourly earnings", points: yearOverYear(s("CES0500000003"))),
                    Series(name: "employment cost index, wages", points: yearOverYear(s("ECIWAG"))),
                    Series(name: "consumer prices", points: yearOverYear(s("CPIAUCSL"))),
                ]),
                // The thesis: software's jobs against everyone's.
                FREDPanel(title: "jobs, over a year (%)", lines: [
                    Series(name: "all nonfarm", points: yearOverYear(s("PAYEMS"))),
                    Series(name: "information", points: yearOverYear(s("USINFO"))),
                    Series(name: "computer systems design", points: yearOverYear(s("CES6054150001"))),
                ]),
                FREDPanel(title: "job postings, Feb 2020 = 100 (Indeed)", lines: [
                    Series(name: "all", points: s("IHLIDXUS")),
                    Series(name: "software development", points: s("IHLIDXUSTPSOFTDEVE")),
                ], format: .ratio),
                // What an hour makes, what an hour costs, and labor's cut.
                FREDPanel(title: "productivity and labor's share, nonfarm business (2017 = 100)", lines: [
                    Series(name: "output per hour", points: s("OPHNFB")),
                    Series(name: "unit labor costs", points: s("ULCNFB")),
                    Series(name: "labor share", points: s("PRS85006173")),
                ], format: .ratio),
            ]
        }
    }
}
