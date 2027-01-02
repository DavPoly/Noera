//! The tools that connect, change, disconnect, restore and walk nodes.

use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::edge_constants::{
    CONNECT_DESCRIPTION, DISCONNECT_DESCRIPTION, NEIGHBORS_DESCRIPTION,
    RESTORE_CONNECTION_DESCRIPTION, UPDATE_CONNECTION_DESCRIPTION,
};
use super::edge_model::{
    ConnectInput, ConnectedOutput, ConnectionOutput, DisconnectInput, NeighborsInput,
    NeighborsOutput, UpdatedConnectionOutput,
};
use crate::common::errors::{Error, ValidationError};
use crate::graph::edges::edge_model::{
    ConnectionDetails, ConnectionKey, NeighborRequest, Neighborhood,
};
use crate::mcp::mcp_tool_server::{McpToolServer, parse_end, parse_id, report};

/// The checked ends and relation of a call, and how they are answered.
fn parse_connection(
    tool: &'static str,
    from: &str,
    to: &str,
    relation: String,
) -> Result<(ConnectionKey, ConnectionOutput), String> {
    let (from, to): (Uuid, Uuid) = (parse_end(tool, "from", from)?, parse_end(tool, "to", to)?);
    let key: ConnectionKey = ConnectionKey::new(from, to, &relation)
        .map_err(|error: ValidationError| -> String { report(tool, &error.into()) })?;
    let output: ConnectionOutput = ConnectionOutput {
        from: from.to_string(),
        to: to.to_string(),
        relation,
    };
    Ok((key, output))
}

/// The checked key of a call that saves a connection, and the connection as it will be saved.
fn parse_saved_connection(
    tool: &'static str,
    input: ConnectInput,
) -> Result<(ConnectionKey, ConnectedOutput), String> {
    let (key, connection): (ConnectionKey, ConnectionOutput) =
        parse_connection(tool, &input.from, &input.to, input.relation)?;
    let details: ConnectionDetails =
        ConnectionDetails::new(input.note.as_deref(), input.start, input.end)
            .map_err(|error: ValidationError| -> String { report(tool, &error.into()) })?;
    Ok((
        key,
        ConnectedOutput {
            connection,
            details,
        },
    ))
}

#[tool_router(router = edge_router, vis = "pub(in crate::mcp)")]
impl McpToolServer {
    #[tool(
        description = CONNECT_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn connect(
        &self,
        Parameters(input): Parameters<ConnectInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<ConnectedOutput>, String> {
        let (key, saved): (ConnectionKey, ConnectedOutput) =
            parse_saved_connection("connect", input)?;
        self.edge_service
            .connect(key, &saved.details, || -> bool {
                cancellation.is_cancelled()
            })
            .await
            .map_err(|error: Error| -> String { report("connect", &error) })?;
        let connection: &ConnectionOutput = &saved.connection;
        tracing::info!(from = %connection.from, to = %connection.to, "nodes connected");
        Ok(Json(saved))
    }

    #[tool(
        description = UPDATE_CONNECTION_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn update_connection(
        &self,
        Parameters(input): Parameters<ConnectInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<UpdatedConnectionOutput>, String> {
        let (key, saved): (ConnectionKey, ConnectedOutput) =
            parse_saved_connection("update_connection", input)?;
        let replaced: ConnectionDetails = self
            .edge_service
            .update(key, &saved.details, || -> bool {
                cancellation.is_cancelled()
            })
            .await
            .map_err(|error: Error| -> String { report("update_connection", &error) })?;
        let connection: &ConnectionOutput = &saved.connection;
        tracing::info!(from = %connection.from, to = %connection.to, "connection updated");
        Ok(Json(UpdatedConnectionOutput { saved, replaced }))
    }

    #[tool(
        description = DISCONNECT_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn disconnect(
        &self,
        Parameters(input): Parameters<DisconnectInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<ConnectionOutput>, String> {
        let (key, connection): (ConnectionKey, ConnectionOutput) =
            parse_connection("disconnect", &input.from, &input.to, input.relation)?;
        self.edge_service
            .disconnect(key, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("disconnect", &error) })?;
        tracing::info!(from = %connection.from, to = %connection.to, "nodes disconnected");
        Ok(Json(connection))
    }

    #[tool(
        description = RESTORE_CONNECTION_DESCRIPTION,
        annotations(read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn restore_connection(
        &self,
        Parameters(input): Parameters<DisconnectInput>,
        cancellation: CancellationToken,
    ) -> Result<Json<ConnectedOutput>, String> {
        let (key, connection): (ConnectionKey, ConnectionOutput) =
            parse_connection("restore_connection", &input.from, &input.to, input.relation)?;
        let details: ConnectionDetails = self
            .edge_service
            .restore(key, || -> bool { cancellation.is_cancelled() })
            .await
            .map_err(|error: Error| -> String { report("restore_connection", &error) })?;
        tracing::info!(from = %connection.from, to = %connection.to, "connection restored");
        Ok(Json(ConnectedOutput {
            connection,
            details,
        }))
    }

    #[tool(
        description = NEIGHBORS_DESCRIPTION,
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn neighbors(
        &self,
        Parameters(input): Parameters<NeighborsInput>,
    ) -> Result<Json<NeighborsOutput>, String> {
        let id: Uuid = parse_id("neighbors", &input.id)?;
        let request: NeighborRequest = NeighborRequest::new(id, input.depth)
            .map_err(|error: ValidationError| -> String { report("neighbors", &error.into()) })?;
        let found: Neighborhood = self
            .edge_service
            .neighbors(request)
            .await
            .map_err(|error: Error| -> String { report("neighbors", &error) })?;
        Ok(Json(found.into()))
    }
}
