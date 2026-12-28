//! Descriptions of the skill tools.

/// Description of `link_skill`.
pub const LINK_SKILL_DESCRIPTION: &str = "Record that the user used, learned or taught a skill \
through a saved node, such as a job or a project. `skill_id` is a node of type `skill`. Optional \
`start` and `end` (YYYY, YYYY-MM or YYYY-MM-DD) and `proof` (1 to 500 characters). Calling again \
with the same ids and `relation` replaces all three, clearing those left out.";

/// Description of `unlink_skill`.
pub const UNLINK_SKILL_DESCRIPTION: &str = "Remove a link made by `link_skill`. Use it only when \
the user asks; calling `link_skill` again brings it back.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::skills::skill_constants::MAX_PROOF_CHARS;

    #[test]
    fn description_states_the_limit_in_force() {
        let claim: String = format!("1 to {MAX_PROOF_CHARS} characters");

        assert!(LINK_SKILL_DESCRIPTION.contains(&claim));
    }
}
