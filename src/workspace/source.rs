use super::WorkspaceError;
use crate::common::span::{SourceId, Span};

#[derive(Debug, Clone, Copy)]
pub enum PositionEncoding {
    Utf8,
    Utf16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

pub struct Document {
    id: SourceId,
    path: String,
    text: String,
    starts: Vec<u32>,
}

impl Document {
    pub(crate) fn span(&self, range: std::ops::Range<usize>) -> Span {
        Span {
            source: self.id,
            range: crate::common::span::TextRange {
                start: range.start as u32,
                end: range.end as u32,
            },
        }
    }
    pub(super) fn new(id: SourceId, path: String, text: String) -> Result<Self, WorkspaceError> {
        u32::try_from(text.len()).map_err(|_| WorkspaceError::SourceTooLarge)?;
        let mut starts = vec![0];
        let mut bytes = text.bytes().enumerate().peekable();
        while let Some((i, b)) = bytes.next() {
            if b == b'\n' || (b == b'\r' && !matches!(bytes.peek(), Some((_, b'\n')))) {
                starts.push((i + 1) as u32);
            }
        }
        Ok(Self {
            id,
            path,
            text,
            starts,
        })
    }

    pub fn id(&self) -> SourceId {
        self.id
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn slice(&self, span: Span) -> Option<&str> {
        if span.source != self.id {
            return None;
        }
        self.text
            .get(span.range.start as usize..span.range.end as usize)
    }

    fn line(&self, index: usize) -> Option<(u32, &str)> {
        let start = *self.starts.get(index)?;
        let end = self
            .starts
            .get(index + 1)
            .map_or(self.text.len(), |&i| i as usize);
        Some((
            start,
            self.text[start as usize..end].trim_end_matches(['\r', '\n']),
        ))
    }

    /// Reject offsets inside UTF-8 characters or between the CR and LF of a line ending.
    pub fn position(&self, offset: u32, encoding: PositionEncoding) -> Option<Position> {
        let line = self.starts.partition_point(|&start| start <= offset) - 1;
        let (start, text) = self.line(line)?;
        let prefix = text.get(..(offset - start) as usize)?;
        let character = match encoding {
            PositionEncoding::Utf8 => prefix.len(),
            PositionEncoding::Utf16 => prefix.encode_utf16().count(),
        };
        Some(Position {
            line: line as u32,
            character: character as u32,
        })
    }

    pub fn offset(&self, position: Position, encoding: PositionEncoding) -> Option<u32> {
        let (start, text) = self.line(position.line as usize)?;
        let mut remaining = position.character as usize;
        match encoding {
            PositionEncoding::Utf8 => text.get(..remaining).map(|_| start + position.character),
            PositionEncoding::Utf16 => {
                for (i, c) in text.char_indices() {
                    if remaining == 0 {
                        return Some(start + i as u32);
                    }
                    remaining = remaining.checked_sub(c.len_utf16())?;
                }
                (remaining == 0).then_some(start + text.len() as u32)
            }
        }
    }
}
