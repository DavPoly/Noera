//! Embedding stored chunks in the background.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use noera::common::database::MIGRATOR;
use noera::common::errors::EmbeddingError;
use noera::graph::chunks::chunk_constants::MIN_CHUNK_CHARS;
use noera::graph::embedding_jobs::embedding_worker::EmbeddingWorker;
use noera::graph::embedding_status::status_constants::MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES;
use noera::graph::node_model::{NewNode, Node};
use noera::graph::node_service::NodeService;
use noera::graph::versioning::version_model::{NodeEdit, Target};
use noera::graph::versioning::version_service::VersionService;
use noera::mcp::tool_server::ToolServer;
use noera::retrieval::embedding::embedder::Embedder;
use noera::retrieval::embedding::embedding_constants::EMBEDDING_DIMENSIONS;
use noera::retrieval::search::search_model::{SearchHit, SearchRequest};
use noera::retrieval::search::search_service::SearchService;
use pgvector::Vector;
use serde_json::{Value, json};
use sqlx::PgPool;
use support::mcp_client::{Client, HeldEmbedder, call, connect, connect_to, output};
use support::{WordEmbedder, embed, embed_with};

/// Content, whether it has a vector of the word model and why not.
type State = (String, bool, Option<String>);

/// Embeds like [`WordEmbedder`], except that documents fail while it is switched off.
#[derive(Default)]
struct SwitchEmbedder(AtomicBool);

impl Embedder for SwitchEmbedder {
    fn model_name(&self) -> &'static str {
        WordEmbedder.model_name()
    }

    fn embed_document(&self, title: &str, body: &str) -> Result<Vec<f32>, EmbeddingError> {
        if self.0.load(Ordering::SeqCst) {
            return Err(EmbeddingError::Model("switched off".to_owned()));
        }
        WordEmbedder.embed_document(title, body)
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingError> {
        WordEmbedder.embed_query(query)
    }
}

/// Returns a vector that is not made of numbers.
struct NotANumberEmbedder;

impl Embedder for NotANumberEmbedder {
    fn model_name(&self) -> &'static str {
        WordEmbedder.model_name()
    }

    fn embed_document(&self, _title: &str, _body: &str) -> Result<Vec<f32>, EmbeddingError> {
        Ok(vec![f32::NAN; EMBEDDING_DIMENSIONS])
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingError> {
        WordEmbedder.embed_query(query)
    }
}

/// Two sections, each long enough to have a chunk of its own.
fn two_sections() -> [String; 2] {
    let filler: String = "x".repeat(MIN_CHUNK_CHARS);
    [format!("# One\n\n{filler}"), format!("# Two\n\n{filler}")]
}

/// Saves a note, whose chunks then wait.
async fn save_waiting(pool: &PgPool, body: &str) -> Node {
    let node: NewNode =
        NewNode::new("note".to_owned(), "Boiler".to_owned(), body.to_owned()).unwrap();
    NodeService::new(pool.clone(), Arc::new(WordEmbedder))
        .create(node, || -> bool { false })
        .await
        .unwrap()
}

