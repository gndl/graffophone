use std::path::{Path, PathBuf};
use gtk::{RecentData, RecentManager};
use crate::gtk::prelude::RecentManagerExt;

use crate::config;

const URI_PREFIX: &str = "file://";

pub fn find_file_path() -> Option<PathBuf> {
    let app_id = glib::GString::from(config::app_id());
    let mut nearest_registration = 0;
    let mut file_path = None;

    for recent_info in RecentManager::default().items() {
        if recent_info.applications().contains(&app_id) {
            let last_session_registration = recent_info.modified().to_unix();
            
            if last_session_registration > nearest_registration && recent_info.exists() {
                
                if let Some(path) = recent_info.uri_display() {
                    file_path = Some(PathBuf::from(path));
                    nearest_registration = last_session_registration;
                }
            }
        }
    }
    file_path
}

pub fn register_file_path(file_path: &Path) {
    if let Some(path) = file_path.to_str() {
        let uri = format!("{URI_PREFIX}{path}");

        if !RecentManager::default().add_full(
            &uri,
            &RecentData::new(
                Some(path),
                Some("Graffophone Session Record"),
                "text/plain",
                config::app_id(),
                "graffophone",
                &["Audio"],
                false,
            )
        ) {
            println!("Graffophone session record {} not registered.", path);
        }
    }
}

