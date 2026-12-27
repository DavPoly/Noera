//! An MCP client connected to the server in memory, and an embedder that can be held.

use std::sync::{Arc, Mutex, mpsc};

use noera::common::errors::EmbeddingError;
use noera::mcp::mcp_tool_server::McpToolServer;
use noera::retrieval::embedding::embedder::Embedder;
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::{RoleClient, RunningService};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::io::DuplexStream;

use super::WordEmbedder;

pub type Client = RunningService<RoleClient, ()>;

#[derive(Clone, Copy, PartialEq)]
enum Held {
    Check,
    Embedding,
}

/// Says when it was asked to check (or to embed) a document, then waits until released.
pub struct HeldEmbedder {
    held: Held,
    started: mpsc::Sender<()>,
    release: Mutex<mpsc::Receiver<()>>,
}

impl HeldEmbedder {
    /// Holds a save while it checks: the embedder, the signal that it is checking and the
    /// handle that releases it.
    pub fn holding_save() -> (Arc<Self>, mpsc::Receiver<()>, mpsc::Sender<()>) {
        Self::holding(Held::Check)
    }

    /// Holds the worker while it embeds: the embedder, the signal that it is embedding and the
    /// handle that releases it.
    pub fn holding_worker() -> (Arc<Self>, mpsc::Receiver<()>, mpsc::Sender<()>) {
        Self::holding(Held::Embedding)
    }

    fn holding(held: Held) -> (Arc<Self>, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (started, has_started): (mpsc::Sender<()>, mpsc::Receiver<()>) = mpsc::channel();
        let (release, released): (mpsc::Sender<()>, mpsc::Receiver<()>) = mpsc::channel();
        let embedder: Arc<Self> = Arc::new(Self {
            held,
            started,
            release: Mutex::new(released),
        });
        (embedder, has_started, release)
    }
}

impl Embedder for HeldEmbedder {
    fn model_name(&self) -> &'static str {
        "held-test-model"
    }

    fn check_document(&self, _title: &str, _body: &str) -> Result<(), EmbeddingError> {
        self.wait_at(Held::Check);
        Ok(())
    }

    fn embed_document(&self, title: &str, body: &str) -> Result<Vec<f32>, EmbeddingError> {
        self.wait_at(Held::Embedding);
        WordEmbedder.embed_document(title, body)
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingError> {
        WordEmbedder.embed_query(query)
    }
}

impl HeldEmbedder {
    fn wait_at(&self, stage: Held) {
        if self.held == stage {
            self.started.send(()).unwrap();
            self.release.lock().unwrap().recv().unwrap();
        }
    }
}

pub async fn connect(pool: PgPool) -> Client {
    connect_with(pool, Arc::new(WordEmbedder)).await
}

pub async fn connect_with(pool: PgPool, embedder: Arc<dyn Embedder>) -> Client {
    connect_to(McpToolServer::new(pool, embedder)).await
}

pub async fn connect_to(server: McpToolServer) -> Client {
    let (server_side, client_side): (DuplexStream, DuplexStream) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move { server.serve(server_side).await.unwrap().waiting().await });
    ().serve(client_side).await.unwrap()
}

pub async fn call(client: &Client, tool: &'static str, arguments: Value) -> CallToolResult {
    let Value::Object(arguments): Value = arguments else {
        return CallToolResult::default();
    };
    let request: CallToolRequestParams = CallToolRequestParams::new(tool).with_arguments(arguments);
    client.call_tool(request).await.unwrap()
}

pub fn output(result: CallToolResult) -> Value {
    assert_ne!(result.is_error, Some(true), "{:?}", result.content);
    result.structured_content.unwrap()
}

/// The message of a call that was refused.
pub fn error_text(result: &CallToolResult) -> String {
    assert_eq!(result.is_error, Some(true));
    result.content[0].as_text().unwrap().text.clone()
}

/// Saves a note and returns the answer.
pub async fn create(client: &Client, title: &str, body: &str) -> Value {
    let note: Value = json!({ "title": title, "body": body });
    output(call(client, "create_node", note).await)
}

/// Saves a note and returns its id.
pub async fn create_id(client: &Client, title: &str, body: &str) -> Value {
    create(client, title, body).await["id"].clone()
}

/// Connects two notes by their ids.
pub async fn link(client: &Client, from: &Value, to: &Value) {
    let edge: Value = json!({ "from": from, "to": to, "relation": "cites" });
    output(call(client, "connect", edge).await);
}

/// The answer to a search for "boiler".
pub async fn search(client: &Client) -> Value {
    output(call(client, "search", json!({ "query": "boiler" })).await)
}
