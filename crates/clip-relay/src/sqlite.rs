//! Penyimpanan SQLite: antrean dan daftar perangkat bertahan walaupun relay dinyalakan ulang.

use std::path::Path;

use clip_core::auth::Acl;
use clip_core::ids::{BlobId, DeviceId, ListVersion, Time};
use clip_core::keys::SignPk;
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::store::{Blob, Group, Member, NewItem, Pushed, Result, Store, StoreError};

pub struct SqliteStore {
    db: Connection,
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError(e.to_string())
    }
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS grup (
    id        BLOB PRIMARY KEY,
    kunci_mac BLOB NOT NULL,
    versi_acl INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS anggota (
    perangkat BLOB PRIMARY KEY,
    grup      BLOB NOT NULL,
    kunci     BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS daftar (
    grup   BLOB PRIMARY KEY,
    versi  INTEGER NOT NULL,
    amplop BLOB NOT NULL
);
-- AUTOINCREMENT: nomor yang sudah di-ack tidak pernah dipakai lagi.
CREATE TABLE IF NOT EXISTS antrean (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    perangkat BLOB NOT NULL,
    habis     INTEGER NOT NULL,
    amplop    BLOB NOT NULL
);
CREATE INDEX IF NOT EXISTS antrean_perangkat ON antrean (perangkat, id);
CREATE TABLE IF NOT EXISTS blob (
    id      BLOB PRIMARY KEY,
    grup    BLOB NOT NULL,
    ukuran  INTEGER NOT NULL,
    habis   INTEGER NOT NULL,
    diklaim INTEGER NOT NULL
) WITHOUT ROWID;
";

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        // Item yang sudah dijawab "diterima" harus selamat walaupun listrik mati.
        db.pragma_update(None, "synchronous", "FULL")?;
        db.execute_batch(SCHEMA)?;
        Ok(SqliteStore { db })
    }
}

