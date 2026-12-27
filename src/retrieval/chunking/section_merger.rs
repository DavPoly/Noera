//! Sharing a chunk between short neighbouring sections.

use std::ops::Range;

use super::markdown_outline::Heading;

/// A part of the body that becomes a chunk, alone or with its neighbours.
#[derive(Debug)]
pub(super) struct Piece {
    /// From the indentation of the first line to the end of the text.
    pub(super) range: Range<usize>,
    /// Where the text begins, after that indentation.
    pub(super) text_start: usize,
    pub(super) heading_path: Vec<String>,
    /// The headings above the first section's own.
    pub(super) parents: Vec<Heading>,
    /// Pieces of a section that was cut are never merged.
    pub(super) is_whole_section: bool,
}

/// The number of characters that a chunk should have at least, and may have at most, and the
/// most that the titles of its added heading lines may have together.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    pub(super) min_chars: usize,
    pub(super) max_chars: usize,
    pub(super) added_titles_cap: usize,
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

/// Whether the two fit in one chunk, together with the heading lines it then needs.
fn can_merge(body: &str, first: &Piece, next: &Piece, limits: Limits) -> bool {
    if !first.is_whole_section || !next.is_whole_section {
        return false;
    }
    let added: String = heading_lines(
        &first.parents,
        common_len(first, next),
        limits.added_titles_cap,
    );
    // Behind added lines, the indentation is inside the text.
    let start: usize = if added.is_empty() {
        first.text_start
    } else {
        first.range.start
    };
    added.chars().count() + body[start..next.range.end].chars().count() <= limits.max_chars
}

/// Markdown lines for the `parents` that a heading path of `shared` titles does not carry,
/// to be put before the chunk's text. When their titles have more than `max_chars` characters,
/// the end is kept, as in an embedded title.
///
/// Only the first section of a chunk can need them: a heading that is above a later section
/// and not in the text between them is above the first one too.
pub(super) fn heading_lines(parents: &[Heading], shared: usize, max_chars: usize) -> String {
    let mut room: usize = max_chars;
    let mut lines: Vec<String> = Vec::new();
    for heading in parents.get(shared..).unwrap_or_default().iter().rev() {
        if room == 0 {
            break;
        }
        let excess: usize = heading.title.chars().count().saturating_sub(room);
        let kept: String = heading.title.chars().skip(excess).collect();
        room -= kept.chars().count();
        lines.push(format!("{} {kept}\n", "#".repeat(heading.level as usize)));
    }
    lines.reverse();
    lines.concat()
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
