//! Turning a Markdown body into chunks.

use text_splitter::{Characters, MarkdownSplitter};

use super::chunk_model::Chunk;
use super::markdown_outline::{Section, line_start, outline};
use super::section_merger::{Limits, Piece, heading_lines, merge_small};

/// Splits a Markdown body into chunks.
///
/// A section starts at each heading that is not inside a block quote or list. A section longer
/// than `max_chars` is cut by [`MarkdownSplitter`], which keeps the largest Markdown and Unicode
/// units that fit. Neighbouring sections that were not cut share a chunk while it is shorter
/// than `min_chars` and stays within `max_chars`, sections under the same heading first. A
/// `min_chars` of 0 gives every section its own chunk.
///
/// The heading path of a shared chunk is the headings that all its sections are under; the
/// other headings stay in its content. A heading above the first section that would be in
/// neither is added as a line such as `## Title` before the content. At most
/// `max_heading_chars` characters of such titles are added, keeping their end.
///
/// Apart from added heading lines, contents are slices of `body` in order, none of them blank,
/// and together they hold all its non-whitespace text. `max_chars` limits the characters of a
/// chunk's text, added lines included. A chunk that is a slice beginning a source line also
/// keeps the spaces and tabs before it, and may be longer by that indentation. A `max_chars`
/// of 0 allows no text at all, so it returns no chunks.
///
/// ```
/// use noera::retrieval::chunking::chunk_model::Chunk;
/// use noera::retrieval::chunking::split_markdown;
///
/// let chunks: Vec<Chunk> = split_markdown("# Trip\n\n## Food\n\nRamen.", 50, 100, 200);
/// assert_eq!(chunks[0].heading_path, ["Trip"]);
/// assert_eq!(chunks[0].content, "# Trip\n\n## Food\n\nRamen.");
/// ```
#[must_use]
pub fn split_markdown(
    body: &str,
    min_chars: usize,
    max_chars: usize,
    max_heading_chars: usize,
) -> Vec<Chunk> {
    // The splitter panics on a limit of 0.
    if max_chars == 0 {
        return Vec::new();
    }
    let splitter: MarkdownSplitter<Characters> = MarkdownSplitter::new(max_chars);
    let pieces: Vec<Piece> = outline(body)
        .into_iter()
        .flat_map(|section: Section| -> Vec<Piece> { cut(body, &splitter, &section) })
        .collect();
    let limits: Limits = Limits {
        min_chars,
        max_chars,
        added_titles_cap: max_heading_chars,
    };
    merge_small(body, pieces, limits)
        .into_iter()
        .map(|piece: Piece| -> Chunk {
            let shared: usize = piece.heading_path.len();
            let mut content: String = heading_lines(&piece.parents, shared, max_heading_chars);
            content.push_str(&body[piece.range]);
            Chunk {
                content,
                heading_path: piece.heading_path,
            }
        })
        .collect()
}