async fn states(pool: &PgPool) -> Vec<State> {
    sqlx::query_as(
        "SELECT content, embedding IS NOT NULL AND model = $1, embed_error \
         FROM chunks ORDER BY ordinal",
    )
    .bind(WordEmbedder.model_name())
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn found(pool: &PgPool, query: &str) -> Vec<String> {
    let request: SearchRequest = SearchRequest::new(query.to_owned(), 5).unwrap();
    SearchService::new(pool.clone(), Arc::new(WordEmbedder))
        .search(request)
        .await
        .unwrap()
        .into_iter()
        .map(|hit: SearchHit| -> String { hit.chunk })
        .collect()
}

fn waiting(content: &str) -> State {
    (content.to_owned(), false, None)
}

fn ready(content: &str) -> State {
    (content.to_owned(), true, None)
}

/// Waits until the held embedder starts on a chunk.
async fn next_start(has_started: Receiver<()>) -> Receiver<()> {
    // The receiver is handed back, as the embedder signals again later.
    tokio::task::spawn_blocking(move || -> Receiver<()> {
        has_started.recv().unwrap();
        has_started
    })
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn waiting_chunk_is_searchable_once_the_worker_has_embedded_it(pool: PgPool) {
    save_waiting(&pool, "Serviced").await;
    assert!(found(&pool, "boiler").await.is_empty());

    embed_with(&pool, Arc::new(WordEmbedder)).await;

    assert_eq!(states(&pool).await, [ready("Serviced")]);
    assert_eq!(found(&pool, "boiler").await, ["Serviced"]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn chunk_of_another_model_is_embedded_again(pool: PgPool) {
    save_waiting(&pool, "Serviced").await;
    embed_with(&pool, Arc::new(WordEmbedder)).await;
    sqlx::query("UPDATE chunks SET model = 'old-model'")
        .execute(&pool)
        .await
        .unwrap();

    embed_with(&pool, Arc::new(WordEmbedder)).await;

    assert_eq!(states(&pool).await, [ready("Serviced")]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn failure_is_stored_and_tried_again_only_when_asked(pool: PgPool) {
    save_waiting(&pool, &two_sections().join("\n\n")).await;
    let embedder: Arc<SwitchEmbedder> = Arc::default();
    embedder.0.store(true, Ordering::SeqCst);
    let worker: EmbeddingWorker = EmbeddingWorker::new(pool.clone(), embedder.clone());

    worker.embed_pending().await.unwrap();

    let failed: Vec<State> = states(&pool).await;
    assert_eq!(failed.len(), 2);
    for (_, is_ready, reason) in failed {
        assert!(!is_ready);
        assert!(reason.unwrap().contains("switched off"));
    }
    embedder.0.store(false, Ordering::SeqCst);
    assert!(!worker.embed_next().await.unwrap());

    worker.retry_failed().await.unwrap();
    worker.embed_pending().await.unwrap();

    let [one, two]: [String; 2] = two_sections();
    assert_eq!(states(&pool).await, [ready(&one), ready(&two)]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn edit_while_embedding_leaves_no_stale_vector(pool: PgPool) {
    let node: Node = save_waiting(&pool, "Serviced").await;
    let (embedder, has_started, release): (Arc<HeldEmbedder>, Receiver<()>, Sender<()>) =
        HeldEmbedder::holding_worker();
    let worker: EmbeddingWorker = EmbeddingWorker::new(pool.clone(), embedder);
    let embedding: tokio::task::JoinHandle<Result<bool, sqlx::Error>> =
        tokio::spawn(async move { worker.embed_next().await });
    let _has_started: Receiver<()> = next_start(has_started).await;

    let edit: NodeEdit = NodeEdit::new(None, Some("Replaced".to_owned())).unwrap();
    let target: Target = Target {
        id: node.id,
        expected_revision: 1,
    };
    VersionService::new(pool.clone(), Arc::new(WordEmbedder))
        .update(target, edit, || -> bool { false })
        .await
        .unwrap();
    release.send(()).unwrap();
    embedding.await.unwrap().unwrap();
    assert_eq!(states(&pool).await, [waiting("Replaced")]);

    embed_with(&pool, Arc::new(WordEmbedder)).await;
    let stored: Vector = sqlx::query_scalar("SELECT embedding FROM chunks")
        .fetch_one(&pool)
        .await
        .unwrap();
    let expected: Vec<f32> = WordEmbedder.embed_document("Boiler", "Replaced").unwrap();
    assert_eq!(stored.to_vec(), expected);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn vector_with_invalid_numbers_is_stored_as_a_failure(pool: PgPool) {
    save_waiting(&pool, "Serviced").await;

    embed_with(&pool, Arc::new(NotANumberEmbedder)).await;

    let (_, is_ready, reason): State = states(&pool).await.remove(0);
    assert!(!is_ready);
    assert!(reason.unwrap().contains("invalid numbers"));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn vector_the_database_refuses_does_not_block_the_next(pool: PgPool) {
    save_waiting(&pool, &two_sections().join("\n\n")).await;
    sqlx::query("ALTER TABLE chunks ADD CONSTRAINT refuse_vectors CHECK (embedding IS NULL)")
        .execute(&pool)
        .await
        .unwrap();

    embed_with(&pool, Arc::new(WordEmbedder)).await;

    for (_, is_ready, reason) in states(&pool).await {
        assert!(!is_ready);
        assert!(reason.unwrap().contains("SQLSTATE 23514"));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn second_worker_leaves_the_chunks_to_the_one_embedding(pool: PgPool) {
    save_waiting(&pool, "Serviced").await;
    let (embedder, has_started, release): (Arc<HeldEmbedder>, Receiver<()>, Sender<()>) =
        HeldEmbedder::holding_worker();
    let first: EmbeddingWorker = EmbeddingWorker::new(pool.clone(), embedder);
    let second: EmbeddingWorker = first.clone();
    let embedding: tokio::task::JoinHandle<Result<(), sqlx::Error>> =
        tokio::spawn(async move { first.embed_pending().await });
    let _has_started: Receiver<()> = next_start(has_started).await;

    // It would hang on the held embedder if it took the chunk too.
    second.embed_pending().await.unwrap();

    assert_eq!(states(&pool).await, [waiting("Serviced")]);
    release.send(()).unwrap();
    embedding.await.unwrap().unwrap();
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn running_worker_embeds_the_chunks_that_wait(pool: PgPool) {
    save_waiting(&pool, &two_sections().join("\n\n")).await;
    let (embedder, has_started, release): (Arc<HeldEmbedder>, Receiver<()>, Sender<()>) =
        HeldEmbedder::holding_worker();

    tokio::spawn(EmbeddingWorker::new(pool.clone(), embedder).run());

    // Starting on the second chunk shows that the first one is done with.
    let has_started: Receiver<()> = next_start(has_started).await;
    release.send(()).unwrap();
    next_start(has_started).await;
    let first: bool =
        sqlx::query_scalar("SELECT embedding IS NOT NULL FROM chunks WHERE ordinal=0")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(first);
    release.send(()).unwrap();
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn running_worker_embeds_what_is_saved_through_the_server(pool: PgPool) {
    let (embedder, has_started, release): (Arc<HeldEmbedder>, Receiver<()>, Sender<()>) =
        HeldEmbedder::holding_worker();
    let server: ToolServer = ToolServer::new(pool, embedder);
    tokio::spawn(server.embedding_worker().run());
    let client: Client = connect_to(server).await;

    call(&client, "create_node", json!({ "title": "a", "body": "b" })).await;

    next_start(has_started).await;
    release.send(()).unwrap();
}

async fn create(client: &Client, title: &str) -> Value {
    let note: Value = json!({ "title": title, "body": "Serviced" });
    output(call(client, "create_node", note).await)
}

async fn search(client: &Client) -> Value {
    output(call(client, "search", json!({ "query": "boiler" })).await)
}

async fn status(client: &Client, id: &Value) -> Value {
    let note: Value = output(call(client, "get_node", json!({ "id": id })).await);
    note["embedding_status"].clone()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn tools_report_a_note_as_pending_until_it_is_embedded(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;

    let created: Value = create(&client, "Boiler").await;
    let edit: Value = json!({ "id": created["id"], "expected_revision": 1, "body": "Fixed" });
    let updated: Value = output(call(&client, "update_node", edit).await);

    let pending: Value = json!({ "state": "pending", "reason": null });
    assert_eq!(created["embedding_status"], pending);
    assert_eq!(updated["embedding_status"], pending);
    assert_eq!(status(&client, &created["id"]).await, pending);
    let listed: Value = json!({
        "notes": [{ "id": created["id"], "title": "Boiler", "state": "pending" }],
        "total": 1
    });
    assert_eq!(search(&client).await["not_fully_embedded"], listed);

    embed(&pool).await;

    let found: Value = search(&client).await;
    assert_eq!(
        found["not_fully_embedded"],
        json!({ "notes": [], "total": 0 })
    );
    assert_eq!(status(&client, &created["id"]).await["state"], "ready");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn tools_report_a_failed_note_with_its_reason_first(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let failed: Value = create(&client, "Boiler").await;
    let embedder: Arc<SwitchEmbedder> = Arc::default();
    embedder.0.store(true, Ordering::SeqCst);
    embed_with(&pool, embedder).await;
    let waiting: Value = create(&client, "Cake").await;

    let failure: Value = status(&client, &failed["id"]).await;
    let found: Value = search(&client).await;

    assert_eq!(failure["state"], "failed");
    let reason: &str = failure["reason"].as_str().unwrap();
    assert!(reason.contains("switched off"), "{reason}");
    assert_eq!(
        found["not_fully_embedded"]["notes"],
        json!([
            { "id": failed["id"], "title": "Boiler", "state": "failed" },
            { "id": waiting["id"], "title": "Cake", "state": "pending" }
        ])
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn list_of_notes_not_embedded_is_capped_and_leaves_out_deleted_ones(pool: PgPool) {
    let client: Client = connect(pool).await;
    let deleted: Value = create(&client, "Gone").await;
    let delete: Value = json!({ "id": deleted["id"], "expected_revision": 1 });
    output(call(&client, "delete_node", delete).await);
    for _ in 0..=MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES {
        create(&client, "Boiler").await;
    }

    let listed: Value = search(&client).await["not_fully_embedded"].clone();

    let notes: &Vec<Value> = listed["notes"].as_array().unwrap();
    assert_eq!(notes.len(), MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES as usize);
    assert_eq!(listed["total"], MAX_LISTED_NOT_FULLY_EMBEDDED_NOTES + 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn vector_of_another_model_is_not_reported_as_ready(pool: PgPool) {
    let client: Client = connect(pool.clone()).await;
    let created: Value = create(&client, "Boiler").await;
    embed(&pool).await;
    sqlx::query("UPDATE chunks SET model = 'older-model'")
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(status(&client, &created["id"]).await["state"], "pending");
    assert_eq!(search(&client).await["not_fully_embedded"]["total"], 1);

    embed(&pool).await;

    assert_eq!(status(&client, &created["id"]).await["state"], "ready");
}
