/// Version of the shared domain core compiled into this app.
#[tauri::command]
fn core_version() -> &'static str {
    npi_core::VERSION
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![core_version])
        .run(tauri::generate_context!());
    if let Err(err) = result {
        eprintln!("failed to start NPI System: {err}");
        std::process::exit(1);
    }
}
