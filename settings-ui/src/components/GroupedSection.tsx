import { AnimatePresence, motion } from 'motion/react';
import { ChevronDown, SlidersHorizontal } from 'lucide-react';
import type { ReactNode } from 'react';

interface GroupedSectionProps {
  title?: string;
  footer?: string;
  children: ReactNode;
}

export function GroupedSection({ title, footer, children }: GroupedSectionProps) {
  return (
    <section className="flex flex-col gap-1.5">
      {title && (
        <h3
          className="m-0 px-3.5 text-[11px] font-semibold tracking-[0.06em] uppercase"
          style={{ color: 'var(--text-secondary)' }}
        >
          {title}
        </h3>
      )}
      <div className="ios-card overflow-visible">{children}</div>
      {footer && (
        <p
          className="m-0 px-3.5 text-[11.5px] leading-relaxed"
          style={{ color: 'var(--text-tertiary)' }}
        >
          {footer}
        </p>
      )}
    </section>
  );
}

interface SettingRowProps {
  label: string;
  description?: string;
  control: ReactNode;
  divider?: boolean;
}

export function SettingRow({
  label,
  description,
  control,
  divider = false,
}: SettingRowProps) {
  return (
    <div className="relative flex min-h-[54px] items-center justify-between gap-4 px-4 py-2.5">
      {divider && (
        <div
          className="pointer-events-none absolute top-0 right-4 left-4 h-[1px]"
          style={{ background: 'var(--separator)' }}
        />
      )}
      <div className="min-w-0 flex-1">
        <div
          className="text-[13.5px] leading-snug font-medium"
          style={{ color: 'var(--text-primary)' }}
        >
          {label}
        </div>
        {description && (
          <div
            className="mt-0.5 text-[12px] leading-snug"
            style={{ color: 'var(--text-secondary)' }}
          >
            {description}
          </div>
        )}
      </div>
      <div className="flex shrink-0 items-center gap-2">{control}</div>
    </div>
  );
}

interface RowDividerProps {
  inset?: boolean;
}

export function RowDivider({ inset = true }: RowDividerProps) {
  return (
    <div
      className={inset ? 'mx-4 h-[1px]' : 'h-[1px]'}
      style={{ background: 'var(--separator)' }}
    />
  );
}

interface AdvancedDisclosureProps {
  title: string;
  subtitle: string;
  open: boolean;
  onToggle: () => void;
  children: ReactNode;
}

export function AdvancedDisclosure({
  title,
  subtitle,
  open,
  onToggle,
  children,
}: AdvancedDisclosureProps) {
  return (
    <div className="ios-card overflow-hidden">
      <button
        type="button"
        onClick={onToggle}
        aria-expanded={open}
        className="flex w-full cursor-pointer items-center justify-between gap-3 border-0 bg-transparent px-4 py-3 text-left outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
        style={{
          color: 'var(--text-primary)',
        }}
      >
        <div className="flex items-center gap-3">
          <div
            className="flex h-6 w-6 items-center justify-center"
            style={{
              color: 'var(--text-secondary)',
            }}
          >
            <SlidersHorizontal size={15} strokeWidth={1.9} />
          </div>
          <div>
            <div className="text-[13.5px] font-semibold">{title}</div>
            <div className="text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
              {subtitle}
            </div>
          </div>
        </div>
        <motion.span
          animate={{ rotate: open ? 180 : 0 }}
          transition={{ type: 'spring', stiffness: 460, damping: 32 }}
          className="flex items-center justify-center"
          style={{ color: 'var(--text-tertiary)' }}
        >
          <ChevronDown size={17} strokeWidth={2.2} />
        </motion.span>
      </button>

      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            key="advanced-content"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: 'auto', opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{
              height: { type: 'spring', stiffness: 420, damping: 36 },
              opacity: { duration: 0.18 },
            }}
            style={{ overflow: 'hidden' }}
          >
            <RowDivider inset={false} />
            <div className="flex flex-col">{children}</div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
