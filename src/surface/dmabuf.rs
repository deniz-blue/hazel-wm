use smithay::{
    backend::{
        allocator::{dmabuf::Dmabuf, format::FormatSet},
        drm::DrmNode,
        renderer::ImportDma,
    },
    reexports::wayland_server::DisplayHandle,
    wayland::dmabuf::{DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
};

use crate::{backend::Backend, compositor::Hazel};

const MAX_PENDING_DMABUF_IMPORTS: usize = 256;

impl DmabufHandler for Hazel {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.compositor.protocols.dmabuf_state
    }

    fn dmabuf_imported(&mut self, _: &DmabufGlobal, dmabuf: Dmabuf, notifier: ImportNotifier) {
        if let Backend::Udev(tty) = &mut self.backend {
            answer_dmabuf_import(notifier, tty.import_on_primary_gpu(&dmabuf));
        } else if self.compositor.pending_dmabuf_imports.len() >= MAX_PENDING_DMABUF_IMPORTS {
            notifier.failed();
        } else {
            self.compositor.pending_dmabuf_imports.push((dmabuf, notifier));
        }
    }
}

pub fn create_dmabuf_global(display_handle: &DisplayHandle, dmabuf_state: &mut DmabufState, render_node: Option<DrmNode>, importable_formats: &FormatSet) {
    let feedback = render_node.and_then(|node| DmabufFeedbackBuilder::new(node.dev_id(), importable_formats.iter().copied()).build().ok());
    match feedback {
        Some(feedback) => {
            dmabuf_state.create_global_with_default_feedback::<Hazel>(display_handle, &feedback);
        }
        None => {
            dmabuf_state.create_global::<Hazel>(display_handle, importable_formats.iter().copied());
        }
    }
}

fn answer_dmabuf_import(notifier: ImportNotifier, imported: bool) {
    if imported {
        let _ = notifier.successful::<Hazel>();
    } else {
        notifier.failed();
    }
}

impl Hazel {
    pub fn answer_dmabuf_imports(&mut self, renderer: &mut impl ImportDma) {
        let pending = std::mem::take(&mut self.compositor.pending_dmabuf_imports);
        for (dmabuf, notifier) in pending {
            answer_dmabuf_import(notifier, renderer.import_dmabuf(&dmabuf, None).is_ok());
        }
    }
}
