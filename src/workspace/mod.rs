//! Hosts supply logical paths and UTF-8 documents, independent of storage.
mod source;
use crate::common::span::{FileId, SourceId};
pub use source::{Document, Position, PositionEncoding};
use std::collections::HashMap;

#[derive(Debug, PartialEq, Eq)]
pub enum WorkspaceError {
    MissingFile,
    DuplicatePath,
    SourceTooLarge,
    IdExhausted,
}

#[derive(Default)]
pub struct Workspace {
    paths: HashMap<String, FileId>,
    documents: HashMap<FileId, Document>,
    next: u32,
}

impl Workspace {
    /// The host supplies a canonical workspace-relative path.
    pub fn add_file(&mut self, path: &str, text: String) -> Result<FileId, WorkspaceError> {
        if self.paths.contains_key(path) {
            return Err(WorkspaceError::DuplicatePath);
        }
        let file = FileId(self.next);
        let document = Document::new(SourceId { file, revision: 0 }, path.to_owned(), text)?;
        self.next = self
            .next
            .checked_add(1)
            .ok_or(WorkspaceError::IdExhausted)?;
        self.documents.insert(file, document);
        self.paths.insert(path.to_owned(), file);
        Ok(file)
    }

    pub fn update_file(&mut self, file: FileId, text: String) -> Result<(), WorkspaceError> {
        let doc = self
            .documents
            .get_mut(&file)
            .ok_or(WorkspaceError::MissingFile)?;
        let revision = doc
            .id()
            .revision
            .checked_add(1)
            .ok_or(WorkspaceError::IdExhausted)?;
        *doc = Document::new(SourceId { file, revision }, doc.path().to_owned(), text)?;
        Ok(())
    }

    pub fn remove_file(&mut self, file: FileId) -> Option<Document> {
        let doc = self.documents.remove(&file)?;
        self.paths.remove(doc.path());
        Some(doc)
    }

    pub fn document(&self, file: FileId) -> Option<&Document> {
        self.documents.get(&file)
    }
    pub fn lookup(&self, path: &str) -> Option<FileId> {
        self.paths.get(path).copied()
    }
}
