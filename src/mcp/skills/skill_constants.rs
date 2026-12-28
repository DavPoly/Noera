//! Descriptions of the skill tools.

/// Description of `map_skill`.
pub const MAP_SKILL_DESCRIPTION: &str = "Record that the user used, learned or taught a skill \
through a saved node, such as a job or a project. `skill_id` is a node of type `skill`. Optional \
`start` and `end` (YYYY, YYYY-MM or YYYY-MM-DD) and `proof` (1 to 500 characters). Fails without \
changing anything when they are already mapped with this `relation`.";

/// Description of `update_skill_mapping`.
pub const UPDATE_SKILL_MAPPING_DESCRIPTION: &str = "Change the dates or proof of a mapping made by \
`map_skill`. Input as for `map_skill`; `start`, `end` and `proof` replace all three, clearing \
those left out. Returns the old three as `replaced`.";

/// Description of `unmap_skill`.
pub const UNMAP_SKILL_DESCRIPTION: &str = "Remove a mapping made by `map_skill`. Use it only when \
the user asks. The removed mapping stays in the history: \
`restore_skill_mapping` brings it back, `map_skill` does not.";

/// Description of `restore_skill_mapping`.
pub const RESTORE_SKILL_MAPPING_DESCRIPTION: &str = "Bring back the latest mapping removed by \
`unmap_skill`, with its dates and proof. Use it only when the user asks, and before the two are \
mapped with this `relation` again. Input as for `unmap_skill`.";

/// Description of `list_skills`.
pub const LIST_SKILLS_DESCRIPTION: &str = "List the user's skills by name, each with `kind`, \
`level` and its `mappings` to saved nodes, latest first. Returns at most 50 `skills` after \
skipping `offset`, and the `total`. A skill shows at most 5 mappings. With `skill_id`, `offset` \
is ignored and that skill shows at most 200; mappings beyond 200 are not listed. \
`total_mappings` counts all.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::skills::skill_constants::{
        MAX_LISTED_SKILLS, MAX_MAPPINGS_OF_ONE_SKILL, MAX_MAPPINGS_PER_SKILL, MAX_PROOF_CHARS,
    };

    #[test]
    fn description_states_the_limit_in_force() {
        let claim: String = format!("1 to {MAX_PROOF_CHARS} characters");

        assert!(MAP_SKILL_DESCRIPTION.contains(&claim));
    }

    #[test]
    fn list_description_states_the_caps_in_force() {
        for claim in [
            format!("at most {MAX_LISTED_SKILLS} `skills`"),
            format!("at most {MAX_MAPPINGS_PER_SKILL} mappings"),
            format!("at most {MAX_MAPPINGS_OF_ONE_SKILL};"),
            format!("beyond {MAX_MAPPINGS_OF_ONE_SKILL} are not listed"),
        ] {
            assert!(LIST_SKILLS_DESCRIPTION.contains(&claim), "missing: {claim}");
        }
    }
}
