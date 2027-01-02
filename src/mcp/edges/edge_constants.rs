//! Descriptions of the connection tools.

/// Description of `connect`.
pub const CONNECT_DESCRIPTION: &str = "Connect two nodes with a named relationship that \
points from one to the other. Use it when the user says how two saved things relate. Input: \
`from` and `to` (ids of two different nodes), `relation` (1 to 50 characters: a-z, 0-9 and \
underscore, starting with a letter; a new name is created, so check `list_types_and_relations` \
first for one that fits) and optionally `note` (why they are connected; 1 to 500 characters after \
trimming), `start` and `end` (when it held: YYYY, YYYY-MM or YYYY-MM-DD; `end` may precede \
`start`). To record that a skill was used, learned or taught, give the skill as `from`, the job, \
project or other note as `to`, `used`, `learned` or `taught` as `relation` and any proof as \
`note`; these three are refused from another note to a skill. Returns `from`, `to`, `relation`, \
`note`, `start` and `end` (null when absent). Saves only what is given: after `disconnect`, use \
`restore_connection` to bring the old connection back. \
To change a live connection, use `update_connection`. Fails without changing anything when a node \
is missing or deleted, the nodes are already connected this way, a rule is broken or the database \
is unreachable. Example: {\"from\": \"3f2b8c1e-5d4a-4b7e-9c1f-0a2b3c4d5e6f\", \"to\": \
\"9a1c7d2b-0e3f-4a5b-8c6d-1f2e3a4b5c6d\", \"relation\": \"depends_on\"}";

/// Description of `update_connection`.
pub const UPDATE_CONNECTION_DESCRIPTION: &str = "Change the note or dates of a connection. \
Input as for `connect`; `note`, `start` and `end` replace all three, clearing those left out. \
Returns the saved connection and the old three as `replaced`. Fails without changing anything \
when a node is missing or deleted or the nodes are not connected this way.";

/// Description of `disconnect`.
pub const DISCONNECT_DESCRIPTION: &str = "Disconnect two nodes. Use it only when the user \
asks. Input: `from`, `to` and `relation`, as given to `connect`; the direction matters. \
Returns the same three. Works when a node is deleted. The connection, its note and dates are \
kept: while both nodes are live, `restore_connection` brings them back, `connect` does not. Fails \
without changing anything when an id is not a UUID, `from` and `to` are the same node, `relation` \
breaks the rule of `connect`, the nodes are not connected this way or the database is unreachable. \
Example: {\"from\": \"3f2b8c1e-5d4a-4b7e-9c1f-0a2b3c4d5e6f\", \"to\": \
\"9a1c7d2b-0e3f-4a5b-8c6d-1f2e3a4b5c6d\", \"relation\": \"depends_on\"}";

/// Description of `restore_connection`.
pub const RESTORE_CONNECTION_DESCRIPTION: &str = "Bring back the latest connection removed by \
`disconnect`, with its note and dates. Use it only when the user asks. Input as for `disconnect`. \
Returns `from`, `to`, `relation`, `note`, `start` and `end`. Fails without changing anything when \
a node is missing or deleted, the nodes are already connected this way or nothing was \
disconnected.";

/// Description of `neighbors`.
pub const NEIGHBORS_DESCRIPTION: &str = "List the notes connected to a note, following \
connections in both directions up to `depth` steps (1 to 3, default 1). Returns at most 100 \
`neighbors` and the `total`; each has the `connection` that reached it, with its `note`, `start` \
and `end`. Deleted notes are skipped.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::constants::MAX_NAME_CHARS;
    use crate::graph::edges::edge_constants::{
        DEFAULT_DEPTH, MAX_DEPTH, MAX_NEIGHBORS, MAX_NOTE_CHARS,
    };

    #[test]
    fn description_states_the_limits_in_force() {
        for claim in [
            format!("1 to {MAX_NAME_CHARS} characters"),
            format!("1 to {MAX_NOTE_CHARS} characters"),
        ] {
            assert!(CONNECT_DESCRIPTION.contains(&claim), "missing: {claim}");
        }
    }

    #[test]
    fn neighbors_description_states_the_limits_in_force() {
        for claim in [
            format!("1 to {MAX_DEPTH}, default {DEFAULT_DEPTH}"),
            format!("at most {MAX_NEIGHBORS}"),
        ] {
            assert!(NEIGHBORS_DESCRIPTION.contains(&claim), "missing: {claim}");
        }
    }
}
