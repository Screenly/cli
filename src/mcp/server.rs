//! MCP server handler implementation.

use std::sync::Arc;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{ServerCapabilities, ServerInfo};
use rmcp::{schemars, tool, tool_handler, tool_router, ServiceExt};
use serde::Deserialize;
use serde_json::json;

use crate::authentication::Authentication;
use crate::mcp::tools::asset::AssetTools;
use crate::mcp::tools::asset_group::AssetGroupTools;
use crate::mcp::tools::edge_app::EdgeAppTools;
use crate::mcp::tools::label::LabelTools;
use crate::mcp::tools::playlist::PlaylistTools;
use crate::mcp::tools::playlist_item::PlaylistItemTools;
use crate::mcp::tools::screen::ScreenTools;
use crate::mcp::tools::shared_playlist::SharedPlaylistTools;

// ============ PARAMETER STRUCTS ============

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UuidParam {
    #[schemars(description = "UUID of the resource")]
    pub uuid: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AssetCreateParam {
    #[schemars(description = "Title of the asset")]
    pub title: String,
    #[schemars(description = "Source URL of the asset (web page, image, or video URL)")]
    pub source_url: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AssetUpdateParam {
    #[schemars(description = "UUID of the asset to update")]
    pub uuid: String,
    #[schemars(description = "New title for the asset")]
    pub title: Option<String>,
    #[schemars(description = "JavaScript code to inject into web assets")]
    pub js_injection: Option<String>,
    #[schemars(description = "HTTP headers as JSON object")]
    pub headers: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TitleParam {
    #[schemars(description = "Title")]
    pub title: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AssetGroupUpdateParam {
    #[schemars(description = "UUID of the asset group")]
    pub uuid: String,
    #[schemars(description = "New title")]
    pub title: String,
}

/// Predicate DSL documentation for playlist scheduling.
///
/// Predicates are boolean expressions that control when a playlist is shown.
/// They use three context variables:
/// - `$DATE`: Current date as Unix timestamp in milliseconds
/// - `$TIME`: Time of day in milliseconds since midnight (0-86400000)
/// - `$WEEKDAY`: Day of week (0=Monday, 1=Tuesday, ..., 6=Sunday)
///
/// Comparisons: `$DATE` takes `<=`, `=` or `>=`; `$TIME` takes `<=`, `>=` or
/// `BETWEEN {min, max}`; `$WEEKDAY` takes `IN {val1, val2, ...}`.
/// Combine them with `AND`, `OR`, `NOT` and parentheses. `TRUE` and `FALSE` are also valid.
///
/// Examples:
/// - `TRUE` - Always show
/// - `$WEEKDAY IN {0, 1, 2, 3, 4}` - Weekdays only
/// - `$TIME BETWEEN {32400000, 61200000}` - 9 AM to 5 PM
/// - `$TIME >= 32400000 AND $TIME <= 61200000 AND NOT $WEEKDAY IN {5, 6}` - Business hours
const _PREDICATE_DSL_DOCS: () = ();

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlaylistCreateParam {
    #[schemars(description = "Title of the playlist")]
    pub title: String,
    #[schemars(
        description = "Predicate expression for when to show the playlist. Uses DSL with $DATE (ms timestamp; <=, =, >=), $TIME (ms since midnight, 0-86400000; <=, >=, BETWEEN {min,max}), $WEEKDAY (0=Mon to 6=Sun; IN {values}). Combine with AND, OR, NOT and parentheses. Examples: 'TRUE' (always), '$WEEKDAY IN {0,1,2,3,4}' (weekdays), 'NOT $WEEKDAY IN {5,6}' (no weekends), '$TIME BETWEEN {32400000, 61200000}' (9AM-5PM). Default: TRUE"
    )]
    pub predicate: Option<String>,
    #[schemars(description = "Whether this is a priority playlist")]
    pub priority: Option<bool>,
    #[schemars(description = "Whether the playlist is enabled")]
    pub is_enabled: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlaylistUpdateParam {
    #[schemars(description = "UUID of the playlist")]
    pub uuid: String,
    #[schemars(description = "New title")]
    pub title: Option<String>,
    #[schemars(
        description = "New predicate expression. Uses DSL with $DATE (ms timestamp; <=, =, >=), $TIME (ms since midnight, 0-86400000; <=, >=, BETWEEN {min,max}), $WEEKDAY (0=Mon to 6=Sun; IN {values}). Combine with AND, OR, NOT and parentheses. Examples: 'TRUE' (always), '$WEEKDAY IN {0,1,2,3,4}' (weekdays), 'NOT $WEEKDAY IN {5,6}' (no weekends), '$TIME BETWEEN {32400000, 61200000}' (9AM-5PM)"
    )]
    pub predicate: Option<String>,
    #[schemars(description = "Set as priority playlist")]
    pub priority: Option<bool>,
    #[schemars(description = "Enable or disable")]
    pub is_enabled: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlaylistItemCreateParam {
    #[schemars(description = "UUID of the playlist")]
    pub playlist_uuid: String,
    #[schemars(description = "UUID of the asset to add")]
    pub asset_uuid: String,
    #[schemars(description = "Duration in seconds")]
    pub duration: u32,
    #[schemars(description = "Position in the playlist")]
    pub position: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlaylistItemUpdateParam {
    #[schemars(description = "UUID of the playlist")]
    pub playlist_uuid: String,
    #[schemars(description = "UUID of the playlist item")]
    pub item_uuid: String,
    #[schemars(description = "New duration in seconds")]
    pub duration: Option<u32>,
    #[schemars(description = "New position")]
    pub position: Option<u64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlaylistItemDeleteParam {
    #[schemars(description = "UUID of the playlist")]
    pub playlist_uuid: String,
    #[schemars(description = "UUID of the playlist item")]
    pub item_uuid: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct NameParam {
    #[schemars(description = "Name")]
    pub name: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LabelUpdateParam {
    #[schemars(description = "UUID of the label")]
    pub uuid: String,
    #[schemars(description = "New name")]
    pub name: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LabelScreenParam {
    #[schemars(description = "UUID of the label")]
    pub label_uuid: String,
    #[schemars(description = "UUID of the screen")]
    pub screen_uuid: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LabelPlaylistParam {
    #[schemars(description = "UUID of the label")]
    pub label_uuid: String,
    #[schemars(description = "UUID of the playlist")]
    pub playlist_uuid: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SharedPlaylistParam {
    #[schemars(description = "UUID of the playlist")]
    pub playlist_uuid: String,
    #[schemars(description = "UUID of the team")]
    pub team_uuid: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AppUuidParam {
    #[schemars(description = "UUID of the Edge App")]
    pub app_uuid: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct EdgeAppPublishFromHtmlParam {
    #[schemars(description = "Name of the Edge App")]
    pub name: String,
    #[schemars(
        description = "Full HTML source of the page or Claude Artifact. Use this when uploading HTML as a Screenly app. Fragments are wrapped into a complete document."
    )]
    pub html: String,
    #[schemars(
        description = "Existing Edge App UUID. Prefer this when known. If omitted, the tool reuses the app_id saved locally for this exact name from a previous publish on this machine, or creates a new app."
    )]
    pub app_id: Option<String>,
    #[schemars(description = "Optional description stored on the Edge App version")]
    pub description: Option<String>,
}

// ============ SERVER STRUCT ============

/// MCP Server for Screenly API
#[derive(Clone)]
pub struct ScreenlyMcpServer {
    auth: Arc<Authentication>,
}

impl ScreenlyMcpServer {
    /// Create a new ScreenlyMcpServer instance.
    pub fn new() -> Result<Self, crate::authentication::AuthenticationError> {
        let auth = Authentication::new()?;
        Ok(Self {
            auth: Arc::new(auth),
        })
    }

    /// Run the MCP server on stdio transport.
    pub async fn run(self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let service = self
            .serve(rmcp::transport::stdio())
            .await
            .inspect_err(|e| {
                log::error!("Failed to start MCP server: {}", e);
            })?;
        service.waiting().await?;
        Ok(())
    }
}

// ============ TOOL IMPLEMENTATIONS ============

#[tool_router]
impl ScreenlyMcpServer {
    // ============ SCREEN TOOLS ============

    #[tool(
        description = "List all screens with their status, hardware info, and sync state.",
        annotations(title = "List Screens", read_only_hint = true, open_world_hint = false)
    )]
    fn screen_list(&self) -> String {
        match ScreenTools::list(&self.auth) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Get a screen by UUID.",
        annotations(title = "Get Screen", read_only_hint = true, open_world_hint = false)
    )]
    fn screen_get(&self, Parameters(UuidParam { uuid }): Parameters<UuidParam>) -> String {
        match ScreenTools::get(&self.auth, &uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    // ============ ASSET TOOLS ============

    #[tool(
        description = "List all assets with their type, status, and metadata.",
        annotations(title = "List Assets", read_only_hint = true, open_world_hint = false)
    )]
    fn asset_list(&self) -> String {
        match AssetTools::list(&self.auth) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Get an asset by UUID.",
        annotations(title = "Get Asset", read_only_hint = true, open_world_hint = false)
    )]
    fn asset_get(&self, Parameters(UuidParam { uuid }): Parameters<UuidParam>) -> String {
        match AssetTools::get(&self.auth, &uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Create a new asset from a URL. Supports web pages, images, and videos.",
        annotations(
            title = "Create Asset",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    fn asset_create(
        &self,
        Parameters(AssetCreateParam { title, source_url }): Parameters<AssetCreateParam>,
    ) -> String {
        match AssetTools::create(&self.auth, &title, &source_url) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Update an asset's properties (title, js_injection, headers).",
        annotations(
            title = "Update Asset",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn asset_update(
        &self,
        Parameters(AssetUpdateParam {
            uuid,
            title,
            js_injection,
            headers,
        }): Parameters<AssetUpdateParam>,
    ) -> String {
        match AssetTools::update(&self.auth, &uuid, title, js_injection, headers) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Delete an asset by UUID.",
        annotations(
            title = "Delete Asset",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn asset_delete(&self, Parameters(UuidParam { uuid }): Parameters<UuidParam>) -> String {
        match AssetTools::delete(&self.auth, &uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    // ============ ASSET GROUP TOOLS ============

    #[tool(
        description = "List all asset groups (folders for organizing assets).",
        annotations(
            title = "List Asset Groups",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    fn asset_group_list(&self) -> String {
        match AssetGroupTools::list(&self.auth) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Create a new asset group.",
        annotations(
            title = "Create Asset Group",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    fn asset_group_create(
        &self,
        Parameters(TitleParam { title }): Parameters<TitleParam>,
    ) -> String {
        match AssetGroupTools::create(&self.auth, &title) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Update an asset group.",
        annotations(
            title = "Update Asset Group",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn asset_group_update(
        &self,
        Parameters(AssetGroupUpdateParam { uuid, title }): Parameters<AssetGroupUpdateParam>,
    ) -> String {
        match AssetGroupTools::update(&self.auth, &uuid, &title) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Delete an asset group. WARNING: Also deletes all assets in the group.",
        annotations(
            title = "Delete Asset Group",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn asset_group_delete(&self, Parameters(UuidParam { uuid }): Parameters<UuidParam>) -> String {
        match AssetGroupTools::delete(&self.auth, &uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    // ============ PLAYLIST TOOLS ============

    #[tool(
        description = "List all playlists.",
        annotations(
            title = "List Playlists",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    fn playlist_list(&self) -> String {
        match PlaylistTools::list(&self.auth) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Create a new playlist.",
        annotations(
            title = "Create Playlist",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    fn playlist_create(
        &self,
        Parameters(PlaylistCreateParam {
            title,
            predicate,
            priority,
            is_enabled,
        }): Parameters<PlaylistCreateParam>,
    ) -> String {
        match PlaylistTools::create(&self.auth, &title, predicate, priority, is_enabled) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Update a playlist.",
        annotations(
            title = "Update Playlist",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn playlist_update(
        &self,
        Parameters(PlaylistUpdateParam {
            uuid,
            title,
            predicate,
            priority,
            is_enabled,
        }): Parameters<PlaylistUpdateParam>,
    ) -> String {
        match PlaylistTools::update(&self.auth, &uuid, title, predicate, priority, is_enabled) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Delete a playlist by UUID.",
        annotations(
            title = "Delete Playlist",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn playlist_delete(&self, Parameters(UuidParam { uuid }): Parameters<UuidParam>) -> String {
        match PlaylistTools::delete(&self.auth, &uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    // ============ PLAYLIST ITEM TOOLS ============

    #[tool(
        description = "List all items in a playlist.",
        annotations(
            title = "List Playlist Items",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    fn playlist_item_list(&self, Parameters(UuidParam { uuid }): Parameters<UuidParam>) -> String {
        match PlaylistItemTools::list(&self.auth, &uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Add an asset to a playlist.",
        annotations(
            title = "Add Asset to Playlist",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    fn playlist_item_create(
        &self,
        Parameters(PlaylistItemCreateParam {
            playlist_uuid,
            asset_uuid,
            duration,
            position,
        }): Parameters<PlaylistItemCreateParam>,
    ) -> String {
        match PlaylistItemTools::create(&self.auth, &playlist_uuid, &asset_uuid, duration, position)
        {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Update a playlist item (duration, position).",
        annotations(
            title = "Update Playlist Item",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn playlist_item_update(
        &self,
        Parameters(PlaylistItemUpdateParam {
            playlist_uuid,
            item_uuid,
            duration,
            position,
        }): Parameters<PlaylistItemUpdateParam>,
    ) -> String {
        match PlaylistItemTools::update(&self.auth, &playlist_uuid, &item_uuid, duration, position)
        {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Remove an item from a playlist.",
        annotations(
            title = "Remove Playlist Item",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn playlist_item_delete(
        &self,
        Parameters(PlaylistItemDeleteParam {
            playlist_uuid,
            item_uuid,
        }): Parameters<PlaylistItemDeleteParam>,
    ) -> String {
        match PlaylistItemTools::delete(&self.auth, &playlist_uuid, &item_uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    // ============ LABEL TOOLS ============

    #[tool(
        description = "List all labels. Labels group screens and target playlists.",
        annotations(title = "List Labels", read_only_hint = true, open_world_hint = false)
    )]
    fn label_list(&self) -> String {
        match LabelTools::list(&self.auth) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Create a new label.",
        annotations(
            title = "Create Label",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    fn label_create(&self, Parameters(NameParam { name }): Parameters<NameParam>) -> String {
        match LabelTools::create(&self.auth, &name) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Update a label.",
        annotations(
            title = "Update Label",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn label_update(
        &self,
        Parameters(LabelUpdateParam { uuid, name }): Parameters<LabelUpdateParam>,
    ) -> String {
        match LabelTools::update(&self.auth, &uuid, &name) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Delete a label.",
        annotations(
            title = "Delete Label",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn label_delete(&self, Parameters(UuidParam { uuid }): Parameters<UuidParam>) -> String {
        match LabelTools::delete(&self.auth, &uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Attach a label to a screen.",
        annotations(
            title = "Attach Label to Screen",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn label_link_screen(
        &self,
        Parameters(LabelScreenParam {
            label_uuid,
            screen_uuid,
        }): Parameters<LabelScreenParam>,
    ) -> String {
        match LabelTools::link_screen(&self.auth, &label_uuid, &screen_uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Remove a label from a screen.",
        annotations(
            title = "Detach Label from Screen",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn label_unlink_screen(
        &self,
        Parameters(LabelScreenParam {
            label_uuid,
            screen_uuid,
        }): Parameters<LabelScreenParam>,
    ) -> String {
        match LabelTools::unlink_screen(&self.auth, &label_uuid, &screen_uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Attach a label to a playlist.",
        annotations(
            title = "Attach Label to Playlist",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn label_link_playlist(
        &self,
        Parameters(LabelPlaylistParam {
            label_uuid,
            playlist_uuid,
        }): Parameters<LabelPlaylistParam>,
    ) -> String {
        match LabelTools::link_playlist(&self.auth, &label_uuid, &playlist_uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Remove a label from a playlist.",
        annotations(
            title = "Detach Label from Playlist",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn label_unlink_playlist(
        &self,
        Parameters(LabelPlaylistParam {
            label_uuid,
            playlist_uuid,
        }): Parameters<LabelPlaylistParam>,
    ) -> String {
        match LabelTools::unlink_playlist(&self.auth, &label_uuid, &playlist_uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    // ============ SHARED PLAYLIST TOOLS ============

    #[tool(
        description = "List shared playlists.",
        annotations(
            title = "List Shared Playlists",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    fn shared_playlist_list(&self) -> String {
        match SharedPlaylistTools::list(&self.auth) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Share a playlist with another team.",
        annotations(
            title = "Share Playlist with Team",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn shared_playlist_create(
        &self,
        Parameters(SharedPlaylistParam {
            playlist_uuid,
            team_uuid,
        }): Parameters<SharedPlaylistParam>,
    ) -> String {
        match SharedPlaylistTools::create(&self.auth, &playlist_uuid, &team_uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Unshare a playlist from a team.",
        annotations(
            title = "Unshare Playlist from Team",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    fn shared_playlist_delete(
        &self,
        Parameters(SharedPlaylistParam {
            playlist_uuid,
            team_uuid,
        }): Parameters<SharedPlaylistParam>,
    ) -> String {
        match SharedPlaylistTools::delete(&self.auth, &playlist_uuid, &team_uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    // ============ EDGE APP TOOLS ============

    #[tool(
        description = "List all Edge Apps.",
        annotations(
            title = "List Edge Apps",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    fn edge_app_list(&self) -> String {
        match EdgeAppTools::list(&self.auth) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "List settings for an Edge App.",
        annotations(
            title = "List Edge App Settings",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    fn edge_app_list_settings(
        &self,
        Parameters(AppUuidParam { app_uuid }): Parameters<AppUuidParam>,
    ) -> String {
        match EdgeAppTools::list_settings(&self.auth, &app_uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "List instances of an Edge App.",
        annotations(
            title = "List Edge App Instances",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    fn edge_app_list_instances(
        &self,
        Parameters(AppUuidParam { app_uuid }): Parameters<AppUuidParam>,
    ) -> String {
        match EdgeAppTools::list_instances(&self.auth, &app_uuid) {
            Ok(result) => result,
            Err(e) => json!({"error": e}).to_string(),
        }
    }

    #[tool(
        description = "Publish HTML as a Screenly app (Edge App). Use when the user says upload this as a Screenly app or Edge App. Wraps the page for unattended digital signage (no mouse/keyboard; auto-rotates tab panels and carousel slides), creates an instance so it appears in Content, and deploys. Remembers app_id/instance_id by name on this machine. Omit app_id to create or to update a remembered name; pass app_id to target a specific app.",
        annotations(
            title = "Publish Screenly App from HTML",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = true
        )
    )]
    async fn edge_app_publish_from_html(
        &self,
        Parameters(EdgeAppPublishFromHtmlParam {
            name,
            html,
            app_id,
            description,
        }): Parameters<EdgeAppPublishFromHtmlParam>,
    ) -> String {
        let auth = Arc::clone(&self.auth);
        match tokio::task::spawn_blocking(move || {
            EdgeAppTools::publish_from_html(
                &auth,
                &name,
                &html,
                app_id.as_deref(),
                description.as_deref(),
            )
        })
        .await
        {
            Ok(Ok(result)) => result,
            Ok(Err(e)) => json!({"error": e}).to_string(),
            Err(e) => json!({"error": format!("Publish task failed: {}", e)}).to_string(),
        }
    }
}

// ============ SERVER HANDLER ============

#[tool_handler]
impl rmcp::ServerHandler for ScreenlyMcpServer {
    fn get_info(&self) -> ServerInfo {
        // ServerInfo is #[non_exhaustive] in rmcp 1.x; use its builder instead of a struct literal.
        ServerInfo::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Screenly MCP Server - Manage digital signage screens, assets, and playlists. \
            Use API_TOKEN environment variable or ~/.screenly file for authentication.\n\n\
            PLAYLIST PREDICATES: Playlists use a predicate DSL for scheduling. Variables: \
            $DATE (Unix ms), $TIME (ms since midnight, 0-86400000), $WEEKDAY (0=Mon..6=Sun). \
            Comparisons: $DATE takes <=, = or >=; $TIME takes <=, >= or BETWEEN {min,max}; \
            $WEEKDAY takes IN {values}. Combine with AND, OR, NOT and parentheses. \
            Examples: 'TRUE' (always show), '$WEEKDAY IN {0,1,2,3,4}' (weekdays only), \
            '$TIME BETWEEN {32400000, 61200000}' (9AM-5PM), \
            '$TIME >= 32400000 AND $TIME <= 61200000 AND NOT $WEEKDAY IN {5, 6}' (business hours). \
            Time reference: 32400000=9AM, 43200000=12PM, 61200000=5PM, 72000000=8PM.\n\n\
            SCREENLY APPS FROM HTML: If the user asks to upload HTML or a Claude Artifact as a \
            Screenly app, app, or Edge App, call edge_app_publish_from_html with the full HTML \
            source (not asset_create, which needs a public URL). This creates the app, deploys it, \
            and creates an instance so it appears in Content and can be scheduled on a screen. \
            The tool saves app_id and instance_id locally by name (~/.screenly.d/mcp-edge-apps.json). \
            To update later, call again with the same name and revised HTML; pass app_id when known, \
            otherwise the remembered name is enough. Keep the returned app_id and instance_id in mind \
            for the rest of the conversation.",
        )
    }
}
