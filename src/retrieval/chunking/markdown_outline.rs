//! Finding the sections of a Markdown body.

use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// A heading with a title.
#[derive(Debug, Clone)]
pub(super) struct Heading {
    pub(super) level: HeadingLevel,
    pub(super) title: String,
}

/// The text from one heading up to the next one.
#[derive(Debug, Default)]
pub(super) struct Section {
    pub(super) heading_path: Vec<String>,
    /// The headings above the section's own, outermost first, their titles opening
    /// `heading_path`.
    pub(super) parents: Vec<Heading>,
    pub(super) range: Range<usize>,
}

/// Moves a position back over the indentation of its line.
pub(super) fn line_start(body: &str, position: usize) -> usize {
    let before: &str = body[..position].trim_end_matches([' ', '\t']);
    if before.is_empty() || before.ends_with(['\n', '\r']) {
        before.len()
    } else {
        position
    }
}

/// The length of the front matter that opens `body`, or 0. It is parsed apart from the rest,
/// as reading metadata blocks further down would hide the headings between two `---` rules.
fn front_matter_len(body: &str) -> usize {
    match Parser::new_ext(body, Options::ENABLE_YAML_STYLE_METADATA_BLOCKS)
        .into_offset_iter()
        .next()
    {
        Some((Event::Start(Tag::MetadataBlock(_)), range)) if range.start == 0 => range.end,
        _ => 0,
    }
}

/// Splits `body` into sections. Only headings outside block quotes and lists start one, as other
/// headings do not structure the document.
pub(super) fn outline(body: &str) -> Vec<Section> {
    let text_start: usize = front_matter_len(body);
    let mut sections: Vec<Section> = Vec::new();
    let mut current: Section = Section::default();
    let mut headings: Vec<Heading> = Vec::new();
    // Gathers all text since the last heading began, so it is that heading's title when it ends.
    let mut title: String = String::new();
    let mut depth: usize = 0;
    for (event, range) in Parser::new(&body[text_start..]).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 && matches!(tag, Tag::Heading { .. }) {
                    let start: usize = line_start(body, text_start + range.start);
                    current.range.end = start;
                    sections.push(std::mem::take(&mut current));
                    current.range.start = start;
                    title.clear();
                }
                depth += 1;
            }
            Event::End(tag) => {
                depth -= 1;
                if let (0, TagEnd::Heading(level)) = (depth, tag) {
                    let title: String = title.trim().to_owned();
                    place(&mut current, &mut headings, Heading { level, title });
                }
            }
            Event::Text(text) | Event::Code(text) => title.push_str(&text),
            Event::SoftBreak | Event::HardBreak => title.push(' '),
            _ => {}
        }
    }
    current.range.end = body.len();
    sections.push(current);
    sections
}

/// Closes the headings that `heading` ends and gives its section the ones that stay open.
fn place(section: &mut Section, headings: &mut Vec<Heading>, heading: Heading) {
    headings.retain(|open: &Heading| -> bool { open.level < heading.level });
    section.parents = titled(headings);
    headings.push(heading);
    section.heading_path = heading_path(headings);
}

/// The open headings that have a title.
fn titled(headings: &[Heading]) -> Vec<Heading> {
    headings
        .iter()
        .filter(|heading: &&Heading| -> bool { !heading.title.is_empty() })
        .cloned()
        .collect()
}

/// The titles of the open headings, outermost first, without the empty ones.
fn heading_path(headings: &[Heading]) -> Vec<String> {
    titled(headings)
        .into_iter()
        .map(|heading: Heading| -> String { heading.title })
        .collect()
}
