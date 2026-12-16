//! The Connect protocol (connectrpc.com) for proto/equities/v1/equities.proto:
//! each call a POST of one message to `/equities.v1.Equities/<Method>`, as
//! protobuf (`application/proto`) or JSON (`application/json`), answered in
//! kind; an error is a status and `{"code", "message"}` in JSON.
//!
//! Only unary calls, which is all the service has: no streaming, so no
//! tonic, and nothing Cloudflare's tunnel and Access don't already pass.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::Extension;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use chrono::NaiveDate;
use prost::Message;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::App;

/// The messages and their JSON form, generated from the .proto (build.rs).
pub mod pb {
    include!(concat!(env!("OUT_DIR"), "/equities.v1.rs"));
    include!(concat!(env!("OUT_DIR"), "/equities.v1.serde.rs"));
}

/// The records the apps and the server share (records.proto, generated
/// from the Rust), beside pb, where pb's messages find them.
#[allow(dead_code)] // every shared record, used here or not
pub mod records {
    pub mod v1 {
        include!(concat!(env!("OUT_DIR"), "/equities.records.v1.rs"));
        include!(concat!(env!("OUT_DIR"), "/equities.records.v1.serde.rs"));
    }
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/equities.v1.Equities/Tickers", post(tickers))
        .route("/equities.v1.Equities/Dashboard", post(dashboard))
        .route("/equities.v1.Equities/Holdings", post(holdings))
        .route("/equities.v1.Equities/Credentials", post(credentials))
        .route("/equities.v1.Equities/Macro", post(macro_series))
        .route("/equities.v1.Equities/Fund", post(fund))
        .route("/equities.v1.Equities/Rents", post(rents))
        .route("/equities.v1.Equities/Prices", post(prices))
        .route("/equities.v1.Equities/Transactions", post(transactions))
        .route("/equities.v1.Equities/Leases", post(leases))
        .route("/equities.v1.Equities/LeaseTerms", post(lease_terms))
        .route("/equities.v1.Equities/Valuation", post(valuation))
}

/// A Connect error: one of the protocol's codes, and a message.
pub struct ConnectError {
    code: &'static str,
    message: String,
}

impl ConnectError {
    pub fn new(code: &'static str, message: impl Into<String>) -> ConnectError {
        ConnectError { code, message: message.into() }
    }

    fn invalid(message: impl Into<String>) -> ConnectError {
        ConnectError::new("invalid_argument", message)
    }

