fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let config_mgr = chrono_config::ConfigManager::load().expect("load config");
    config_mgr.ensure_default_file().ok();
    let config = config_mgr.config().clone();

    tracing::info!("Starting ChronoConsole");
    chrono_ui::prepare_display();
    chrono_ui::launch(config);
}
