import type { Virtualizer } from "@tanstack/react-virtual";
import { useLayoutEffect, useRef } from "react";

/** Refresh the estimates after a row-size change. Keep the same top row in fixed-height lists. */
export function useVirtualRowHeight(
  virtualizer: Virtualizer<HTMLDivElement, Element>,
  height: number,
  measured = false,
) {
  const previous = useRef(height);
  useLayoutEffect(() => {
    const before = previous.current;
    if (before === height) return;
    previous.current = height;
    const top = virtualizer.scrollElement?.scrollTop ?? 0;
    const margin = virtualizer.options.scrollMargin;
    virtualizer.measure();
    if (measured || top <= margin) return;
    const adjusted = margin + (top - margin) * height / before;
    const frame = requestAnimationFrame(() => virtualizer.scrollToOffset(adjusted));
    return () => cancelAnimationFrame(frame);
  }, [virtualizer, height, measured]);
}
