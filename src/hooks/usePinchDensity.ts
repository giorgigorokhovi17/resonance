import { useEffect, type RefObject } from "react";

const STEP = Math.log(1.2);

/** Treat a pinch as a density change, leaving single-finger scroll and taps alone. */
export function usePinchDensity(
  ref: RefObject<HTMLElement>,
  change: ((steps: number) => void) | undefined,
  onStart?: () => void,
) {
  useEffect(() => {
    const el = ref.current;
    if (!el || !change) return;

    let pinching = false;
    let distance = 0;
    const span = (event: TouchEvent) => {
      const [a, b] = [event.touches[0], event.touches[1]];
      return Math.max(1, Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY));
    };
    const start = (event: TouchEvent) => {
      if (event.touches.length < 2) return;
      if (event.cancelable) event.preventDefault();
      if (!pinching) onStart?.();
      pinching = true;
      distance = span(event);
    };
    const move = (event: TouchEvent) => {
      if (!pinching) return;
      if (event.cancelable) event.preventDefault();
      if (event.touches.length !== 2 || !distance) return;
      const next = span(event);
      const steps = Math.trunc(Math.log(distance / next) / STEP);
      if (steps) {
        distance = next;
        change(steps);
      }
    };
    const end = (event: TouchEvent) => {
      if (!pinching) return;
      if (event.cancelable) event.preventDefault();
      distance = event.touches.length === 2 ? span(event) : 0;
      if (event.touches.length === 0) pinching = false;
    };
    const contextMenu = (event: MouseEvent) => {
      if (!pinching) return;
      event.preventDefault();
      event.stopPropagation();
    };

    el.addEventListener("touchstart", start, { passive: false });
    el.addEventListener("touchmove", move, { passive: false });
    el.addEventListener("touchend", end, { passive: false });
    el.addEventListener("touchcancel", end);
    el.addEventListener("contextmenu", contextMenu, true);
    return () => {
      el.removeEventListener("touchstart", start);
      el.removeEventListener("touchmove", move);
      el.removeEventListener("touchend", end);
      el.removeEventListener("touchcancel", end);
      el.removeEventListener("contextmenu", contextMenu, true);
    };
  }, [ref, change, onStart]);
}
