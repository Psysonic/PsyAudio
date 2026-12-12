import {
  type MouseEvent,
  type PointerEvent,
  type ReactNode,
  useEffect,
  useRef,
  useState,
} from "react";
import type { VinylGap } from "../../ipc/vinyl";
import { cutPoint } from "./cuts";

/** Width of one bar and the space after it, in CSS pixels. */
const BAR = 3;
const SPACE = 1;

export interface WaveformProps {
  peaks: number[];
  /** Seconds per peak. */
  step: number;
  /** The seconds shown, left to right edge. */
  from: number;
  to: number;
  /** Bars between these seconds are drawn in the accent colour (the part under the magnifier). */
  lit?: [number, number];
  /** Pauses drawn as dashed lines. */
  gaps?: VinylGap[];
  /**
   * Peaks drawn behind (same `step`), in a muted colour: the side before cleaning, with `peaks`
   * then the cleaned side in front.
   */
  behind?: number[];
  className?: string;
  /** Called with the seconds under the pointer: on press, while dragging, on release. */
  onPointer?: (at: number, phase: "down" | "move" | "up", e: PointerEvent<HTMLDivElement>) => void;
  /** Called with the seconds under the pointer on a double-click. */
  onDouble?: (at: number, e: MouseEvent<HTMLDivElement>) => void;
  /** Marks, labels and the like laid over the waveform; positioned with {@link xOf}. */
  children?: ReactNode;
}

/** The share of the width (0..1) where second `at` lies when `from` to `to` is shown. */
export function xOf(at: number, from: number, to: number): number {
  return to > from ? (at - from) / (to - from) : 0;
}

/** The loudest peak (0..1) of every bar when `bars` bars show `from` to `to`. */
export function barPeaks(
  peaks: number[],
  step: number,
  from: number,
  to: number,
  bars: number,
): number[] {
  const per = (to - from) / Math.max(1, bars);
  return Array.from({ length: bars }, (_, b) => {
    const lo = Math.max(0, Math.floor((from + b * per) / step));
    const hi = Math.min(peaks.length, Math.max(lo + 1, Math.ceil((from + (b + 1) * per) / step)));
    let m = 0;
    for (let i = lo; i < hi; i++) m = Math.max(m, peaks[i] ?? 0);
    return m / 255;
  });
}

function color(el: Element, name: string): string {
  return getComputedStyle(el).getPropertyValue(name).trim() || "#888";
}

/** A waveform drawn as bars around the middle line, with marks laid over it. */
export function Waveform({
  peaks,
  step,
  from,
  to,
  lit,
  gaps,
  behind,
  className,
  onPointer,
  onDouble,
  children,
}: WaveformProps) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [size, setSize] = useState<[number, number]>([0, 0]);
  const dragging = useRef(false);

  useEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(([e]) => {
      if (e) setSize([e.contentRect.width, e.contentRect.height]);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const c = canvas.current;
    const ctx = c?.getContext("2d");
    const [w, h] = size;
    if (!c || !ctx || w === 0 || h === 0) return;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(w * dpr);
    c.height = Math.round(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);
    const bars = Math.floor(w / (BAR + SPACE));
    const levels = barPeaks(peaks, step, from, to, bars);
    const wave = color(c, "--wave");
    const on = color(c, "--wave-on");
    const mid = h / 2;
    const per = (to - from) / Math.max(1, bars);
    if (behind) {
      ctx.fillStyle = color(c, "--wave-behind");
      barPeaks(behind, step, from, to, bars).forEach((l, b) => {
        const half = Math.max(0.5, l * (mid - 2));
        ctx.fillRect(b * (BAR + SPACE), mid - half, BAR, half * 2);
      });
    }
    levels.forEach((l, b) => {
      const t = from + (b + 0.5) * per;
      ctx.fillStyle = lit && t >= lit[0] && t <= lit[1] ? on : wave;
      const half = Math.max(0.5, l * (mid - 2));
      ctx.fillRect(b * (BAR + SPACE), mid - half, BAR, half * 2);
    });
    if (gaps) {
      ctx.strokeStyle = color(c, "--text-secondary");
      ctx.lineWidth = 1;
      for (const g of gaps) {
        if (g.end < from || g.start > to) continue;
        for (const [at, dash] of [
          [g.start, [3, 3]],
          [g.end, [3, 3]],
          [cutPoint(g), [6, 4]],
        ] as const) {
          const x = Math.round(xOf(at, from, to) * w) + 0.5;
          ctx.setLineDash([...dash]);
          ctx.beginPath();
          ctx.moveTo(x, 0);
          ctx.lineTo(x, h);
          ctx.stroke();
        }
      }
      ctx.setLineDash([]);
    }
  }, [peaks, step, from, to, lit, gaps, behind, size]);

  const at = (e: MouseEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    return from + ((e.clientX - r.left) / Math.max(1, r.width)) * (to - from);
  };

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: mouse use only; the slider around it takes the same actions from the keyboard
    <div
      ref={box}
      className={`waveform${className ? ` ${className}` : ""}`}
      onPointerDown={(e) => {
        if (!onPointer || e.button !== 0) return;
        dragging.current = true;
        e.currentTarget.setPointerCapture?.(e.pointerId);
        onPointer(at(e), "down", e);
      }}
      onPointerMove={(e) => {
        if (dragging.current) onPointer?.(at(e), "move", e);
      }}
      onPointerUp={(e) => {
        if (!dragging.current) return;
        dragging.current = false;
        onPointer?.(at(e), "up", e);
      }}
      // an interrupted drag (focus lost, touch cancelled) ends where the mark last was
      onPointerCancel={(e) => {
        if (!dragging.current) return;
        dragging.current = false;
        onPointer?.(at(e), "up", e);
      }}
      onLostPointerCapture={() => {
        dragging.current = false;
      }}
      onDoubleClick={(e) => onDouble?.(at(e), e)}
    >
      {/* biome-ignore lint/a11y/noAriaHiddenOnFocusable: the canvas only draws; it takes no focus */}
      <canvas ref={canvas} aria-hidden="true" />
      {children}
    </div>
  );
}
