//! Saving notes as chunks.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

mod support;

use std::sync::{Arc, Mutex};

use noera::common::database::MIGRATOR;
use noera::common::errors::{EmbeddingError, Error};
use noera::graph::chunks::chunk_constants::{MAX_CHUNK_CHARS, MAX_CHUNKS, MAX_HEADING_PATH_CHARS};
use noera::graph::node_model::{NewNode, Node};
use noera::graph::node_service::NodeService;
use noera::graph::versioning::version_model::{NodeEdit, Target};
use noera::graph::versioning::version_service::VersionService;
use noera::retrieval::embedding::embedder::Embedder;
use sqlx::PgPool;
use support::WordEmbedder;
use uuid::Uuid;

/// Ordinal, heading path and content.
type Chunk = (i32, Option<Vec<String>>, String);

/// A chunk holding this is refused as too long.
const DENSE: &str = "dense";

/// Keeps the title and text of every document it embeds.
#[derive(Default)]
struct RecordingEmbedder(Mutex<Vec<(String, String)>>);

impl Embedder for RecordingEmbedder {
    fn model_name(&self) -> &'static str {
        WordEmbedder.model_name()
    }

    fn check_document(&self, _title: &str, body: &str) -> Result<(), EmbeddingError> {
        if body.contains(DENSE) {
            return Err(EmbeddingError::TooLong { tokens: 2, max: 1 });
        }
        Ok(())
    }

    fn embed_document(&self, title: &str, body: &str) -> Result<Vec<f32>, EmbeddingError> {
        let document: (String, String) = (title.to_owned(), body.to_owned());
        self.0.lock().unwrap().push(document);
        WordEmbedder.embed_document(title, body)
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingError> {
        WordEmbedder.embed_query(query)
    }
}

async fn save(pool: &PgPool, embedder: Arc<dyn Embedder>, body: &str) -> Node {
    let node: NewNode =
        NewNode::new("note".to_owned(), "Japan".to_owned(), body.to_owned()).unwrap();
    NodeService::new(pool.clone(), embedder)
        .create(node, || -> bool { false })
        .await
        .unwrap()
}

