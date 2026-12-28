# noera

Noera is a personal knowledge graph that your AI assistant reads and writes through the
[Model Context Protocol](https://modelcontextprotocol.io) (MCP). It keeps notes, to-dos, links,
your profile and your skills in your own Postgres database, connects them, keeps every earlier
version and finds them by meaning.

The search model runs on your CPU. What the assistant reads through Noera goes to that assistant,
so choose one you trust with it.

## What you need

- Linux, or Windows with WSL2. These steps are for Ubuntu 24.04; run them all inside Linux.
- [Docker](https://docs.docker.com/get-started/get-docker/) with Docker Compose, for the database.
  Under WSL2 this can be Docker Desktop with WSL integration turned on, or Docker Engine inside
  WSL.
- A network connection for the first setup. It downloads the model
  [`google/embeddinggemma-2`](https://huggingface.co/google/embeddinggemma-2) (about 1.5 GB) from
  Hugging Face. No Hugging Face account or token is needed.
- About 5 GB of free disk space, and memory to spare: embedding a long text can take up to 2.5 GB.

Install the build tools:

```sh
sudo apt update
sudo apt install build-essential pkg-config libssl-dev git curl
```

Then install [Rust](https://www.rust-lang.org/tools/install) with `rustup`.

## Set up

### 1. Build and install

```sh
git clone https://github.com/DavPoly/noera.git
cd noera
rustup toolchain install
cargo install --path . --locked
```

This puts the `noera` program in `~/.cargo/bin`. The first build takes several minutes. If
`rustup toolchain install` asks for a toolchain name, run `rustup self update` and try again.

### 2. Start the database

[`compose.yaml`](compose.yaml) runs Postgres with [pgvector](https://github.com/pgvector/pgvector),
listening on your own machine only. In the `noera` directory, pick a password made of letters and
digits (it goes into a URL) and run:

```sh
export NOERA_DB_PASSWORD=<your password>
docker compose up -d --wait
export DATABASE_URL="postgres://noera:${NOERA_DB_PASSWORD}@127.0.0.1:5432/noera"
```

If port 5432 is taken, also `export NOERA_DB_PORT=5433` before `docker compose up`, and use 5433
in `DATABASE_URL`.

The password is set when the database is first created; changing the variable later does not
change it. In a new shell, export `NOERA_DB_PASSWORD` and `DATABASE_URL` again (and
`NOERA_DB_PORT`, if you changed it) before you use Docker Compose or `noera`. The database starts again with Docker. Your data is in a Docker volume
(`noera_noera-data`): `docker compose down` keeps it, `docker compose down -v` erases it.

To use your own Postgres instead, it needs the pgvector extension, and the user in `DATABASE_URL`
must be allowed to create it and the tables.

### 3. Prepare the database and the model

```sh
noera setup
```

This creates the tables, downloads the model and checks that it runs. It ends with
`setup finished`.

### 4. Connect your MCP client

Noera speaks MCP over stdio: your client starts `noera` itself, so you do not run it yourself.
Add it to the client's MCP server settings. Many clients use this form; check yours for the file
to edit. Use the full path to the program (`which noera` prints it):

```json
{
  "mcpServers": {
    "noera": {
      "command": "/home/<you>/.cargo/bin/noera",
      "env": {
        "DATABASE_URL": "postgres://noera:<your password>@127.0.0.1:5432/noera"
      }
    }
  }
}
```

For a client that runs on Windows while Noera is in WSL2, start it through `wsl.exe`. `WSLENV`
passes `DATABASE_URL` on to Linux. Replace `Ubuntu-24.04` with the name that `wsl -l` shows:

```json
{
  "mcpServers": {
    "noera": {
      "command": "wsl.exe",
      "args": ["-d", "Ubuntu-24.04", "--exec", "/home/<you>/.cargo/bin/noera"],
      "env": {
        "DATABASE_URL": "postgres://noera:<your password>@127.0.0.1:5432/noera",
        "WSLENV": "DATABASE_URL"
      }
    }
  }
}
```

These settings hold your database password, so keep that file private. Restart the client, and it
should list the tools below.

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
| Connections | `connect` | Connects two nodes with a named relationship. |
| | `disconnect` | Removes a connection. |
| | `neighbors` | Lists the nodes connected to a node. |
| To-dos | `list_todos` | Lists to-dos by status, earliest due first. |
| Skills | `list_skills` | Lists skills with their level and where you used them. |
| | `map_skill` | Records that you used, learned or taught a skill in a job, project or other node. |
| | `update_skill_mapping` | Changes the dates or proof of such a record. |
| | `unmap_skill` | Removes such a record. |
| | `restore_skill_mapping` | Brings a removed record back. |

## Things to ask

- "Remember that the boiler was serviced in March." Later: "When was the heating last checked?"
- "Add a to-do to renew my passport, due June 2027." "What is still open?"
- "Save https://www.rust-lang.org as a link about Rust."
- "I worked at Example Ltd as a developer from 2021 to 2023. Add it to my profile."
- "Add Rust as a skill, intermediate level, and note that I used it in that job."
- "Show the history of the boiler note and go back to the first version."
- "Delete the passport to-do." Later: "Bring it back."

A new or changed note is searchable after it has been embedded in the background: seconds, or
minutes for a very long one.

## Update

In the `noera` directory, with `DATABASE_URL` set:

```sh
git pull
rustup toolchain install
cargo install --path . --locked
noera setup
```

Then restart your client.

## If something goes wrong

- `noera` logs to standard error, which most clients keep in a log file.
- Both `noera` and `noera setup` need `DATABASE_URL`.
- The model is kept in `~/.cache/noera`. `HF_HOME`, `FASTEMBED_CACHE_DIR` or `XDG_CACHE_HOME`
  move it. If you set one of these for `noera setup`, set it in the client's `env` too; through
  `wsl.exe`, also add its name to `WSLENV`, as in `"DATABASE_URL:HF_HOME"`.

## License

Copyright (C) 2026 David Pretty

Noera is licensed under the [GNU Affero General Public License, version 3 only](LICENSE)
(`AGPL-3.0-only`).
