use std::path::PathBuf;

extern crate failure;

extern crate cairo;
extern crate gio;
extern crate gtk;

extern crate talker;
extern crate session;

use crate::gtk::prelude::ApplicationExt;
use crate::gtk::prelude::ApplicationExtManual;
use gtk::gdk::Display;
use gtk::{CssProvider, prelude::*, STYLE_PROVIDER_PRIORITY_APPLICATION};

use session::event_bus::EventBus;

mod application_view;
mod config;
mod graph_control;
mod graph_presenter;
mod graph_view;
mod i18n;
mod mixer_control;
mod mixer_presenter;
mod output_presenter;
mod recent_session;
mod session_actions;
mod session_presenter;
mod settings;
mod talker_control;
mod talker_view;
mod talkers_list_view;
mod ui;
mod undo_redo_list;
mod util;

use application_view::ApplicationView;
use session_presenter::SessionPresenter;

fn main() {
    // Initialize locale and translations
    i18n::init();

    // Load resources from installed location
    let res = gio::Resource::load(config::resources_file())
        .expect("Could not load gresource file");
    gio::resources_register(&res);

    let app_id = config::app_id();

    let _settings = settings::Settings::new(app_id);

    // Create a new application
    let application =
        gtk::Application::new(Some(app_id), gio::ApplicationFlags::HANDLES_OPEN);

    application.connect_startup(|_: &gtk::Application| {
        // The CSS "magic" happens here.
        let provider = CssProvider::new();
        provider.load_from_string(include_str!("css/style.css").as_ref());

        // We give the CssProvided to the default screen so the CSS rules we added
        // can be applied to our window.
        gtk::style_context_add_provider_for_display(
            &Display::default().expect("Could not connect to a display."),
            &provider,
            STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });

    application.connect_activate(|app| {
        match init(app, None) {
            Ok(_) => (),
            Err(e) => eprintln!("{}", e),
        }
    });

    application.connect_open(|app, files, _| {
        match init(app, files.first().and_then(|f| f.path())) {
            Ok(_) => (),
            Err(e) => eprintln!("{}", e),
        }
    });

    application.run();

    sourceview5::finalize();
}

fn init(app: &gtk::Application, file_path: Option<PathBuf>) -> Result<(), failure::Error> {
    sourceview5::init();
    let event_bus = EventBus::new_ref();

    let session_presenter = SessionPresenter::new_ref(&event_bus)?;

    settings::create_actions_entries(app, &session_presenter);
    app.set_accels_for_action("window.close", &["<Ctrl>Q"]);

    ApplicationView::new_ref(app, &session_presenter, &event_bus)?;
    session_presenter.borrow().init();

    match file_path {
        Some(file_path) => SessionPresenter::open_session(&session_presenter, &file_path),
        None => SessionPresenter::open_recent_session(&session_presenter),
    };

    Ok(())
}
