//! Every company's whole dashboard, as the API serves it, written to a
//! file each (<TICKER>.pb, the DashboardResponse's protobuf bytes), for
//! cloudkit-upload to put in CloudKit's public database: the layer the
//! phone reads after its own copy and before the API (the device, then
//! the clouds, then atec.pub, then the sources). Asks a server that
//! checks nothing (`optimates --no-access --listen 127.0.0.1:8788`, the
//! nightly job's own, on this machine only) for each listing: every item,
//! every period, the market days, the valuation models, the people and
//! the metrics.
//!
//!     export-dashboards [--server http://127.0.0.1:8788] --out DIR [TICKER ...]

use std::error::Error;

use prost::Message;

#[allow(dead_code, clippy::all)]
mod pb {
    include!(concat!(env!("OUT_DIR"), "/equities.v1.rs"));
}
#[allow(dead_code, clippy::all)]
mod records {
    pub mod v1 {
        include!(concat!(env!("OUT_DIR"), "/equities.records.v1.rs"));
    }
}

async fn call<I: Message, O: Message + Default>(http: &reqwest::Client, server: &str, method: &str, input: &I) -> Result<(O, Vec<u8>), Box<dyn Error>> {
    let res = http.post(format!("{}/equities.v1.Equities/{}", server, method))
        .header("Content-Type", "application/proto").body(input.encode_to_vec()).send().await?;
    let status = res.status();
    let bytes = res.bytes().await?.to_vec();
    if !status.is_success() { return Err(format!("{}: HTTP {}", method, status).into()) }
    Ok((O::decode(bytes.as_slice())?, bytes))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let server = flag("--server").unwrap_or_else(|| "http://127.0.0.1:8788".into());
    let out = flag("--out").ok_or("--out DIR")?;
    std::fs::create_dir_all(&out)?;
    let named: Vec<String> = args.iter().enumerate()
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || !args[i - 1].starts_with("--"))).map(|(_, a)| a.clone()).collect();
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(120)).build()?;
    let tickers = if named.is_empty() {
        let (reply, _): (pb::TickersResponse, _) = call(&http, &server, "Tickers", &pb::TickersRequest::default()).await?;
        reply.tickers
    } else { named };
    // Every item there is, in every period the phone asks for.
    let items: Vec<i32> = (1..1000).filter(|i| matches!(records::v1::Item::try_from(*i), Ok(item) if item != records::v1::Item::Unspecified)).collect();
    let periods = vec![pb::Period::PointInTime as i32, pb::Period::Quarter as i32, pb::Period::Year as i32];
    let (mut written, mut failed) = (0, 0);
    for ticker in &tickers {
        let request = pb::DashboardRequest {
            ticker: ticker.clone(), items: items.clone(), periods: periods.clone(),
            valuation_models: true, market_days: true, labor: true, metrics: true, factor_model: true, ..Default::default()
        };
        match call::<_, pb::DashboardResponse>(&http, &server, "Dashboard", &request).await {
            Ok((_, bytes)) => {
                std::fs::write(format!("{}/{}.pb", out, ticker.to_uppercase()), bytes)?;
                written += 1;
            }
            Err(e) => { failed += 1; eprintln!("{}: {}", ticker, e) }
        }
    }
    eprintln!("{} dashboards written to {}, {} failed", written, out, failed);
    Ok(())
}
