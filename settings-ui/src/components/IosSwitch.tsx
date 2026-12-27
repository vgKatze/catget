import { motion } from 'motion/react';

interface IosSwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  ariaLabel?: string;
  activeColor?: string;
  disabled?: boolean;
}

export function IosSwitch({
  checked,
  onChange,
  ariaLabel,
  activeColor = 'var(--ios-green)',
  disabled = false,
}: IosSwitchProps) {
  return (
    <motion.button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      disabled={disabled}
      onClick={() => !disabled && onChange(!checked)}
      whileTap={disabled ? undefined : { scale: 0.94 }}
      className="relative inline-flex shrink-0 cursor-pointer items-center rounded-full p-[2px] outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] disabled:cursor-not-allowed disabled:opacity-45"
      style={{
        width: 48,
        height: 28,
        backgroundColor: checked ? activeColor : 'var(--bg-switch-off)',
        transition: 'background-color 220ms cubic-bezier(0.22, 1, 0.36, 1)',
        boxShadow: 'inset 0 1px 2px rgba(0,0,0,0.14)',
      }}
    >
      <motion.span
        layout
        transition={{
          type: 'spring',
          stiffness: 560,
          damping: 32,
          mass: 0.75,
        }}
        className="block rounded-full bg-white"
        style={{
          width: 24,
          height: 24,
          marginLeft: checked ? 20 : 0,
          boxShadow: '0 2px 5px rgba(0,0,0,0.22), 0 1px 1px rgba(0,0,0,0.1)',
        }}
      />
    </motion.button>
  );
}
