//! The device's habits (its visits and marks) as the devices share them
//! through the app's iCloud mirror: by ticker, merged by lib's rule
//! (equities::lru::merge_habits). A habit for a company this device doesn't
//! keep yet waits in `habit_pending` until it does.

use equities::lru::{merge_habits, Habit, HABIT_VISITS};
use equities::store::Store as _;
use rusqlite::{params, OptionalExtension};

use crate::{store_error, LocalError, LocalStore};

/// The tables (and `mark.at`, when the mark was set), made once.
pub fn prepare(db: &rusqlite::Connection) -> rusqlite::Result<()> {
    let has_at: bool = db.prepare("SELECT 1 FROM pragma_table_info('mark') WHERE name = 'at'")?.exists([])?;
    if !has_at { db.execute_batch("ALTER TABLE mark ADD COLUMN at integer NOT NULL DEFAULT 0")?; }
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS mark_cleared (issuer_id integer PRIMARY KEY, at integer NOT NULL);
         CREATE TABLE IF NOT EXISTS habit_pending (ticker text PRIMARY KEY, visits text NOT NULL, mark integer, marked_at integer NOT NULL);")
}

fn kept_id(store: &mut sqlite::Store, ticker: &str) -> Result<Option<i32>, LocalError> {
    Ok(store.listing(ticker).map_err(store_error)?.map(|l| l.issuer_id))
}

