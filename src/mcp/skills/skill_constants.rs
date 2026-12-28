//! Descriptions of the skill tools.

/// Description of `link_skill`.
pub const LINK_SKILL_DESCRIPTION: &str = "Record that the user used, learned or taught a skill \
through a saved node, such as a job or a project. `skill_id` is a node of type `skill`. Optional \
`start` and `end` (YYYY, YYYY-MM or YYYY-MM-DD) and `proof` (1 to 500 characters). Fails without \
changing anything when they are already linked with this `relation`.";

/// Description of `update_skill_link`.
pub const UPDATE_SKILL_LINK_DESCRIPTION: &str = "Change the dates or proof of a link made by \
`link_skill`. Input as for `link_skill`; `start`, `end` and `proof` replace all three, clearing \
those left out. Returns the old three as `replaced`.";

/// Description of `unlink_skill`.
pub const UNLINK_SKILL_DESCRIPTION: &str = "Remove a link made by `link_skill`. Use it only when \
the user asks. The removed link stays in the history: \
`restore_skill_link` brings it back, `link_skill` does not.";

/// Description of `restore_skill_link`.
pub const RESTORE_SKILL_LINK_DESCRIPTION: &str = "Bring back the latest link removed by \
`unlink_skill`, with its dates and proof. Use it only when the user asks. Input as for \
`unlink_skill`.";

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
