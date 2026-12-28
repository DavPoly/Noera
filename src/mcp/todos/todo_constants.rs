//! Description of the to-do tool.

/// Description of `list_todos`.
pub const LIST_TODOS_DESCRIPTION: &str = "List to-dos by `status` (default \"open\"), earliest \
`due` first and those without one last. Returns at most 500 `todos` and the `total`.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::todos::todo_constants::MAX_LISTED_TODOS;
    use crate::graph::todos::todo_model::TodoStatus;

    #[test]
    fn description_states_the_limit_and_default_in_force() {
        for claim in [
            format!("at most {MAX_LISTED_TODOS}"),
            format!("default \"{}\"", TodoStatus::default().as_str()),
        ] {
            assert!(LIST_TODOS_DESCRIPTION.contains(&claim), "missing: {claim}");
        }
    }
}
