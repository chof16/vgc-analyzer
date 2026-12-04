use crate::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Welcome {
    pub pending: bool,
    pub store_url: Option<String>,
}

fn welcome_pending(saved_battles: bool, paired_extensions: usize) -> bool {
    !saved_battles && paired_extensions == 0
}

impl Application {
    pub async fn welcome(&self, isolated: bool) -> Result<Welcome, AppError> {
        let store_url = (!isolated).then(|| self.extension_store_url()).flatten();
        let db = self.jobs.db.clone();
        blocking(move || {
            let library = Library::open(&db)?;
            let pending = welcome_pending(
                !library.list(0)?.is_empty(),
                library.paired_extensions()?.len(),
            );
            Ok(Welcome { pending, store_url })
        })
        .await
    }
}

#[cfg(test)]
mod tests;
