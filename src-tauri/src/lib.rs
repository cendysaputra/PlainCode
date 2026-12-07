//! PlainCode: explain selected code line by line in plain Indonesian.

// The desktop glue that uses these modules comes in the next step.
#[allow(dead_code)]
mod lang;
#[allow(dead_code)]
mod llm;
#[allow(dead_code)]
mod secrets;
#[allow(dead_code)]
mod settings;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running PlainCode");
}