/// The pieces of one section, more than one when it is too long.
fn cut(body: &str, splitter: &MarkdownSplitter<Characters>, section: &Section) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    for (offset, piece) in splitter.chunk_indices(&body[section.range.clone()]) {
        let text: &str = piece.trim_start();
        let text_start: usize = section.range.start + offset + piece.len() - text.len();
        let text: &str = text.trim_end();
        if text.is_empty() {
            continue;
        }
        pieces.push(Piece {
            range: line_start(body, text_start)..text_start + text.len(),
            text_start,
            heading_path: section.heading_path.clone(),
            parents: section.parents.clone(),
            is_whole_section: false,
        });
    }
    if let [only] = pieces.as_mut_slice() {
        only.is_whole_section = true;
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRICKY_BODIES: &[&str] = &[
        "",
        " \n\t\n",
        "plain text",
        "intro\n\n# One\n\ntext\n\n## Two\n\n### Three\n\n# Four",
        "Setext\n===\n\nbody\n\nSecond\nline\n---\nmore",
        "```\n# not a heading\n\n\n```\n\n    indented code\n    more\n",
        "> # quoted\n> text\n\n- # listed\n  item\n\n1. one\n2. two",
        "# Über café 🎉\r\n\r\nnaïve façade\r\n日本語のテキストです。\r\n",
        "  # indented heading\n   text after\u{a0}a no-break space\u{3000}and wide one",
        "[ref]: http://example.com\n\n<div>\n# html\n</div>\n\n---\n\n| a | b |\n|---|---|",
        "#\n\nempty heading\n\n## \n\nx",
        "old\rmac\r# endings\r",
        "Supercalifragilisticexpialidocious e\u{301}e\u{301} 👨\u{200d}👩\u{200d}👧 🇳🇱",
        "- one item\r\n- two item\r\n  \r\n  - nested\r\n\r\n\
        ```\r\nlet a;\r\n\r\n    let b;\r\n```",
        "```\nfn f() {\n    if x {\n        deeper();\n    }\n}\n```",
        "- top\n    - second level item\n        - third\n\t- tabbed",
    ];

    const HEADING_CHARS: usize = 200;

    fn split(body: &str, min_chars: usize, max_chars: usize) -> Vec<Chunk> {
        split_markdown(body, min_chars, max_chars, HEADING_CHARS)
    }

    /// The part of a content that is the next text of the body, without added heading lines.
    fn slice_of<'a>(content: &'a str, rest: &str) -> &'a str {
        let mut slice: &str = content;
        while !rest.trim_start().starts_with(slice.trim_start()) {
            let line_end: Option<usize> = slice.find('\n');
            assert!(line_end.is_some(), "{content:?} is out of order");
            slice = &slice[line_end.unwrap_or_default() + 1..];
        }
        slice
    }

    fn visible(text: &str) -> String {
        text.chars()
            .filter(|character: &char| -> bool { !character.is_whitespace() })
            .collect()
    }

    fn assert_invariants(body: &str, max_chars: usize) {
        for min_chars in [0, max_chars / 2, max_chars] {
            assert_chunks_keep_the_body(body, min_chars, max_chars);
        }
    }

    fn assert_chunks_keep_the_body(body: &str, min_chars: usize, max_chars: usize) {
        let chunks: Vec<Chunk> = split(body, min_chars, max_chars);
        let mut rest: &str = body;
        let mut joined: String = String::new();
        for chunk in &chunks {
            let text: &str = chunk.content.trim_start();
            assert!(!text.is_empty(), "blank chunk for {body:?} at {max_chars}");
            assert!(
                text.chars().count() <= max_chars,
                "{text:?} exceeds {max_chars}"
            );
            let slice: &str = slice_of(&chunk.content, rest);
            let found: Option<usize> = rest.find(slice);
            assert!(found.is_some(), "{slice:?} is out of order in {body:?}");
            let start: usize = body.len() - rest.len() + found.unwrap_or_default();
            assert_eq!(
                line_start(body, start),
                start,
                "{slice:?} lost its indentation"
            );
            rest = &rest[found.unwrap_or_default() + slice.len()..];
            joined.push_str(&visible(slice));
        }
        assert_eq!(
            joined,
            visible(body),
            "text lost or repeated at {max_chars}"
        );
    }

    fn contents(body: &str, min_chars: usize, max_chars: usize) -> Vec<String> {
        split(body, min_chars, max_chars)
            .into_iter()
            .map(|chunk: Chunk| -> String { chunk.content })
            .collect()
    }

    fn paths(body: &str, min_chars: usize, max_chars: usize) -> Vec<Vec<String>> {
        split(body, min_chars, max_chars)
            .into_iter()
            .map(|chunk: Chunk| -> Vec<String> { chunk.heading_path })
            .collect()
    }

    #[test]
    fn keeps_the_invariants_at_every_limit() {
        for body in TRICKY_BODIES {
            for max_chars in 1..=40 {
                assert_invariants(body, max_chars);
            }
        }
    }

    #[test]
    fn keeps_the_invariants_for_generated_bodies() {
        const PARTS: &[&str] = &[
            "a", "word", "é", "🎉", " ", "  ", "    ", "\n", "\r\n", "\t", "# ", "## ", "===",
            "---", "> ", "- ", "```", "`", "*", "[", "](", "<", "|",
        ];
        let mut state: usize = 7_usize;
        for _ in 0..2000 {
            let mut body: String = String::new();
            for _ in 0..60 {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
                body.push_str(PARTS[(state >> 16) % PARTS.len()]);
            }
            assert_invariants(&body, 1 + state % 30);
        }
    }

    #[test]
    fn starts_a_chunk_at_each_heading_with_its_path() {
        let body: &str = "intro\n# A\ntext\n## B *bold* `code`\n### C\nD\nE\n---\n# F";

        let expected: [&[&str]; 6] = [
            &[],
            &["A"],
            &["A", "B bold code"],
            &["A", "B bold code", "C"],
            &["A", "D E"],
            &["F"],
        ];
        assert_eq!(paths(body, 0, 1000), expected);
        assert_eq!(contents(body, 0, 1000)[4], "D\nE\n---");
    }

    #[test]
    fn reads_front_matter_as_text_rather_than_a_heading() {
        let body: &str = "---\ntitle: Trip\n# comment\n---\n\n# Food\n\nRamen.";

        assert_eq!(
            contents(body, 0, 1000),
            ["---\ntitle: Trip\n# comment\n---", "# Food\n\nRamen."]
        );
        assert_eq!(paths(body, 0, 1000), [vec![], vec!["Food".to_owned()]]);
        for max_chars in 1..=40 {
            assert_invariants(body, max_chars);
        }
    }

    #[test]
    fn keeps_a_heading_that_follows_a_rule() {
        let body: &str = "text\n\n---\n## Food\n\nRamen.\n\n---";

        assert_eq!(paths(body, 0, 1000), [vec![], vec!["Food".to_owned()]]);
    }

    #[test]
    fn ignores_headings_in_code_quotes_and_lists() {
        let body: &str = "```\n# code\n```\n\n> # quote\n\n- # item";

        assert_eq!(contents(body, 0, 1000), [body]);
        assert_eq!(paths(body, 0, 1000), [Vec::<String>::new()]);
    }

    #[test]
    fn cuts_at_the_largest_boundaries_that_fit() {
        assert_eq!(
            contents("one two\n\nthree\nfour", 0, 12),
            ["one two", "three\nfour"]
        );
        assert_eq!(contents("ab cd ef", 0, 5), ["ab cd", "ef"]);
        assert_eq!(contents("ab ééééééé", 0, 3), ["ab", "ééé", "ééé", "é"]);
    }

    #[test]
    fn keeps_the_indentation_of_code() {
        let body: &str = "text\n\n    let a;\n    let b;";

        assert_eq!(contents(body, 0, 22), ["text", "    let a;\n    let b;"]);
    }

    #[test]
    fn keeps_the_indentation_of_each_line_cut_from_a_code_block() {
        let body: &str = "```\nfn f() {\n    one();\n        two();\n}\n```";

        assert_eq!(
            contents(body, 0, 14),
            ["```", "fn f() {", "    one();", "        two();", "}\n```"]
        );
    }

    #[test]
    fn keeps_an_indentation_beyond_the_limit() {
        assert_eq!(contents("abcd\n\n    efgh", 0, 4), ["abcd", "    efgh"]);
    }

    #[test]
    fn returns_nothing_when_no_character_is_allowed() {
        assert!(split("text", 0, 0).is_empty());
    }

    #[test]
    fn handles_large_adversarial_bodies() {
        for part in ["a ", "x", " \n", "# h\n", "> ", "[", "*a_ ", "- a\n"] {
            assert_invariants(&part.repeat(2_000), 1);
            assert_invariants(&part.repeat(20_000), 500);
        }
    }

    /// A heading of `level` with a text of about `length` characters.
    fn section(level: usize, title: &str, length: usize) -> String {
        format!(
            "{} {title}\n\n{}\n\n",
            "#".repeat(level),
            "a ".repeat(length / 2)
        )
    }

    #[test]
    fn many_tiny_sections_share_few_chunks_of_the_minimum_size() {
        let body: String = (0..40)
            .map(|_| -> String { section(2, "Day", 90) })
            .collect();

        let chunks: Vec<Chunk> = split(&body, 500, 1500);

        assert!(chunks.len() <= 8, "{}", chunks.len());
        for chunk in &chunks {
            let length: usize = chunk.content.chars().count();
            assert!((500..=1500).contains(&length), "{length}");
            assert!(chunk.content.starts_with("## Day"));
        }
    }

    #[test]
    fn never_cuts_a_section_to_fill_a_chunk() {
        let sections: [String; 3] = [
            section(1, "One", 400),
            section(1, "Two", 1200),
            section(1, "Three", 400),
        ];

        let found: Vec<String> = contents(&sections.concat(), 500, 1500);

        let expected: Vec<&str> = sections.iter().map(|text: &String| text.trim()).collect();
        assert_eq!(found, expected);
    }

    #[test]
    fn merges_under_the_same_parent_before_another() {
        let body: String = [
            section(1, "A", 600),
            section(2, "a1", 600),
            section(2, "a2", 100),
            section(1, "B", 100),
            section(2, "b1", 600),
        ]
        .concat();

        assert_eq!(paths(&body, 500, 1500), [vec!["A"], vec!["A"], vec!["B"]]);
    }

    #[test]
    fn a_shared_chunk_keeps_the_headings_outside_its_common_path() {
        let body: &str = "# Trip\n\n## Food\n\nRamen.\n\n# Home\n\nTea.";

        let chunks: Vec<Chunk> = split(body, 500, 1500);

        assert_eq!(chunks.len(), 1);
        assert!(chunks[0].heading_path.is_empty());
        assert_eq!(chunks[0].content, body);
    }

    #[test]
    fn adds_the_parent_heading_that_a_shared_chunk_would_lose() {
        let trip: String = section(1, "Trip to Japan", 1400);
        let food: String = section(2, "Food", 100);
        let home: String = section(1, "Home", 100);

        let body: String = [trip.as_str(), &food, &home].concat();

        let expected: String = format!("# Trip to Japan\n{food}{}", home.trim());
        assert_eq!(contents(&body, 500, 1500)[1], expected);
        assert_eq!(
            paths(&body, 500, 1500),
            [vec!["Trip to Japan".to_owned()], vec![]]
        );
    }

    #[test]
    fn adds_every_lost_level_and_no_heading_that_the_text_has() {
        let body: &str = "# A\n\nlong long long long\n\n## B\n\n### C\n\nc\n\n## D\n\n# E";

        let found: Vec<String> = contents(body, 15, 30);

        assert_eq!(found[1], "# A\n## B\n\n### C\n\nc\n\n## D\n\n# E");
    }

    #[test]
    fn does_not_merge_when_the_added_heading_would_not_fit() {
        let body: &str = "# Trip\n\nlong long\n\n## Food\n\n# Home";

        assert_eq!(contents(body, 15, 21)[1..], ["## Food", "# Home"]);
        assert_eq!(contents(body, 15, 22)[1..], ["# Trip\n## Food\n\n# Home"]);
    }

    #[test]
    fn cuts_added_titles_from_the_start() {
        let body: &str = "# Outer\n\n## Inner\n\ntext text text text text text\n\n### a\n\n# b";

        let chunks: Vec<Chunk> = split_markdown(body, 10, 40, 7);

        let last: Option<&Chunk> = chunks.last();
        assert_eq!(
            last.map(|chunk: &Chunk| -> &str { &chunk.content }),
            Some("# er\n## Inner\n### a\n\n# b")
        );
    }

    #[test]
    fn a_tiny_section_beside_a_huge_one_stays_small() {
        let body: String = format!("{}{}", section(1, "Tiny", 10), section(1, "Huge", 4000));

        let chunks: Vec<String> = contents(&body, 500, 1500);

        assert_eq!(chunks[0], section(1, "Tiny", 10).trim());
        assert_eq!(chunks, contents(&body, 0, 1500));
    }

    #[test]
    fn a_body_of_the_largest_size_in_tiny_sections_gives_few_chunks() {
        for heading in ["# a\n", "## a\n\nb\n\n", "# a\n## b\n### c\n"] {
            let body: String = heading.repeat(20_000 / heading.len());

            let count: usize = split(&body, 500, 1500).len();

            assert!(count <= 40, "{count} chunks of {heading:?}");
        }
    }
}
