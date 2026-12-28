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
`unlink_skill`, with its dates and proof. Use it only when the user asks, and before the two are \
linked with this `relation` again. Input as for `unlink_skill`.";

/// Description of `list_skills`.
pub const LIST_SKILLS_DESCRIPTION: &str = "List the user's skills by name, each with `kind`, \
`level` and its `links` to saved nodes, latest first. Returns at most 50 `skills` after skipping \
`offset`, and the `total`. A skill shows at most 5 links. With `skill_id`, `offset` is ignored and \
that skill shows at most 200; links beyond 200 are not listed. `total_links` counts all.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::skills::skill_constants::{
        MAX_LINKS_OF_ONE_SKILL, MAX_LINKS_PER_SKILL, MAX_LISTED_SKILLS, MAX_PROOF_CHARS,
    };

    #[test]
    fn description_states_the_limit_in_force() {
        let claim: String = format!("1 to {MAX_PROOF_CHARS} characters");

        assert!(LINK_SKILL_DESCRIPTION.contains(&claim));
    }

    #[test]
    fn list_description_states_the_caps_in_force() {
        for claim in [
            format!("at most {MAX_LISTED_SKILLS} `skills`"),
            format!("at most {MAX_LINKS_PER_SKILL} links"),
            format!("at most {MAX_LINKS_OF_ONE_SKILL};"),
            format!("beyond {MAX_LINKS_OF_ONE_SKILL} are not listed"),
        ] {
            assert!(LIST_SKILLS_DESCRIPTION.contains(&claim), "missing: {claim}");
        }
    }
}
