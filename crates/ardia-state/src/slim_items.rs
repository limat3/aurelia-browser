use crate::settings::{Settings, SettingsPatch};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SlimZone {
    Strip,
    Bar,
}

macro_rules! slim_items {
    ($($item:ident = $key:literal, $title:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum SlimItem {
            $($item,)*
        }

        impl SlimItem {
            pub const ALL: &'static [SlimItem] = &[$(SlimItem::$item,)*];

            pub fn key(self) -> &'static str {
                match self {
                    $(SlimItem::$item => $key,)*
                }
            }

            pub fn title(self) -> &'static str {
                match self {
                    $(SlimItem::$item => $title,)*
                }
            }
        }
    };
}

slim_items! {
    Back = "back", "Back";
    Forward = "forward", "Forward";
    Reload = "reload", "Reload";
    Search = "search", "Search tabs or the web";
    Address = "address", "Address";
    Tabs = "tabs", "Tabs";
    Playing = "playing", "Now playing";
    Tools = "tools", "Tools";
    Bookmarks = "bookmarks", "Bookmarks";
    History = "history", "History";
    Downloads = "downloads", "Downloads";
    Extensions = "extensions", "Extensions";
    OpenSettings = "settings", "Settings";
    SpeedCraft = "speedCraft", "SpeedCraft";
    ReopenTab = "reopenTab", "Reopen Closed Tab";
    SleepOthers = "sleepOthers", "Sleep other tabs";
    SplitView = "splitView", "Split View";
    BookmarkPage = "bookmarkPage", "Bookmark this page";
    CopyLink = "copyLink", "Copy Link";
    Screenshot = "screenshot", "Screenshot";
    Zoom = "zoom", "Zoom";
    Space = "space", "Space";
    Divider = "divider", "Divider";
}

impl SlimItem {
    pub const TOOLS: [SlimItem; 5] = [
        SlimItem::Bookmarks,
        SlimItem::History,
        SlimItem::Downloads,
        SlimItem::Extensions,
        SlimItem::OpenSettings,
    ];

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|item| item.key() == key)
    }

    pub fn repeats(self) -> bool {
        matches!(self, SlimItem::Space | SlimItem::Divider)
    }

    pub fn stays(self) -> bool {
        matches!(self, SlimItem::Tabs | SlimItem::Search | SlimItem::Address)
    }

    pub fn fits(self, zone: SlimZone, with_bar: bool) -> bool {
        match self {
            SlimItem::Search => zone == SlimZone::Strip && !with_bar,
            SlimItem::Address => zone == SlimZone::Bar,
            SlimItem::Tabs | SlimItem::Playing | SlimItem::Tools => zone == SlimZone::Strip,
            _ => zone == SlimZone::Strip || with_bar,
        }
    }
}

fn started(zone: SlimZone, with_bar: bool) -> &'static [SlimItem] {
    use SlimItem::*;
    match (zone, with_bar) {
        (SlimZone::Strip, false) => &[Back, Reload, Search, Tabs, Playing, Tools],
        (SlimZone::Strip, true) => &[Tabs, Playing, Tools],
        (SlimZone::Bar, _) => &[Back, Forward, Reload, Address, BookmarkPage, Extensions],
    }
}

fn key_of(zone: SlimZone, with_bar: bool) -> &'static str {
    match (zone, with_bar) {
        (SlimZone::Strip, false) => "slimStripItems",
        (SlimZone::Strip, true) => "slimStripItemsWithBar",
        (SlimZone::Bar, _) => "slimBarItems",
    }
}

impl Settings {
    pub fn slim_items(&self, zone: SlimZone) -> Vec<SlimItem> {
        let with_bar = self.slim_top_bar;
        let saved = match (zone, with_bar) {
            (SlimZone::Strip, false) => &self.slim_strip_items,
            (SlimZone::Strip, true) => &self.slim_strip_items_with_bar,
            (SlimZone::Bar, _) => &self.slim_bar_items,
        };
        if saved.is_empty() {
            return started(zone, with_bar).to_vec();
        }
        let mut items: Vec<SlimItem> = Vec::with_capacity(saved.len());
        for item in saved.iter().filter_map(|key| SlimItem::from_key(key)) {
            if item.fits(zone, with_bar) && (item.repeats() || !items.contains(&item)) {
                items.push(item);
            }
        }
        for item in started(zone, with_bar) {
            if item.stays() && !items.contains(item) {
                items.push(*item);
            }
        }
        items
    }

    pub fn shows_slim_item(&self, item: SlimItem) -> bool {
        self.slim_items(SlimZone::Strip).contains(&item)
            || (self.slim_top_bar && self.slim_items(SlimZone::Bar).contains(&item))
    }

    pub fn hidden_slim_items(&self) -> Vec<SlimItem> {
        let with_bar = self.slim_top_bar;
        SlimItem::ALL
            .iter()
            .copied()
            .filter(|item| {
                item.fits(SlimZone::Strip, with_bar)
                    || (with_bar && item.fits(SlimZone::Bar, with_bar))
            })
            .filter(|item| item.repeats() || !self.shows_slim_item(*item))
            .collect()
    }

