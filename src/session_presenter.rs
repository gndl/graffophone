use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use std::collections::HashMap;
use gtk::RecentManager;
use crate::gtk::prelude::RecentManagerExt;
use gtk::glib;

use luil::ui_connector::UiConnector;

use crate::talker::identifier::{Id, Index, Identifier};
use crate::talker::talker::RTalker;

use crate::session::channel;
use crate::session::band::Operation;
use crate::session::event_bus::{Notification, REventBus};
use crate::session::factory::{Factory, OutputParam};
use crate::session::mixer::{self, RMixer};
use crate::session::session::{self, Session};
use crate::session::state::State;

use crate::mixer_presenter::MixerPresenter;
use crate::output_presenter::{self, OutputPresenter};
use crate::undo_redo_list::UndoRedoList;
use crate::util;

const GSR: &str = "
Sinusoidal 2#Sin
><440
>1<0
>2<1

Pan 17#Pan
><0.5

Mixer 1#Mixer
><0.1
>1<2:0
>1.0.1<1
>1.0.2<17:0
>1.0.3<17:1
";

fn find_more_recent_session_valide_file_path() -> Option<String> {
    let mut removeds = Vec::new();

    for recent_info in RecentManager::default().items() {
        if !recent_info.exists() {
            removeds.push(recent_info.uri())
        }
    }

    for removed in &removeds {
        let _ = RecentManager::default().remove_item(removed);
    }

    for recent_info in RecentManager::default().items() {
        return Some(recent_info.uri().to_string());
    }
    None
}

pub struct SessionPresenter {
    session: Session,
    state: State,
    modified: bool,
    mixers_presenters: Vec<MixerPresenter>,
    undo_redo_list: UndoRedoList,
    ui_count: usize,
    event_bus: REventBus,
}
pub type RSessionPresenter = Rc<RefCell<SessionPresenter>>;

impl SessionPresenter {
    pub fn new_ref(event_bus: &REventBus, file_path: Option<PathBuf>) -> Result<RSessionPresenter, failure::Error> {

        let (mut session, register_file_path) = match file_path {
            Some(file_path) => (Session::from_file(file_path.as_path())?, true),
            None => match find_more_recent_session_valide_file_path() {
                Some(file_path) => (Session::from_file(PathBuf::from(file_path).as_path())?, true),
                None => (Session::new(GSR.to_string())?, false),
            }
        };

        if register_file_path {
            session.file_path().to_str().iter().for_each(|p| { RecentManager::default().add_item(*p); });
        }

        let state = session.state();
        let undo_redo_list = UndoRedoList::new(session.backup_band()?);

        Ok(Rc::new(RefCell::new(Self {
            session,
            state,
            modified: false,
            mixers_presenters: Vec::new(),
            undo_redo_list,
            ui_count: 0,
            event_bus: event_bus.clone(),
        })))
    }

    pub fn new_session(session_presenter: &RSessionPresenter) {
        session_presenter.borrow_mut().exit();
        session_presenter.borrow_mut().receive_new_session(Session::new(GSR.to_string()));
        session_presenter.borrow().notify_new_session();
    }

    pub fn open_session(session_presenter: &RSessionPresenter, file_path: &Path) {
        session_presenter.borrow_mut().exit();
        session_presenter.borrow_mut().receive_new_session(Session::from_file(file_path));
        session_presenter.borrow().notify_new_session();
        session_presenter.borrow().register_session_file_path();
    }

    pub fn save_session(&mut self) {
        let res = self.session.save();
        self.modified = self.modified && res.is_err();

        self.manage_result(res, Some(Notification::SessionSaved));
    }

