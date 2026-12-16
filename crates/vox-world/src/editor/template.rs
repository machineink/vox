//! The clipboard's answers (a copy's `CopyDone`) and saving it as a template from the page (`ToServer::SaveTemplate`, step 6 of
//! docs/design/world-generators.md): the page's `SaveTemplate` command becomes a request the box
//! tool's system sends, the world answers `TemplateSaved` or refuses, and the page hears either
//! under its `ref`. Refusals travel the editor's ordinary refusal path (`EditorState::refused`).

use super::{ClipInfo, EditorState, Event, MAX_TRACKED};
use crate::client::WorldClient;
use vox_core::wire::{ToServer, WireAnchor};

/// A `SaveTemplate` from the page, until it is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRequest {
    pub name: String,
    pub tags: Vec<String>,
    pub ground: u8,
    pub anchors: Vec<WireAnchor>,
    pub page: Option<u32>,
}

/// Sends `req` to the world, numbered like an edit. With no clipboard it is refused to the page
/// without asking the world; with no link, as `Offline`.
pub fn send_save(w: &WorldClient, state: &mut EditorState, req: SaveRequest) -> Result<u32, Event> {
    let refused = |why: &str, text: &str| Event::Refused {
        id: 0,
        r#ref: req.page,
        why: why.into(),
        text: text.into(),
    };
    if !w.linked() {
        return Err(refused("Offline", "the world isn't connected right now"));
    }
    if state.clip.is_none() {
        return Err(refused(
            "Nothing",
            "copy a box first: there is nothing to save",
        ));
    }
    let id = state.fresh_id();
    state.saves_out.insert(id);
    while state.saves_out.len() > MAX_TRACKED {
        state.saves_out.pop_first();
    }
    if let Some(page) = req.page {
        state.fill_refs.insert(id, page);
        while state.fill_refs.len() > MAX_TRACKED {
            state.fill_refs.pop_first();
        }
    }
    w.send_entity(&ToServer::SaveTemplate {
        id,
        name: req.name,
        tags: req.tags,
        ground: req.ground,
        anchors: req.anchors,
    });
    Ok(id)
}

impl EditorState {
    /// The world wrote the template saved under `id`: the page hears it under its `ref`. None for
    /// a save this client did not send.
    pub(crate) fn template_saved(&mut self, id: u32) -> Option<Event> {
        if !self.saves_out.remove(&id) {
            return None;
        }
        Some(Event::TemplateSaved {
            r#ref: self.fill_refs.remove(&id),
        })
    }

    /// The world kept the box copied under `id` (`ToClient::CopyDone`): it is the clipboard now, and
    /// the page hears its size and solid count under the copy's `ref`. None for a copy this client
    /// did not send.
    pub(crate) fn copy_done(&mut self, id: u32, size: [u8; 3], solid: u32) -> Option<Event> {
        if !self.copies_out.remove(&id) {
            return None;
        }
        self.clip = Some(ClipInfo { size, solid });
        let page = self.fill_refs.remove(&id);
        Some(Event::CopyDone {
            r#ref: page,
            size,
            solid,
        })
    }
}
