const kept = window[Symbol.for("aurelia.videoPlace")];
const box = (element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return [x, y, width, height];
};
const biggest = (elements) => {
  let best = null;
  let size = 0;
  for (const element of elements) {
    const [, , width, height] = box(element);
    if (width * height > size) [best, size] = [element, width * height];
  }
  return best;
};
const find = () => {
  const full = document.fullscreenElement;
  if (full) return full.matches("video, iframe") ? full : biggest(full.querySelectorAll("video")) ?? biggest(full.querySelectorAll("iframe")) ?? full;
  if (document.pictureInPictureElement) return document.pictureInPictureElement;
  return kept?.last?.isConnected ? kept.last : biggest(document.querySelectorAll("video"));
};
const covers = () => outerWidth >= screen.width - 2 && outerHeight >= screen.height - 2;
let size = "";
let steady = 0;
const settled = () => {
  if (wanted === "full") return !!document.fullscreenElement && covers();
  if (wanted === "back") return document.hidden ? !!find()?.paused : !document.pictureInPictureElement;
  if (wanted !== "page") return true;
  const next = `${innerWidth} ${innerHeight}`;
  steady = next === size ? steady + 1 : 0;
  size = next;
  return !document.fullscreenElement && !covers() && steady > 2;
};
let tries = 0;
let done = false;
const answer = () => {
  done = settled();
  if (!done && ++tries < 14) return void setTimeout(answer, 16);
  const tell = () => {
    const element = find();
    const full = document.fullscreenElement;
    if (kept && element) kept.last = element;
    post("result", JSON.stringify({
      before: (element && kept?.places.get(element)) ?? (full && kept?.places.get(full)) ?? null,
      now: element ? box(element) : null,
      scale: devicePixelRatio,
      width: innerWidth,
      hidden: document.hidden,
      paused: element instanceof HTMLMediaElement && element.paused,
      settled: done,
      full: !!full,
      video: !!element?.matches("video, iframe"),
    }));
  };
  if (wanted === "at once" || document.hidden) return tell();
  requestAnimationFrame(() => requestAnimationFrame(tell));
};
answer();
