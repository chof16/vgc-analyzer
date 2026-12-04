use super::*;

impl Workspace {
    pub(crate) fn poll_import(&mut self) {
        if self.imports.import_loading {
            return;
        }
        if self
            .imports
            .import_status
            .as_ref()
            .is_some_and(|s| matches!(s.phase, Phase::Complete | Phase::Failed | Phase::Cancelled))
        {
            return;
        }
        let (Some(service), Some(id)) = (self.service.clone(), self.imports.import_id.clone())
        else {
            return;
        };
        self.imports.import_loading = true;
        self.launch(async move {
            let result = service.import_status(&id);
            Event::ImportStatus(id, result)
        });
    }

    pub(crate) fn receive_import(
        &mut self,
        id: &str,
        result: Result<ImportStatus, AppError>,
        cx: &mut Context<Self>,
    ) {
        if self.imports.import_id.as_deref() != Some(id) {
            return;
        }
        self.imports.import_loading = false;
        match result {
            Ok(status) => {
                if status.phase == Phase::Complete
                    && !self
                        .imports
                        .import_status
                        .as_ref()
                        .is_some_and(|s| s.phase == Phase::Complete)
                {
                    self.refresh_saved_data(cx);
                }
                self.imports.import_status = Some(status);
                self.imports.import_failure = None;
            }
            Err(e) => self.imports.import_failure = Some(e.message),
        }
    }

    pub(super) fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.import_busy() {
            return;
        }
        self.imports.import_loading = true;
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import replay".into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            match picker.await {
                Ok(Ok(Some(paths))) if paths.len() == 1 => {
                    let path = paths.into_iter().next().unwrap();
                    let _ = view.update_in(cx, |view, _, cx| {
                        if let Some(service) = view.service.clone() {
                            view.imports.import_loading = true;
                            view.launch(async move { Event::ImportStarted(service.import_file(path)) }); cx.notify();
                        }
                    });
                }
                Ok(Ok(_)) => { let _ = view.update_in(cx, |view, _, cx| { view.imports.import_loading = false; cx.notify(); }); }
                _ => { let _ = view.update_in(cx, |view, _, cx| { view.imports.import_loading = false; view.imports.import_failure = Some("The file picker could not open. Check your desktop file-picker service and try again.".into()); cx.notify(); }); }
            }
        }).detach();
    }

    pub(super) fn import_busy(&self) -> bool {
        self.imports.import_loading
            || self.imports.import_status.as_ref().is_some_and(|s| {
                !matches!(s.phase, Phase::Complete | Phase::Failed | Phase::Cancelled)
            })
    }

    pub(super) fn import_action(&mut self, save: bool) {
        let (Some(service), Some(id)) = (self.service.clone(), self.imports.import_id.clone())
        else {
            return;
        };
        self.imports.import_loading = true;
        self.launch(async move {
            let result = (if save {
                service.import_commit(&id)
            } else {
                service.import_cancel(&id)
            })
            .and_then(|_| service.import_status(&id));
            Event::ImportStatus(id, result)
        });
    }
}
