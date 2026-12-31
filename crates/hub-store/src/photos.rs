//! What was read in photos, so that it is read once (ADR-0115).

use std::collections::HashMap;
use std::path::PathBuf;

use hub_core::{Dated, Taken};
use hub_traits::Stamp;

use crate::{Store, StoreError};

impl Store {
    /// When photos were taken, as far as they were read, by where they are.
    pub fn dates(&self) -> Result<HashMap<PathBuf, Dated>, StoreError> {
        self.read(|connection| {
            let mut rows = connection.prepare("SELECT path, modified, size, taken FROM photo")?;
            let rows = rows.query_map([], |row| {
                let path: String = row.get(0)?;
                let stamp = Stamp {
                    modified: row.get(1)?,
                    size: row.get::<_, i64>(2)?.cast_unsigned(),
                };
                let taken: Option<i64> = row.get(3)?;
                let taken = taken.and_then(Taken::from_number);
                Ok((path.into(), Dated { stamp, taken }))
            })?;
            rows.collect()
        })
    }

    /// Stores what was read in photos.
    pub fn keep_dates(&self, read: Vec<(PathBuf, Dated)>) {
        self.change(move |transaction| {
            let mut add = transaction.prepare(
                "INSERT OR REPLACE INTO photo (path, modified, size, taken) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (path, Dated { stamp, taken }) in &read {
                // One whose name is no text is read again each time.
                let Some(path) = path.to_str() else { continue };
                let taken = taken.map(Taken::number);
                add.execute((path, stamp.modified, stamp.size.cast_signed(), taken))?;
            }
            Ok(())
        });
    }

    /// Forgets the photos at `gone`.
    pub fn forget_dates(&self, gone: Vec<PathBuf>) {
        self.change(move |transaction| {
            let mut forget = transaction.prepare("DELETE FROM photo WHERE path = ?1")?;
            for path in gone.iter().filter_map(|path| path.to_str()) {
                forget.execute([path])?;
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_read_in_photos_is_kept_and_forgotten() {
        let store = Store::in_memory().unwrap();
        let stamp = Stamp {
            modified: 1_718_172_607,
            size: 4_000_000,
        };
        let taken = Taken::in_text("2024:06:12 06:10:07");
        let of = |path: &str, taken| (PathBuf::from(path), Dated { stamp, taken });
        store.keep_dates(vec![of("/p/Đà Lạt/a.jpg", None), of("/p/b.jpg", None)]);
        store.keep_dates(vec![of("/p/Đà Lạt/a.jpg", taken)]);
        let both = [of("/p/Đà Lạt/a.jpg", taken), of("/p/b.jpg", None)];
        assert_eq!(store.dates().unwrap(), both.into());
        store.forget_dates(vec!["/p/b.jpg".into(), "/none".into()]);
        assert_eq!(store.dates().unwrap().len(), 1);
    }
}
