//! Description of the skill tool.

/// Description of `list_skills`.
pub const LIST_SKILLS_DESCRIPTION: &str = "List the user's skills by name, each with `kind`, \
`level` and its `mappings`: its `used`, `learned` and `taught` connections to saved nodes, latest \
first, each with its `note`, `start` and `end`. Returns at most 50 `skills` after skipping \
`offset`, and the `total`. A skill shows at most 5 mappings. With `skill_id`, `offset` is ignored \
and that skill shows at most 200; mappings beyond 200 are not listed. `total_mappings` counts \
all. To add or change a mapping, `connect` from the skill or use `update_connection`.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::skills::skill_constants::{
        MAX_LISTED_SKILLS, MAX_MAPPINGS_OF_ONE_SKILL, MAX_MAPPINGS_PER_SKILL,
    };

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
