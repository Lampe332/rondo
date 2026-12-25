//! The pictures of characters that are gone for good. A backup holds the database, not the card
//! pictures, so they stay in `<data>/trash` for a while: a restore of an older backup brings them
//! back. A picture belongs to an id **and** a creation time, as SQLite gives a free id again.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::params;

use super::{now, Res, Store};

const DIR: &str = "trash";
const KEEP: Duration = Duration::from_secs(30 * 86_400);
const LIMIT: u64 = 200 * 1024 * 1024;

/// Id and creation time of a character.
type Who = (i64, i64);

/// Removes what is older than `keep`, then the oldest files until `limit` bytes are left.
fn prune(dir: &Path, keep: Duration, limit: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok().filter(|m| m.is_file())?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    let now = SystemTime::now();
    let mut size = 0u64;
    for (at, len, path) in files {
        size = size.saturating_add(len);
        if size > limit || now.duration_since(at).is_ok_and(|age| age > keep) {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Store {
    /// The two pictures of a character: where they are shown from and where they are kept.
    fn pictures(&self, (id, created_at): Who) -> [(PathBuf, PathBuf); 2] {
        let kept = |ext: &str| self.dir.join(DIR).join(format!("{id}-{created_at}.{ext}"));
        [(self.png_path(id), kept("png")), (self.avatar_path(id), kept("avatar"))]
    }

    /// Moves the pictures of a character that is gone out of the way. A picture that cannot be
    /// moved (held open) stays where it is.
    pub(super) fn trash_pictures(&self, who: Who) {
        let _ = std::fs::remove_file(self.thumb_path(who.0));
        for (shown, kept) in self.pictures(who) {
            if !shown.exists() {
                continue;
            }
            // Its time in the trash counts from now, not from the import.
            if let Ok(f) = std::fs::File::options().write(true).open(&shown) {
                let _ = f.set_modified(SystemTime::now());
            }
            let moved = std::fs::create_dir_all(self.dir.join(DIR)).and_then(|()| std::fs::rename(&shown, &kept));
            if let Err(e) = moved {
                eprintln!("picture of a deleted character not moved: {e}");
            }
        }
    }

    pub(super) fn prune_trash(&self) {
        prune(&self.dir.join(DIR), KEEP, LIMIT);
    }

    pub(super) fn character_ids(conn: &rusqlite::Connection) -> Res<Vec<Who>> {
        Ok(conn.prepare("SELECT id, created_at FROM characters")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }

    /// After a restore: `before` are the characters the database had until then. The pictures of
    /// those that are not in it any more go to the trash, the characters that came back get
    /// theirs from there. A character never gets the picture of another one.
    pub(super) fn sort_pictures(&mut self, before: &[Who]) -> Res<()> {
        let restored = Self::character_ids(&self.conn)?;
        let known: HashSet<Who> = before.iter().copied().collect();
        let here: HashSet<Who> = restored.iter().copied().collect();
        for &who in before.iter().filter(|w| !here.contains(w)) {
            self.trash_pictures(who);
        }
        for &who in restored.iter().filter(|w| !known.contains(w)) {
            let id = who.0;
            // Whatever still lies there belongs to nobody known.
            self.trash_pictures((id, 0));
            let mut foreign = [false; 2];
            for ((shown, kept), foreign) in self.pictures(who).into_iter().zip(&mut foreign) {
                *foreign = shown.exists();
                if !*foreign && kept.exists() {
                    if let Err(e) = std::fs::rename(&kept, &shown) {
                        eprintln!("picture of a restored character not brought back: {e}");
                    }
                }
            }
            // A new revision: browsers keep the picture they had under this id and revision.
            self.conn.execute(
                "UPDATE characters SET has_png = has_png AND NOT ?2, avatar_mime = CASE WHEN ?3 THEN NULL ELSE avatar_mime END,
                     avatar_rev = MAX(avatar_rev + 1, ?4), thumb_rev = NULL WHERE id = ?1",
                params![id, foreign[0], foreign[1], now()],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{sample, temp_store};
    use super::*;
    use crate::backup::{Reason, DIR as BACKUPS};

    fn add(s: &mut Store, name: &str, png: &[u8], created_at: i64) -> i64 {
        let id = s.add_character(&sample(&format!(r#"{{"name":"{name}"}}"#)), Some(png)).unwrap().id;
        s.conn.execute("UPDATE characters SET created_at = ?2 WHERE id = ?1", params![id, created_at]).unwrap();
        id
    }

    fn shown(s: &Store, id: i64) -> Option<Vec<u8>> {
        s.avatar(id).unwrap().and_then(|(path, _)| std::fs::read(path).ok())
    }

    /// Mara is deleted, the app starts again and Theo gets her id: the backup brings her back
    /// with her own pictures, and going back to Theo brings his.
    #[test]
    fn a_restored_character_gets_its_own_picture_back() {
        let (mut s, dir) = temp_store();
        let mara = add(&mut s, "Mara", b"mara png", 100);
        s.set_avatar(mara, Some((b"mara photo", "image/jpeg"))).unwrap();
        let (with_mara, _) = s.backup(Reason::Manual).unwrap();
        assert!(s.set_deleted(mara, true).unwrap());
        drop(s);

        let mut s = Store::open(&dir).unwrap();
        assert!(!s.png_path(mara).exists() && !s.avatar_path(mara).exists());
        let theo = add(&mut s, "Theo", b"theo png", 200);
        assert_eq!(theo, mara, "the free id is given again");
        let (with_theo, _) = s.backup(Reason::Manual).unwrap();

        s.restore_from(&dir.join(BACKUPS).join(&with_mara.name)).unwrap();
        assert_eq!(s.character(mara).unwrap().unwrap().info.name, "Mara");
        assert_eq!(shown(&s, mara).as_deref(), Some(&b"mara photo"[..]));
        assert_eq!(std::fs::read(s.png_path(mara)).unwrap(), b"mara png");
        assert_eq!(s.thumbs_missing().unwrap(), vec![mara], "its small picture is made anew");

        s.restore_from(&dir.join(BACKUPS).join(&with_theo.name)).unwrap();
        assert_eq!(shown(&s, theo).as_deref(), Some(&b"theo png"[..]));
        assert!(!s.avatar_path(theo).exists());
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Without a kept picture (the trash was emptied) there is none, never someone else's.
    #[test]
    fn a_restored_character_never_shows_the_picture_of_another() {
        let (mut s, dir) = temp_store();
        let mara = add(&mut s, "Mara", b"mara png", 100);
        let (with_mara, _) = s.backup(Reason::Manual).unwrap();
        s.set_deleted(mara, true).unwrap();
        drop(s);
        let mut s = Store::open(&dir).unwrap();
        std::fs::remove_dir_all(dir.join(DIR)).unwrap();
        assert_eq!(add(&mut s, "Theo", b"theo png", 200), mara);
        s.restore_from(&dir.join(BACKUPS).join(&with_mara.name)).unwrap();
        assert_eq!(s.character(mara).unwrap().unwrap().info.name, "Mara");
        assert_eq!(shown(&s, mara), None);
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_trash_has_an_age_and_a_size_limit() {
        let (s, dir) = temp_store();
        let trash = dir.join(DIR);
        std::fs::create_dir_all(&trash).unwrap();
        for (name, days) in [("1-1.png", 1), ("2-1.png", 2), ("3-1.png", 3), ("4-1.png", 31)] {
            let path = trash.join(name);
            std::fs::write(&path, [0; 10]).unwrap();
            let at = SystemTime::now() - Duration::from_secs(days * 86_400);
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
        }
        let left = || {
            let mut names: Vec<_> = std::fs::read_dir(&trash).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        };
        s.prune_trash();
        assert_eq!(left(), ["1-1.png", "2-1.png", "3-1.png"]);
        prune(&trash, KEEP, 25);
        assert_eq!(left(), ["1-1.png", "2-1.png"]);
        drop(s);
        let _ = std::fs::remove_dir_all(dir);
    }
}
