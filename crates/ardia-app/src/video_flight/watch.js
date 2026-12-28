const key = Symbol.for("aurelia.videoPlace");
if (!window[key]) {
  const places = new WeakMap();
  const note = (event) => {
    if (!event.isTrusted || document.fullscreenElement) return;
    if (event.type === "keydown" && !/^(?:f| |Enter)$/i.test(event.key)) return;
    for (const element of [...event.composedPath(), ...document.querySelectorAll("video")]) {
      if (!(element instanceof Element)) continue;
      const box = element.getBoundingClientRect();
      places.set(element, [box.x, box.y, box.width, box.height]);
    }
  };
  for (const kind of ["pointerdown", "keydown"]) addEventListener(kind, note, { capture: true, passive: true });
  addEventListener("pointerover", (event) => event.target instanceof HTMLIFrameElement && note(event), { capture: true, passive: true });
  Object.defineProperty(window, key, { value: { places, last: null } });
}
post("result", "true");
