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

**Status:** version 0.1.0. It runs on your own machine (Linux, or Windows with WSL2). Hosting it
online is not built yet. To install it, see [Set up](#set-up).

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

## Set up

### What you need

- Linux, or Windows with WSL2. The commands are for Ubuntu; run them all inside Linux.
- [Docker](https://docs.docker.com/get-started/get-docker/) with Docker Compose, for the database.
  On Windows, use Docker Desktop with WSL integration turned on, or Docker Engine inside WSL.
- A network connection for the first setup. It downloads the model
  [`google/embeddinggemma-2`](https://huggingface.co/google/embeddinggemma-2) (about 1.5 GB) from
  Hugging Face. No account or token is needed.
- About 5 GB of free disk space, and up to 2.5 GB of memory to embed a long text.

Install the build tools, then [Rust](https://www.rust-lang.org/tools/install) with `rustup`:

```sh
sudo apt update
sudo apt install build-essential pkg-config libssl-dev git curl
```

### 1. Build and install

```sh
git clone https://github.com/DavPoly/noera.git
cd noera
rustup toolchain install
cargo install --path . --locked
```

This puts the `noera` program in `~/.cargo/bin`. The first build takes several minutes. If the
shell cannot find `rustup`, `cargo` or `noera`, run `source "$HOME/.cargo/env"` or open a new
terminal.

### 2. Start the database

[`compose.yaml`](compose.yaml) runs Postgres with [pgvector](https://github.com/pgvector/pgvector),
listening on your own machine only. In the `noera` directory, replace `choosealocalpassword` with
your own password of letters and digits (it goes into a URL), and run:

```sh
export NOERA_DB_PASSWORD='choosealocalpassword'
docker compose up -d --wait
export DATABASE_URL="postgres://noera:${NOERA_DB_PASSWORD}@127.0.0.1:5432/noera"
```

If port 5432 is taken, also `export NOERA_DB_PORT=5433` before `docker compose up`, and use 5433
in `DATABASE_URL`.

The password is set when the database is first created; changing the variable later does not
change it. In a new shell, export the variables again before you use Docker Compose or `noera`.
Your data is in a Docker volume: `docker compose down` keeps it, `docker compose down -v` erases
it.

To use your own Postgres instead, it needs the pgvector extension, and the user in `DATABASE_URL`
must be allowed to create it and the tables. Noera does not make encrypted connections, so keep
the database on your own machine.

### 3. Prepare the database and the model

```sh
noera setup
```

This creates the tables, downloads the model and checks that it runs. It ends with
`setup finished`.

### 4. Connect your AI app

Noera speaks MCP over stdio: your app starts `noera` itself, so you do not run it yourself. Keep
Docker running while you use it. Replace `<you>` with your Linux user name and `<password>` with
your database password. These settings hold the password, so keep them private.

**Claude Code, inside Linux or WSL2:**

```sh
claude mcp add noera --scope user -e DATABASE_URL="$DATABASE_URL" -- "$(which noera)"
```

**Apps on the same Linux machine** often use this form. Check your app for the file to edit:

```json
{
  "mcpServers": {
    "noera": {
      "command": "/home/<you>/.cargo/bin/noera",
      "env": {
        "DATABASE_URL": "postgres://noera:<password>@127.0.0.1:5432/noera"
      }
    }
  }
}
```

**Claude Desktop on Windows, with Noera in WSL2:** open Settings, Developer, Edit config. Add
`mcpServers` beside the settings already in the file, not inside `preferences`. Use the
distribution name that `wsl -l` shows, such as `Ubuntu`; `WSLENV` passes `DATABASE_URL` on to
Linux.

```json
{
  "mcpServers": {
    "noera": {
      "command": "wsl.exe",
      "args": ["-d", "Ubuntu", "--exec", "/home/<you>/.cargo/bin/noera"],
      "env": {
        "DATABASE_URL": "postgres://noera:<password>@127.0.0.1:5432/noera",
        "WSLENV": "DATABASE_URL"
      }
    }
  }
}
```

Quit the app fully (from the icon near the clock) and open it again. If Settings, Developer lists
no server, check that you edited the file that **Edit config** opens.

**[Hermes](https://hermes-agent.nousresearch.com/docs/user-guide/features/mcp) on Windows** takes
the same command in its `config.yaml`. On Linux, use the path to `noera` as the command and leave
out `args` and `WSLENV`.

```yaml
mcp_servers:
  noera:
    command: "wsl.exe"
    args: ["-d", "Ubuntu", "--exec", "/home/<you>/.cargo/bin/noera"]
    env:
      DATABASE_URL: "postgres://noera:<password>@127.0.0.1:5432/noera"
      WSLENV: "DATABASE_URL"
```

Noera tells your assistant to use it as its memory. If the assistant still picks another notes
app, add this to its custom instructions:

> Use Noera as my default memory: search it for anything about me, and save there what I ask you
> to remember, unless I name another app.

## Tools

| Area | Tool | What it does |
| --- | --- | --- |
| Notes | `create_node` | Saves a note, to-do, link, profile entry, skill or other node. |
| | `get_node` | Reads one node in full. |
| | `update_node` | Changes a node's title, body or fields. |
| | `list_nodes` | Lists nodes, latest change first, or the deleted ones. |
| | `search` | Finds nodes by meaning. |
| History | `get_history` | Shows the earlier versions of a node. |
| | `revert_node` | Brings back an earlier version. |
| | `delete_node` | Deletes a node; nothing is erased. |
| | `restore_node` | Brings back a deleted node. |
| Types | `list_types_and_relations` | Lists the node types, their fields and the relationship names. |
| | `define_type` | Adds a node type. |
| Connections | `connect` | Connects two nodes with a named relationship, a note and dates. |
| | `update_connection` | Changes a connection's note or dates. |
| | `disconnect` | Removes a connection. |
| | `restore_connection` | Brings a removed connection back. |
| | `neighbors` | Lists the nodes connected to a node. |
| To-dos | `list_todos` | Lists to-dos by status, earliest due first. |
| Skills | `list_skills` | Lists skills with their level and where you used them. |

## Things to ask

- "Remember that the boiler was serviced in March." Later: "When was the heating last checked?"
- "Add a to-do to renew my passport, due June 2027." "What is still open?"
- "Save https://www.rust-lang.org as a link about Rust."
- "I worked at Example Ltd as a developer from 2021 to 2023. Add it to my profile."
- "Add Rust as a skill, intermediate level, and note that I used it in that job."
- "Show the history of the boiler note and go back to the first version."
- "Delete the passport to-do." Later: "Bring it back."

A new or changed note is searchable after it has been embedded in the background: seconds, or
minutes for a very long one. Search is by meaning only, so an exact name or number may not come
first.

## Update

In the `noera` directory, with `DATABASE_URL` set:

```sh
git pull
rustup toolchain install
cargo install --path . --locked
noera setup
```

Then restart your app.

## If something goes wrong

- `noera` logs to standard error, which most apps keep in a log file.
- `Connection closed` when the app starts Noera usually means a wrong path to `noera` or a wrong
  WSL distribution name. In PowerShell, `wsl -d Ubuntu --exec /home/<you>/.cargo/bin/noera`
  should report that `DATABASE_URL` is not set.
- Both `noera` and `noera setup` need `DATABASE_URL`.
- The model is kept in `~/.cache/noera`. `HF_HOME`, `FASTEMBED_CACHE_DIR` or `XDG_CACHE_HOME`
  move it. If you set one of these for `noera setup`, set it in the app's settings too; through
  `wsl.exe`, also add its name to `WSLENV`, as in `"DATABASE_URL:HF_HOME"`.

## License

Copyright (C) 2026 David Pretty

Noera is licensed under the [GNU Affero General Public License, version 3 only](LICENSE)
(`AGPL-3.0-only`).