    fn status(&self) -> StatusCode {
        match self.code {
            "invalid_argument" | "failed_precondition" | "out_of_range" => StatusCode::BAD_REQUEST,
            "unauthenticated" => StatusCode::UNAUTHORIZED,
            "permission_denied" => StatusCode::FORBIDDEN,
            "not_found" => StatusCode::NOT_FOUND,
            "unimplemented" => StatusCode::NOT_IMPLEMENTED,
            "unavailable" => StatusCode::SERVICE_UNAVAILABLE,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl From<tokio_postgres::Error> for ConnectError {
    fn from(e: tokio_postgres::Error) -> ConnectError {
        ConnectError::new("internal", e.to_string())
    }
}

impl From<crate::ApiError> for ConnectError {
    fn from(e: crate::ApiError) -> ConnectError {
        ConnectError::new(if e.0.is_server_error() { "internal" } else { "invalid_argument" }, e.1)
    }
}

impl IntoResponse for ConnectError {
    fn into_response(self) -> Response {
        let status = self.status();
        if status.is_server_error() { eprintln!("{}: {}", self.code, self.message) }
        (status, Json(serde_json::json!({ "code": self.code, "message": self.message }))).into_response()
    }
}

/// How a call's messages are written: its Content-Type.
#[derive(Clone, Copy)]
enum Codec {
    Proto,
    Json,
}

impl Codec {
    /// Or the protocol's answer to another: 415, Unsupported Media Type.
    fn of(headers: &HeaderMap) -> Result<Codec, Response> {
        let content_type = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
        match content_type.split(';').next().unwrap_or("").trim() {
            "application/proto" => Ok(Codec::Proto),
            "application/json" => Ok(Codec::Json),
            _ => Err((StatusCode::UNSUPPORTED_MEDIA_TYPE, [("accept-post", "application/proto, application/json")]).into_response()),
        }
    }

    fn decode<M: Message + Default + DeserializeOwned>(self, body: &[u8]) -> Result<M, ConnectError> {
        match self {
            Codec::Proto => M::decode(body).map_err(|e| ConnectError::invalid(e.to_string())),
            // An empty body is the empty message.
            Codec::Json if body.iter().all(u8::is_ascii_whitespace) => Ok(M::default()),
            Codec::Json => serde_json::from_slice(body).map_err(|e| ConnectError::invalid(e.to_string())),
        }
    }

    fn encode<M: Message + Serialize>(self, m: &M) -> Response {
        match self {
            Codec::Proto => ([(header::CONTENT_TYPE, "application/proto")], m.encode_to_vec()).into_response(),
            Codec::Json => Json(m).into_response(),
        }
    }
}

async fn tickers(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Result<Response, ConnectError> {
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let _: pb::TickersRequest = codec.decode(&body)?;
    let tickers = crate::load_tickers(&*app.client().await?).await?;
    Ok(codec.encode(&pb::TickersResponse { tickers }))
}

async fn dashboard(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Result<Response, ConnectError> {
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let req: pb::DashboardRequest = codec.decode(&body)?;
    if req.ticker.trim().is_empty() {
        return Err(ConnectError::invalid("no ticker"));
    }
    let items = req.items.iter().map(|&i| match records::v1::Item::try_from(i) {
        Ok(records::v1::Item::Unspecified) | Err(_) => Err(ConnectError::invalid(format!("not an item: {}", i))),
        // The prost variant's name is equities::Item's: TotalAssets.
        Ok(item) => Ok(format!("{:?}", item)),
    }).collect::<Result<Vec<_>, _>>()?;
    let periods = req.periods.iter().map(|&p| match pb::Period::try_from(p) {
        Ok(p) => period_name(p).ok_or_else(|| ConnectError::invalid(format!("not a period: {}", p.as_str_name()))),
        Err(_) => Err(ConnectError::invalid(format!("not a period: {}", p))),
    }).collect::<Result<Vec<_>, _>>()?;
    let periods: Vec<String> = periods.into_iter().map(String::from).collect();
    let loaded = crate::load_dashboard(&*app.client().await?, &req.ticker, &items, &periods, &[]).await?;

    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let series = loaded.into_iter().filter_map(|((name, period, currency), points)| {
        let of = pb::series::Of::Reported(pb::Reported {
            item: records::v1::Item::from_str_name(&format!("ITEM_{}", screaming(&name)))? as i32,
            period: period_of(&period)? as i32,
        });
        Some(pb::Series {
            of: Some(of),
            currency,
            points: points.into_iter()
                .map(|(date, value)| pb::Point { epoch_day: (date - epoch).num_days() as i32, value })
                .collect(),
        })
    }).collect();
    let mut series: Vec<pb::Series> = series;
    let mut valuation_models = Vec::new();
    if req.valuation_models {
        // Each model's market values for the listing (load-valuation), in
        // its listing's currency, and the models with their scores.
        let client = app.client().await?;
        let rows = client.query(
            "SELECT v.model, l.currency::text, v.date, v.value
             FROM model_value v JOIN listing l USING (ticker)
             WHERE v.ticker = upper($1) ORDER BY v.model, v.date", &[&req.ticker]).await?;
        for r in rows {
            let (model, currency, date): (String, String, NaiveDate) = (r.get(0), r.get(1), r.get(2));
            let point = pb::Point { epoch_day: (date - epoch).num_days() as i32, value: r.get(3) };
            match series.last_mut() {
                Some(s) if s.of == Some(pb::series::Of::ValuationModel(model.clone())) => s.points.push(point),
                _ => series.push(pb::Series { of: Some(pb::series::Of::ValuationModel(model)), currency: currency.trim().to_string(), points: vec![point] }),
            }
        }
        valuation_models = client.query(
            "SELECT m.name, m.description, coalesce(s.typical, 0), coalesce(s.bias, 0), coalesce(s.within_25, 0), coalesce(s.r2, 0)
             FROM valuation_model m LEFT JOIN model_score s ON s.model = m.name AND s.date IS NULL
             ORDER BY m.position", &[]).await?.iter().map(|r| pb::ValuationModel {
                name: r.get(0), description: r.get(1), typical_error: r.get(2), bias: r.get(3), within_25: r.get(4), r2: r.get(5),
            }).collect();
    }
    // The market days: what was known each day (market_day), the records
    // the devices keep; the ratios are theirs to compute.
    let mut market = Vec::new();
    if req.market_days {
        let rows = app.client().await?.query(
            "SELECT ticker, date, currency::text, close, market_cap, book, income, average_book, cost_of_equity, persistence
             FROM market_day WHERE ticker = upper($1) ORDER BY date, currency", &[&req.ticker]).await?;
        for r in rows {
            let currency: String = r.get(2);
            market.push(records::v1::Market {
                ticker: r.get(0), date: (r.get::<_, NaiveDate>(1) - epoch).num_days() as i32,
                currency: records::v1::Currency::from_str_name(&format!("CURRENCY_{}", currency.trim())).map_or(0, |c| c as i32),
                close: r.get(3), market_cap: r.get(4), book: r.get(5), income: r.get(6), average_book: r.get(7),
                cost_of_equity: r.get(8), persistence: r.get(9),
            });
        }
    }
    // What the company says about its people: each filing's reading, by the
    // listing's issuer (or the ticker it was read under).
    let mut labor = Vec::new();
    if req.labor {
        let rows = app.client().await?.query(
            "SELECT accession, form, report_date, filed, employees, median_pay, pay_ratio, sentence FROM labor
             WHERE ticker = upper($1) OR cik = (SELECT i.cik FROM listing l JOIN issuer i ON i.id = l.issuer_id WHERE l.ticker = upper($1) LIMIT 1)
             ORDER BY filed", &[&req.ticker]).await?;
        let day = |d: Option<NaiveDate>| d.map(|d| (d - epoch).num_days() as i32).unwrap_or(0);
        for r in rows {
            labor.push(pb::LaborFact {
                accession: r.get(0), form: r.get(1), report_epoch_day: day(r.get(2)), filed_epoch_day: day(Some(r.get(3))),
                employees: r.get(4), median_pay: r.get(5), pay_ratio: r.get(6), sentence: r.get(7),
            });
        }
    }
    // The operating metrics it reports in prose, by ticker or issuer.
    let mut metrics = Vec::new();
    if req.metrics {
        let rows = app.client().await?.query(
            "SELECT accession, metric, period, value, filed, sentence FROM company_metric
             WHERE ticker = upper($1) OR cik = (SELECT i.cik FROM listing l JOIN issuer i ON i.id = l.issuer_id WHERE l.ticker = upper($1) LIMIT 1)
             ORDER BY filed", &[&req.ticker]).await?;
        for r in rows {
            metrics.push(pb::CompanyMetric {
                accession: r.get(0), metric: r.get(1), period: r.get(2), value: r.get(3),
                filed_epoch_day: (r.get::<_, NaiveDate>(4) - epoch).num_days() as i32, sentence: r.get(5),
            });
        }
    }
    // The conditional factor model's latest reading, if it scored the company.
    let mut factor_model = None;
    if req.factor_model {
        let client = app.client().await?;
        if let Some(r) = client.query_opt(
            "SELECT m.month, e.expected, m.factors, m.companies, coalesce(m.total_r2, 0), coalesce(m.predictive_r2, 0), coalesce(m.market_r2, 0), coalesce(m.characteristics, 34),
                    (SELECT count(*) FROM factor_expectation o WHERE o.month = e.month AND o.expected < e.expected)::float8 / greatest(m.companies - 1, 1)
             FROM factor_expectation e JOIN factor_model m USING (month)
             WHERE e.ticker = upper($1) ORDER BY e.month DESC LIMIT 1", &[&req.ticker]).await? {
            let month: NaiveDate = r.get(0);
            let contributions = client.query(
                "SELECT c.characteristic, c.rank, c.contribution, coalesce(p.premium, 0) FROM factor_contribution c
                 LEFT JOIN (SELECT characteristic, avg(contribution / rank) AS premium FROM factor_contribution
                            WHERE month = $1 AND abs(rank) > 0.05 GROUP BY characteristic) p USING (characteristic)
                 WHERE c.month = $1 AND c.ticker = upper($2) ORDER BY abs(c.contribution) DESC", &[&month, &req.ticker]).await?
                .iter().map(|c| pb::FactorContribution { characteristic: c.get(0), rank: c.get(1), contribution: c.get(2), premium: c.get(3) }).collect();
            factor_model = Some(pb::FactorReading {
                month_epoch_day: (month - epoch).num_days() as i32, expected: r.get(1), contributions,
                factors: r.get(2), companies: r.get(3), total_r2: r.get(4), predictive_r2: r.get(5), percentile: r.get(8),
                market_r2: r.get(6), characteristics: r.get(7),
            });
        }
    }
    Ok(codec.encode(&pb::DashboardResponse { series, valuation_models, market, labor, metrics, factor_model }))
}

/// The most FRED series one Macro call may ask for.
const MACRO_MAX_SERIES: usize = 1024;

async fn macro_series(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Result<Response, ConnectError> {
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let req: pb::MacroRequest = codec.decode(&body)?;
    if req.series.len() > MACRO_MAX_SERIES {
        return Err(ConnectError::invalid(format!("at most {} series", MACRO_MAX_SERIES)));
    }
    let ids: Vec<String> = req.series.iter().map(|s| s.trim().to_uppercase()).collect();
    let rows = app.client().await?.query(
        "SELECT s.id, coalesce(s.title, ''), o.date, o.value
         FROM fred_series s JOIN fred_observation o ON o.series_id = s.id
         WHERE s.id = ANY($1) AND o.value IS NOT NULL
         ORDER BY s.id, o.date", &[&ids]).await?;
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let mut series: Vec<pb::MacroSeries> = Vec::new();
    for r in rows {
        let id: String = r.get(0);
        if series.last().is_none_or(|s| s.id != id) {
            series.push(pb::MacroSeries { id, title: r.get(1), points: vec![] });
        }
        let date: NaiveDate = r.get(2);
        series.last_mut().unwrap().points.push(pb::Point { epoch_day: (date - epoch).num_days() as i32, value: r.get(3) });
    }
    Ok(codec.encode(&pb::MacroResponse { series }))
}

/// A fund's latest N-PORT portfolio (fund_report, fund_holding), its
/// holdings joined to the listings their tickers name (the fund's own, or
/// what OpenFIGI maps their ISINs to: security_isin).
async fn fund(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Result<Response, ConnectError> {
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let req: pb::FundRequest = codec.decode(&body)?;
    let client = app.client().await?;
    let funds: Vec<String> = client.query(
        "SELECT c.ticker FROM fund_class c WHERE EXISTS (SELECT 1 FROM fund_report r WHERE r.series_id = c.series_id)
         ORDER BY c.ticker", &[]).await?.iter().map(|r| r.get(0)).collect();
    let ticker = req.ticker.trim().to_uppercase();
    let mut response = pb::FundResponse { funds, ..Default::default() };
    if ticker.is_empty() {
        return Ok(codec.encode(&response));
    }
    let Some(series) = client.query_opt("SELECT series_id FROM fund_class WHERE ticker = $1", &[&ticker]).await? else {
        return Err(ConnectError::invalid(format!("no fund {}", ticker)));
    };
    let series_id: String = series.get(0);
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let day = |d: NaiveDate| (d - epoch).num_days() as i32;
    for r in client.query("SELECT report_date, net_assets FROM fund_report WHERE series_id = $1 ORDER BY report_date", &[&series_id]).await? {
        response.net_assets_history.push(pb::Point { epoch_day: day(r.get(0)), value: r.get(1) });
    }
    let Some(latest) = client.query_opt(
        "SELECT accession, report_date, net_assets FROM fund_report WHERE series_id = $1 ORDER BY report_date DESC LIMIT 1",
        &[&series_id]).await? else {
        return Ok(codec.encode(&response));
    };
    let accession: String = latest.get(0);
    response.series_id = series_id;
    response.report_epoch_day = day(latest.get(1));
    response.net_assets = latest.get(2);
    // A fund writes BRK/B or BRK.B where the listings say BRK-B.
    let rows = client.query(
        "SELECT h.issuer, coalesce(h.title, ''), coalesce(h.cusip, ''), coalesce(h.isin, ''), coalesce(h.ticker, s.ticker, ''),
                h.value_usd, h.percent, coalesce(h.asset_category, ''), coalesce(h.issuer_type, ''), coalesce(h.country, ''),
                h.maturity, coalesce(h.coupon_type, ''), h.coupon, coalesce(l.ticker, '')
         FROM fund_holding h
         LEFT JOIN security_isin s ON s.isin = h.isin
         LEFT JOIN listing l ON l.ticker = translate(upper(coalesce(h.ticker, s.ticker)), '/.', '--')
         WHERE h.accession = $1 ORDER BY h.percent DESC, h.position", &[&accession]).await?;
    response.holdings = rows.iter().map(|r| pb::FundHolding {
        issuer: r.get(0), title: r.get(1), cusip: r.get(2), isin: r.get(3), ticker: r.get(4),
        value_usd: r.get(5), percent: r.get(6), asset_category: r.get(7), issuer_type: r.get(8), country: r.get(9),
        maturity_epoch_day: r.get::<_, Option<NaiveDate>>(10).map(day), coupon_type: r.get(11), coupon: r.get(12),
        listing: r.get(13),
    }).collect();
    response.tilt = fund_tilt(&client, &accession).await?;
    response.figures = fund_figures(&client, &ticker).await?;
    Ok(codec.encode(&response))
}

/// What a report's stocks are (lookthrough.sql's for one fund): the
/// money-weighted percentiles of size, book to market and return on equity
/// among the listings priced in the last 30 days.
async fn fund_tilt(client: &tokio_postgres::Client, accession: &str) -> Result<Option<pb::FundTilt>, ConnectError> {
    let r = client.query_one(
        "WITH mk AS (SELECT DISTINCT ON (ticker) ticker, market_cap, book, return_on_equity FROM market
                     WHERE date >= current_date - 30 AND market_cap > 0 ORDER BY ticker, date DESC),
         pct AS (SELECT ticker, percent_rank() OVER (ORDER BY market_cap) size_p,
                        percent_rank() OVER (ORDER BY book / market_cap) bm_p,
                        percent_rank() OVER (ORDER BY return_on_equity) prof_p
                 FROM mk WHERE book > 0 AND return_on_equity IS NOT NULL),
         h AS (SELECT h.asset_category, h.value_usd, p.size_p, p.bm_p, p.prof_p FROM fund_holding h
               LEFT JOIN security_isin si ON si.isin = h.isin
               LEFT JOIN pct p ON p.ticker = translate(upper(coalesce(h.ticker, si.ticker)), '/.', '--')
               WHERE h.accession = $1)
         SELECT 100 * sum(value_usd) FILTER (WHERE size_p IS NOT NULL) / nullif(sum(value_usd) FILTER (WHERE asset_category = 'EC'), 0),
                100 * sum(value_usd * size_p) / nullif(sum(value_usd) FILTER (WHERE size_p IS NOT NULL), 0),
                100 * sum(value_usd * bm_p) / nullif(sum(value_usd) FILTER (WHERE size_p IS NOT NULL), 0),
                100 * sum(value_usd * prof_p) / nullif(sum(value_usd) FILTER (WHERE size_p IS NOT NULL), 0)
         FROM h", &[&accession]).await?;
    let get = |i: usize| r.get::<_, Option<f64>>(i);
    Ok(match (get(0), get(1), get(2), get(3)) {
        (Some(matched_percent), Some(size), Some(value), Some(profitability)) =>
            Some(pb::FundTilt { matched_percent, size, value, profitability }),
        _ => None,
    })
}

/// A fund's return, volatility and Sharpe ratio over its last 3 and 10
/// years of month-end prices (stooq_month), T-bills (SHV) over the same
/// months the risk-free rate.
async fn fund_figures(client: &tokio_postgres::Client, ticker: &str) -> Result<Vec<pb::FundFigures>, ConnectError> {
    use backtest::portfolio::{annualized, figures, sharpe, Returns};
    let mut closes: BTreeMap<String, Vec<(NaiveDate, f64)>> = BTreeMap::new();
    for r in client.query(
        "SELECT upper(symbol), date, close FROM stooq_month WHERE upper(symbol) IN ($1, 'SHV') AND close > 0 ORDER BY date",
        &[&ticker]).await? {
        closes.entry(r.get(0)).or_default().push((r.get(1), r.get(2)));
    }
    let (Some(fund), Some(bills)) = (closes.get(ticker), closes.get("SHV")) else { return Ok(vec![]) };
    let bills: BTreeMap<NaiveDate, f64> = bills.iter().copied().collect();
    let mut out = Vec::new();
    for years in [3, 10] {
        let months = years as usize * 12;
        if fund.len() < months + 1 { continue }
        let window = &fund[fund.len() - months - 1..];
        if !window.iter().all(|(d, _)| bills.contains_key(d)) { continue }
        let r: Vec<f64> = window.windows(2).map(|w| w[1].1 / w[0].1 - 1.0).collect();
        let rf: Vec<f64> = window.windows(2).map(|w| bills[&w[1].0] / bills[&w[0].0] - 1.0).collect();
        let rows = vec![r];
        let ret = Returns(&rows);
        let f = annualized(&figures(&[1.0], &ret.means(), &ret.covariance()));
        let risk_free = rf.iter().sum::<f64>() / rf.len() as f64 * 12.0;
        out.push(pb::FundFigures {
            years, return_percent: f.mean * 100.0, volatility_percent: f.volatility * 100.0, sharpe: sharpe(&f, risk_free),
        });
    }
    Ok(out)
}

/// Predicted against actual price-to-book across the listings: the latest
/// day's points, and the median absolute log error of each prediction at
/// each year-end (Ohlson's model, the industry's median, the market's
/// median, and book value: a price-to-book of 1).
async fn valuation(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Result<Response, ConnectError> {
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let _req: pb::ValuationRequest = codec.decode(&body)?;
    let client = app.client().await?;
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let day = |d: NaiveDate| (d - epoch).num_days() as i32;
    let points = client.query(
        "WITH latest AS (
           SELECT DISTINCT ON (m.ticker) m.ticker, m.date, m.price_to_book pb, m.fair_price_to_book fpb, m.market_cap,
                  coalesce(left(i.sic, 2), '') grp
           FROM market m JOIN listing l USING (ticker) JOIN issuer i ON i.id = l.issuer_id
           WHERE m.price_to_book > 0 AND m.date > current_date - 30
           ORDER BY m.ticker, m.date DESC),
         ind AS (SELECT grp, percentile_cont(0.5) WITHIN GROUP (ORDER BY pb) v, count(*) n FROM latest GROUP BY grp)
         SELECT l.ticker, l.date, l.pb, CASE WHEN l.fpb > 0 THEN l.fpb END, CASE WHEN ind.n >= 5 AND l.grp <> '' THEN ind.v END,
                l.grp, l.market_cap
         FROM latest l LEFT JOIN ind USING (grp) ORDER BY l.market_cap DESC", &[]).await?;
    let years = client.query(
        "WITH ye AS (
           SELECT DISTINCT ON (m.ticker, extract(year FROM m.date)) date_trunc('year', m.date)::date + 364 yr_end,
                  extract(year FROM m.date)::int yr, m.price_to_book pb, m.fair_price_to_book fpb, left(i.sic, 2) grp
           FROM market m JOIN listing l USING (ticker) JOIN issuer i ON i.id = l.issuer_id
           WHERE m.price_to_book > 0 AND extract(month FROM m.date) = 12
           ORDER BY m.ticker, extract(year FROM m.date), m.date DESC),
         ind AS (SELECT yr, grp, percentile_cont(0.5) WITHIN GROUP (ORDER BY pb) v, count(*) n FROM ye GROUP BY yr, grp),
         mkt AS (SELECT yr, percentile_cont(0.5) WITHIN GROUP (ORDER BY pb) v FROM ye GROUP BY yr),
         e AS (SELECT ye.yr, ye.yr_end, abs(ln(pb / fpb)) eo, abs(ln(pb / ind.v)) ei, abs(ln(pb / mkt.v)) em, abs(ln(pb)) eb
               FROM ye JOIN ind USING (yr, grp) JOIN mkt USING (yr)
               WHERE fpb > 0 AND ind.n >= 5)
         SELECT max(yr_end), count(*)::int,
                percentile_cont(0.5) WITHIN GROUP (ORDER BY eo), percentile_cont(0.5) WITHIN GROUP (ORDER BY ei),
                percentile_cont(0.5) WITHIN GROUP (ORDER BY em), percentile_cont(0.5) WITHIN GROUP (ORDER BY eb)
         FROM e GROUP BY yr HAVING count(*) >= 30 ORDER BY yr", &[]).await?;
    Ok(codec.encode(&pb::ValuationResponse {
        points: points.iter().map(|r| pb::ValuationPoint {
            ticker: r.get(0), epoch_day: day(r.get(1)), price_to_book: r.get(2),
            model_price_to_book: r.get(3), industry_price_to_book: r.get(4), industry: r.get(5), market_cap: r.get(6),
        }).collect(),
        years: years.iter().map(|r| pb::ValuationYear {
            epoch_day: day(r.get(0)), listings: r.get(1),
            model_error: r.get(2), industry_error: r.get(3), market_error: r.get(4), book_error: r.get(5),
        }).collect(),
    }))
}

/// How long a sync stays fresh: a Holdings call asking for a refresh within
/// it reads what's stored.
const SYNC_FRESH_SECONDS: i64 = 15 * 60;

/// What a short of `short` shares brought in: its newest short sales, as
/// (shares, proceeds), newest first. The older ones were covered first
/// (FIFO), so the newest are what's still open. None if the sales on record
/// (Plaid's two years) don't add up to the position.
pub fn short_proceeds(short: f64, sales_newest_first: &[(f64, f64)]) -> Option<f64> {
    let (mut left, mut proceeds) = (short, 0.0);
    for &(shares, amount) in sales_newest_first {
        if left <= 1e-9 { break }
        if shares <= 0.0 { continue }
        let take = shares.min(left);
        proceeds += amount * take / shares;
        left -= take;
    }
    (left <= 1e-6).then_some(proceeds)
}

/// The ticker positions are measured against: the portfolio's r.
pub const BASELINE: &str = "MINT";

/// The market, for over/under market: the S&P 500 (SPY, total return).
pub const MARKET: &str = "SPY";

/// A ticker's total return level by day (Tiingo's adjusted closes), oldest
/// first; empty, and logged, when it isn't in the cache.
fn total_return_index(ticker: &str) -> Vec<(NaiveDate, f64)> {
    tiingo::Cache::new(tiingo::Cache::default_dir()).prices(ticker)
        .map(|p| p.iter().filter_map(|p| Some((p.day()?, p.adj_close))).collect())
        .unwrap_or_else(|e| { eprintln!("{}: {}", ticker, e); Vec::new() })
}

/// What the dollars behind `held` shares would be worth had they gone into
/// the baseline instead, on the same days: (cost, value now). The buys are
/// (day, shares, dollars), newest first; the older ones were sold first
/// (FIFO), so the newest are what's held. `index` is the baseline's total
/// return level (adjusted closes) by day, oldest first; a buy is matched to
/// the last level on or before its day. None if the buys on record don't
/// account for every share held, or one predates the index.
pub fn baseline(held: f64, buys_newest_first: &[(NaiveDate, f64, f64)], index: &[(NaiveDate, f64)]) -> Option<Measured> {
    let now = index.last()?.1;
    let level = |day: NaiveDate| -> Option<f64> {
        let i = index.partition_point(|(d, _)| *d <= day);
        (i > 0).then(|| index[i - 1].1)
    };
    let (mut left, mut cost, mut value, mut since, mut lots) = (held, 0.0, 0.0, None, Vec::new());
    for &(day, shares, dollars) in buys_newest_first {
        if left <= 1e-9 { break }
        if shares <= 0.0 { continue }
        let take = shares.min(left);
        let part = dollars * take / shares;
        cost += part;
        value += part * now / level(day)?;
        since = Some(day);
        lots.push((day, part));
        left -= take;
    }
    (left <= 1e-6).then_some(Measured { cost, value, since: since?, lots })
}

/// A position measured against the baseline: what its held shares' buys
/// cost, what those dollars would be worth in the baseline, the day of the
/// oldest of those buys, and the buys themselves (day, dollars): the dated
/// flows an annual rate is solved from (xirr).
#[derive(Debug, PartialEq)]
pub struct Measured {
    pub cost: f64,
    pub value: f64,
    pub since: NaiveDate,
    pub lots: Vec<(NaiveDate, f64)>,
}


/// The ratio that turns shares bought on `day` into today's shares: the
/// product of the splits (day, new shares per old) after that day. A buy on
/// a split's day is already in the new shares.
pub fn split_factor(day: NaiveDate, splits: &[(NaiveDate, f64)]) -> f64 {
    splits.iter().filter(|(d, _)| *d > day).map(|(_, r)| r).product()
}

/// Dividends a position received from `since` on: cash in, positive (Plaid
/// writes money in as a negative amount; a short pays dividends out, which
/// count against it). `paid` is (day, amount as Plaid wrote it).
pub fn dividends_since(since: NaiveDate, paid: &[(NaiveDate, f64)]) -> f64 {
    paid.iter().filter(|(d, _)| *d >= since).map(|(_, amount)| -amount).sum()
}

/// The family may read the dashboards; the portfolio and the keys are the
/// owner's (PORTFOLIO_OWNERS) and the Mac's (its service token).
fn owner_only(app: &App, who: Option<&crate::access::Identity>, what: &str) -> Result<(), ConnectError> {
    if app.access.is_none() { return Ok(()) }
    let allowed = match who {
        Some(crate::access::Identity::Person(email)) => app.portfolio_owners.contains(&email.to_lowercase()),
        Some(crate::access::Identity::ServiceToken(_)) => true,
        None => false,
    };
    if allowed { Ok(()) } else { Err(ConnectError::new("permission_denied", &format!("{} is its owner's", what))) }
}

/// The services whose keys Credentials serves: each a folder in the owner's
/// Keybase, holding `key`. "keybase" is the paper key of the apps' service
/// account (atec_secretary): once a device has it (in iCloud Keychain), it
/// reads the others from Keybase itself.
const CREDENTIAL_SERVICES: [&str; 3] = ["tiingo", "edinet", "keybase"];

/// Who may have the keys: an owner (PORTFOLIO_OWNERS) signed in as
/// themselves, or one of the service tokens named for it (CREDENTIAL_TOKENS,
/// by client ID), not any token Cloudflare's policy lets through.
fn may_have_keys(owners: &[String], tokens: &[String], who: Option<&crate::access::Identity>) -> bool {
    match who {
        Some(crate::access::Identity::Person(email)) => owners.contains(&email.to_lowercase()),
        Some(crate::access::Identity::ServiceToken(id)) => tokens.iter().any(|t| t == id),
        None => false,
    }
}

async fn credentials(State(app): State<Arc<App>>, who: Option<Extension<crate::access::Identity>>, headers: HeaderMap, body: Bytes)
    -> Result<Response, ConnectError>
{
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let _: pb::CredentialsRequest = codec.decode(&body)?;
    if app.access.is_some() && !may_have_keys(&app.portfolio_owners, &app.credential_tokens, who.as_deref()) {
        return Err(ConnectError::new("permission_denied", "the keys are their owner's"));
    }
    // KEYBASE_ETC, else the owner's: /keybase/private/atec/etc. Read with
    // Keybase's client, which needs no mounted filesystem. The keys are
    // never logged.
    let etc = std::env::var("KEYBASE_ETC").unwrap_or_else(|_| "/keybase/private/atec/etc".into());
    let keybase = std::env::var("KEYBASE_BIN").unwrap_or_else(|_| "/usr/local/bin/keybase".into());
    let mut credentials = Vec::new();
    for service in CREDENTIAL_SERVICES {
        let read = tokio::process::Command::new(&keybase).args(["fs", "read", &format!("{}/{}/key", etc, service)]).output().await;
        match read {
            Ok(out) if out.status.success() => {
                let key = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !key.is_empty() { credentials.push(pb::Credential { service: service.into(), key }) }
            }
            Ok(_) => eprintln!("credentials: no {} key in Keybase", service),
            Err(e) => eprintln!("credentials: keybase: {}", e),
        }
    }
    Ok(codec.encode(&pb::CredentialsResponse { credentials }))
}

async fn holdings(State(app): State<Arc<App>>, who: Option<Extension<crate::access::Identity>>, headers: HeaderMap, body: Bytes)
    -> Result<Response, ConnectError>
{
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let req: pb::HoldingsRequest = codec.decode(&body)?;
    owner_only(&app, who.as_deref(), "the portfolio")?;
    let db = app.client().await?;
    let synced = |db: Arc<tokio_postgres::Client>| async move {
        db.query_one("SELECT extract(epoch FROM max(synced_at))::bigint FROM portfolio_sync", &[]).await
            .map(|r| r.get::<_, Option<i64>>(0))
    };
    if req.refresh {
        let last = synced(db.clone()).await?.unwrap_or(0);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        if now - last > SYNC_FRESH_SECONDS {
            let run = tokio::process::Command::new(&app.store_plaid).kill_on_drop(true).output();
            match tokio::time::timeout(std::time::Duration::from_secs(90), run).await {
                Ok(Ok(out)) if out.status.success() => {}
                Ok(Ok(out)) => eprintln!("load-plaid: {}", String::from_utf8_lossy(&out.stderr).trim()),
                Ok(Err(e)) => eprintln!("load-plaid: {}", e),
                Err(_) => eprintln!("load-plaid: over 90 s, stopped"),
            }
        }
    }

    // Short sales still on record, newest first, by (account, security).
    let mut sales: std::collections::HashMap<(String, String), Vec<(f64, f64)>> = Default::default();
    for r in db.query("SELECT account_id, security_id, -quantity, -amount FROM portfolio_transaction
                       WHERE name LIKE 'sell_short%' AND quantity < 0 ORDER BY date DESC, transaction_id", &[]).await? {
        sales.entry((r.get(0), r.get(1))).or_default().push((r.get(2), r.get(3)));
    }
    // Buys on record, newest first, by (account, security), and the
    // baseline's total return level by day (Tiingo's adjusted closes).
    // Splits (from the Robinhood reports; Plaid has none): a buy's shares
    // are in today's shares once multiplied by the ratios of the splits
    // after it.
    let mut splits: std::collections::HashMap<(String, String), Vec<(NaiveDate, f64)>> = Default::default();
    for r in db.query("SELECT account_id, security_id, date, quantity FROM portfolio_transaction
                       WHERE type = 'split' AND quantity > 0", &[]).await? {
        splits.entry((r.get(0), r.get(1))).or_default().push((r.get(2), r.get(3)));
    }
    let mut buys: std::collections::HashMap<(String, String), Vec<(NaiveDate, f64, f64)>> = Default::default();
    for r in db.query("SELECT account_id, security_id, date, quantity, amount FROM portfolio_transaction
                       WHERE name LIKE 'buy %' AND quantity > 0 AND amount > 0 ORDER BY date DESC, transaction_id", &[]).await? {
        let key: (String, String) = (r.get(0), r.get(1));
        let day: NaiveDate = r.get(2);
        let shares = r.get::<_, f64>(3) * splits.get(&key).map(|s| split_factor(day, s)).unwrap_or(1.0);
        buys.entry(key).or_default().push((day, shares, r.get(4)));
    }
    // Cash dividends, by (account, security): (day, amount as Plaid wrote it).
    // Plaid gives a dividend no security; Robinhood's description names its
    // ticker: "Cash dividend of $0.05 from CL - DIVIDEND".
    let mut paid: std::collections::HashMap<(String, String), Vec<(NaiveDate, f64)>> = Default::default();
    for r in db.query("SELECT t.account_id, s.security_id, t.date, t.amount
                       FROM portfolio_transaction t
                       JOIN portfolio_security s ON s.ticker = substring(t.name FROM 'from (\\S+) - DIVIDEND') AND s.type <> 'derivative'
                       WHERE t.type = 'cash' AND t.subtype = 'dividend' AND t.amount IS NOT NULL", &[]).await? {
        paid.entry((r.get(0), r.get(1))).or_default().push((r.get(2), r.get(3)));
    }
    let index = total_return_index(BASELINE);
    let market = total_return_index(MARKET);

    let rows = db.query(
        "SELECT a.account_id, coalesce(a.institution, ''), a.name, coalesce(a.subtype, ''), coalesce(a.balance, 0),
                s.security_id, coalesce(s.ticker, ''), coalesce(s.name, ''), coalesce(s.type, ''),
                h.quantity, coalesce(h.price, 0), coalesce(h.value, h.quantity * h.price, 0), h.cost_basis, h.price_as_of
         FROM portfolio_holding h JOIN portfolio_account a USING (account_id) JOIN portfolio_security s USING (security_id)
         WHERE h.as_of = (SELECT max(as_of) FROM portfolio_holding)
         ORDER BY a.balance DESC NULLS LAST, a.account_id, abs(coalesce(h.value, 0)) DESC", &[]).await?;
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let mut accounts: Vec<(String, pb::Account)> = Vec::new();
    let day = |d: NaiveDate| (d - epoch).num_days() as i32;
    for r in rows {
        let account_id: String = r.get(0);
        if accounts.last().is_none_or(|(id, _)| *id != account_id) {
            accounts.push((account_id.clone(), pb::Account {
                institution: r.get(1), name: r.get(2), subtype: r.get(3), balance: r.get(4), positions: vec![],
            }));
        }
        let (security_id, kind_name): (String, String) = (r.get(5), r.get(8));
        let quantity: f64 = r.get(9);
        let kind = match kind_name.as_str() {
            "derivative" => pb::PositionKind::Option,
            "cash" => pb::PositionKind::Cash,
            _ if quantity < 0.0 => pb::PositionKind::Short,
            _ => pb::PositionKind::Long,
        };
        let (cost, source) = match kind {
            pb::PositionKind::Long => match r.get::<_, Option<f64>>(12) {
                Some(c) => (Some(c), pb::CostSource::Institution),
                None => (None, pb::CostSource::Unspecified),
            },
            pb::PositionKind::Short => match sales.get(&(account_id.clone(), security_id.clone())).and_then(|s| short_proceeds(-quantity, s)) {
                Some(p) => (Some(-p), pb::CostSource::ShortSales),
                None => (None, pb::CostSource::Unspecified),
            },
            _ => (None, pb::CostSource::Unspecified),
        };
        let key = (account_id.clone(), security_id);
        let measured = match kind {
            pb::PositionKind::Long => buys.get(&key).and_then(|b| baseline(quantity, b, &index)),
            _ => None,
        };
        // The dividends that belong with the measured shares: those paid
        // since their oldest buy.
        let dividends = measured.as_ref().map(|m| paid.get(&key).map(|p| dividends_since(m.since, p)).unwrap_or(0.0));
        // The same dollars, on the same days, in the market instead.
        let in_market = match measured {
            Some(_) => buys.get(&key).and_then(|b| baseline(quantity, b, &market)).map(|m| m.value),
            None => None,
        };
        let value: f64 = r.get(11);

        // What its rates are computed from, where they're shown (lib's
        // returns::rates and returns::r10_value): the buys behind the shares
        // held, and the dividends since the oldest (cash in, positive:
        // Plaid writes it negative).
        let lots: Vec<pb::Flow> = measured.iter().flat_map(|m| &m.lots).map(|&(d, x)| pb::Flow { epoch_day: day(d), amount: x }).collect();
        let dividend_payments: Vec<pb::Flow> = match &measured {
            Some(m) => paid.get(&key).into_iter().flatten().filter(|(d, _)| *d >= m.since)
                .map(|&(d, a)| pb::Flow { epoch_day: day(d), amount: -a }).collect(),
            None => Vec::new(),
        };
        accounts.last_mut().unwrap().1.positions.push(pb::Position {
            ticker: r.get(6), name: r.get(7), kind: kind as i32, quantity, price: r.get(10), value,
            cost, cost_source: source as i32,
            price_epoch_day: r.get::<_, Option<NaiveDate>>(13).map(|d| (d - epoch).num_days() as i32).unwrap_or(0),
            baseline_cost: measured.as_ref().map(|m| m.cost),
            baseline_value: measured.as_ref().map(|m| m.value),
            dividends,
            market_value: in_market,
            lots,
            dividend_payments,
        });
    }
    let wash_watch = wash_watch(&db).await?;
    let synced_unix = synced(db).await?.unwrap_or(0);
    let last_day = |i: &[(NaiveDate, f64)]| i.last().map(|(d, _)| (*d - epoch).num_days() as i32).unwrap_or(0);
    Ok(codec.encode(&pb::HoldingsResponse {
        accounts: accounts.into_iter().map(|(_, a)| a).collect(),
        synced_unix,
        baseline: BASELINE.into(),
        baseline_epoch_day: last_day(&index),
        market: MARKET.into(),
        market_epoch_day: last_day(&market),
        wash_watch,
    }))
}

/// Today's wash-sale windows from every account's transactions (lib's
/// lots: the trades, their lots, the washes, where the washed losses went,
/// and what to watch).
async fn wash_watch(db: &tokio_postgres::Client) -> Result<Vec<pb::WashWatch>, ConnectError> {
    use equities::lots;
    let rows: Vec<lots::Row> = db.query(
        "SELECT a.name, coalesce(s.ticker, s.name, t.security_id), coalesce(s.type, ''), t.date, t.type,
                coalesce(t.quantity, 0), coalesce(t.amount, 0), coalesce(a.subtype = 'ira', false)
         FROM portfolio_transaction t JOIN portfolio_account a USING (account_id) LEFT JOIN portfolio_security s USING (security_id)
         WHERE t.security_id IS NOT NULL", &[]).await?
        .iter().map(|r| lots::Row { account: r.get(0), security: r.get(1), kind: r.get(2), date: r.get(3), ty: r.get(4),
                                    quantity: r.get(5), amount: r.get(6), ira: r.get(7) }).collect();
    let today = chrono::Local::now().date_naive();
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let day = |d: Option<NaiveDate>| d.map(|d| (d - epoch).num_days() as i32).unwrap_or(0);
    // The phone runs the same, from the rows mirrored in iCloud (Washes.swift).
    Ok(lots::wash_watch(today, rows).into_iter().map(|w| pb::WashWatch {
        security: w.security, no_buy_until_epoch_day: day(w.no_buy_until), recent_loss: w.recent_loss,
        no_loss_sale_until_epoch_day: day(w.no_loss_sale_until), bought_in: w.bought_in,
        deferred: w.deferred, washed_this_year: w.washed_this_year,
    }).collect())
}


/// `TotalAssets` → `TOTAL_ASSETS`, the .proto's spelling.
pub fn screaming(camel: &str) -> String {
    let mut s = String::new();
    for (i, c) in camel.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 { s.push('_') }
        s.push(c.to_ascii_uppercase());
    }
    s
}

/// The store's names for periods (listing_facts) and market fields (the
/// `market` table's columns).
const PERIODS: [(pb::Period, &str); 5] = [
    (pb::Period::Quarter, "3m"),
    (pb::Period::HalfYear, "6m"),
    (pb::Period::NineMonths, "9m"),
    (pb::Period::Year, "12m"),
    (pb::Period::PointInTime, "pit"),
];

fn period_name(p: pb::Period) -> Option<&'static str> { PERIODS.iter().find(|x| x.0 == p).map(|x| x.1) }
fn period_of(name: &str) -> Option<pb::Period> { PERIODS.iter().find(|x| x.1 == name).map(|x| x.0) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_to_owners_and_named_tokens_only() {
        use crate::access::Identity;
        let owners = vec!["owner@example.com".to_string()];
        let tokens = vec!["named.access".to_string()];
        assert!(may_have_keys(&owners, &tokens, Some(&Identity::Person("Owner@Example.com".into()))));
        assert!(!may_have_keys(&owners, &tokens, Some(&Identity::Person("someone@example.com".into()))));
        assert!(may_have_keys(&owners, &tokens, Some(&Identity::ServiceToken("named.access".into()))));
        assert!(!may_have_keys(&owners, &tokens, Some(&Identity::ServiceToken("other.access".into()))));
        assert!(!may_have_keys(&owners, &[], Some(&Identity::ServiceToken("named.access".into()))));
        assert!(!may_have_keys(&owners, &tokens, None));
    }

    /// The .proto's Item and equities::Item name the same items, and each
    /// converts to the other by name.
    #[test]
    fn items_agree() {
        let mut missing = Vec::new();
        for item in equities::item::Item::ALL {
            let name = format!("{:?}", item);
            match records::v1::Item::from_str_name(&format!("ITEM_{}", screaming(&name))) {
                Some(p) => assert_eq!(format!("{:?}", p), name, "the .proto's {} doesn't convert back", p.as_str_name()),
                None => missing.push(format!("ITEM_{}", screaming(&name))),
            }
        }
        assert!(missing.is_empty(), "add to the .proto's Item, numbered after the last: {:?}", missing);
        // And none the other way: the .proto has one more, UNSPECIFIED.
        let in_proto = (1..1000).filter(|&i| records::v1::Item::try_from(i).is_ok()).count();
        assert_eq!(in_proto, equities::item::Item::ALL.len(), "the .proto has items equities::Item hasn't");
    }

    /// The bytes both sides must agree on: the same hex is in optimates'
    /// Tests/OptimatesTests (ContractTests), decoded and encoded by the
    /// Swift the app compiles from this .proto. Changing either means a
    /// change to the wire format: one the app on the phone won't read.
    // ticker "gs", items [TotalAssets], periods [Quarter], market_days
    pub const GOLDEN_REQUEST: &str = "0a026773 120116 1a0101 3001";
    // TotalAssets at a point in time in USD, 2026-03-31: 1.5e12; a market day of
    // 7203.T, 1970-01-02, in JPY: close 0.25, market cap 2, book 1
    pub const GOLDEN_RESPONSE: &str = "0a1a0a04081610051a03555344220d08bfa0011100008079efd37542 1a270a06373230332e541001180521000000000000d03f29000000000000004031000000000000f03f";

    fn golden() -> (pb::DashboardRequest, pb::DashboardResponse) {
        let request = pb::DashboardRequest {
            ticker: "gs".into(),
            items: vec![records::v1::Item::TotalAssets as i32],
            periods: vec![pb::Period::Quarter as i32],
            valuation_models: false,
            market_days: true,
            labor: false,
            metrics: false,
            factor_model: false,
        };
        let response = pb::DashboardResponse {
            series: vec![
                pb::Series {
                    of: Some(pb::series::Of::Reported(pb::Reported { item: records::v1::Item::TotalAssets as i32, period: pb::Period::PointInTime as i32 })),
                    currency: "USD".into(),
                    points: vec![pb::Point { epoch_day: 20543, value: 1.5e12 }],
                },
            ],
            valuation_models: vec![],
            market: vec![records::v1::Market {
                ticker: "7203.T".into(), date: 1, currency: records::v1::Currency::Jpy as i32, close: 0.25, market_cap: 2.0,
                book: Some(1.0), income: None, average_book: None, cost_of_equity: None, persistence: None,
            }],
            labor: vec![],
            metrics: vec![],
            factor_model: None,
        };
        (request, response)
    }

    fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{:02x}", b)).collect() }

    #[test]
    fn golden_bytes() {
        let (request, response) = golden();
        let squash = |s: &str| s.replace(' ', "");
        assert_eq!(hex(&request.encode_to_vec()), squash(GOLDEN_REQUEST), "request");
        assert_eq!(hex(&response.encode_to_vec()), squash(GOLDEN_RESPONSE), "response");
    }

    #[test]
    fn shorts_cost_what_their_newest_sales_brought_in() {
        // Shorted 1 share at 60, covered, shorted 1 at 50; short 1 now.
        let sales = [(1.0, 50.0), (1.0, 60.0)];
        assert_eq!(short_proceeds(1.0, &sales), Some(50.0));
        assert_eq!(short_proceeds(2.0, &sales), Some(110.0));
        assert_eq!(short_proceeds(1.5, &sales), Some(80.0));
        // More short than the sales on record: not known.
        assert_eq!(short_proceeds(3.0, &sales), None);
        assert_eq!(short_proceeds(1.0, &[]), None);
    }

    #[test]
    fn the_same_dollars_in_the_baseline() {
        let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();
        // The baseline rose 2% from January to June, then 1% to now.
        let index = [(d(2026, 1, 2), 100.0), (d(2026, 6, 1), 102.0), (d(2026, 11, 25), 103.02)];
        // Held 3 shares: bought 2 in June ($200), 2 in January ($100), 1 sold since.
        let buys = [(d(2026, 6, 1), 2.0, 200.0), (d(2026, 1, 5), 2.0, 100.0)];
        let m = baseline(3.0, &buys, &index).unwrap();
        // June's $200 grew 1%; half of January's ($50), bought on a weekend
        // after the 2nd's level, grew 3.02%. The oldest held buy: January's.
        assert!((m.cost - 250.0).abs() < 1e-9);
        assert!((m.value - (200.0 * 1.01 + 50.0 * 1.0302)).abs() < 1e-9);
        assert_eq!(m.since, d(2026, 1, 5));
        // More held than bought on record: not known.
        assert_eq!(baseline(5.0, &buys, &index), None);
        // A buy before the index starts: not known.
        assert_eq!(baseline(1.0, &[(d(2025, 12, 1), 1.0, 10.0)], &index), None);
    }

    #[test]
    fn splits_after_a_buy_scale_its_shares() {
        let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();
        let splits = [(d(2020, 8, 31), 5.0), (d(2022, 8, 25), 3.0)];
        assert_eq!(split_factor(d(2020, 1, 2), &splits), 15.0);
        assert_eq!(split_factor(d(2021, 1, 4), &splits), 3.0);
        // On the day: already new shares.
        assert_eq!(split_factor(d(2022, 8, 25), &splits), 1.0);
    }



    #[test]
    fn dividends_since_the_oldest_held_buy() {
        let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();
        // Plaid writes cash in as negative: $1.57 and $1.60 received, the
        // first before the shares held were bought; $0.35 paid out (a short).
        let paid = [(d(2025, 12, 1), -1.57), (d(2026, 3, 1), -1.60), (d(2026, 6, 1), 0.35)];
        assert!((dividends_since(d(2026, 1, 5), &paid) - (1.60 - 0.35)).abs() < 1e-9);
        assert_eq!(dividends_since(d(2027, 1, 1), &paid), 0.0);
    }

    #[test]
    fn periods_and_fields_cover_the_store() {
        assert_eq!(PERIODS.map(|x| x.1), crate::PERIODS);
    }
}

/// Rents by market from every source in the store, each source's latest
/// reading per market (RentsResponse); the devices key them by metro.
async fn rents(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Result<Response, ConnectError> {
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let _req: pb::RentsRequest = codec.decode(&body)?;
    let client = app.client().await?;
    let mut rents = Vec::new();
    // The landlords' tables: the latest quarter each reported each market.
    for r in client.query(
        "SELECT DISTINCT ON (ticker, market, metric) ticker, market, metric, period, value FROM market_metric
         ORDER BY ticker, market, metric, filed DESC", &[]).await? {
        rents.push(pb::MarketRent { source: r.get(0), market: r.get(1), metric: r.get(2), period: r.get(3), value: r.get(4) });
    }
    // HUD's two-bedroom Fair Market Rent for each metro, its latest year.
    for r in client.query(
        "SELECT DISTINCT ON (entity) area_name, year, two_bedroom FROM hud_fmr WHERE zip = '' AND two_bedroom IS NOT NULL
         ORDER BY entity, year DESC", &[]).await? {
        rents.push(pb::MarketRent { source: "HUD".into(), market: r.get(0), metric: "two_bedroom".into(),
                                    period: r.get::<_, i32>(1).to_string(), value: r.get(2) });
    }
    // Inside Airbnb's cities, their latest snapshot: listings, the share
    // asking 30 nights or more, the median price a night.
    for r in client.query(
        "WITH latest AS (SELECT state, city, max(snapshot) s FROM airbnb_listing GROUP BY 1, 2)
         SELECT a.city, l.s::text, count(*)::float8, 100.0 * avg((a.minimum_nights >= 30)::int)::float8,
                percentile_cont(0.5) WITHIN GROUP (ORDER BY a.price)::float8
         FROM airbnb_listing a JOIN latest l ON l.state = a.state AND l.city = a.city AND l.s = a.snapshot
         GROUP BY a.city, l.s", &[]).await? {
        let (city, snapshot): (String, String) = (r.get(0), r.get(1));
        for (metric, value) in [("listings", r.get::<_, f64>(2)), ("share_30_nights", r.get(3)), ("median_price", r.get::<_, Option<f64>>(4).unwrap_or(0.0))] {
            rents.push(pb::MarketRent { source: "Inside Airbnb".into(), market: city.clone(), metric: metric.into(), period: snapshot.clone(), value });
        }
    }
    Ok(codec.encode(&pb::RentsResponse { rents }))
}

/// Daily closes for the symbols asked (stooq_day), as records.
async fn prices(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Result<Response, ConnectError> {
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let req: pb::PricesRequest = codec.decode(&body)?;
    let symbols: Vec<String> = req.symbols.iter().map(|s| s.trim().to_uppercase()).filter(|s| !s.is_empty()).take(50).collect();
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let since = epoch + chrono::Days::new(req.since_epoch_day.max(0) as u64);
    let client = app.client().await?;
    let mut series: Vec<pb::PriceSeries> = symbols.iter().map(|s| pb::PriceSeries { symbol: s.clone(), closes: vec![] }).collect();
    for r in client.query("SELECT symbol, date, close FROM stooq_day WHERE symbol = ANY($1) AND date >= $2 ORDER BY symbol, date", &[&symbols, &since]).await? {
        let symbol: String = r.get(0);
        if let Some(s) = series.iter_mut().find(|s| s.symbol == symbol) {
            s.closes.push(pb::Point { epoch_day: (r.get::<_, NaiveDate>(1) - epoch).num_days() as i32, value: r.get(2) });
        }
    }
    Ok(codec.encode(&pb::PricesResponse { series }))
}

/// The owner's transactions and latest holdings, as the store keeps them.
async fn transactions(State(app): State<Arc<App>>, who: Option<Extension<crate::access::Identity>>, headers: HeaderMap, body: Bytes)
    -> Result<Response, ConnectError>
{
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let req: pb::TransactionsRequest = codec.decode(&body)?;
    owner_only(&app, who.as_deref(), "the portfolio")?;
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let since = epoch + chrono::Days::new(req.since_epoch_day.max(0) as u64);
    let day = |d: NaiveDate| (d - epoch).num_days() as i32;
    let db = app.client().await?;
    let transactions = db.query(
        "SELECT t.transaction_id, a.name, coalesce(s.ticker, s.name, t.security_id, ''), coalesce(s.type, ''), t.date, coalesce(t.type, ''),
                coalesce(t.subtype, ''), coalesce(t.quantity, 0), coalesce(t.price, 0), coalesce(t.amount, 0), coalesce(a.subtype = 'ira', false),
                coalesce(t.name, '')
         FROM portfolio_transaction t JOIN portfolio_account a USING (account_id) LEFT JOIN portfolio_security s USING (security_id)
         WHERE t.date >= $1 ORDER BY t.date, t.transaction_id", &[&since]).await?
        .iter().map(|r| {
            let mut t = pb::PortfolioTransaction {
                id: r.get(0), account: r.get(1), security: r.get(2), kind: r.get(3), epoch_day: day(r.get(4)), r#type: r.get(5),
                subtype: r.get(6), quantity: r.get(7), price: r.get(8), amount: r.get(9), ira: r.get(10),
            };
            // A cash dividend names its security only in its description:
            // attached to it, type "dividend", received positive and paid
            // (on a short) negative (lib's lots::holdings).
            if t.security.is_empty() && t.subtype == "dividend" {
                if let Some((security, amount)) = equities::lots::dividend_of(r.get::<_, &str>(11)) {
                    (t.security, t.r#type, t.amount) = (security, "dividend".into(), amount);
                }
            }
            t
        }).collect();
    let holdings = db.query(
        "SELECT a.name, coalesce(s.ticker, s.name, h.security_id, ''), coalesce(s.type, ''), h.as_of, coalesce(h.quantity, 0), coalesce(h.price, 0)
         FROM portfolio_holding h JOIN portfolio_account a USING (account_id) LEFT JOIN portfolio_security s USING (security_id)
         WHERE h.as_of = (SELECT max(as_of) FROM portfolio_holding)", &[]).await?
        .iter().map(|r| pb::PortfolioHolding {
            account: r.get(0), security: r.get(1), kind: r.get(2), as_of_epoch_day: day(r.get(3)), quantity: r.get(4), price: r.get(5),
        }).collect();
    Ok(codec.encode(&pb::TransactionsResponse { transactions, holdings }))
}

/// Places to live on a short lease in a state: the landlords' units quoted
/// at up to `max_months` (their latest reading), beside the same unit's
/// 12-month rent; and Airbnb's listings taking stays of a month up to
/// that many months (each city's latest snapshot).
async fn leases(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Result<Response, ConnectError> {
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let req: pb::LeasesRequest = codec.decode(&body)?;
    let state = req.state.to_uppercase();
    let max = if req.max_months > 0 { req.max_months } else { 3 };
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let day = |d: NaiveDate| (d - epoch).num_days() as i32;
    let db = app.client().await?;
    let mut listings: Vec<pb::LeaseListing> = db.query(
        // Each unit once (furnished or not): at the longest term up to
        // `max_months`, moving in soonest.
        "WITH latest AS (SELECT url, max(snapshot) AS snapshot FROM lease_quote GROUP BY url)
         SELECT * FROM (
           SELECT DISTINCT ON (q.url, q.unit, q.furnished)
                  q.source, p.name, p.address, p.city, p.latitude, p.longitude, q.url, q.unit, q.bedrooms, q.sqft, q.available,
                  q.months, q.price, coalesce(y.price, 0) AS year_price, q.furnished, q.snapshot
           FROM lease_quote q JOIN latest USING (url, snapshot) JOIN lease_property p USING (source, url)
           LEFT JOIN lease_quote y ON y.source = q.source AND y.url = q.url AND y.snapshot = q.snapshot AND y.unit = q.unit
                AND y.available = q.available AND y.furnished = q.furnished AND y.months = 12
           WHERE p.state = $1 AND q.months <= $2
           ORDER BY q.url, q.unit, q.furnished, q.months DESC, q.available) one
         ORDER BY price", &[&state, &max]).await?
        .iter().map(|r| {
            let (source, url, unit): (String, String, String) = (r.get(0), r.get(6), r.get(7));
            // AvalonBay's quotes are each a unit's own page.
            let url = listing_url(&source, url, &unit);
            pb::LeaseListing {
                source, name: r.get(1), address: r.get(2), city: r.get(3), latitude: r.get(4), longitude: r.get(5),
                url, unit, bedrooms: r.get(8), sqft: r.get(9), available_epoch_day: day(r.get(10)),
                months: r.get(11), price: r.get(12), year_price: r.get(13), furnished: r.get(14), snapshot_epoch_day: day(r.get(15)),
                ..Default::default()
            }
        }).collect();
    let nights = max * 31;
    listings.extend(db.query(
        "WITH latest AS (SELECT state, city, max(snapshot) AS snapshot FROM airbnb_listing GROUP BY state, city)
         SELECT l.name, a.city, l.latitude, l.longitude, a.id, a.room_type, a.minimum_nights, a.price, a.snapshot
         FROM airbnb_listing a JOIN latest USING (state, city, snapshot) JOIN airbnb_location l USING (snapshot, state, city, id)
         WHERE a.state = lower($1) AND a.minimum_nights BETWEEN 28 AND $2 AND a.price > 0", &[&state, &nights]).await?
        .iter().map(|r| {
            let min: i32 = r.get(6);
            pb::LeaseListing {
                source: "airbnb".into(), name: r.get(0), city: r.get(1), latitude: r.get(2), longitude: r.get(3),
                url: format!("https://www.airbnb.com/rooms/{}", r.get::<_, i64>(4)), room_type: r.get(5), minimum_nights: min,
                months: (min + 29) / 30, price: r.get::<_, f64>(7) * 30.0, furnished: true, snapshot_epoch_day: day(r.get(8)),
                ..Default::default()
            }
        }));
    Ok(codec.encode(&pb::LeasesResponse { listings }))
}

/// The term structure of rents in a state, each reading (lib's leases:
/// premiums, season, forward_rent), and its cheapest 3-month leases.
async fn lease_terms(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Result<Response, ConnectError> {
    use equities::leases::{self, Quote};
    use std::collections::BTreeMap;
    let codec = match Codec::of(&headers) { Ok(c) => c, Err(refusal) => return Ok(refusal) };
    let req: pb::LeaseTermsRequest = codec.decode(&body)?;
    let state = req.state.to_uppercase();
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();
    let day = |d: NaiveDate| (d - epoch).num_days() as i32;
    let db = app.client().await?;
    let rows = db.query(
        "SELECT q.snapshot, q.source, q.url, p.name, p.address, p.city, p.latitude, p.longitude,
                q.unit, q.bedrooms, q.sqft, q.available, q.months, q.price, q.furnished
         FROM lease_quote q JOIN lease_property p USING (source, url)
         WHERE p.state = $1 ORDER BY q.snapshot", &[&state]).await?;
    // By reading, then property: units are named within a property.
    let mut by: BTreeMap<NaiveDate, BTreeMap<(String, String), Vec<Quote>>> = BTreeMap::new();
    let mut places: BTreeMap<(String, String), &tokio_postgres::Row> = BTreeMap::new();
    for r in &rows {
        let key = (r.get::<_, String>(1), r.get::<_, String>(2));
        places.entry(key.clone()).or_insert(r);
        by.entry(r.get(0)).or_default().entry(key).or_default().push(Quote {
            unit: r.get(8), bedrooms: r.get::<_, i32>(9) as u32, sqft: r.get(10), available: r.get(11),
            months: r.get::<_, i32>(12) as u32, price: r.get(13), furnished: r.get(14),
        });
    }
    let median = |xs: Vec<f64>| leases::median(xs).unwrap_or(0.0);
    let mut snapshots = Vec::new();
    for (snapshot, properties) in by {
        let (mut premiums, mut forwards, mut threes) = (Vec::new(), Vec::new(), Vec::new());
        for ((source, url), quotes) in &properties {
            premiums.extend(leases::premiums(quotes));
            let year: BTreeMap<(&str, NaiveDate, bool), f64> = quotes.iter().filter(|q| q.months == 12)
                .map(|q| ((q.unit.as_str(), q.available, q.furnished), q.price)).collect();
            // Each unit's earliest 3-month quote, unfurnished.
            let mut seen = std::collections::BTreeSet::new();
            let mut three: Vec<&Quote> = quotes.iter().filter(|q| q.months == 3 && !q.furnished).collect();
            three.sort_by_key(|q| q.available);
            for q in three {
                let y = year.get(&(q.unit.as_str(), q.available, false)).copied();
                if let Some(f) = y.and_then(|y| leases::forward_rent(3, q.price, 12, y).map(|f| f / y - 1.0)) { forwards.push(f) }
                if seen.insert(q.unit.clone()) { threes.push((source.clone(), url.clone(), q.clone(), y.unwrap_or(0.0))) }
            }
        }
        let mut curve: BTreeMap<u32, Vec<f64>> = BTreeMap::new();
        for p in &premiums { curve.entry(p.months).or_default().push(p.premium) }
        let fit = leases::season(&premiums);
        threes.sort_by(|a, b| a.2.price.total_cmp(&b.2.price));
        let cheapest = threes.iter().take(10).map(|(source, url, q, year)| {
            let p = places[&(source.clone(), url.clone())];
            let url = listing_url(source, url.clone(), &q.unit);
            pb::LeaseListing {
                source: source.clone(), name: p.get(3), address: p.get(4), city: p.get(5), latitude: p.get(6), longitude: p.get(7),
                url, unit: q.unit.clone(), bedrooms: q.bedrooms as i32, sqft: q.sqft, available_epoch_day: day(q.available),
                months: 3, price: q.price, year_price: *year, snapshot_epoch_day: day(snapshot), ..Default::default()
            }
        }).collect();
        snapshots.push(pb::LeaseSnapshot {
            snapshot_epoch_day: day(snapshot),
            curve: curve.into_iter().map(|(m, xs)| pb::TermPoint { months: m as i32, count: xs.len() as i32, value: median(xs) }).collect(),
            terms: fit.as_ref().map(|s| s.terms.iter().map(|(m, v)| pb::TermPoint { months: *m as i32, value: *v, count: 0 }).collect()).unwrap_or_default(),
            months: fit.as_ref().map(|s| s.months.iter().map(|(m, v)| pb::TermPoint { months: *m as i32, value: *v, count: 0 }).collect()).unwrap_or_default(),
            quotes: premiums.len() as i32,
            move_in_months: fit.as_ref().map(|s| s.move_in_months as i32).unwrap_or(0),
            forward_discount: median(forwards),
            median_three_month: median(threes.iter().map(|t| t.2.price).collect()),
            cheapest,
        });
    }
    Ok(codec.encode(&pb::LeaseTermsResponse { snapshots }))
}

/// Where to see and apply for a landlord's quote: AvalonBay's unit's own
/// page, UDR's property's pricing page, else the property's page.
fn listing_url(source: &str, property: String, unit: &str) -> String {
    match source {
        "avb" => format!("{}apartment/{}/", property, unit),
        "udr" => format!("{}apartments-pricing/", property),
        "ess" => format!("{}floor-plans-and-pricing", property),
        _ => property,
    }
}
