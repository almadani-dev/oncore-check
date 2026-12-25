//! قاعدة البيانات (SQLite): عينة كل ثانيتين (3 أيام) ومجاميع الدقائق (دايماً) لرسم السحب.
use crate::accounting::Interval;
use rusqlite::{params, Connection, Result};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

const RAW_KEEP: f64 = 3.0 * 86400.0;
/// مدى أكبر من هيك بينقرأ من جدول الدقائق
const RAW_RANGE_MAX: f64 = 6.0 * 3600.0;
const POINTS: f64 = 240.0;

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
CREATE TABLE IF NOT EXISTS samples(ts INTEGER PRIMARY KEY, w REAL, cpu REAL, gpu REAL, oth REAL, chg REAL);
CREATE TABLE IF NOT EXISTS minutes(m INTEGER PRIMARY KEY, wh REAL, sec REAL, peak REAL, minw REAL);
";

pub struct Store {
    db: Connection,
    pending: Vec<Interval>,
}

#[derive(Serialize, Debug, Default)]
pub struct Point {
    pub t: f64,
    pub w: f64,
    pub max: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oth: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chg: Option<f64>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(SCHEMA)?;
        Ok(Self { db, pending: vec![] })
    }

    pub fn record(&mut self, i: &Interval) {
        self.pending.push(i.clone());
    }

    pub fn flush(&mut self) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let tx = self.db.transaction()?;
        {
            let mut s = tx.prepare_cached("INSERT OR REPLACE INTO samples VALUES(?,?,?,?,?,?)")?;
            let mut m = tx.prepare_cached(
                "INSERT INTO minutes VALUES(?,?,?,?,?) ON CONFLICT(m) DO UPDATE SET wh=wh+excluded.wh, \
                 sec=sec+excluded.sec, peak=max(peak,excluded.peak), minw=min(minw,excluded.minw)",
            )?;
            for i in &self.pending {
                s.execute(params![(i.t1 * 1000.0) as i64, i.total_w, i.cpu_w, i.gpu_w, i.other_w, i.chg_w])?;
                m.execute(params![(i.t1 / 60.0).floor() as i64, i.total_wh, i.dt, i.total_w, i.total_w])?;
            }
        }
        tx.commit()?;
        self.pending.clear();
        Ok(())
    }

    pub fn prune(&self, now: f64) -> Result<()> {
        self.db.execute("DELETE FROM samples WHERE ts < ?", [((now - RAW_KEEP) * 1000.0) as i64]).map(|_| ())
    }

    /// سلسلة للرسم، 240 نقطة كحد أقصى
    pub fn series(&mut self, seconds: f64, now: f64) -> Result<Vec<Point>> {
        self.flush()?;
        let (since, bucket) = (now - seconds, seconds / POINTS);
        let at = |t: f64| ((t - since) / bucket).floor() as i64;
        let mid = |b: i64| since + (b as f64 + 0.5) * bucket;
        if seconds <= RAW_RANGE_MAX {
            let mut out: BTreeMap<i64, (f64, [f64; 5], f64)> = BTreeMap::new();
            let mut q = self.db.prepare_cached("SELECT ts,w,cpu,gpu,oth,chg FROM samples WHERE ts>=? ORDER BY ts")?;
            let mut rows = q.query([(since * 1000.0) as i64])?;
            while let Some(r) = rows.next()? {
                let b = out.entry(at(r.get::<_, i64>(0)? as f64 / 1000.0)).or_default();
                b.0 += 1.0;
                for k in 0..5 {
                    b.1[k] += r.get::<_, f64>(k + 1)?;
                }
                b.2 = b.2.max(r.get(1)?);
            }
            return Ok(out
                .into_iter()
                .map(|(b, (n, v, max))| Point {
                    t: mid(b),
                    w: v[0] / n,
                    max,
                    cpu: Some(v[1] / n),
                    gpu: Some(v[2] / n),
                    oth: Some(v[3] / n),
                    chg: Some(v[4] / n),
                })
                .collect());
        }
        let mut out: BTreeMap<i64, [f64; 3]> = BTreeMap::new();
        let mut q = self.db.prepare_cached("SELECT m,wh,sec,peak FROM minutes WHERE m>=? ORDER BY m")?;
        let mut rows = q.query([(since / 60.0).floor() as i64])?;
        while let Some(r) = rows.next()? {
            let b = out.entry(at(r.get::<_, i64>(0)? as f64 * 60.0)).or_default();
            b[0] += r.get::<_, f64>(1)?;
            b[1] += r.get::<_, f64>(2)?;
            b[2] = b[2].max(r.get(3)?);
        }
        Ok(out
            .into_iter()
            .map(|(b, [wh, sec, max])| Point {
                t: mid(b),
                w: if sec > 0.0 { wh * 3600.0 / sec } else { 0.0 },
                max,
                ..Default::default()
            })
            .collect())
    }

    pub fn minutes_total_wh(&self) -> Result<f64> {
        self.db.query_row("SELECT COALESCE(SUM(wh),0) FROM minutes", [], |r| r.get(0))
    }
}