    pub fn save_session_as(&mut self, file_path: &Path) {
        let file_path = file_path.to_string_lossy().replace("..", ".");
        let res = self.session.save_as(PathBuf::from(file_path).as_path());
        self.modified = self.modified && res.is_err();

        self.manage_result(res, Some(Notification::SessionSavedAs(self.session.file_path().to_owned())));
        self.register_session_file_path();
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    fn receive_new_session(&mut self, result: Result<Session, failure::Error>) {
        match result {
            Ok(mut session) => {
                match session.backup_band() {
                    Ok(band_rep) => self.undo_redo_list.new_state(band_rep),
                    Err(e) => self.event_bus.borrow().notify_error(e),
                }

                self.session = session;
                self.check_state();
            },
            Err(e) => self.event_bus.borrow().notify_error(e),
        }
        self.modified = false;
    }

    fn register_session_file_path(&self) {
        self.session.file_path().to_str().iter().for_each(|p| { RecentManager::default().add_item(*p); });
    }

    pub fn notify(&self, notification: Notification) {
        self.event_bus.borrow().notify(notification);
    }

    fn notify_new_session(&self) {
        self.event_bus.borrow().notify(Notification::NewSession(
            self.session.file_path().to_string_lossy().to_string(),
        ));
    }

    fn manage_result(&self, result: Result<(), failure::Error>, on_ok: Option<Notification>) {
        match result {
            Ok(()) => {
                if let Some(notification) = on_ok {
                    self.event_bus.borrow().notify(notification)
                }
            }
            Err(e) => self.event_bus.borrow().notify_error(e),
        }
    }

    fn manage_state(&mut self, state: State) {

        if state != self.state {
            self.event_bus.borrow().notify(Notification::State(state));
            self.state = state;
        }
    }

    fn manage_state_result(&mut self, result: Result<State, failure::Error>) -> bool {
        match result {
            Ok(state) => {
                self.manage_state(state);
                true
            },
            Err(e) => {
                self.event_bus.borrow().notify_error(e);
                false
            },
        }
    }

    pub fn check_state(&mut self) -> State {
        let state = self.session.state();
        self.manage_state(state);
        self.state
    }

    pub fn init(&self) {
        let res = session::init();
        self.manage_result(res, None);

        let res = Factory::visit(|factory| {
            self.event_bus.borrow().notify(Notification::TalkersRange(
                factory.get_categorized_talkers_label_model(),
            ));
            Ok(())
        });
        self.manage_result(res, None);
        self.notify_new_session();
    }

    pub fn sample_rate(&self) -> usize {
        self.session.sample_rate()
    }
    pub fn set_sample_rate(&mut self, sample_rate: usize) {
        let res = self.session.set_sample_rate(sample_rate);
        self.manage_state_result(res);
    }

    pub fn mixers(&self) -> &HashMap<u32, RMixer> {
        self.session.mixers()
    }

    pub fn talkers(&self) -> &HashMap<u32, RTalker> {
        self.session.talkers()
    }
    pub fn find_talker(&self, talker_id: Id) -> Option<&RTalker> {
        self.session.talkers().get(&talker_id)
    }

    pub fn add_talker(&mut self, talker_model: &str) {
        let talker_id = self.session.produce_next_talker_id();

        if self.modify_band(
            &Operation::AddTalker(
                talker_id,
                talker_model.to_string())) {
            self.event_bus.borrow().notify(Notification::NewTalker);
        }
    }

    pub fn duplicate_talker(&mut self, talker_id: Id) {
        if let Some(tkr) = self.find_talker(talker_id) {
            self.add_talker(&tkr.model())
        }
    }

    pub fn set_talker_data(&mut self, talker_id: Id, data: &str) {

        if self.modify_band(&Operation::SetTalkerData(talker_id, data.to_string())) {
            self.event_bus.borrow().notify(Notification::TalkerChanged);
        }
    }

    pub fn find_compatible_hum_with_voice_in_ear(
        &self,
        _talker_id: Id,
        _ear_idx: Index,
        _voice_tkr_id: Id,
        _voice_port: Index,
    ) -> Result<Index, failure::Error> {
        // TODO : do the job
        Ok(0)
    }

    pub fn modify_band_volatly(&mut self, operation: &Operation) -> bool {
        let res = self.session.modify_band(operation);
        self.manage_state_result(res)
    }

    pub fn modify_band(&mut self, operation: &Operation) -> bool {
        let state_ok = self.modify_band_volatly(operation);

        if state_ok {
            match self.session.backup_band() {
                Ok(band_rep) => self.undo_redo_list.new_state(band_rep),
                Err(e) => self.event_bus.borrow().notify_error(e),
            }
        }
        self.modified = true;

        state_ok
    }

    pub fn get_mixer_tracks_count(&self, mixer_id: Id) -> Option<usize> {
        if let Some(tkr) = self.find_talker(mixer_id) {
            return Some(tkr.ear(mixer::TRACKS_EAR_INDEX).sets_len());
        }
        None
    }

    pub fn set_audible_tracks(&mut self, mixer_id: Id, audible_tracks: Vec<Index>) {
        let res = self.session.set_audible_tracks(mixer_id, audible_tracks);
        self.manage_state_result(res);
    }

    pub fn set_start_tick(&mut self, t: i64) {
        let res = self.session.set_start_tick(t);
        self.manage_state_result(res);
    }

    pub fn set_end_tick(&mut self, t: i64) {
        let res = self.session.set_end_tick(t);
        self.manage_state_result(res);
    }

    fn monitor_state(session_presenter_reference: &RSessionPresenter) {
        let this = session_presenter_reference.clone();

        glib::timeout_add_seconds_local(1, move || {
            match this.borrow_mut().check_state() {
                State::Playing | State::Recording => glib::ControlFlow::Continue,
                _ => glib::ControlFlow::Break,
            }
        });
    }

    pub fn undo(&mut self) {
        if let Some(bd) = self.undo_redo_list.undo() {
            let res = self.session.load_band(bd);

            if self.manage_state_result(res) {
                self.event_bus.borrow().notify(Notification::TalkerChanged);
                self.modified = true;
            }
        }
    }

    pub fn redo(&mut self) {
        if let Some(bd) = self.undo_redo_list.redo() {
            let res = self.session.load_band(bd);

            if self.manage_state_result(res) {
                self.event_bus.borrow().notify(Notification::TalkerChanged);
                self.modified = true;
            }
        }
    }

    pub fn is_modified(&self) -> bool {
        self.modified
    }

    pub fn read_ports_events(&self, talker_id: Id) -> Vec<(u32, u32, Vec<u8>)> {
        match self.session.read_ports_events(talker_id) {
            Ok(port_events) => port_events,
            Err(e) => {
                self.event_bus.borrow().notify_error(e);
                Vec::new()
            },
        }
    }

    // UI
    pub fn add_plugin_handle(&mut self, talker_id: Id, ui_connector: UiConnector) {
        let res = self.session.add_plugin_handle(talker_id, ui_connector);

        if self.manage_state_result(res) {
            self.ui_count += 1;
        }
    }

    pub fn update_band_and_ui_count(&mut self) -> (usize, usize) {
        match self.session.update_band_and_ui_count() {
            Ok((modification_count, ui_count)) => {
                if modification_count > 0 {
                    match self.session.backup_band() {
                        Ok(band_rep) => self.undo_redo_list.new_state(band_rep),
                        Err(e) => self.event_bus.borrow().notify_error(e),
                    }

                    self.modified = true;
                }
                self.ui_count = ui_count;

                (modification_count, ui_count)
            }
            Err(e) => {
                self.event_bus.borrow().notify_error(e);
                (0, 0)
            },
        }
    }

    pub fn ui_count(&self) -> usize {
        self.ui_count
    }

    pub fn play_or_pause(&mut self, monitor: &RSessionPresenter) {

        let (res, monitor_state) = match self.session.state() {
            State::Playing => (self.session.pause(), false),
            _ => (self.session.play(), true),
        };
        self.manage_state_result(res);

        if monitor_state {
            SessionPresenter::monitor_state(monitor);
        }
    }

    pub fn stop(&mut self) {
        let res = self.session.stop();
        self.manage_state_result(res);
    }

    pub fn restart(&mut self, monitor: &RSessionPresenter) {
        let res = self.session.stop();

        if self.manage_state_result(res) {
            let res = self.session.play();

            if self.manage_state_result(res) {
                SessionPresenter::monitor_state(monitor);
            }
        }
    }

    pub fn record(&mut self, monitor: &RSessionPresenter) {
        let res = self.session.record();
        self.manage_state_result(res);
        SessionPresenter::monitor_state(monitor);
    }

    pub fn exit(&mut self) {
        self.undo_redo_list.reset();
        let res = self.session.exit();
        self.manage_state_result(res);
    }


    // Mixers presenters

    pub fn init_mixers_presenters(&mut self) {
        self.mixers_presenters.clear();

        for mixer in self.session.mixers().values() {
            self.mixers_presenters.push(MixerPresenter::new(mixer));
        }
    }

    pub fn mixers_presenters(&self) -> &Vec<MixerPresenter> {
        &self.mixers_presenters
    }

    pub fn visite_mixer<F>(&self, mixer_id: Id, mut f: F) where F: FnMut(&MixerPresenter), {
        for mixer in &self.mixers_presenters {
            if mixer.id() == mixer_id {
                f(mixer);
                break;
            }
        }
    }

    pub fn visite_mutable_mixer<F>(&mut self, mixer_id: Id, mut f: F) where F: FnMut(&mut MixerPresenter), {
        for mixer in self.mixers_presenters.iter_mut() {
            if mixer.id() == mixer_id {
                f(mixer);
                break;
            }
        }
    }

    pub fn visite_mutable_mixer_output<F>(&mut self, mixer_id: Id, output_id: Id, mut f: F) where F: FnMut(&mut OutputPresenter), {
        self.visite_mutable_mixer(mixer_id, |mixer| {
            for output in mixer.mutable_outputs().iter_mut() {
                if output.id() == output_id {
                    f(output);
                    break;
                }
            }
        });
    }

    pub fn set_mixer_output_codec(&mut self, mixer_id: Id, output_id: Id, value_index: usize) {
        let codec_name = output_presenter::CODECS_NAMES[value_index];
        let extention = output_presenter::CODEC_CONTAINERS_EXTENTIONS[value_index];

        self.visite_mutable_mixer_output(mixer_id, output_id, |o| {
            let file_path = util::filename_with_extention(o.file_path(), extention);
            o.set_file_path(&file_path);
            o.set_codec_name(codec_name);
        });
    }

    pub fn set_mixer_output_sample_rate(&mut self, mixer_id: Id, output_id: Id, value_index: usize) {
        let sample_rate = usize::from_str(output_presenter::SAMPLE_RATES[value_index]).unwrap();

        self.visite_mutable_mixer_output(mixer_id, output_id, |o| o.set_sample_rate(sample_rate));
    }

    pub fn set_mixer_output_channel_layout(&mut self, mixer_id: Id, output_id: Id, value_index: usize) {
        let channel_layout = channel::Layout::from_index(value_index);

        self.visite_mutable_mixer_output(mixer_id, output_id, |o| o.set_channel_layout(channel_layout));
    }

    pub fn set_mixer_output_file_path(&mut self, mixer_id: Id, output_id: Id, value: &Path) {
        self.visite_mutable_mixer_output(mixer_id, output_id, |o| o.set_file_path(value));
    }

    pub fn add_mixer_file_output(&mut self, mixer_id: Id) {
        let file_path = util::filename_with_extention(self.session.file_path(), output_presenter::DEFAULT_AUDIO_FILE_EXTENTION);

        self.visite_mutable_mixer(mixer_id, |mixer| {
            let id = mixer.outputs().len() as u32;

            let output = OutputPresenter::new(
                Identifier::new(id, "", "file"), 
                output_presenter::DEFAULT_CODEC,
                output_presenter::DEFAULT_SAMPLE_RATE,
                channel::DEFAULT_LAYOUT,
                file_path.to_owned());

            mixer.add_output(output);
        });
    }

    pub fn remove_mixer_output(&mut self, mixer_id: Id, output_id: Id) {
        self.visite_mutable_mixer(mixer_id, |mixer| mixer.remove_output(output_id));
    }

    pub fn ratify_mixers_outputs(&mut self) {
        let mut operations = Vec::new();

        for mixer_presenter in &self.mixers_presenters {

            let mut outputs_params = Vec::new();

            for output in mixer_presenter.outputs() {
                let output_params = OutputParam::File(
                    output.codec_name().to_string(),
                    output.sample_rate(),
                    output.channel_layout().to_string(),
                    output.file_path().to_owned());

                outputs_params.push(output_params);
            }
            operations.push(Operation::SetMixerOutputs(mixer_presenter.id(), outputs_params));
        }

        let mut operations_ok = true;

        for operation in &operations {
            operations_ok &= self.modify_band(operation);
        }

        if operations_ok {
            self.event_bus.borrow().notify(Notification::TalkerChanged);
        }
    }

    pub fn cancel_mixers_presenters(&mut self) {
        self.mixers_presenters.clear();
    }
}
