//! Where uploaded files live (D-15). Everything goes through [`Storage`], so an
//! object store can replace the local volume later.

use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use bytes::Bytes;
use time::OffsetDateTime;
use uuid::Uuid;

/// A file as [`Storage::list`] reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFile {
    /// Relative path, as [`Storage::get`] takes it.
    pub path: String,
    /// When the file was last written.
    pub modified: OffsetDateTime,
}

/// A key-value store for files, addressed by a relative path such as
/// `originals/ab/abcd….jpg`.
#[async_trait]
pub trait Storage: Send + Sync {
    /// Store `bytes` under `rel`, replacing any file already there. A reader
    /// never sees a half-written file.
    ///
    /// # Errors
    /// Fails when `rel` is not a plain relative path or the write fails.
    async fn put(&self, rel: &str, bytes: Bytes) -> Result<()>;

    /// Read the file stored under `rel`.
    ///
    /// # Errors
    /// Fails when `rel` is not a plain relative path or the file is missing.
    async fn get(&self, rel: &str) -> Result<Bytes>;

    /// Remove the file stored under `rel`. A file that is already gone is not
    /// an error, so a retried cleanup succeeds.
    ///
    /// # Errors
    /// Fails when `rel` is not a plain relative path or the removal fails.
    async fn delete(&self, rel: &str) -> Result<()>;

    /// When the file under `rel` was last written, or `None` when it is gone.
    ///
    /// # Errors
    /// Fails when `rel` is not a plain relative path or the lookup fails.
    async fn modified(&self, rel: &str) -> Result<Option<OffsetDateTime>>;

    /// Every file stored under the directory `prefix`, at any depth. A prefix
    /// that holds nothing yields an empty list.
    ///
    /// # Errors
    /// Fails when `prefix` is not a plain relative path or the listing fails.
    async fn list(&self, prefix: &str) -> Result<Vec<StoredFile>>;
}

/// Files on a local directory. Caddy serves its `public/` subdirectory at
/// `/media/`; `originals/` is never exposed.
#[derive(Debug, Clone)]
pub struct LocalStorage {
    root: PathBuf,
}

impl LocalStorage {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn resolve(&self, rel: &str) -> Result<PathBuf> {
        let path = Path::new(rel);
        let plain = path.components().count() > 0
            && path
                .components()
                .all(|component| matches!(component, Component::Normal(_)));
        if !plain {
            bail!("storage path {rel:?} must be relative and stay inside the media directory");
        }
        Ok(self.root.join(path))
    }
}

/// The name of the file [`LocalStorage`] writes before it renames it.
fn temp_name(id: Uuid) -> String {
    format!(".{id}.tmp")
}

/// Whether `path` names such a temporary file, exactly as [`temp_name`] makes
/// it. One that a crash left behind is for the orphan sweep to delete.
pub(crate) fn is_temp_file(path: &str) -> bool {
    path.rsplit('/').next().is_some_and(|name| {
        name.strip_prefix('.')
            .and_then(|rest| rest.strip_suffix(".tmp"))
            .and_then(|id| Uuid::parse_str(id).ok())
            .is_some_and(|id| temp_name(id) == name)
    })
}

/// Run `write`, which fills `temp`, then move it to `path`. When either step
/// fails, `temp` is removed: a partial upload still carries its metadata.
async fn move_into_place(
    temp: &Path,
    path: &Path,
    write: impl Future<Output = std::io::Result<()>> + Send,
) -> Result<()> {
    let moved = match write.await {
        Ok(()) => tokio::fs::rename(temp, path)
            .await
            .with_context(|| format!("moving into {}", path.display())),
        Err(error) => Err(error).with_context(|| format!("writing {}", temp.display())),
    };
    if moved.is_err() {
        let _ = tokio::fs::remove_file(temp).await;
    }
    moved
}

#[async_trait]
impl Storage for LocalStorage {
    async fn put(&self, rel: &str, bytes: Bytes) -> Result<()> {
        let path = self.resolve(rel)?;
        let dir = path.parent().context("storage path has a parent")?;
        tokio::fs::create_dir_all(dir)
            .await
            .with_context(|| format!("creating {}", dir.display()))?;
        // Write beside the target and rename, so the file appears whole.
        let temp = dir.join(temp_name(Uuid::new_v4()));
        move_into_place(&temp, &path, tokio::fs::write(&temp, &bytes)).await
    }

    async fn get(&self, rel: &str) -> Result<Bytes> {
        let path = self.resolve(rel)?;
        let bytes = tokio::fs::read(&path)
            .await
            .with_context(|| format!("reading {}", path.display()))?;
        Ok(Bytes::from(bytes))
    }

