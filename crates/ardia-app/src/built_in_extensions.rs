use std::path::Path;

use ardia_state::ProfileId;

use crate::coordinator::AppCoordinator;

const SPEEDCRAFT: &str = "speedcraft";
const INSTALLED_MARK: &str = "Aurelia Built-in Extensions";

fn still_to_install(profile_dir: &Path) -> bool {
    profile_dir.is_absolute() && !profile_dir.join(INSTALLED_MARK).exists()
}

fn note_installed(profile_dir: &Path) -> std::io::Result<()> {
    std::fs::write(profile_dir.join(INSTALLED_MARK), SPEEDCRAFT)
}

impl AppCoordinator {
    pub(crate) fn install_built_in_extensions(&self, profile: &ProfileId) {
        if profile.is_incognito() {
            return;
        }
        let Some(source) = crate::content_blocker::bundled(SPEEDCRAFT) else {
            return;
        };
        let (Some(engine), Some(dir)) = (self.engine(), self.service_profile_dir(profile)) else {
            return;
        };
        if !still_to_install(Path::new(&dir)) {
            return;
        }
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
            if let Err(problem) = note_installed(Path::new(&dir)) {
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
        let profile = tempfile::tempdir().expect("a folder");
        assert!(still_to_install(profile.path()));
        note_installed(profile.path()).expect("a mark");
        assert!(!still_to_install(profile.path()));
        assert!(!still_to_install(Path::new("Default")));
    }
}