/// A kept issuer's habit, as this device has it.
fn local(db: &rusqlite::Connection, ticker: &str, id: i32) -> Result<Habit, LocalError> {
    let mut q = db.prepare("SELECT at FROM visit WHERE issuer_id = ?1 ORDER BY at DESC LIMIT ?2").map_err(store_error)?;
    let mut visits: Vec<i64> = q.query_map(params![id, HABIT_VISITS as i64], |r| r.get(0)).map_err(store_error)?
        .collect::<Result<_, _>>().map_err(store_error)?;
    visits.reverse();
    let marked: Option<(i64, i64)> = db.query_row("SELECT keep, at FROM mark WHERE issuer_id = ?1", params![id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional().map_err(store_error)?;
    let (mark, marked_at) = match marked {
        Some((keep, at)) => (Some(keep != 0), at),
        None => (None, db.query_row("SELECT at FROM mark_cleared WHERE issuer_id = ?1", params![id], |r| r.get(0))
            .optional().map_err(store_error)?.unwrap_or(0)),
    };
    Ok(Habit { ticker: ticker.to_string(), visits, mark, marked_at })
}

/// A kept issuer's habit written: visits added, the mark as it says.
fn write(db: &rusqlite::Connection, id: i32, habit: &Habit) -> Result<(), LocalError> {
    for at in &habit.visits {
        db.execute("INSERT INTO visit (issuer_id, at) SELECT ?1, ?2 WHERE NOT EXISTS (SELECT 1 FROM visit WHERE issuer_id = ?1 AND at = ?2)",
                   params![id, at]).map_err(store_error)?;
    }
    match habit.mark {
        Some(keep) => {
            db.execute("INSERT INTO mark (issuer_id, keep, at) VALUES (?1, ?2, ?3)
                        ON CONFLICT (issuer_id) DO UPDATE SET keep = excluded.keep, at = excluded.at",
                       params![id, keep as i64, habit.marked_at]).map_err(store_error)?;
            db.execute("DELETE FROM mark_cleared WHERE issuer_id = ?1", params![id]).map_err(store_error)?;
        }
        None => {
            db.execute("DELETE FROM mark WHERE issuer_id = ?1", params![id]).map_err(store_error)?;
            if habit.marked_at > 0 {
                db.execute("INSERT INTO mark_cleared (issuer_id, at) VALUES (?1, ?2)
                            ON CONFLICT (issuer_id) DO UPDATE SET at = excluded.at", params![id, habit.marked_at]).map_err(store_error)?;
            }
        }
    }
    Ok(())
}

fn pending(db: &rusqlite::Connection, ticker: &str) -> Result<Option<Habit>, LocalError> {
    db.query_row("SELECT visits, mark, marked_at FROM habit_pending WHERE ticker = ?1", params![ticker], |r| {
        let visits: String = r.get(0)?;
        Ok(Habit {
            ticker: ticker.to_string(),
            visits: visits.split(',').filter_map(|v| v.parse().ok()).collect(),
            mark: r.get::<_, Option<i64>>(1)?.map(|k| k != 0),
            marked_at: r.get(2)?,
        })
    }).optional().map_err(store_error)
}

fn write_pending(db: &rusqlite::Connection, habit: &Habit) -> Result<(), LocalError> {
    let visits = habit.visits.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    db.execute("INSERT INTO habit_pending (ticker, visits, mark, marked_at) VALUES (?1, ?2, ?3, ?4)
                ON CONFLICT (ticker) DO UPDATE SET visits = excluded.visits, mark = excluded.mark, marked_at = excluded.marked_at",
               params![habit.ticker, visits, habit.mark.map(|k| k as i64), habit.marked_at]).map_err(store_error)?;
    Ok(())
}

impl LocalStore {
    /// Pending habits whose companies are now kept, folded in.
    fn fold_pending(store: &mut sqlite::Store) -> Result<(), LocalError> {
        let tickers: Vec<String> = store.db.prepare("SELECT ticker FROM habit_pending").map_err(store_error)?
            .query_map([], |r| r.get(0)).map_err(store_error)?.collect::<Result<_, _>>().map_err(store_error)?;
        for ticker in tickers {
            let Some(id) = kept_id(store, &ticker)? else { continue };
            let waiting = pending(&store.db, &ticker)?.expect("just listed");
            write(&store.db, id, &merge_habits(local(&store.db, &ticker, id)?, waiting))?;
            store.db.execute("DELETE FROM habit_pending WHERE ticker = ?1", params![ticker]).map_err(store_error)?;
        }
        Ok(())
    }
}

#[uniffi::export]
impl LocalStore {
    /// `ticker`'s habit as this device has it (kept or waiting), to send.
    pub fn habit(&self, ticker: String) -> Result<Option<Habit>, LocalError> {
        let ticker = ticker.to_uppercase();
        let mut store = self.store.lock().unwrap();
        match kept_id(&mut store, &ticker)? {
            Some(id) => Ok(Some(local(&store.db, &ticker, id)?)),
            None => pending(&store.db, &ticker),
        }
    }

    /// Every company's habit here (kept, or waiting), to send them all.
    pub fn habits(&self) -> Result<Vec<Habit>, LocalError> {
        let mut store = self.store.lock().unwrap();
        Self::fold_pending(&mut store)?;
        let kept: Vec<(i32, String)> = store.db.prepare("SELECT issuer_id, min(ticker) FROM listing GROUP BY issuer_id").map_err(store_error)?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(store_error)?.collect::<Result<_, _>>().map_err(store_error)?;
        let mut all = kept.into_iter().map(|(id, ticker)| local(&store.db, &ticker, id)).collect::<Result<Vec<_>, _>>()?;
        let waiting: Vec<String> = store.db.prepare("SELECT ticker FROM habit_pending").map_err(store_error)?
            .query_map([], |r| r.get(0)).map_err(store_error)?.collect::<Result<_, _>>().map_err(store_error)?;
        for ticker in waiting { all.extend(pending(&store.db, &ticker)?) }
        Ok(all)
    }

    /// Every visit this device keeps, by ticker (all of them, not a habit's
    /// last few): what lib's attention rows are made from.
    pub fn visit_log(&self) -> Result<Vec<equities::attention::Visit>, LocalError> {
        let store = self.store.lock().unwrap();
        let mut statement = store.db.prepare(
            "SELECT l.ticker, v.at FROM visit v JOIN (SELECT issuer_id, min(ticker) AS ticker FROM listing GROUP BY issuer_id) l USING (issuer_id) ORDER BY v.at"
        ).map_err(store_error)?;
        let visits = statement.query_map([], |r| Ok(equities::attention::Visit { ticker: r.get(0)?, at: r.get(1)? }))
            .map_err(store_error)?.collect::<Result<Vec<_>, _>>().map_err(store_error)?;
        Ok(visits)
    }

    /// Other devices' habits, merged into this one's. Returns the tickers
    /// marked to keep that this device doesn't keep yet: the app syncs
    /// them, and their habits are folded in then.
    pub fn apply_habits(&self, habits: Vec<Habit>) -> Result<Vec<String>, LocalError> {
        let mut store = self.store.lock().unwrap();
        let mut wanted = Vec::new();
        for remote in habits {
            let ticker = remote.ticker.to_uppercase();
            let remote = Habit { ticker: ticker.clone(), ..remote };
            match kept_id(&mut store, &ticker)? {
                Some(id) => write(&store.db, id, &merge_habits(local(&store.db, &ticker, id)?, remote))?,
                None => {
                    let merged = match pending(&store.db, &ticker)? { Some(p) => merge_habits(p, remote), None => remote };
                    if merged.mark == Some(true) { wanted.push(ticker) }
                    write_pending(&store.db, &merged)?;
                }
            }
        }
        Self::fold_pending(&mut store)?;
        Ok(wanted)
    }

    /// Fold in the habits waiting for companies now kept (after a sync).
    pub fn fold_pending_habits(&self) -> Result<(), LocalError> {
        Self::fold_pending(&mut self.store.lock().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> (std::path::PathBuf, std::sync::Arc<LocalStore>) {
        let path = std::env::temp_dir().join(format!("habits-{}-{}.sqlite", std::process::id(), rand_suffix()));
        let store = LocalStore::open(path.to_string_lossy().into()).unwrap();
        (path, store)
    }

    fn rand_suffix() -> u128 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() }

    fn keep_company(s: &LocalStore, id: i32, ticker: &str) {
        let store = s.store.lock().unwrap();
        store.db.execute("INSERT INTO issuer (id, name) VALUES (?1, ?2)", params![id, ticker]).unwrap();
        store.db.execute("INSERT INTO listing (ticker, issuer_id, currency) VALUES (?1, ?2, 'USD')", params![ticker, id]).unwrap();
    }

    #[test]
    fn habits_merge_into_kept_companies_and_wait_for_the_rest() {
        let (path, s) = open();
        keep_company(&s, 1, "GIS");
        s.store.lock().unwrap().db.execute("INSERT INTO visit (issuer_id, at) VALUES (1, 100)", []).unwrap();

        let wanted = s.apply_habits(vec![
            Habit { ticker: "gis".into(), visits: vec![50, 100, 200], mark: Some(true), marked_at: 300 },
            Habit { ticker: "HSY".into(), visits: vec![10], mark: Some(true), marked_at: 20 },
            Habit { ticker: "MKC".into(), visits: vec![10], mark: None, marked_at: 0 },
        ]).unwrap();
        assert_eq!(wanted, vec!["HSY".to_string()]);
        assert_eq!(s.habit("GIS".into()).unwrap(), Some(Habit { ticker: "GIS".into(), visits: vec![50, 100, 200], mark: Some(true), marked_at: 300 }));
        assert_eq!(s.habit("HSY".into()).unwrap().unwrap().visits, vec![10]);

        // HSY kept now: its waiting habit is folded in.
        keep_company(&s, 2, "HSY");
        s.fold_pending_habits().unwrap();
        assert_eq!(s.habit("HSY".into()).unwrap(), Some(Habit { ticker: "HSY".into(), visits: vec![10], mark: Some(true), marked_at: 20 }));
        assert_eq!(s.store.lock().unwrap().db.query_row("SELECT count(*) FROM habit_pending WHERE ticker = 'HSY'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert_eq!(s.habits().unwrap().len(), 3);   // GIS, HSY kept; MKC waiting

        // A mark cleared later on another device clears it here.
        s.apply_habits(vec![Habit { ticker: "GIS".into(), visits: vec![], mark: None, marked_at: 400 }]).unwrap();
        let gis = s.habit("GIS".into()).unwrap().unwrap();
        assert_eq!((gis.mark, gis.marked_at), (None, 400));
        drop(s);
        let _ = std::fs::remove_file(path);
    }
}
