//! Sharing a chunk between short neighbouring sections.

use std::ops::Range;

/// A part of the body that becomes a chunk, alone or with its neighbours.
#[derive(Debug)]
pub(super) struct Piece {
    /// From the indentation of the first line to the end of the text.
    pub(super) range: Range<usize>,
    /// Where the text begins, after that indentation.
    pub(super) text_start: usize,
    pub(super) heading_path: Vec<String>,
    /// How many titles of the first section's path come from headings above its own.
    pub(super) parent_titles: usize,
    /// Pieces of a section that was cut are never merged.
    pub(super) is_whole_section: bool,
}

/// The number of characters that a chunk should have at least, and may have at most.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    pub(super) min_chars: usize,
    pub(super) max_chars: usize,
}

/// Merges neighbouring pieces shorter than the minimum, those sharing the most headings first.
pub(super) fn merge_small(body: &str, mut pieces: Vec<Piece>, limits: Limits) -> Vec<Piece> {
    let deepest: usize = pieces
        .iter()
        .map(|piece: &Piece| -> usize { piece.heading_path.len() })
        .max()
        .unwrap_or_default();
    let is_short = |piece: &Piece| -> bool {
        body[piece.text_start..piece.range.end].chars().count() < limits.min_chars
    };
    for shared in (0..=deepest).rev() {
        let can_join = |first: &Piece, next: &Piece| -> bool {
            can_merge(body, first, next, limits) && common_len(first, next) >= shared
        };
        // Short pieces take in the ones after them until they are long enough.
        pieces = join_neighbours(pieces, |first: &Piece, next: &Piece| -> bool {
            is_short(first) && can_join(first, next)
        });
        // What is still short goes to the piece before it.
        pieces = join_neighbours(pieces, |first: &Piece, next: &Piece| -> bool {
            is_short(next) && can_join(first, next)
        });
    }
    pieces
}

/// Appends each piece to the one before it when `joins` allows that, in a single pass, so
/// a joined piece can take in the next one too.
fn join_neighbours(pieces: Vec<Piece>, joins: impl Fn(&Piece, &Piece) -> bool) -> Vec<Piece> {
    let mut joined: Vec<Piece> = Vec::new();
    for next in pieces {
        match joined.last_mut() {
            Some(first) if joins(first, &next) => {
                first.heading_path.truncate(common_len(first, &next));
                first.range.end = next.range.end;
            }
            _ => joined.push(next),
        }
    }
    joined
}

/// Whether the two fit in one chunk that loses no heading: a heading above the first piece
/// is in neither text, so it has to be on the common path.
fn can_merge(body: &str, first: &Piece, next: &Piece, limits: Limits) -> bool {
    first.is_whole_section
        && next.is_whole_section
        && first.parent_titles <= common_len(first, next)
        && body[first.text_start..next.range.end].chars().count() <= limits.max_chars
}

/// The number of headings, from the outermost, that both pieces are under.
fn common_len(first: &Piece, next: &Piece) -> usize {
    first
        .heading_path
        .iter()
        .zip(&next.heading_path)
        .take_while(|(one, other): &(&String, &String)| -> bool { one == other })
        .count()
}
