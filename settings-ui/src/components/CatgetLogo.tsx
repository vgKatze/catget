import { motion } from 'motion/react';
import { useId } from 'react';
import { SPRINGS } from '../lib/motion';

interface CatgetLogoProps {
  size?: number;
  className?: string;
}

/**
 * Catget brand emblem — organic minimalist obsidian-plum black cat silhouette
 * resting inside a rose-blush Liquid Glass squircle.
 */
export function CatgetLogo({ size = 34, className }: CatgetLogoProps) {
  const uid = useId().replace(/:/g, '');
  const bgId = `catget-bg-${uid}`;
  const bloomId = `catget-bloom-${uid}`;
  const clipId = `catget-clip-${uid}`;
  const lipId = `catget-lip-${uid}`;

  return (
    <motion.div
      whileHover={{ scale: 1.045, y: -0.5 }}
      whileTap={{ scale: 0.95 }}
      transition={SPRINGS.micro}
      className={className}
      style={{
        width: size,
        height: size,
        borderRadius: size * 0.27,
        overflow: 'hidden',
        flexShrink: 0,
        boxShadow:
          'inset 0 1px 0 rgba(255,255,255,0.62), 0 5px 16px rgba(216, 122, 158, 0.34), 0 1px 3px rgba(20, 18, 27, 0.16)',
      }}
    >
      <svg
        width={size}
        height={size}
        viewBox="0 0 64 64"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
        role="img"
        aria-label="Catget"
      >
        <defs>
          <linearGradient id={bgId} x1="6" y1="2" x2="58" y2="62" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#FAD4DF" />
            <stop offset="52%" stopColor="#F2A7C0" />
            <stop offset="100%" stopColor="#D87A9E" />
          </linearGradient>
          <radialGradient id={bloomId} cx="48%" cy="35%" r="48%">
            <stop offset="0%" stopColor="#FFF0F5" stopOpacity="0.46" />
            <stop offset="100%" stopColor="#FFF0F5" stopOpacity="0" />
          </radialGradient>
          <linearGradient id={lipId} x1="12" y1="0" x2="52" y2="0" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#FFFFFF" stopOpacity="0" />
            <stop offset="50%" stopColor="#FFFFFF" stopOpacity="0.7" />
            <stop offset="100%" stopColor="#FFFFFF" stopOpacity="0" />
          </linearGradient>
          <clipPath id={clipId}>
            <rect width="64" height="64" rx="17" />
          </clipPath>
        </defs>

        <g clipPath={`url(#${clipId})`}>
          <rect width="64" height="64" fill={`url(#${bgId})`} />
          <rect width="64" height="64" fill={`url(#${bloomId})`} />

          {/* Organic minimalist obsidian-plum cat silhouette */}
          <path
            d="M11 66 C11 54.5 16.2 48.2 21.8 46.2 C17.6 43.2 15.2 38.6 15.6 32.8 C15.9 28.4 15.0 21.2 16.2 14.2 C16.7 11.4 19.6 10.7 21.8 12.6 C24.6 15.0 26.8 19.6 27.9 22.8 C29.2 22.5 30.6 22.3 32 22.3 C33.4 22.3 34.8 22.5 36.1 22.8 C37.2 19.6 39.4 15.0 42.2 12.6 C44.4 10.7 47.3 11.4 47.8 14.2 C49.0 21.2 48.1 28.4 48.4 32.8 C48.8 38.6 46.4 43.2 42.2 46.2 C47.8 48.2 53 54.5 53 66 Z"
            fill="#14121B"
          />

          {/* Refined almond-shaped warm pearl eyes */}
          <ellipse
            cx="25.2"
            cy="35.6"
            rx="3.0"
            ry="2.05"
            transform="rotate(11 25.2 35.6)"
            fill="#FFF4F7"
          />
          <ellipse
            cx="38.8"
            cy="35.6"
            rx="3.0"
            ry="2.05"
            transform="rotate(-11 38.8 35.6)"
            fill="#FFF4F7"
          />

          {/* Liquid Glass top inner specular catch-light */}
          <line x1="14" y1="1.6" x2="50" y2="1.6" stroke={`url(#${lipId})`} strokeWidth="1.5" />
          <rect
            x="0.75"
            y="0.75"
            width="62.5"
            height="62.5"
            rx="16.25"
            stroke="#FFF5F8"
            strokeOpacity="0.45"
            strokeWidth="1.2"
          />
        </g>
      </svg>
    </motion.div>
  );
}
