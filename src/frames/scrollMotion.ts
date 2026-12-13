export const ENTER_MS = 250;
export const EXIT_MS = 220;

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
      const eased = 1 - (1 - progress) ** 3;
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
