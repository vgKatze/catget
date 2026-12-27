interface IosSliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  formatValue: (val: number) => string;
  onChange: (val: number) => void;
  onCommit: (val: number) => void;
}

export function IosSlider({
  label,
  value,
  min,
  max,
  step,
  formatValue,
  onChange,
  onCommit,
}: IosSliderProps) {
  const pct = max > min ? Math.max(0, Math.min(100, ((value - min) / (max - min)) * 100)) : 0;

  return (
    <div className="flex flex-col gap-1.5 px-4 py-3">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[13px] font-medium" style={{ color: 'var(--text-primary)' }}>
          {label}
        </span>
        <span
          className="tabular-nums text-[12.5px] font-medium"
          style={{
            color: 'var(--text-secondary)',
          }}
        >
          {formatValue(value)}
        </span>
      </div>
      <div className="relative flex h-[22px] items-center">
        <div
          className="pointer-events-none absolute inset-x-0 h-[5px] overflow-hidden rounded-full"
          style={{ background: 'var(--bg-segmented)' }}
        >
          <div
            className="h-full rounded-full"
            style={{
              width: `${pct}%`,
              background: 'var(--accent)',
            }}
          />
        </div>
        <input
          type="range"
          min={min}
          max={max}
          step={step}
          value={value}
          onChange={(e) => onChange(parseFloat(e.target.value))}
          onPointerUp={(e) => onCommit(parseFloat((e.target as HTMLInputElement).value))}
          onKeyUp={(e) => onCommit(parseFloat((e.target as HTMLInputElement).value))}
          className="ios-slider-input relative z-10"
          aria-label={label}
        />
      </div>
    </div>
  );
}
