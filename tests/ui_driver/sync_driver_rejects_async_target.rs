use aquifer::{
    AsyncReloadTarget, ReloadCause, ReloadDriver, ReloadSummary, WatchHint,
};

struct AsyncOnly;

impl AsyncReloadTarget for AsyncOnly {
    type Error = String;

    fn watch_hints(&self) -> Vec<WatchHint> {
        Vec::new()
    }

    async fn trigger_reload(&self, _cause: ReloadCause) -> Result<ReloadSummary, String> {
        Ok(ReloadSummary {
            generation: 0,
            changed: 0,
        })
    }
}

fn main() {
    let _driver = ReloadDriver::new(AsyncOnly);
}
