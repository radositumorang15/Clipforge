use crate::models::{
    BrandKit, ExportMetadata, ProjectThumbnailManifest, ThumbnailDocument, ThumbnailTemplate,
};
use crate::templates::{validate_document, validate_template};
use chrono::Utc;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("revision conflict: expected {expected}, current {current}")]
    RevisionConflict { expected: u64, current: u64 },
    #[error("validation error: {0}")]
    Validation(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub struct ThumbnailStorage {
    work_dir: PathBuf,
}

impl ThumbnailStorage {
    pub fn new(work_dir: impl Into<PathBuf>) -> Self {
        Self {
            work_dir: work_dir.into(),
        }
    }

    pub fn project_root(&self, project_id: &str) -> PathBuf {
        let safe_id = sanitize_id(project_id);
        self.work_dir
            .join("projects")
            .join(safe_id)
            .join("thumbnails")
    }

    pub fn documents_dir(&self, project_id: &str) -> PathBuf {
        self.project_root(project_id).join("documents")
    }

    pub fn candidates_dir(&self, project_id: &str) -> PathBuf {
        self.project_root(project_id).join("candidates")
    }

    pub fn previews_dir(&self, project_id: &str) -> PathBuf {
        self.project_root(project_id).join("previews")
    }

    pub fn exports_dir(&self, project_id: &str) -> PathBuf {
        self.project_root(project_id).join("exports")
    }

    pub fn manifest_path(&self, project_id: &str) -> PathBuf {
        self.project_root(project_id).join("manifest.json")
    }

    pub async fn ensure_dirs(&self, project_id: &str) -> Result<(), StorageError> {
        tokio::fs::create_dir_all(self.documents_dir(project_id)).await?;
        tokio::fs::create_dir_all(self.candidates_dir(project_id)).await?;
        tokio::fs::create_dir_all(self.previews_dir(project_id)).await?;
        tokio::fs::create_dir_all(self.exports_dir(project_id)).await?;
        Ok(())
    }

    pub async fn load_manifest(
        &self,
        project_id: &str,
    ) -> Result<ProjectThumbnailManifest, StorageError> {
        let path = self.manifest_path(project_id);
        if !path.exists() {
            return Ok(ProjectThumbnailManifest {
                project_id: project_id.to_string(),
                ..Default::default()
            });
        }
        let bytes = tokio::fs::read(&path).await?;
        let mut manifest: ProjectThumbnailManifest = serde_json::from_slice(&bytes)?;
        if manifest.project_id.is_empty() {
            manifest.project_id = project_id.to_string();
        }
        Ok(manifest)
    }

    pub async fn save_manifest(
        &self,
        project_id: &str,
        manifest: &ProjectThumbnailManifest,
    ) -> Result<(), StorageError> {
        self.ensure_dirs(project_id).await?;
        let path = self.manifest_path(project_id);
        let json = serde_json::to_vec_pretty(manifest)?;
        atomic_write(&path, &json).await?;
        Ok(())
    }

    pub async fn load_document(
        &self,
        project_id: &str,
        document_id: &str,
    ) -> Result<ThumbnailDocument, StorageError> {
        let path = self
            .documents_dir(project_id)
            .join(format!("{}.json", sanitize_id(document_id)));
        if !path.exists() {
            return Err(StorageError::NotFound(format!(
                "Thumbnail document not found: {document_id}"
            )));
        }
        let bytes = tokio::fs::read(&path).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn load_active_document(
        &self,
        project_id: &str,
    ) -> Result<Option<ThumbnailDocument>, StorageError> {
        let manifest = self.load_manifest(project_id).await?;
        let Some(active_id) = manifest.active_document_id else {
            return Ok(None);
        };
        match self.load_document(project_id, &active_id).await {
            Ok(doc) => Ok(Some(doc)),
            Err(StorageError::NotFound(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Save document with optimistic concurrency revision check (PRD §37.5).
    pub async fn save_document(
        &self,
        mut doc: ThumbnailDocument,
        expected_revision: u64,
        set_as_active: bool,
    ) -> Result<ThumbnailDocument, StorageError> {
        validate_document(&doc).map_err(StorageError::Validation)?;
        let project_id = doc.project_id.clone();
        self.ensure_dirs(&project_id).await?;

        let doc_path = self
            .documents_dir(&project_id)
            .join(format!("{}.json", sanitize_id(&doc.document_id)));

        if doc_path.exists() {
            let existing = self.load_document(&project_id, &doc.document_id).await?;
            if existing.revision != expected_revision {
                return Err(StorageError::RevisionConflict {
                    expected: expected_revision,
                    current: existing.revision,
                });
            }
            doc.revision = existing.revision + 1;
        } else {
            doc.revision = expected_revision.max(1);
        }
        doc.updated_at = Utc::now();
        if set_as_active {
            doc.is_active = true;
        }

        let json = serde_json::to_vec_pretty(&doc)?;
        atomic_write(&doc_path, &json).await?;

        let mut manifest = self.load_manifest(&project_id).await?;
        if !manifest.saved_documents.contains(&doc.document_id) {
            manifest.saved_documents.push(doc.document_id.clone());
        }
        if set_as_active {
            manifest.active_document_id = Some(doc.document_id.clone());
        }
        self.save_manifest(&project_id, &manifest).await?;

        Ok(doc)
    }

    pub async fn save_custom_template(
        &self,
        project_id: &str,
        tpl: ThumbnailTemplate,
    ) -> Result<ThumbnailTemplate, StorageError> {
        validate_template(&tpl).map_err(StorageError::Validation)?;
        let mut manifest = self.load_manifest(project_id).await?;
        manifest.custom_templates.retain(|t| t.id != tpl.id);
        manifest.custom_templates.push(tpl.clone());
        self.save_manifest(project_id, &manifest).await?;
        Ok(tpl)
    }

    pub async fn save_brand_kit(
        &self,
        project_id: &str,
        kit: BrandKit,
    ) -> Result<BrandKit, StorageError> {
        let mut manifest = self.load_manifest(project_id).await?;
        manifest.brand_kit = Some(kit.clone());
        self.save_manifest(project_id, &manifest).await?;
        Ok(kit)
    }

    pub async fn record_export(
        &self,
        project_id: &str,
        meta: ExportMetadata,
        set_as_active: bool,
    ) -> Result<(), StorageError> {
        let mut manifest = self.load_manifest(project_id).await?;
        if set_as_active {
            manifest.active_document_id = Some(meta.document_id.clone());
            manifest.active_export_path = Some(meta.file_path.clone());
            manifest.active_export_url = Some(meta.download_url.clone());
        }
        manifest.exports.push(meta);
        self.save_manifest(project_id, &manifest).await?;
        Ok(())
    }

    /// Clean up old preview/candidate files under budget without ever deleting saved documents or exports (PRD §40.4).
    pub async fn prune_previews_under_budget(
        &self,
        project_id: &str,
        max_preview_files: usize,
    ) -> Result<usize, StorageError> {
        let previews_dir = self.previews_dir(project_id);
        if !previews_dir.exists() {
            return Ok(0);
        }
        let mut entries = Vec::new();
        let mut rd = tokio::fs::read_dir(&previews_dir).await?;
        while let Some(ent) = rd.next_entry().await? {
            if let Ok(meta) = ent.metadata().await
                && meta.is_file()
            {
                let modified = meta.modified().ok();
                entries.push((ent.path(), modified));
            }
        }
        if entries.len() <= max_preview_files {
            return Ok(0);
        }
        entries.sort_by_key(|(_, m)| *m);
        let to_remove = entries.len() - max_preview_files;
        let mut removed = 0;
        for (path, _) in entries.into_iter().take(to_remove) {
            if tokio::fs::remove_file(path).await.is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }
}

pub fn sanitize_id(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub async fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let tmp = path.with_extension("tmp");
    tokio::fs::write(&tmp, bytes).await?;
    tokio::fs::rename(&tmp, path).await?;
    Ok(())
}