/// SQLite hanya punya angka bertanda. Yang tidak muat dibulatkan ke angka terbesar.
fn int(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn blob_row(row: &Row<'_>) -> rusqlite::Result<Blob> {
    Ok(Blob {
        group: DeviceId(row.get("grup")?),
        size: row.get("ukuran")?,
        expires: Time(row.get("habis")?),
        claimed: row.get("diklaim")?,
    })
}

impl Store for SqliteStore {
    fn member(&self, device: &DeviceId) -> Result<Option<Member>> {
        let row = |r: &Row<'_>| Ok(Member { device: *device, group: DeviceId(r.get(0)?), sign_pk: SignPk(r.get(1)?) });
        let sql = "SELECT grup, kunci FROM anggota WHERE perangkat = ?1";
        Ok(self.db.query_row(sql, [&device.0], row).optional()?)
    }

    fn group(&self, group: &DeviceId) -> Result<Option<Group>> {
        let row = |r: &Row<'_>| Ok(Group { mac_pk: SignPk(r.get(0)?), acl_version: ListVersion(r.get(1)?) });
        let sql = "SELECT kunci_mac, versi_acl FROM grup WHERE id = ?1";
        Ok(self.db.query_row(sql, [&group.0], row).optional()?)
    }

    fn put_acl(&mut self, mac_pk: SignPk, acl: &Acl) -> Result<bool> {
        let tx = self.db.transaction()?;
        for (device, _) in &acl.members {
            let sql = "SELECT EXISTS (SELECT 1 FROM anggota WHERE perangkat = ?1 AND grup != ?2)";
            if tx.query_row(sql, [&device.0, &acl.mac.0], |r| r.get(0))? {
                return Ok(false);
            }
        }
        tx.execute("DELETE FROM anggota WHERE grup = ?1", [&acl.mac.0])?;
        for (device, key) in &acl.members {
            tx.execute(
                "INSERT INTO anggota (perangkat, grup, kunci) VALUES (?1, ?2, ?3)",
                [&device.0[..], &acl.mac.0, &key.0],
            )?;
        }
        tx.execute("DELETE FROM antrean WHERE perangkat NOT IN (SELECT perangkat FROM anggota)", [])?;
        tx.execute(
            "INSERT OR REPLACE INTO grup (id, kunci_mac, versi_acl) VALUES (?1, ?2, ?3)",
            params![acl.mac.0, mac_pk.0, int(acl.version.0)],
        )?;
        tx.commit()?;
        Ok(true)
    }

    fn list_version(&self, group: &DeviceId) -> Result<ListVersion> {
        let sql = "SELECT versi FROM daftar WHERE grup = ?1";
        let version: Option<u64> = self.db.query_row(sql, [&group.0], |r| r.get(0)).optional()?;
        Ok(ListVersion(version.unwrap_or(0)))
    }

    fn list(&self, group: &DeviceId) -> Result<Option<Vec<u8>>> {
        Ok(self.db.query_row("SELECT amplop FROM daftar WHERE grup = ?1", [&group.0], |r| r.get(0)).optional()?)
    }

    fn put_list(&mut self, group: &DeviceId, version: ListVersion, raw: &[u8]) -> Result<bool> {
        // Syaratnya ada di dalam satu perintah, jadi dua unggahan serentak tidak bisa saling mendahului.
        let sql = "INSERT INTO daftar (grup, versi, amplop) VALUES (?1, ?2, ?3)
                   ON CONFLICT (grup) DO UPDATE SET versi = excluded.versi, amplop = excluded.amplop
                   WHERE excluded.versi > daftar.versi";
        Ok(self.db.execute(sql, params![group.0, int(version.0), raw])? == 1)
    }

    fn push(&mut self, item: &NewItem) -> Result<Pushed> {
        let tx = self.db.transaction()?;
        if let Some((id, expires)) = &item.blob {
            let sql = "SELECT EXISTS (SELECT 1 FROM blob WHERE id = ?1 AND grup = ?2 AND habis > ?3)";
            if !tx.query_row(sql, params![id.0, item.group.0, int(item.now.0)], |r| r.get(0))? {
                return Ok(Pushed::BlobGone);
            }
            tx.execute(
                "UPDATE blob SET diklaim = 1, habis = ?2 WHERE id = ?1 AND diklaim = 0",
                params![id.0, int(expires.0)],
            )?;
        }
        let (mut known, mut full) = (0, 0);
        for device in &item.to {
            let sql = "SELECT EXISTS (SELECT 1 FROM anggota WHERE perangkat = ?1 AND grup = ?2)";
            if !tx.query_row(sql, [&device.0, &item.group.0], |r| r.get(0))? {
                continue;
            }
            known += 1;
            let sql = "SELECT COUNT(*) FROM antrean WHERE perangkat = ?1 AND habis > ?2";
            let len: usize = tx.query_row(sql, params![device.0, int(item.now.0)], |r| r.get(0))?;
            if len >= item.max_queue {
                full += 1;
                continue;
            }
            tx.execute(
                "INSERT INTO antrean (perangkat, habis, amplop) VALUES (?1, ?2, ?3)",
                params![device.0, int(item.expires.0), item.raw],
            )?;
        }
        if full > 0 && full == known {
            return Ok(Pushed::AllFull);
        }
        tx.commit()?;
        Ok(Pushed::Queued { full })
    }

    fn oldest(&self, device: &DeviceId, now: Time) -> Result<Option<(u64, Vec<u8>)>> {
        let sql = "SELECT id, amplop FROM antrean WHERE perangkat = ?1 AND habis > ?2 ORDER BY id LIMIT 1";
        Ok(self.db.query_row(sql, params![device.0, int(now.0)], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    fn ack(&mut self, device: &DeviceId, id: u64) -> Result<()> {
        self.db.execute("DELETE FROM antrean WHERE id = ?1 AND perangkat = ?2", params![int(id), device.0])?;
        Ok(())
    }

    fn blob(&self, id: &BlobId, now: Time) -> Result<Option<Blob>> {
        let sql = "SELECT grup, ukuran, habis, diklaim FROM blob WHERE id = ?1 AND habis > ?2";
        Ok(self.db.query_row(sql, params![id.0, int(now.0)], blob_row).optional()?)
    }

    fn blob_usage(&self, group: &DeviceId) -> Result<u64> {
        let sql = "SELECT COALESCE(SUM(ukuran), 0) FROM blob WHERE grup = ?1";
        Ok(self.db.query_row(sql, [&group.0], |r| r.get(0))?)
    }

    fn add_blob(&mut self, id: &BlobId, blob: &Blob) -> Result<()> {
        self.db.execute(
            "INSERT INTO blob (id, grup, ukuran, habis, diklaim) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id.0, blob.group.0, int(blob.size), int(blob.expires.0), blob.claimed],
        )?;
        Ok(())
    }

    fn all_blobs(&self) -> Result<Vec<BlobId>> {
        let mut stmt = self.db.prepare("SELECT id FROM blob")?;
        let ids = stmt.query_map([], |r| r.get(0).map(BlobId))?;
        Ok(ids.collect::<rusqlite::Result<_>>()?)
    }

    fn expire(&mut self, now: Time) -> Result<Vec<BlobId>> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM antrean WHERE habis <= ?1", [int(now.0)])?;
        let dead = {
            let mut stmt = tx.prepare("DELETE FROM blob WHERE habis <= ?1 RETURNING id")?;
            let ids = stmt.query_map([int(now.0)], |r| r.get(0).map(BlobId))?;
            ids.collect::<rusqlite::Result<_>>()?
        };
        tx.commit()?;
        Ok(dead)
    }
}
