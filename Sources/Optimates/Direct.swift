import Foundation
import Equities

// Reading the sources directly, when api.atec.pub can't be reached: the
// sources' logic is Rust (atecce/lib's equities::sources, through uniffi),
// and the app lends it the network, URLSession, through equities' `Http`.
// OPTIMATES_DIRECT=1 skips the API altogether (to try this path on the Mac).

/// Whether to skip the API and read the sources directly.
let directOnly = ProcessInfo.processInfo.environment["OPTIMATES_DIRECT"] != nil

/// equities' `Http`, by URLSession: a blocking GET, as the Rust calls it,
/// which is never on the main thread (`direct` detaches).
final class URLSessionHttp: Http, @unchecked Sendable {
    func get(url: String, headers: [Header]) throws -> HttpReply {
        guard let u = URL(string: url) else { throw HttpError.Transport(message: "not a URL: \(url)") }
        var request = URLRequest(url: u, timeoutInterval: 60)
        for h in headers { request.setValue(h.value, forHTTPHeaderField: h.name) }
        let done = DispatchSemaphore(value: 0)
        var result: Result<HttpReply, Error> = .failure(HttpError.Transport(message: "no reply"))
        URLSession.shared.dataTask(with: request) { data, response, error in
            if let error {
                result = .failure(HttpError.Transport(message: error.localizedDescription))
            } else {
                result = .success(HttpReply(status: UInt16((response as? HTTPURLResponse)?.statusCode ?? 0), body: data ?? Data()))
            }
            done.signal()
        }.resume()
        done.wait()
        return try result.get()
    }
}

/// FRED's series `ids`, read directly, off the main thread: those that
/// came, by id (the API's other series, Zillow's or the macrohistory's,
/// aren't FRED's and don't come this way).
func fredDirect(_ ids: [String]) async -> [String: [Point]] {
    let fetched = await Task.detached { fredSeries(http: URLSessionHttp(), ids: ids) }.value
    return Dictionary(fetched.filter { $0.error == nil }.map { s in
        (s.id, s.points.map { Point(time: Date(timeIntervalSince1970: $0.time), value: $0.value) })
    }, uniquingKeysWith: { a, _ in a })
}
