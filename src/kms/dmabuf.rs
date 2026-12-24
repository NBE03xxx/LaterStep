//! Advertise the formats supported by the active hardware GLES renderer.
use super::*;
use smithay::{
    backend::{allocator::dmabuf::Dmabuf, renderer::ImportDma},
    reexports::drm::node::{DrmNode, NodeType},
    wayland::dmabuf::{DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, ImportNotifier},
};

impl Kms {
    pub fn enable_dmabuf(&self, app: &mut App) -> Result<()> {
        if !self.require_gpu {
            return Err("DMA-BUF trial requires LATERSTEP_RENDERER=gpu".into());
        }
        let gpu = self.gpu.borrow();
        let gpu = gpu
            .as_ref()
            .filter(|g| !g.virgl)
            .ok_or("DMA-BUF trial requires native hardware GLES")?;
        let node = DrmNode::from_file(&self.card)?
            .node_with_type(NodeType::Render)
            .ok_or("no DRM render node")??;
        let formats = gpu.renderer.dmabuf_formats();
        if formats.iter().next().is_none() {
            return Err("GLES has no DMA-BUF import formats".into());
        }
        let feedback = DmabufFeedbackBuilder::new(node.dev_id(), formats).build()?;
        app.dmabuf
            .create_global_with_default_feedback::<App>(&app.dh, &feedback);
        let renderer = Rc::downgrade(&self.gpu);
        let revoked = self.revoked.clone();
        app.dmabuf_import = Some(Box::new(move |buffer| {
            !revoked.get()
                && renderer.upgrade().is_some_and(|renderer| {
                    renderer
                        .borrow_mut()
                        .as_mut()
                        .is_some_and(|gpu| gpu.renderer.import_dmabuf(buffer, None).is_ok())
                })
        }));
        println!("dmabuf=ready");
        Ok(())
    }
}

pub type Import = Box<dyn FnMut(&Dmabuf) -> bool>;

impl DmabufHandler for App {
    fn dmabuf_state(&mut self) -> &mut smithay::wayland::dmabuf::DmabufState {
        &mut self.dmabuf
    }

    fn dmabuf_imported(&mut self, _: &DmabufGlobal, buffer: Dmabuf, notifier: ImportNotifier) {
        if self
            .dmabuf_import
            .as_mut()
            .is_some_and(|import| import(&buffer))
        {
            let _ = notifier.successful::<App>();
        } else {
            notifier.failed();
        }
    }
}

smithay::delegate_dmabuf!(App);
