use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::Result;
pub use libedgeapp::MOCK_DATA_FILENAME;
use libedgeapp::{AppSource, EdgeServer, Event, Metadata, MockData, ServeRequest, ServerConfig};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::api::edge_app::setting::SettingType;
use crate::commands::edge_app::manifest::EdgeAppManifest;
use crate::commands::edge_app::EdgeAppCommand;
use crate::commands::serde_utils::format_yaml;
use crate::commands::CommandError;

/// The CLI has always pointed `cors_proxy_url` here; players use 3030.
const CLI_CORS_PROXY_URL: &str = "http://127.0.0.1:8080";

/// Starts the Edge App emulator on a free loopback port and returns the URL of
/// the app's root (`http://127.0.0.1:<port>/edge/<id>`).
///
/// `mock-data.yml` is re-read on every `screenly.js` request so edits show up
/// on reload; without it `screenly.js` 404s and a hint is printed.
///
/// `screenly.signalReadyForRendering()` and `screenly.signalAbort()` are
/// reported in the terminal, once per page load, so developers can see what
/// a player would do with their app.
pub async fn run_server(
    path: &Path,
    secrets: Vec<(String, String)>,
) -> Result<String, anyhow::Error> {
    let (url, mut events) = start_emulator(path, secrets).await?;
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            println!("{}", describe_event(&event));
        }
    });
    Ok(url)
}

fn describe_event(event: &Event) -> &'static str {
    match event {
        Event::ReadyForRender { .. } => {
            "Edge App signalled ready (signalReadyForRendering): a player would now show it."
        }
        Event::Aborted { .. } => {
            "Edge App signalled abort (signalAbort): a player would skip it and not show it."
        }
    }
}

async fn start_emulator(
    path: &Path,
    secrets: Vec<(String, String)>,
) -> Result<(String, UnboundedReceiver<Event>), anyhow::Error> {
    let dir = path.to_path_buf();
    let mock_path = dir.join(MOCK_DATA_FILENAME);
    let config = ServerConfig {
        cors_proxy_url: CLI_CORS_PROXY_URL.to_owned(),
        // Real endpoints, so the signals reach us; a reload re-arms them.
        signal_endpoints: true,
        rearm_on_load: true,
        mock_data: Some(Arc::new(move |_app: &str| read_mock_data(&mock_path))),
        ..Default::default()
    };

    // Everything that can fail goes before `start`: the server keeps running
    // when its handle is dropped, so an early return after it would leak a
    // listener.
    let source = AppSource::directory(&dir)?;
    let (server, events) = EdgeServer::start(config, Metadata::emulator_default()).await?;
    let served = server.serve(ServeRequest {
        name: dir.display().to_string(),
        entrypoint: "index.html".to_owned(),
        // The emulator never holds the page back; this only makes the first
        // ready signal per load count, so it can be reported.
        ready_signal: true,
        source,
        settings: BTreeMap::new(),
        secrets: secrets.into_iter().collect(),
    });

    Ok((
        server.base_url(&served.id).trim_end_matches('/').to_owned(),
        events,
    ))
}

fn read_mock_data(path: &Path) -> Option<MockData> {
    let Ok(content) = fs::read_to_string(path) else {
        eprintln!(
            "Mock data does not exist. Use \"screenly edge-app run --generate-mock-data\" to create mock data."
        );
        return None;
    };
    match MockData::from_yaml(&content) {
        Ok(data) => Some(data),
        Err(e) => {
            eprintln!("Failed to parse mock data: {e}");
            None
        }
    }
}

