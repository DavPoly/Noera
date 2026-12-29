# Noera

A personal knowledge graph that an AI assistant can read and write, built in Rust.

Tell your assistant to remember something, and Noera saves it in your own Postgres database. Ask
about it weeks later in different words, and Noera finds it by meaning. It speaks the
[Model Context Protocol](https://modelcontextprotocol.io) (MCP), so any client that supports MCP
over stdio can use it.

```text
You:        Remember that the boiler was serviced in March.
(later)
You:        When was the heating last checked?
Assistant:  Your note says the boiler was serviced in March.
```

**Status:** in development, with no release yet. It runs on your own machine (Linux or WSL2).
Hosting it online is not built yet.

## What it does

- **Saves** notes, to-dos, web links, a profile (work, education, projects and more) and skills.
- **Searches by meaning**, with an embedding model that runs locally on the CPU.
- **Connects** entries with named relationships, such as a skill to the job where it was used.
- **Keeps history**: every earlier version is kept, and deleted entries can be restored.
- **Grows without code changes**: the assistant can define new entry types, each with its own
  fields.

## Built with

Rust (2024 edition) · [Tokio](https://tokio.rs) · PostgreSQL with
[pgvector](https://github.com/pgvector/pgvector) ·
[SQLx](https://github.com/launchbadge/sqlx) · the
[official Rust MCP SDK](https://github.com/modelcontextprotocol/rust-sdk) ·
[EmbeddingGemma](https://huggingface.co/google/embeddinggemma-2) through
[fastembed](https://github.com/Anush008/fastembed-rs) · Docker Compose · GitHub Actions

## How it fits together

```mermaid
flowchart LR
    client[AI assistant] <-->|MCP over stdio| tools[Tool layer]
    tools --> services[Graph services]
    services <--> db[(PostgreSQL + pgvector)]
    worker[Embedding worker] <--> db
    worker --> model[Local embedding model]
    tools -->|embeds queries| model
```

The code is split into [`mcp`](src/mcp) (what the assistant sees), [`graph`](src/graph) (the rules
and the SQL), [`retrieval`](src/retrieval) (chunking, embedding and search) and
[`common`](src/common).

## Engineering decisions worth a look

- **Saving never waits for the model.** A note is stored at once and embedded by a
  [background worker](src/graph/embedding_jobs/embedding_worker.rs). A Postgres advisory lock keeps
  two processes from doing the same work, failures are recorded and retried, and search reports
  what it cannot fully find yet.
- **Long notes are split by their structure.** The
  [chunker](src/retrieval/chunking/chunk_splitter.rs) follows Markdown headings, merges short
  sections and keeps each chunk's heading path as context for the model.
- **Edits cannot silently overwrite each other.** Every change names the revision it was made from
  and is refused if the entry has moved on
  ([version service](src/graph/versioning/version_service.rs)).
- **User-defined types are still validated.** Fields are checked against a
  [JSON Schema](src/graph/fields/field_validation.rs) with limits on size and depth, and off the
  async threads.
- **Private text stays out of the logs.** Error messages that could quote a note or a client
  message are replaced or left unprinted, and a
  [test](tests/serve_command_test.rs) covers the startup case.

## Quality

- [Integration tests](tests) run against a real Postgres database. A stand-in embedder keeps them
  fast; [tests with the real model](tests/real_model_test.rs) are run on demand.
- Every pull request runs [CI](.github/workflows/ci.yml): formatting, Clippy with pedantic lints,
  tests, a dependency license check and a secret scan of the full history. `unsafe` code is
  forbidden.
- Two AI reviews check pull requests: one [against the stated goal](.github/workflows/spec.yml)
  and one for [code quality](.github/workflows/quality.yml), using a
  [written standard](.github/code-quality.md).

## How I work

I build Noera with Claude Code. I decide what it should do, and each change goes through a
[pull request](https://github.com/DavPoly/noera/pulls?q=is%3Apr+is%3Amerged) with a stated goal and
acceptance criteria before I merge it.

## Try it

You need Docker, [Rust](https://www.rust-lang.org/tools/install), a C toolchain with OpenSSL
headers, about 5 GB of disk and up to 2.5 GB of memory. The first setup downloads a model of about
1.5 GB.

```sh
git clone https://github.com/DavPoly/noera.git && cd noera
export NOERA_DB_PASSWORD=choosealocalpassword   # letters and digits only
docker compose up -d --wait
export DATABASE_URL="postgres://noera:${NOERA_DB_PASSWORD}@127.0.0.1:5432/noera"
cargo install --path . --locked
noera setup
```

Then add `noera` to your MCP client as a stdio server, with `DATABASE_URL` in its environment.
[`compose.yaml`](compose.yaml) explains the database settings.

## License

Copyright (C) 2026 David Pretty

Noera is licensed under the [GNU Affero General Public License, version 3 only](LICENSE)
(`AGPL-3.0-only`).
