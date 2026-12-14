// Match the drawer's --nav-ease for programmatic scroll positions.
function navEase(x: number) {
  if (x <= 0 || x >= 1) return x;
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 16; i++) {
    const t = (lo + hi) / 2;
    if (0.6 * t * (1 - t) + t ** 3 < x) lo = t;
    else hi = t;
  }
  return 1 - 0.6 * lo * (1 - lo) ** 2 - (1 - lo) ** 3;
}

export function createScrollMotion(element: HTMLElement) {
  let frame = 0;
  let restore: (() => void) | undefined;

  function cancel() {
    cancelAnimationFrame(frame);
    frame = 0;
    restore?.();
    restore = undefined;
  }

  function to(left: number, duration: number, done = () => {}) {
    cancel();
    const from = element.scrollLeft;
    if (!duration || Math.abs(left - from) < 0.5) {
      element.scrollTo({ left, behavior: "instant" });
      done();
      return;
    }
    const snap = element.style.scrollSnapType;
    element.style.scrollSnapType = "none";
    restore = () => {
      element.style.scrollSnapType = snap;
    };
    const start = performance.now();
    const tick = (now: number) => {
      const progress = Math.min(1, (now - start) / duration);
      const eased = navEase(progress);
      element.scrollTo({ left: from + (left - from) * eased, behavior: "instant" });
      if (progress < 1) frame = requestAnimationFrame(tick);
      else {
        cancel();
        done();
      }
    };
    frame = requestAnimationFrame(tick);
  }

  return { to, cancel };
}