impl EdgeAppCommand {
    pub fn run(&self, path: &Path, secrets: Vec<(String, String)>) -> Result<(), anyhow::Error> {
        let address_shared = Arc::new(Mutex::new(None));
        let address_clone = address_shared.clone();

        let runtime = tokio::runtime::Runtime::new().unwrap();
        let path = path.to_path_buf();
        runtime.block_on(async {
            tokio::spawn(async move {
                let address = run_server(path.as_path(), secrets).await.unwrap();
                let mut locked_address = address_clone.lock().unwrap();
                *locked_address = Some(address);
            })
            .await
            .unwrap();

            while address_shared.lock().unwrap().is_none() {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }

            println!(
                "Edge App emulator is running at {}/index.html",
                address_shared.lock().unwrap().as_ref().unwrap()
            );

            if let Err(e) = self.open_browser(&format!(
                "{}/index.html",
                address_shared.lock().unwrap().as_ref().unwrap()
            )) {
                eprintln!("{e}");
            }

            loop {
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });

        Ok(())
    }

    fn open_browser(&self, address: &str) -> Result<(), CommandError> {
        let (command, args) = match std::env::consts::OS {
            "macos" => ("open", vec![address]),
            "windows" => ("cmd", vec!["/C", "start", "", address]),
            "linux" => ("xdg-open", vec![address]),
            _ => {
                return Err(CommandError::OpenBrowserError(
                    "Unsupported OS to open browser".to_string(),
                ))
            }
        };

        let output = std::process::Command::new(command)
            .args(&args)
            .output()
            .expect("Failed to open browser");

        if !output.status.success() {
            return Err(CommandError::OpenBrowserError(format!(
                "Failed to open browser: {}",
                std::str::from_utf8(&output.stderr).unwrap()
            )));
        }

        Ok(())
    }

    pub fn generate_mock_data(&self, path: &Path) -> Result<(), CommandError> {
        let data = fs::read_to_string(path)?;
        let manifest: EdgeAppManifest = serde_yaml::from_str(&data)?;
        let edge_app_dir = path.parent().ok_or(CommandError::MissingField)?;

        if edge_app_dir.join(MOCK_DATA_FILENAME).exists() {
            println!("Mock data for Edge App emulator already exists.");
            return Ok(());
        }

        let default_metadata = Metadata::emulator_default();

        let mut settings: HashMap<String, serde_yaml::Value> = HashMap::new();
        for setting in &manifest.settings {
            if setting.type_ != SettingType::Secret {
                let settings_default_value = match setting.default_value {
                    Some(ref default_value) => default_value.clone(),
                    None => "".to_owned(),
                };
                settings.insert(
                    setting.name.clone(),
                    serde_yaml::Value::String(settings_default_value),
                );
            }
        }

        let mut mock_data: HashMap<String, serde_yaml::Value> = HashMap::new();
        mock_data.insert(
            "metadata".to_string(),
            serde_yaml::to_value(default_metadata)?,
        );
        mock_data.insert("settings".to_string(), serde_yaml::to_value(settings)?);

        let mock_data_yaml = format_yaml(&serde_yaml::to_string(&mock_data)?);

        fs::write(edge_app_dir.join(MOCK_DATA_FILENAME), mock_data_yaml)?;

        println!("Mock data for Edge App emulator was generated.");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::tempdir;

    use super::*;
    use crate::api::edge_app::setting::{Setting, SettingType};
    use crate::authentication::{Authentication, Config};
    use crate::commands::edge_app::test_utils::tests::{
        create_edge_app_manifest_for_test, prepare_edge_apps_test,
    };
    use crate::commands::edge_app::EdgeAppCommand;

    fn setup_temp_dir_with_mock_data() -> tempfile::TempDir {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join(MOCK_DATA_FILENAME);
        let mut file = fs::File::create(file_path).unwrap();

        writeln!(
            file,
            r#"
metadata:
  coordinates:
  - '37.3861'
  - '-122.0839'
  hardware: x86
  hostname: srly-t6kb0ta1jrd9o0w
  location: Silicon Valley, USA
  screen_name: Code Cafe Display
  tags:
  - All Screens
settings:
  multi_line: |
    This is a
    multi-line
    string.
  enable_analytics: 'true'
  override_timezone: ''
  tag_manager_id: ''
"#
        )
        .unwrap();

        dir
    }

    #[tokio::test]
    async fn test_server_should_serve_correct_mock_data() {
        let dir = setup_temp_dir_with_mock_data();
        let dir_path = dir.path().to_path_buf();

        let address = run_server(&dir_path, vec![("key".to_string(), "value".to_string())])
            .await
            .unwrap();
        let resp = reqwest::get(format!("{address}/screenly.js?version=1"))
            .await
            .unwrap();
        let content = resp.text().await.unwrap();
        assert!(content.starts_with("var screenly = {"));
        assert!(content.contains("\"screen_name\": \"Code Cafe Display\""));
        assert!(content.contains("\"tags\": [\n    \"All Screens\"\n  ]"));
        assert!(content.contains("\"enable_analytics\": \"true\""));
        assert!(content.contains("\"key\": \"value\""));
        assert!(content.contains("\"multi_line\": \"This is a\\nmulti-line\\nstring.\\n\""));
        assert!(content.contains("cors_proxy_url: \"http://127.0.0.1:8080\""));
        assert!(content.contains("signalReadyForRendering: function()"));
        assert!(content.contains("signalAbort: function()"));
        assert!(content.contains("/edge/abort/"));
        assert!(content.contains("/edge/ready/"));
    }

    #[tokio::test]
    async fn test_server_without_mock_data() {
        let dir = tempdir().unwrap();
        let dir_path = dir.path().to_path_buf();

        let address = run_server(&dir_path, vec![("key".to_string(), "value".to_string())])
            .await
            .unwrap();
        let resp = reqwest::get(format!("{address}/screenly.js?version=1"))
            .await
            .unwrap();

        assert_eq!(resp.status(), 404);
    }

    #[tokio::test]
    async fn test_server_when_invalid_version_requested_should_return() {
        let dir = setup_temp_dir_with_mock_data();
        let dir_path = dir.path().to_path_buf();

        let address = run_server(&dir_path, vec![("key".to_string(), "value".to_string())])
            .await
            .unwrap();

        let resp = reqwest::get(format!("{address}/screenly.js?version=2"))
            .await
            .unwrap();

        assert_eq!(resp.status(), 404);
    }

    #[tokio::test]
    async fn test_server_should_serve_javascript_with_correct_mime_type() {
        let dir = setup_temp_dir_with_mock_data();
        let dir_path = dir.path().to_path_buf();

        let address = run_server(&dir_path, vec![("key".to_string(), "value".to_string())])
            .await
            .unwrap();
        let resp = reqwest::get(format!("{address}/screenly.js?version=1"))
            .await
            .unwrap();

        // Verify the response is successful
        assert_eq!(resp.status(), 200);

        // Verify the Content-Type header is correct
        let content_type = resp.headers().get("content-type").unwrap();
        assert_eq!(content_type, "application/javascript");
    }

    /// Pulls the URL `screenly.js` posts to for `signal` ("ready"/"abort").
    fn signal_url(js: &str, signal: &str) -> String {
        let marker = format!("/edge/{signal}/");
        let at = js.find(&marker).unwrap();
        let start = js[..at].rfind('"').unwrap() + 1;
        let end = at + js[at..].find('"').unwrap();
        js[start..end].to_owned()
    }

    #[tokio::test]
    async fn test_server_should_report_ready_and_abort_once_per_page_load() {
        let dir = setup_temp_dir_with_mock_data();
        let (address, mut events) = start_emulator(dir.path(), vec![]).await.unwrap();
        let client = reqwest::Client::new();

        for _load in 0..2 {
            let js = client
                .get(format!("{address}/screenly.js?version=1"))
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap();
            for signal in ["ready", "abort", "abort"] {
                let resp = client.post(signal_url(&js, signal)).send().await.unwrap();
                assert_eq!(resp.status(), 200);
            }
            assert!(matches!(
                events.recv().await,
                Some(Event::ReadyForRender { .. })
            ));
            assert!(matches!(events.recv().await, Some(Event::Aborted { .. })));
            assert!(
                events.try_recv().is_err(),
                "second abort must not be reported"
            );
        }
    }

    #[test]
    fn test_describe_event_explains_what_a_player_would_do() {
        let abort = describe_event(&Event::Aborted {
            name: "x".into(),
            abort_id: "a".into(),
        });
        assert!(abort.contains("signalAbort") && abort.contains("skip"));
        let ready = describe_event(&Event::ReadyForRender {
            name: "x".into(),
            ready_id: "r".into(),
        });
        assert!(ready.contains("signalReadyForRendering") && ready.contains("show"));
    }

    #[test]
    fn test_generate_mock_data_creates_file_with_expected_content() {
        let (_dir, command, _mock_server, _manifest, _instance_manifest) =
            prepare_edge_apps_test(false, false);
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test_manifest.yml");

        let manifest = create_edge_app_manifest_for_test(vec![
            Setting {
                name: "asetting".to_string(),
                type_: SettingType::String,
                title: Some("atitle".to_string()),
                optional: false,
                default_value: Some("yes".to_string()),
                is_global: false,
                help_text: "help text".to_string(),
            },
            Setting {
                name: "nsetting".to_string(),
                type_: SettingType::String,
                title: Some("ntitle".to_string()),
                optional: false,
                default_value: Some("".to_string()),
                is_global: false,
                help_text: "help text".to_string(),
            },
        ]);

        EdgeAppManifest::save_to_file(&manifest, &file_path).unwrap();
        command.generate_mock_data(&file_path).unwrap();

        let mock_data_path = dir.path().join(MOCK_DATA_FILENAME);
        assert!(mock_data_path.exists());

        let _generated_content = fs::read_to_string(&mock_data_path).unwrap();
        let _expected_content = r#"metadata:
      coordinates:
        - "37.3861"
        - "-122.0839"
      hostname: "srly-t6kb0ta1jrd9o0w"
      location: "Code Cafe, Mountain View, California"
      screen_name: "Code Cafe Display"
      tags:
        - "All Screens"
    settings:
      asetting: "yes"
      nsetting: ""
    "#;
    }

    #[test]
    fn test_generate_mock_data_excludes_secret_settings() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test_manifest_with_varied_settings.yml");

        let manifest = create_edge_app_manifest_for_test(vec![
            Setting {
                name: "excluded_setting".to_string(),
                type_: SettingType::Secret,
                title: Some("excluded title".to_string()),
                optional: false,
                default_value: None,
                is_global: false,
                help_text: "help text".to_string(),
            },
            Setting {
                name: "included_setting".to_string(),
                type_: SettingType::String,
                title: Some("included title".to_string()),
                optional: false,
                default_value: Some("".to_string()),
                is_global: false,
                help_text: "help text".to_string(),
            },
        ]);

        EdgeAppManifest::save_to_file(&manifest, &file_path).unwrap();
        let config = Config::new("".to_owned());
        let authentication = Authentication::new_with_config(config, "token");
        let command = EdgeAppCommand::new(authentication);
        command.generate_mock_data(&file_path).unwrap();

        let mock_data_path = dir.path().join(MOCK_DATA_FILENAME);
        let content = fs::read_to_string(mock_data_path).unwrap();

        assert!(!content.contains("excluded_setting"));
        assert!(content.contains("included_setting"));
    }
}
