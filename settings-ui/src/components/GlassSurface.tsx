import type { HTMLAttributes, PointerEvent, ReactNode } from 'react';
import { useCallback, useRef } from 'react';

interface GlassSurfaceProps extends HTMLAttributes<HTMLDivElement> {
  /** Enables a hairline-only pointer-tracked specular rim catch-light matching Rust `ios_glass.rs`. */
  interactiveGlow?: boolean;
  /** Visual surface variant matching `ios_glass.rs`. */
  variant?: 'panel' | 'rail' | 'subtle';
  children: ReactNode;
}

/**
 * Core Liquid Glass container primitive matching Rust `draw_liquid_glass_rect_cached`:
 * translucent tint + 4-stop vertical sheen + 0.75px top catch-light lip + masked hairline specular rim.
 * Zero interior spotlight blob — keeps menus and typography crystal clear (`no-slop-ui` + `lume` craft).
 */
export function GlassSurface({
  interactiveGlow = false,
  variant = 'panel',
  className = '',
  style,
  onPointerMove,
  onPointerLeave,
  children,
  ...rest
}: GlassSurfaceProps) {
  const ref = useRef<HTMLDivElement | null>(null);

  const handlePointerMove = useCallback(
    (e: PointerEvent<HTMLDivElement>) => {
      if (interactiveGlow && ref.current) {
        const rect = ref.current.getBoundingClientRect();
        ref.current.style.setProperty('--mx', `${e.clientX - rect.left}px`);
        ref.current.style.setProperty('--my', `${e.clientY - rect.top}px`);
        ref.current.style.setProperty('--rim-o', '1');
      }
      onPointerMove?.(e);
    },
    [interactiveGlow, onPointerMove]
  );

  const handlePointerLeave = useCallback(
    (e: PointerEvent<HTMLDivElement>) => {
      if (interactiveGlow && ref.current) {
        ref.current.style.setProperty('--rim-o', '0');
      }
      onPointerLeave?.(e);
    },
    [interactiveGlow, onPointerLeave]
  );

  const variantClass =
    variant === 'rail' ? 'glass-rail' : variant === 'subtle' ? 'glass-subtle' : 'glass-panel';

  return (
    <div
      ref={ref}
      className={`${variantClass} ${interactiveGlow ? 'glass-rim-track' : ''} ${className}`}
      style={style}
      onPointerMove={interactiveGlow ? handlePointerMove : onPointerMove}
      onPointerLeave={interactiveGlow ? handlePointerLeave : onPointerLeave}
      {...rest}
    >
      {interactiveGlow && <span aria-hidden="true" className="glass-rim-layer" />}
      {children}
    </div>
  );
}
