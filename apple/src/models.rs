//! A kept company valued by each published model (lib's valuation), the
//! way the server values every listing: its inputs at its latest market day
//! built by valuation::inputs from what the device keeps, then each model's
//! fit, as the batch job published it (load-valuation, `models.json`).

use std::sync::Arc;

use chrono::NaiveDate;
use equities::sources::Http;
use equities::store::Store as _;
use valuation::inputs::{company, Facts, Known, MarketDay};
use valuation::Published;

use crate::{kept_issuer, store_error, LocalError, LocalStore};

/// One model's value of a company: its name and description, as the menus
/// show them, its value (None where it can't value the company), and the
/// market's, on `date`; `fitted_on` is the date the published fit is of.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ModelValue {
    pub name: String,
    pub description: String,
    pub value: Option<f64>,
    pub market_value: f64,
    pub date: NaiveDate,
    pub fitted_on: String,
}

#[uniffi::export]
impl LocalStore {
    /// `ticker` valued by each model of `published` (the JSON the batch job
    /// publishes), at its latest market day kept here (its market values,
    /// with the FRED series fetched through `http`). Empty without market
    /// values (no prices kept), or without a positive book value. Blocks:
    /// call it off the main thread.
    pub fn model_values(&self, http: Arc<dyn Http>, published: String, ticker: String) -> Result<Vec<ModelValue>, LocalError> {
        let published: Published = serde_json::from_str(&published).map_err(|e| LocalError::Store { message: format!("the published models: {}", e) })?;
        let ticker = ticker.to_uppercase();
        let Some(day) = self.market(http, ticker.clone())?.pop() else { return Ok(Vec::new()) };
        let Some(price_to_book) = day.price_to_book() else { return Ok(Vec::new()) };
        if day.market_cap <= 0.0 { return Ok(Vec::new()) }
        let (industry, facts) = {
            let mut store = self.store.lock().unwrap();
            let (_, source, id) = kept_issuer(&mut store, &ticker)?;
            let industry = store.issuer(id).map_err(store_error)?.and_then(|i| i.sic).map(|s| s.chars().take(2).collect::<String>()).unwrap_or_default();
            let reports = store.reports(id, source.as_str()).map_err(store_error)?;
            let facts = Facts::new(reports.iter().map(|r| (r.item.as_str(), r.period.as_str(), Known {
                filed: r.filed_at, period_end: r.period_end, value: r.value, currency: r.currency.trim().to_string(),
            })));
            (industry, facts)
        };
        let inputs = company(&ticker, &industry, day.date, MarketDay {
            market_value: day.market_cap, price_to_book, earnings_yield: day.earnings_yield(),
            roe: day.return_on_equity(), cost_of_equity: day.cost_of_equity, persistence: day.persistence,
        }, &facts);
        Ok(published.models.iter().map(|m| ModelValue {
            name: m.name.clone(), description: m.description.clone(),
            value: m.fitted.value(&inputs).filter(|v| v.is_finite() && *v > 0.0),
            market_value: day.market_cap, date: day.date, fitted_on: published.date.clone(),
        }).collect())
    }
}