    async fn delete(&self, rel: &str) -> Result<()> {
        let path = self.resolve(rel)?;
        match tokio::fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error).with_context(|| format!("removing {}", path.display())),
        }
    }

    async fn modified(&self, rel: &str) -> Result<Option<OffsetDateTime>> {
        let path = self.resolve(rel)?;
        match tokio::fs::metadata(&path).await {
            Ok(meta) => Ok(Some(meta.modified()?.into())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
        }
    }

    async fn list(&self, prefix: &str) -> Result<Vec<StoredFile>> {
        let start = self.resolve(prefix)?;
        let mut files = Vec::new();
        let mut pending = vec![(start, prefix.trim_end_matches('/').to_owned())];
        while let Some((dir, rel)) = pending.pop() {
            let mut entries = match tokio::fs::read_dir(&dir).await {
                Ok(entries) => entries,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(error).with_context(|| format!("listing {}", dir.display()));
                }
            };
            while let Some(entry) = entries
                .next_entry()
                .await
                .with_context(|| format!("listing {}", dir.display()))?
            {
                let Ok(name) = entry.file_name().into_string() else {
                    continue;
                };
                let rel = format!("{rel}/{name}");
                let kind = entry.file_type().await?;
                if kind.is_dir() {
                    pending.push((entry.path(), rel));
                } else if kind.is_file() {
                    let modified = entry.metadata().await?.modified()?;
                    files.push(StoredFile {
                        path: rel,
                        modified: modified.into(),
                    });
                }
            }
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storage() -> LocalStorage {
        LocalStorage::new(std::env::temp_dir().join(format!("pranata-storage-{}", Uuid::new_v4())))
    }

    #[tokio::test]
    async fn put_then_get_round_trips_and_replaces() {
        let storage = storage();
        storage
            .put("a/b/c.bin", Bytes::from_static(b"one"))
            .await
            .unwrap();
        storage
            .put("a/b/c.bin", Bytes::from_static(b"two"))
            .await
            .unwrap();
        assert_eq!(
            storage.get("a/b/c.bin").await.unwrap(),
            Bytes::from_static(b"two")
        );
        let leftovers = std::fs::read_dir(storage.root.join("a/b")).unwrap().count();
        assert_eq!(leftovers, 1, "no temp file may remain");
    }

    #[tokio::test]
    async fn a_failed_write_leaves_no_temp_file() {
        let storage = storage();
        std::fs::create_dir_all(&storage.root).unwrap();
        let temp = storage.root.join(temp_name(Uuid::new_v4()));
        let path = storage.root.join("photo.jpg");
        // As a full disk would: part of the bytes arrive, then the write fails.
        let partial = async {
            tokio::fs::write(&temp, b"half a ph").await?;
            Err(std::io::ErrorKind::StorageFull.into())
        };
        assert!(move_into_place(&temp, &path, partial).await.is_err());
        assert!(!temp.exists(), "the partial file must be removed");
        assert!(!path.exists());
    }

    #[test]
    fn only_a_temp_name_of_our_own_is_a_temp_file() {
        let ours = temp_name(Uuid::new_v4());
        assert!(is_temp_file(&format!("originals/ab/{ours}")));
        assert!(is_temp_file(&ours));
        for other in [
            ".notes.tmp",
            ".3f2b8c1e9a4d4f6bb0c2d5e7f8a9b0c1.tmp",
            ".3F2B8C1E-9A4D-4F6B-B0C2-D5E7F8A9B0C1.tmp",
            "3f2b8c1e-9a4d-4f6b-b0c2-d5e7f8a9b0c1.tmp",
            ".3f2b8c1e-9a4d-4f6b-b0c2-d5e7f8a9b0c1.jpg",
        ] {
            assert!(!is_temp_file(&format!("originals/ab/{other}")), "{other}");
        }
    }

    #[tokio::test]
    async fn delete_removes_the_file_and_tolerates_a_missing_one() {
        let storage = storage();
        storage
            .put("a/b.bin", Bytes::from_static(b"x"))
            .await
            .unwrap();
        storage.delete("a/b.bin").await.unwrap();
        assert!(storage.get("a/b.bin").await.is_err());
        storage.delete("a/b.bin").await.unwrap();
    }

    #[tokio::test]
    async fn paths_cannot_leave_the_root() {
        let storage = storage();
        for rel in ["../x", "/etc/passwd", "a/../../x", "", "."] {
            assert!(storage.put(rel, Bytes::new()).await.is_err(), "{rel:?}");
            assert!(storage.get(rel).await.is_err(), "{rel:?}");
            assert!(storage.delete(rel).await.is_err(), "{rel:?}");
        }
    }

    #[tokio::test]
    async fn list_walks_a_prefix_and_reports_modification_times() {
        let storage = storage();
        for rel in ["a/x/1.bin", "a/2.bin", "b/3.bin"] {
            storage.put(rel, Bytes::from_static(b"x")).await.unwrap();
        }
        let listed = storage.list("a").await.unwrap();
        let paths: Vec<&str> = listed.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["a/2.bin", "a/x/1.bin"]);
        let age = OffsetDateTime::now_utc() - listed[0].modified;
        assert!(age.whole_seconds().abs() < 60);
        assert_eq!(storage.list("missing").await.unwrap(), []);
        assert!(storage.list("../a").await.is_err());
    }

    #[tokio::test]
    async fn missing_files_are_errors() {
        assert!(storage().get("nope.bin").await.is_err());
    }
}
