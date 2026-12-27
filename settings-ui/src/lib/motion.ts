import type { Transition, Variants } from 'motion/react';

/**
 * 1:1 physics parity with Rust `src/ui/animation.rs` `SpringConfig`.
 * Every interactive element across Catget's widgets and Settings shares the exact same mass/bounce feel.
 */
export const SPRINGS = {
  /** iOS 26 Liquid Glass flyouts & modal sheets */
  popupOpen: { type: 'spring', visualDuration: 0.36, bounce: 0.34 } as Transition,
  /** `layoutId` pills — sidebar active indicator, segmented control */
  snappy: { type: 'spring', visualDuration: 0.25, bounce: 0.18 } as Transition,
  /** Toggle switch knobs */
  toggle: { type: 'spring', visualDuration: 0.24, bounce: 0.22 } as Transition,
  /** Tab content transitions & accordions */
  gentle: { type: 'spring', visualDuration: 0.34, bounce: 0.14 } as Transition,
  /** Micro hover / tap tactile feedback */
  micro: { type: 'spring', visualDuration: 0.16, bounce: 0.16 } as Transition,
} as const;

export const STAGGER_CONTAINER: Variants = {
  hidden: { opacity: 0 },
  visible: {
    opacity: 1,
    transition: {
      staggerChildren: 0.032,
      delayChildren: 0.02,
    },
  },
};

export const STAGGER_ITEM: Variants = {
  hidden: { opacity: 0, y: 8 },
  visible: {
    opacity: 1,
    y: 0,
    transition: SPRINGS.gentle,
  },
};
