import React, { useRef, useState } from "react";

interface TactileSliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  defaultValue?: number;
  disabled?: boolean;
  decimals?: number;
  unit?: string;
  accentGradient?: string;
  onStartDrag: () => void;
  onChange: (value: number) => void;
  onCommit: (value: number) => void;
}

export const TactileSlider: React.FC<TactileSliderProps> = ({
  label,
  value,
  min,
  max,
  step = 1,
  defaultValue = 0,
  disabled = false,
  decimals = 0,
  unit = "",
  accentGradient,
  onStartDrag,
  onChange,
  onCommit,
}) => {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState(false);

  const clampAndSnap = (raw: number) => {
    const clamped = Math.max(min, Math.min(max, raw));
    const snapped = Math.round(clamped / step) * step;
    const factor = Math.pow(10, decimals);
    return Math.round(snapped * factor) / factor;
  };

  const valueFromPointer = (clientX: number) => {
    const el = trackRef.current;
    if (!el) return value;
    const rect = el.getBoundingClientRect();
    const t = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(rect.width, 1)));
    return clampAndSnap(min + t * (max - min));
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (disabled) return;
    if (e.detail === 2) {
      // Double-click resets directly
      onStartDrag();
      onCommit(defaultValue);
      return;
    }
    e.currentTarget.setPointerCapture(e.pointerId);
    setDragging(true);
    onStartDrag();
    const next = valueFromPointer(e.clientX);
    onChange(next);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging || disabled) return;
    const next = valueFromPointer(e.clientX);
    onChange(next);
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    setDragging(false);
    const next = valueFromPointer(e.clientX);
    onCommit(next);
  };

  const handleDoubleClick = () => {
    if (disabled) return;
    onStartDrag();
    onCommit(defaultValue);
  };

  const pct = ((value - min) / (max - min)) * 100;
  const isBipolar = min < 0 && max > 0;
  const zeroPct = ((0 - min) / (max - min)) * 100;

  const fillLeft = isBipolar ? Math.min(pct, zeroPct) : 0;
  const fillWidth = isBipolar ? Math.abs(pct - zeroPct) : pct;

  const isModified = Math.abs(value - defaultValue) > 1e-4;
  const formatted =
    (value > 0 && isBipolar ? "+" : "") + value.toFixed(decimals) + unit;

  return (
    <div
      className={`group py-1.5 ${disabled ? "opacity-40 pointer-events-none" : ""}`}
      onDoubleClick={handleDoubleClick}
    >
      <div className="flex items-center justify-between mb-1">
        <span
          className={`text-[12px] transition-colors ${
            isModified ? "text-zinc-100 font-medium" : "text-zinc-400"
          }`}
        >
          {label}
        </span>
        <span
          className={`text-[11px] font-mono tabular-nums ${
            isModified ? "text-amber-400" : "text-zinc-500"
          }`}
        >
          {formatted}
        </span>
      </div>

      <div
        ref={trackRef}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
        title="Drag to adjust • Double-click to reset"
        className="relative h-5 flex items-center cursor-ew-resize touch-none"
      >
        {/* Background Track */}
        <div
          className="relative w-full h-[5px] rounded-full overflow-hidden bg-[#26262E] border border-white/[0.04]"
          style={accentGradient ? { background: accentGradient } : undefined}
        >
          {!accentGradient && (
            <div
              className="absolute top-0 bottom-0 bg-amber-400/90 transition-[background-color]"
              style={{
                left: `${fillLeft}%`,
                width: `${fillWidth}%`,
              }}
            />
          )}
        </div>

        {/* Center Zero Tick for Bipolar Sliders */}
        {isBipolar && (
          <div
            className="absolute top-1.5 bottom-1.5 w-[1px] bg-white/25 pointer-events-none"
            style={{ left: `${zeroPct}%` }}
          />
        )}

        {/* Tactile Thumb */}
        <div
          className={`absolute top-1/2 -translate-y-1/2 -translate-x-1/2 w-3.5 h-3.5 rounded-full bg-zinc-100 border border-black/40 shadow-md transition-transform ${
            dragging ? "scale-125 ring-2 ring-amber-400/50" : "group-hover:scale-110"
          }`}
          style={{ left: `${pct}%` }}
        />
      </div>
    </div>
  );
};
