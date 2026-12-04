use super::*;

impl Workspace {
    pub(crate) fn load_welcome(&mut self) {
        let Some(service) = self.service.clone() else {
            return;
        };
        let isolated = self.isolated;
        self.launch(async move { WorkspaceEvent::Welcome(service.welcome(isolated).await) });
    }

    pub(crate) fn receive_welcome(&mut self, event: Event) {
        self.welcome.welcome = event.ok();
    }

    pub(super) fn pair_from_welcome(&mut self, cx: &mut Context<Self>) {
        self.navigate(Page::Capture, cx);
    }

    pub(super) fn skip_welcome(&mut self, cx: &mut Context<Self>) {
        self.welcome.dismissed = true;
        cx.notify();
    }
}
