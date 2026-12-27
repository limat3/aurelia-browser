use std::path::{Path, PathBuf};

use ardia_state::ProfileId;

use crate::coordinator::AppCoordinator;

const SPEEDCRAFT: &str = "speedcraft";
const INSTALLED_MARK: &str = "Aurelia Built-in Extensions";

fn installed_mark(data_dir: &Path, profile_dir: &str) -> Option<PathBuf> {
    let folder = Path::new(profile_dir).file_name()?;
    Some(data_dir.join(INSTALLED_MARK).join(folder))
}

fn note_installed(mark: &Path) -> std::io::Result<()> {
    if let Some(folder) = mark.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(mark, SPEEDCRAFT)
}

impl AppCoordinator {
    pub(crate) fn install_built_in_extensions(&self, profile: &ProfileId) {
        if profile.is_incognito() {
            return;
        }
        let Some(source) = crate::content_blocker::bundled(SPEEDCRAFT) else {
            log::warn!("SpeedCraft isn't in this copy of Aurelia, so it can't install");
            return;
        };
        let (Some(engine), Some(dir)) = (self.engine(), self.service_profile_dir(profile)) else {
            return;
        };
        let mark = self
            .config
            .data_dir
            .as_deref()
            .and_then(|data| installed_mark(data, &dir));
        let Some(mark) = mark.filter(|mark| !mark.exists()) else {
            return;
        };
        let me = self.weak();
        self.spawn(async move {
            let installed = ardia_engine::Services::new(engine.as_ref(), &dir)
                .extensions()
                .install(&source.to_string_lossy())
                .await;
            if let Err(problem) = installed {
                log::warn!("SpeedCraft didn't install, so the next start tries again: {problem}");
                return;
            }
            if let Err(problem) = note_installed(&mark) {
                log::warn!("couldn't note that SpeedCraft is installed: {problem}");
            }
            if let Some(me) = me.upgrade() {
                me.refresh_toolbar_extensions(Some(&dir));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_gets_the_built_in_extension_once_so_removing_it_sticks() {
        let data = tempfile::tempdir().expect("a folder");
        let named = installed_mark(data.path(), "Default").expect("a mark");
        assert!(!named.exists());
        note_installed(&named).expect("a mark");
        let whole = data.path().join("User Data").join("Default");
        assert_eq!(
            installed_mark(data.path(), &whole.to_string_lossy()),
            Some(named.clone())
        );
        assert!(named.exists());
        assert!(
            !installed_mark(data.path(), "Profile 2")
                .expect("a mark")
                .exists()
        );
    }
}
