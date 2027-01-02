//! The migration that turns skill mappings into connections.

// A failed expectation is how a test fails.
#![allow(clippy::unwrap_used)]

use noera::common::database::MIGRATOR;
use sqlx::PgPool;

/// A connection: source, relation, target, note, start, end and whether it is live.
type Row = (
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    bool,
);

/// Skills `S` and `T`, notes `A` to `F`, and what the schema before the migration held.
const SEED: &str = "
INSERT INTO nodes (node_type, title, body)
SELECT CASE WHEN title IN ('S', 'T') THEN 'skill' ELSE 'note' END, title, ''
FROM unnest(ARRAY['S', 'T', 'A', 'B', 'C', 'D', 'E', 'F']) AS title;

INSERT INTO edge_types (name) VALUES ('used'), ('cites');

INSERT INTO skill_mappings
    (skill_id, node_id, relation, start_date, end_date, proof, created_at, deleted_at)
SELECT skill.id, node.id, seed.relation, seed.start_date, seed.end_date, seed.proof,
    '2026-01-01Z', seed.deleted_at::timestamptz
FROM (VALUES
    ('A', 'learned', '2020', '2021', 'diploma', NULL),
    ('B', 'used', NULL, NULL, 'gone', '2026-02-01Z'),
    ('D', 'used', '2022', NULL, 'mapped', NULL),
    ('E', 'used', NULL, NULL, NULL, NULL)
) AS seed (node, relation, start_date, end_date, proof, deleted_at)
JOIN nodes AS skill ON skill.title = 'S'
JOIN nodes AS node ON node.title = seed.node;

INSERT INTO edges (source_id, relation, target_id, note, start_date, end_date, deleted_at)
SELECT source.id, seed.relation, target.id, seed.note, seed.start_date, seed.end_date,
    seed.deleted_at::timestamptz
FROM (VALUES
    ('C', 'used', 'S', 'reversed', '2018', NULL, NULL),
    ('C', 'used', 'S', 'older', NULL, NULL, '2026-02-01Z'),
    ('S', 'used', 'D', 'forward', '2001', NULL, NULL),
    ('D', 'used', 'S', 'backward', NULL, '2002', NULL),
    ('S', 'used', 'E', NULL, '2003', NULL, NULL),
    ('E', 'used', 'S', 'from the reversed one', NULL, NULL, NULL),
    ('S', 'used', 'F', NULL, '2020', NULL, NULL),
    ('F', 'used', 'S', 'gap', '2019', '2021', NULL),
    ('A', 'cites', 'S', NULL, NULL, NULL, NULL),
    ('T', 'used', 'S', NULL, NULL, NULL, NULL)
) AS seed (source, relation, target, note, start_date, end_date, deleted_at)
JOIN nodes AS source ON source.title = seed.source
JOIN nodes AS target ON target.title = seed.target;
";

fn row(ends: [&str; 3], note: Option<&str>, period: [Option<&str>; 2], is_live: bool) -> Row {
    let [source, relation, target] = ends.map(str::to_owned);
    let [start, end] =
        period.map(|date: Option<&str>| -> Option<String> { date.map(str::to_owned) });
    (
        source,
        relation,
        target,
        note.map(str::to_owned),
        start,
        end,
        is_live,
    )
}

/// Every connection after the migration, by ends and note.
async fn migrated(pool: &PgPool) -> Vec<Row> {
    MIGRATOR.run_to(14, pool).await.unwrap();
    sqlx::raw_sql(SEED).execute(pool).await.unwrap();
    MIGRATOR.run(pool).await.unwrap();
    sqlx::query_as(
        "SELECT source.title, relation, target.title, note, start_date, end_date, \
           edges.deleted_at IS NULL \
         FROM edges JOIN nodes AS source ON source.id = source_id \
         JOIN nodes AS target ON target.id = target_id \
         ORDER BY source.title COLLATE \"C\", target.title, edges.deleted_at IS NULL, \
           note COLLATE \"C\"",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn mappings_and_reversed_connections_become_connections_from_the_skill(pool: PgPool) {
    let rows: Vec<Row> = migrated(&pool).await;

    let none: [Option<&str>; 2] = [None, None];
    let expected: [Row; 15] = [
        row(["A", "cites", "S"], None, none, true),
        row(
            ["S", "learned", "A"],
            Some("diploma"),
            [Some("2020"), Some("2021")],
            true,
        ),
        row(["S", "used", "B"], Some("gone"), none, false),
        row(["S", "used", "C"], Some("older"), none, false),
        row(
            ["S", "used", "C"],
            Some("reversed"),
            [Some("2018"), None],
            true,
        ),
        row(
            ["S", "used", "D"],
            Some("backward"),
            [None, Some("2002")],
            false,
        ),
        row(
            ["S", "used", "D"],
            Some("forward"),
            [Some("2001"), None],
            false,
        ),
        row(
            ["S", "used", "D"],
            Some("mapped"),
            [Some("2022"), None],
            true,
        ),
        row(
            ["S", "used", "E"],
            Some("from the reversed one"),
            none,
            false,
        ),
        row(["S", "used", "E"], None, [Some("2003"), None], false),
        row(
            ["S", "used", "E"],
            Some("from the reversed one"),
            none,
            true,
        ),
        row(
            ["S", "used", "F"],
            Some("gap"),
            [Some("2019"), Some("2021")],
            false,
        ),
        row(["S", "used", "F"], None, [Some("2020"), None], false),
        row(
            ["S", "used", "F"],
            Some("gap"),
            [Some("2020"), Some("2021")],
            true,
        ),
        row(["T", "used", "S"], None, none, true),
    ];
    assert_eq!(rows, expected);
    let tables: Option<String> = sqlx::query_scalar("SELECT to_regclass('skill_mappings')::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(tables, None);
}

#[sqlx::test(migrations = false)]
async fn migrated_mappings_keep_their_times(pool: PgPool) {
    migrated(&pool).await;

    let kept: Vec<(String, bool, bool)> = sqlx::query_as(
        "SELECT title, edges.created_at = '2026-01-01Z', \
           edges.deleted_at IS NOT DISTINCT FROM '2026-02-01Z' \
         FROM edges JOIN nodes ON nodes.id = target_id \
         WHERE note IN ('diploma', 'gone', 'mapped') ORDER BY title",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    let expected: [(String, bool, bool); 3] = [
        ("A".into(), true, false),
        ("B".into(), true, true),
        ("D".into(), true, false),
    ];
    assert_eq!(kept, expected);
}
