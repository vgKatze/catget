import { AnimatePresence, motion } from 'motion/react';
import { ShieldCheck } from 'lucide-react';
import { useEffect } from 'react';

interface LocationConsentSheetProps {
  open: boolean;
  title: string;
  body: string;
  allowLabel: string;
  denyLabel: string;
  onAllow: () => void;
  onDeny: () => void;
}

export function LocationConsentSheet({
  open,
  title,
  body,
  allowLabel,
  denyLabel,
  onAllow,
  onDeny,
}: LocationConsentSheetProps) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onDeny();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onDeny]);

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          key="consent-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16 }}
          onClick={onDeny}
          className="fixed inset-0 z-50 flex items-center justify-center p-5"
          style={{
            background: 'rgba(0, 0, 0, 0.42)',
            backdropFilter: 'blur(10px)',
          }}
        >
          <motion.div
            key="consent-sheet"
            initial={{ opacity: 0, scale: 0.93, y: 12 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.95, y: 8 }}
            transition={{ type: 'spring', stiffness: 460, damping: 32 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-[390px] rounded-[22px] p-6 text-center"
            style={{
              background: 'var(--bg-elevated)',
              border: '1px solid var(--border-card)',
              boxShadow: 'var(--glass-rim), var(--shadow-sheet)',
            }}
          >
            <div
              className="mx-auto mb-3.5 flex h-12 w-12 items-center justify-center rounded-[14px]"
              style={{
                background: 'var(--accent-soft)',
                color: 'var(--accent)',
              }}
            >
              <ShieldCheck size={24} strokeWidth={2} />
            </div>
            <h2
              className="m-0 text-[17px] font-semibold tracking-tight"
              style={{ color: 'var(--text-primary)' }}
            >
              {title}
            </h2>
            <p
              className="mt-2 mb-5 text-[13px] leading-relaxed"
              style={{ color: 'var(--text-secondary)' }}
            >
              {body}
            </p>
            <div className="flex items-center justify-center gap-2.5">
              <button type="button" onClick={onDeny} className="ios-button flex-1 py-2.5">
                {denyLabel}
              </button>
              <button
                type="button"
                onClick={onAllow}
                className="ios-button ios-button-accent flex-1 py-2.5"
              >
                {allowLabel}
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
