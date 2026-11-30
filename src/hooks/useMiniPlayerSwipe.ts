import { useLayoutEffect, useRef, type MouseEvent, type PointerEvent } from "react";

type Direction = -1 | 1; // Previous or next in the queue.

interface Gesture {
  id: number;
  x: number;
  y: number;
  dragging: boolean;
  offset: number;
  motion: boolean;
}

const ease = "cubic-bezier(0.22, 1, 0.36, 1)";
const translate = (x: number) => "translateX(" + x + "px)";
const frame = (x: number, opacity: number) => ({ transform: translate(x), opacity });

export function useMiniPlayerSwipe(trackKey: string, skip: (direction: Direction) => boolean) {
  const content = useRef<HTMLSpanElement>(null);
  const gesture = useRef<Gesture | null>(null);
  const suppressClick = useRef(false);
  const animation = useRef<Animation | null>(null);
  const pendingSwipe = useRef<Direction | null>(null);

  useLayoutEffect(() => {
    const el = content.current;
    if (el) el.style.transform = "";
    gesture.current = null;
    const direction = pendingSwipe.current;
    pendingSwipe.current = null;
    if (!el || direction === null) return;
    animation.current?.cancel();
    animation.current = el.animate(
      [frame(direction * Math.min(84, el.clientWidth * 0.34), 0.24), frame(0, 1)],
      { duration: 280, easing: ease },
    );
  }, [trackKey]);

  function onPointerDown(e: PointerEvent<HTMLDivElement>) {
    if (!e.isPrimary || e.button !== 0) return;
    suppressClick.current = false;
    if (e.pointerType !== "touch" && e.pointerType !== "pen") return;
    gesture.current = {
      id: e.pointerId,
      x: e.clientX,
      y: e.clientY,
      dragging: false,
      offset: 0,
      motion: !matchMedia("(prefers-reduced-motion: reduce)").matches,
    };
  }

  function onPointerMove(e: PointerEvent<HTMLDivElement>) {
    const swipe = gesture.current;
    const el = content.current;
    if (!swipe || swipe.id !== e.pointerId || !el) return;
    const dx = e.clientX - swipe.x;
    const dy = e.clientY - swipe.y;
    if (!swipe.dragging) {
      if (Math.max(Math.abs(dx), Math.abs(dy)) < 8) return;
      suppressClick.current = true;
      if (Math.abs(dx) <= Math.abs(dy) * 1.15) {
        gesture.current = null;
        return;
      }
      swipe.dragging = true;
      pendingSwipe.current = null;
      animation.current?.cancel();
    }
    const limit = el.clientWidth * 0.55;
    swipe.offset = Math.max(-limit, Math.min(limit, dx));
    if (swipe.motion) el.style.transform = translate(swipe.offset);
  }

  function finish(e: PointerEvent<HTMLDivElement>, canceled = false) {
    const swipe = gesture.current;
    if (!swipe || swipe.id !== e.pointerId) return;
    gesture.current = null;
    const el = content.current;
    if (!swipe.dragging || !el) return;
    const dx = e.clientX - swipe.x;
    const direction = dx < 0 ? 1 : -1;
    const threshold = Math.min(64, e.currentTarget.clientWidth * 0.22);
    const changed = !canceled && Math.abs(dx) >= threshold && skip(direction);
    if (!swipe.motion) return;

    el.style.transform = "";
    const frames = [frame(swipe.offset, 1)];
    if (changed) {
      pendingSwipe.current = direction;
      // If playback doesn't report a new song in time, bring the current card back.
      frames.push(frame(swipe.offset - direction * 30, 0.3));
    }
    frames.push(frame(0, 1));
    const settle = el.animate(frames, { duration: changed ? 420 : 220, easing: ease });
    animation.current = settle;
    settle.onfinish = () => {
      if (animation.current === settle) pendingSwipe.current = null;
    };
  }

  function onClickCapture(e: MouseEvent<HTMLDivElement>) {
    if (!suppressClick.current || e.detail === 0) return;
    suppressClick.current = false;
    e.preventDefault();
    e.stopPropagation();
  }

  return {
    content,
    handlers: {
      onPointerDown,
      onPointerMove,
      onPointerUp: (e: PointerEvent<HTMLDivElement>) => finish(e),
      onPointerCancel: (e: PointerEvent<HTMLDivElement>) => finish(e, true),
      onLostPointerCapture: (e: PointerEvent<HTMLDivElement>) => finish(e, true),
      onClickCapture,
    },
  };
}
