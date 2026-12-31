#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use burrow_core::{Config, Core};
use serde_json::Value;
use tauri::{Emitter, Manager, RunEvent, State};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::OnceCell;

/// Opened on first use so that a failure reaches the window as a message.
#[derive(Default)]
struct Engine(OnceCell<Arc<Core>>);

#[tauri::command]
async fn call(
    app: tauri::AppHandle,
    engine: State<'_, Engine>,
    method: String,
    args: Value,
) -> Result<Value, String> {
    if method == "restart" {
        if let Some(core) = engine.0.get() {
            core.shutdown().await;
        }
        app.restart();
    }
    let core = engine.0.get_or_try_init(|| open(app)).await?;
    core.call(&method, args).await
}

async fn open(app: tauri::AppHandle) -> Result<Arc<Core>, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let core = Core::open(Config::production(dir.join("engine")))?;
    core.start().await?;

    let mut changes = core.changes();
    let window = app.clone();
    tauri::async_runtime::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match changes.recv().await {
                Ok(change) => drop(window.emit("change", change)),
                // Missed some: have the window refetch everything.
                Err(RecvError::Lagged(_)) => drop(window.emit("change", Value::Null)),
                Err(RecvError::Closed) => return,
            }
        }
    });

    let alerts = core.notifications().await?;
    tauri::async_runtime::spawn(async move {
        while let Some(alert) = alerts.next().await {
            let focused = app
                .webview_windows()
                .values()
                .any(|w| w.is_focused().unwrap_or(false));
            if focused || alert.is_from_self {
                continue;
            }
            let title = alert
                .group_name
                .or(alert.sender.display_name)
                .unwrap_or_else(|| "Sinewave".into());
            let body = alert.preview_text.unwrap_or_else(|| "New message".into());
            let _ = app.notification().builder().title(title).body(body).show();
        }
    });
    Ok(core)
}

fn main() {
    // The engine's futures are deep; Tokio's default 2 MiB stack is tight.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(8 * 1024 * 1024)
        .build()
        .expect("Sinewave could not start its runtime");
    tauri::async_runtime::set(runtime.handle().clone());
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            for window in app.webview_windows().values() {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .manage(Engine::default())
        .invoke_handler(tauri::generate_handler![call])
        .build(tauri::generate_context!())
        .expect("Sinewave could not start")
        .run(|app, event| {
            if let RunEvent::Exit = event
                && let Some(core) = app.state::<Engine>().0.get()
            {
                tauri::async_runtime::block_on(core.shutdown());
            }
        });
}
