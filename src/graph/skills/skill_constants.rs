//! Limits of skills and their links.

/// Largest number of characters in the proof of a link, after trimming.
pub const MAX_PROOF_CHARS: usize = 500;
/// Largest number of skills in one page of a listing.
pub const MAX_LISTED_SKILLS: u32 = 50;
/// Largest number of links listed under each skill of a page.
pub const MAX_LINKS_PER_SKILL: u32 = 20;
/// Largest number of links listed when one skill is asked for.
pub const MAX_LINKS_OF_ONE_SKILL: u32 = 200;
