import { motion } from 'motion/react';
import { useId } from 'react';

export interface SegmentOption<T extends string> {
  value: T;
  label: string;
}

interface IosSegmentedControlProps<T extends string> {
  options: SegmentOption<T>[];
  value: T;
  onChange: (value: T) => void;
  layoutGroup?: string;
  compact?: boolean;
}

export function IosSegmentedControl<T extends string>({
  options,
  value,
  onChange,
  layoutGroup,
  compact = false,
}: IosSegmentedControlProps<T>) {
  const autoId = useId();
  const pillId = `seg-pill-${layoutGroup ?? autoId}`;

  return (
    <div
      role="radiogroup"
      className="relative inline-flex items-center rounded-[10px] p-[2px]"
      style={{
        background: 'var(--bg-segmented)',
        boxShadow: 'inset 0 1px 2px rgba(0,0,0,0.08)',
      }}
    >
      {options.map((opt) => {
        const selected = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            role="radio"
            aria-checked={selected}
            onClick={() => {
              if (!selected) onChange(opt.value);
            }}
            className={`relative z-10 cursor-pointer whitespace-nowrap rounded-[8px] border-0 bg-transparent font-medium outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] ${
              compact ? 'px-2.5 py-1 text-[12px]' : 'px-3 py-1.5 text-[12.5px]'
            }`}
            style={{
              color: selected ? 'var(--text-primary)' : 'var(--text-secondary)',
              transition: 'color 160ms ease',
            }}
          >
            {selected && (
              <motion.span
                layoutId={pillId}
                transition={{
                  type: 'spring',
                  stiffness: 520,
                  damping: 36,
                  mass: 0.72,
                }}
                className="absolute inset-0 -z-10 rounded-[8px]"
                style={{
                  background: 'var(--bg-segmented-active)',
                  boxShadow: 'var(--shadow-pill)',
                }}
              />
            )}
            <span className="relative z-10">{opt.label}</span>
          </button>
        );
      })}
    </div>
  );
}
