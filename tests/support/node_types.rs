//! Looking up node types, and the nodes that tests save under them.

use noera::graph::node_types::type_model::NodeType;
use serde_json::{Value, json};

/// The type with this name among those listed.
pub fn find_type<'types>(types: &'types [NodeType], name: &str) -> &'types NodeType {
    types
        .iter()
        .find(|node_type: &&NodeType| -> bool { node_type.name == name })
        .unwrap()
}

/// The node that saves these fields under this type.
pub fn node_of(node_type: &str, fields: &Value) -> Value {
    json!({ "type": node_type, "title": "A", "body": "", "fields": fields })
}
