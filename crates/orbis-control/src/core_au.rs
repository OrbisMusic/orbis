//! Audio Unit chain commands. Plugins load off-thread in the engine, so these return at once.

use crate::core_bus::OrbisCore;
use orbis_types::{OrbisCommand, OrbisResponse};

impl OrbisCore {
    pub(crate) fn handle_au_command(&mut self, cmd: OrbisCommand) -> OrbisResponse {
        match cmd {
            OrbisCommand::ListAuPlugins => OrbisResponse::AuPlugins(self.audio.list_au_plugins()),
            OrbisCommand::SetAuChain { chain } => {
                if chain.is_active() && self.is_dop_locked() {
                    return Self::dop_locked_error("dop_dsp_locked", "Audio Unit processing");
                }
                self.audio.set_au_chain(chain);
                let (chain, slots) = self.audio.capture_au_chain(false);
                OrbisResponse::AuChain { chain, slots }
            }
            OrbisCommand::CaptureAuChain { status_only } => {
                let (chain, slots) = self.audio.capture_au_chain(!status_only);
                OrbisResponse::AuChain { chain, slots }
            }
            OrbisCommand::OpenAuEditor { slot_id } => {
                if self.audio.open_au_editor(slot_id) {
                    OrbisResponse::Ok { message: "opened plugin editor".into() }
                } else {
                    OrbisResponse::Error { code: "au_slot_not_loaded".into(), message: "that plugin is not loaded".into() }
                }
            }
            _ => OrbisResponse::Error { code: "unsupported".into(), message: "not an Audio Unit command".into() },
        }
    }
}