async fn chunks(pool: &PgPool, id: Uuid) -> Vec<Chunk> {
    sqlx::query_as(
        "SELECT ordinal, heading_path, content FROM chunks WHERE node_id = $1 ORDER BY ordinal",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn chunk(ordinal: i32, path: &[&str], content: &str) -> Chunk {
    let path: Vec<String> = path.iter().map(ToString::to_string).collect();
    (ordinal, Some(path), content.to_owned())
}

const TRIP: &str = "Intro.\n\n# Trip\n\n## Food\n\nRamen.";

fn trip_chunks() -> [Chunk; 3] {
    [
        chunk(0, &[], "Intro."),
        chunk(1, &["Trip"], "# Trip"),
        chunk(2, &["Trip", "Food"], "## Food\n\nRamen."),
    ]
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn markdown_note_is_saved_as_chunks_under_their_headings(pool: PgPool) {
    let embedder: Arc<RecordingEmbedder> = Arc::default();

    let node: Node = save(&pool, embedder.clone(), TRIP).await;

    assert_eq!(chunks(&pool, node.id).await, trip_chunks());
    let titles: Vec<String> = embedder
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|(title, _): &(String, String)| -> String { title.clone() })
        .collect();
    assert_eq!(titles, ["Japan", "Japan > Trip", "Japan > Trip > Food"]);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn long_headings_and_indentation_are_capped_only_in_what_is_embedded(pool: PgPool) {
    let embedder: Arc<RecordingEmbedder> = Arc::default();
    let indented: String = format!("{}code", " ".repeat(MAX_CHUNK_CHARS * 3));
    let body: String = format!("# {}\n\n## Food\n\n{indented}", "h".repeat(1000));

    let node: Node = save(&pool, embedder.clone(), &body).await;

    for (title, text) in embedder.0.lock().unwrap().iter() {
        assert!(title.chars().count() <= "Japan".len() + MAX_HEADING_PATH_CHARS);
        assert!(text.chars().count() <= MAX_CHUNK_CHARS);
    }
    let innermost: String = embedder.0.lock().unwrap().last().unwrap().0.clone();
    assert!(innermost.ends_with("h > Food"), "{innermost}");
    let stored: Vec<Chunk> = chunks(&pool, node.id).await;
    assert!(
        stored
            .iter()
            .any(|(_, _, content): &Chunk| -> bool { content.ends_with(&indented) })
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn editing_replaces_the_chunks(pool: PgPool) {
    let node: Node = save(&pool, Arc::new(WordEmbedder), TRIP).await;
    let edit: NodeEdit = NodeEdit::new(None, Some("# Food\n\nUdon.".to_owned())).unwrap();
    let target: Target = Target {
        id: node.id,
        expected_revision: 1,
    };

    VersionService::new(pool.clone(), Arc::new(WordEmbedder))
        .update(target, edit, || -> bool { false })
        .await
        .unwrap();

    let expected: [Chunk; 1] = [chunk(0, &["Food"], "# Food\n\nUdon.")];
    assert_eq!(chunks(&pool, node.id).await, expected);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn body_without_text_is_saved_as_one_empty_chunk(pool: PgPool) {
    for body in ["", " \n\t\n"] {
        let node: Node = save(&pool, Arc::new(WordEmbedder), body).await;

        assert_eq!(chunks(&pool, node.id).await, [chunk(0, &[], "")]);
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn cancelling_between_chunks_stops_embedding(pool: PgPool) {
    let embedder: Arc<RecordingEmbedder> = Arc::default();
    let node: NewNode =
        NewNode::new("note".to_owned(), "Japan".to_owned(), TRIP.to_owned()).unwrap();
    let watched: Arc<RecordingEmbedder> = embedder.clone();

    let result: Result<Node, Error> = NodeService::new(pool, embedder.clone())
        .create(node, move || -> bool {
            !watched.0.lock().unwrap().is_empty()
        })
        .await;

    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(embedder.0.lock().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn cancelled_save_does_not_check_chunks(pool: PgPool) {
    let embedder: Arc<RecordingEmbedder> = Arc::default();
    let node: NewNode =
        NewNode::new("note".to_owned(), "Japan".to_owned(), DENSE.to_owned()).unwrap();

    let result: Result<Node, Error> = NodeService::new(pool, embedder)
        .create(node, || -> bool { true })
        .await;

    assert!(matches!(result, Err(Error::Cancelled)));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn too_many_chunks_are_refused_before_embedding(pool: PgPool) {
    let embedder: Arc<RecordingEmbedder> = Arc::default();
    let node: Node = save(&pool, Arc::new(WordEmbedder), &"# a\n".repeat(MAX_CHUNKS)).await;
    let body: String = "# a\n".repeat(MAX_CHUNKS + 1);
    let new: NewNode = NewNode::new("note".to_owned(), "a".to_owned(), body.clone()).unwrap();
    let edit: NodeEdit = NodeEdit::new(None, Some(body)).unwrap();
    let target: Target = Target {
        id: node.id,
        expected_revision: 1,
    };

    let created: Result<Node, Error> = NodeService::new(pool.clone(), embedder.clone())
        .create(new, || -> bool { false })
        .await;
    let updated: Result<Node, Error> = VersionService::new(pool, embedder.clone())
        .update(target, edit, || -> bool { false })
        .await;

    for result in [created, updated] {
        assert!(matches!(
            result,
            Err(Error::TooManyChunks { count: 101, .. })
        ));
    }
    assert!(embedder.0.lock().unwrap().is_empty());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn a_refused_later_chunk_saves_nothing(pool: PgPool) {
    let body: String = format!("first\n\n# {DENSE}");
    let new: NewNode = NewNode::new("note".to_owned(), "a".to_owned(), body).unwrap();

    let embedder: Arc<RecordingEmbedder> = Arc::default();

    let result: Result<Node, Error> = NodeService::new(pool.clone(), embedder.clone())
        .create(new, || -> bool { false })
        .await;

    assert!(matches!(
        result,
        Err(Error::Embedding(EmbeddingError::ChunkTooLong { .. }))
    ));
    assert!(embedder.0.lock().unwrap().is_empty());
    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM nodes")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(saved, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn updating_a_note_saved_before_chunking_replaces_its_chunk(pool: PgPool) {
    let node: Node = save(&pool, Arc::new(WordEmbedder), "Ramen.").await;
    sqlx::query("UPDATE chunks SET heading_path = NULL")
        .execute(&pool)
        .await
        .unwrap();
    let edit: NodeEdit = NodeEdit::new(None, Some("Udon.".to_owned())).unwrap();
    let target: Target = Target {
        id: node.id,
        expected_revision: 1,
    };

    VersionService::new(pool.clone(), Arc::new(WordEmbedder))
        .update(target, edit, || -> bool { false })
        .await
        .unwrap();

    assert_eq!(chunks(&pool, node.id).await, [chunk(0, &[], "Udon.")]);
}
