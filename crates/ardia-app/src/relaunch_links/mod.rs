use std::cell::RefCell;

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub(crate) use windows::watch;

thread_local! {
    static HANDED_OVER: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn take() -> Vec<String> {
    HANDED_OVER.take()
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn app_links(launch: &[u16]) -> Option<Vec<String>> {
    let mut fields = launch.split(|unit| *unit == 0);
    if String::from_utf16_lossy(fields.next()?) != "START" {
        return None;
    }
    let command_line = String::from_utf16_lossy(fields.nth(1)?);
    Some(
        command_line
            .split_whitespace()
            .map(|argument| argument.trim_matches('"'))
            .filter(|argument| argument.starts_with("ardia://"))
            .take(crate::launch_open::LAUNCH_URLS)
            .map(str::to_owned)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::app_links;

    fn launch(text: &str) -> Option<Vec<String>> {
        app_links(&text.encode_utf16().collect::<Vec<_>>())
    }

    #[test]
    fn only_the_apps_own_links_are_read_from_another_launch() {
        assert_eq!(
            launch(
                "START\0C:\\Users\\a\0\"C:\\Aurelia\\Aurelia.exe\" \"ardia://settings/privacy\" https://a.test/ ardia://settings\0"
            ),
            Some(vec![
                "ardia://settings/privacy".to_owned(),
                "ardia://settings".to_owned()
            ])
        );
        assert_eq!(launch("START\0C:\\\0Aurelia.exe\0"), Some(Vec::new()));
        assert_eq!(launch("OTHER\0C:\\\0ardia://settings\0"), None);
        assert_eq!(launch("START"), None);
    }
}