    pub fn move_slim_item(
        &self,
        item: SlimItem,
        from: Option<(SlimZone, usize)>,
        to: Option<(SlimZone, usize)>,
    ) -> Option<SettingsPatch> {
        let with_bar = self.slim_top_bar;
        let allowed = match to {
            Some((zone, _)) => item.fits(zone, with_bar),
            None => !item.stays(),
        };
        if !allowed {
            return None;
        }
        let zones = [SlimZone::Strip, SlimZone::Bar];
        let mut lists = zones.map(|zone| self.slim_items(zone));
        let slot = |zone: SlimZone| usize::from(zone == SlimZone::Bar);
        let mut to = to;
        if let Some((zone, at)) = from {
            let list = &mut lists[slot(zone)];
            if list.get(at) != Some(&item) {
                return None;
            }
            list.remove(at);
            if let Some((onto, place)) = &mut to
                && *onto == zone
                && *place > at
            {
                *place -= 1;
            }
        }
        if let Some((zone, at)) = to {
            let list = &mut lists[slot(zone)];
            list.insert(at.min(list.len()), item);
        }
        let mut patch = SettingsPatch::new();
        for zone in zones {
            let touched = [from, to].into_iter().flatten().any(|(at, _)| at == zone);
            if touched {
                let keys: Vec<&str> = lists[slot(zone)].iter().map(|item| item.key()).collect();
                patch = patch.set(key_of(zone, with_bar), keys);
            }
        }
        Some(patch)
    }

    pub fn pin_slim_tool(&self, item: SlimItem) -> Option<SettingsPatch> {
        let strip = self.slim_items(SlimZone::Strip);
        let place = |list: &[SlimItem], wanted| list.iter().position(|item| *item == wanted);
        if let Some(at) = place(&strip, item) {
            return self.move_slim_item(item, Some((SlimZone::Strip, at)), None);
        }
        let onto = place(&strip, SlimItem::Tools).unwrap_or(strip.len());
        let from = place(&self.slim_items(SlimZone::Bar), item)
            .filter(|_| self.slim_top_bar)
            .map(|at| (SlimZone::Bar, at));
        self.move_slim_item(item, from, Some((SlimZone::Strip, onto)))
    }

    pub fn reset_slim_items() -> SettingsPatch {
        let none: [&str; 0] = [];
        SettingsPatch::new()
            .set("slimStripItems", none)
            .set("slimStripItemsWithBar", none)
            .set("slimBarItems", none)
    }
}

#[cfg(test)]
mod tests {
    use super::SlimItem::*;
    use super::*;
    use crate::settings::SettingsMeta;

    fn after(settings: &Settings, patch: Option<SettingsPatch>) -> Settings {
        let mut settings = settings.clone();
        settings.apply(
            &mut SettingsMeta::default(),
            &patch.expect("an allowed move"),
            false,
            false,
        );
        settings
    }

    #[test]
    fn a_pinned_tool_sits_above_tools_and_unpins_again() {
        let start = Settings::default();
        let pinned = after(&start, start.pin_slim_tool(Extensions));
        assert_eq!(
            pinned.slim_items(SlimZone::Strip),
            [Back, Reload, Search, Tabs, Playing, Extensions, Tools]
        );
        let unpinned = after(&pinned, pinned.pin_slim_tool(Extensions));
        assert!(!unpinned.shows_slim_item(Extensions));
    }

    #[test]
    fn the_layouts_with_and_without_the_top_bar_are_kept_apart() {
        let start = Settings::default();
        let mut with_bar = after(&start, start.pin_slim_tool(History));
        with_bar.slim_top_bar = true;
        assert_eq!(
            with_bar.slim_items(SlimZone::Strip),
            [Tabs, Playing, Tools]
        );
        let moved = after(&with_bar, with_bar.pin_slim_tool(Extensions));
        assert!(!moved.slim_items(SlimZone::Bar).contains(&Extensions));
        assert!(moved.slim_items(SlimZone::Strip).contains(&Extensions));
        assert!(!moved.slim_items(SlimZone::Strip).contains(&History));
    }

    #[test]
    fn moves_keep_their_place_and_refuse_what_does_not_belong() {
        let start = Settings::default();
        let strip = |at| Some((SlimZone::Strip, at));
        let moved = after(&start, start.move_slim_item(Back, strip(0), strip(3)));
        assert_eq!(
            moved.slim_items(SlimZone::Strip),
            [Reload, Search, Back, Tabs, Playing, Tools]
        );
        assert!(start.move_slim_item(Tabs, strip(3), None).is_none());
        assert!(start.move_slim_item(Address, None, strip(0)).is_none());
        assert!(start.move_slim_item(Reload, strip(0), None).is_none());
    }

    #[test]
    fn saved_lists_drop_unknown_and_repeated_items_and_keep_the_tabs() {
        let settings = Settings {
            slim_strip_items: ["space", "back", "back", "space", "gone", "address"]
                .map(str::to_owned)
                .to_vec(),
            ..Settings::default()
        };
        assert_eq!(
            settings.slim_items(SlimZone::Strip),
            [Space, Back, Space, Search, Tabs]
        );
    }
}
