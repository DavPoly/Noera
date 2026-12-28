//! Limits of skills and their mappings.

/// Largest number of characters in the proof of a mapping, after trimming.
pub const MAX_PROOF_CHARS: usize = 500;
/// Largest number of skills in one page of a listing.
pub const MAX_LISTED_SKILLS: u32 = 50;
/// Largest number of mappings listed under each skill of a page.
pub const MAX_MAPPINGS_PER_SKILL: u32 = 5;
/// Largest number of mappings listed when one skill is asked for.
pub const MAX_MAPPINGS_OF_ONE_SKILL: u32 = 200;
