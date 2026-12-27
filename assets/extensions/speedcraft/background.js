chrome.runtime.onInstalled.addListener(async () => {
  const existing = await chrome.storage.sync.get("settings");
  if (!existing || !existing.settings) {
    // Content script and UI merge with SpeedCraftDefaults automatically;
    // keep storage clean so defaults remain authoritative on first run.
    await chrome.storage.sync.set({ settingsInitialized: true });
  }
});

chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (msg && msg.type === "GET_TAB_INFO") {
    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const tab = tabs && tabs[0];
      sendResponse({ tabId: tab?.id ?? null, url: tab?.url ?? "" });
    });
    return true;
  }
});
