mod context;
mod display;
mod keyboard;
mod properties;
mod search;
mod selection;
mod text;
mod workspace;

use std::collections::HashMap;

use crate::client::PluginEvent;
use crate::host_messages as msg;
use crate::notification::EditorNotification;
use crate::paths::PathStyle;
use crate::port::EditorPort;
use crate::protocol::{Reply, Request, Target};
use crate::sci;
use crate::types::ViewId;
use context::Context;
use search::SearchState;

const MAX_LOGGED_MESSAGES: usize = 1024;
const MAX_STORED_VALUES: usize = 65_536;

#[derive(Clone, Debug, Default)]
pub struct AdapterConfig {
    pub plugins_dir: String,
    pub config_dir: String,
    pub settings_dir: String,
    pub app_path: String,
    pub locale: String,
    pub dark: bool,
    pub paths: PathStyle,
}

#[derive(Default)]
struct ViewState {
    revision: i64,
    target: (usize, usize),
    search_anchor: usize,
    rectangle: (usize, usize),
    search: SearchState,
    numbers: HashMap<(u32, i64), i64>,
    texts: HashMap<(u32, i64), String>,
    indicator: u32,
    indicator_value: i32,
    styling_position: usize,
    status: i64,
    marker_handles: Vec<(usize, u32)>,
    call_tip_position: usize,
    completion_start: usize,
}

struct IdRange {
    next: i32,
    last: i32,
}

impl IdRange {
    fn new(first: i32, last: i32) -> Self {
        Self { next: first, last }
    }

    fn allocate(&mut self, count: i64) -> Option<i32> {
        let count = i32::try_from(count).ok().filter(|&count| count > 0)?;
        let start = self.next;
        let end = start.checked_add(count)?;
        (end <= self.last + 1).then(|| {
            self.next = end;
            start
        })
    }
}

pub struct Adapter {
    config: AdapterConfig,
    views: [ViewState; 2],
    commands: IdRange,
    markers: IdRange,
    indicators: IdRange,
    modified_mask: i32,
    line_number_mode: i64,
    unknown: Vec<(Target, u32)>,
    events: Vec<PluginEvent>,
}

impl Adapter {
    pub fn new(config: AdapterConfig) -> Self {
        let mut views = [ViewState::default(), ViewState::default()];
        views.iter_mut().for_each(|view| view.revision = 1);
        Self {
            config,
            views,
            commands: IdRange::new(msg::DYNAMIC_COMMAND_FIRST, msg::DYNAMIC_COMMAND_LAST),
            markers: IdRange::new(msg::MARKER_FIRST, msg::MARKER_LAST),
            indicators: IdRange::new(msg::INDICATOR_FIRST, msg::INDICATOR_LAST),
            modified_mask: sci::MOD_INSERT_TEXT | sci::MOD_DELETE_TEXT,
            line_number_mode: 0,
            unknown: Vec::new(),
            events: Vec::new(),
        }
    }

    pub fn handle(&mut self, port: &mut dyn EditorPort, request: &Request) -> Reply {
        let reply = match request.target {
            Target::Host => self.host_message(port, request),
            Target::Main => self.editor_message(port, ViewId::Main, request),
            Target::Second => self.editor_message(port, ViewId::Second, request),
        };
        reply.unwrap_or_else(|| {
            let entry = (request.target, request.message);
            if self.unknown.len() < MAX_LOGGED_MESSAGES && !self.unknown.contains(&entry) {
                self.unknown.push(entry);
            }
            Reply::default()
        })
    }

    fn editor_message(
        &mut self,
        port: &mut dyn EditorPort,
        view: ViewId,
        request: &Request,
    ) -> Option<Reply> {
        let state = &mut self.views[view.index()];
        let mut context = Context { port, view, state };
        [
            text::handle,
            selection::handle,
            search::handle,
            keyboard::handle,
            display::handle,
            properties::handle,
        ]
        .into_iter()
        .find_map(|handler| handler(&mut context, request))
    }

    pub fn observe(&mut self, notification: &EditorNotification) {
        if notification.invalidates_text() {
            self.touch();
        }
        if let EditorNotification::DarkModeChanged(dark) = notification {
            self.config.dark = *dark;
        }
    }

    pub fn release_caches(&mut self) {
        for view in &mut self.views {
            view.search.release();
        }
    }

    pub fn modified_mask(&self) -> i32 {
        self.modified_mask
    }

    pub fn unknown_messages(&self) -> &[(Target, u32)] {
        &self.unknown
    }

    pub(crate) fn take_events(&mut self) -> Vec<PluginEvent> {
        std::mem::take(&mut self.events)
    }

    fn touch(&mut self) {
        for view in &mut self.views {
            view.revision += 1;
        }
    }
}

fn done() -> Option<Reply> {
    Some(Reply::default())
}

fn value(value: impl TryInto<i64>) -> Option<Reply> {
    Some(Reply::value(value.try_into().unwrap_or(i64::MAX)))
}

fn flag(value: bool) -> Option<Reply> {
    Some(Reply::value(i64::from(value)))
}

fn text_reply(request: &Request, text: impl Into<Vec<u8>>) -> Option<Reply> {
    let mut reply = Reply::data(text);
    if request.lparam == 0 {
        reply.data = Vec::new();
    }
    Some(reply)
}
