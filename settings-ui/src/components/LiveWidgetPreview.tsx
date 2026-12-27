import { AnimatePresence, motion } from 'motion/react';
import { useState } from 'react';
import {
  Cloud,
  CloudDrizzle,
  CloudFog,
  CloudLightning,
  CloudMoon,
  CloudRain,
  CloudSnow,
  CloudSun,
  Moon,
  Music2,
  Pause,
  Sun,
  Wifi,
  Volume2,
} from 'lucide-react';
import type { Config, LivePreviewSnapshot, ResolvedTheme, SettingsTab } from '../types';

interface LiveWidgetPreviewProps {
  title: string;
  subtitle: string;
  config: Config;
  preview: LivePreviewSnapshot;
  theme: ResolvedTheme;
  activeTab?: SettingsTab;
  onSelectTab?: (tab: SettingsTab) => void;
}

function WeatherGlyph({ condition, size, color }: { condition: string; size: number; color: string }) {
  const props = { size, strokeWidth: 2.0, style: { color } };
  switch (condition) {
    case 'ClearDay':
      return <Sun {...props} />;
    case 'ClearNight':
      return <Moon {...props} />;
    case 'PartlyCloudyDay':
      return <CloudSun {...props} />;
    case 'PartlyCloudyNight':
      return <CloudMoon {...props} />;
    case 'Cloudy':
      return <Cloud {...props} />;
    case 'Fog':
      return <CloudFog {...props} />;
    case 'Drizzle':
      return <CloudDrizzle {...props} />;
    case 'Rain':
      return <CloudRain {...props} />;
    case 'Snow':
      return <CloudSnow {...props} />;
    case 'Thunderstorm':
      return <CloudLightning {...props} />;
    default:
      return <CloudSun {...props} />;
  }
}

function scaleRgbaAlpha(css: string, factor: number): string {
  if (factor <= 0.005) return 'transparent';
  const match = css.match(
    /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)$/i
  );
  if (!match) return css;
  const [, r, g, b, aStr] = match;
  const baseAlpha = aStr !== undefined ? parseFloat(aStr) : 1;
  const scaledAlpha = Math.max(0, Math.min(1, baseAlpha * factor));
  return `rgba(${r}, ${g}, ${b}, ${scaledAlpha.toFixed(3)})`;
}

export function LiveWidgetPreview({
  title,
  config,
  preview,
  theme,
  onSelectTab,
}: LiveWidgetPreviewProps) {
  const isDark = theme === 'dark';
  const [hoveredPill, setHoveredPill] = useState<'weather' | 'music' | null>(null);
  const opacity = Math.max(0, Math.min(1, config.general.opacity));

  const weatherOnLeft = config.weather.slot === 'auto_left' || config.weather.slot === 'left';
  const musicOnLeft = config.music.slot === 'auto_left' || config.music.slot === 'left';
  const isCentered = preview.taskbar_alignment !== 'left';
  const sameSide = !isCentered || weatherOnLeft === musicOnLeft;
  const coupled = sameSide && config.weather.enabled && config.music.enabled;
  const weatherFirst = coupled
    ? preview.widgets_adjacent
      ? preview.weather_first_when_adjacent
      : true
    : weatherOnLeft;

  const pillRadiusOuter = 16;
  const pillRadiusInner = 6;

  const weatherBorderRadius = coupled
    ? weatherFirst
      ? `${pillRadiusOuter}px ${pillRadiusInner}px ${pillRadiusInner}px ${pillRadiusOuter}px`
      : `${pillRadiusInner}px ${pillRadiusOuter}px ${pillRadiusOuter}px ${pillRadiusInner}px`
    : `${pillRadiusOuter}px`;

  const musicBorderRadius = coupled
    ? weatherFirst
      ? `${pillRadiusInner}px ${pillRadiusOuter}px ${pillRadiusOuter}px ${pillRadiusInner}px`
      : `${pillRadiusOuter}px ${pillRadiusInner}px ${pillRadiusInner}px ${pillRadiusOuter}px`
    : `${pillRadiusOuter}px`;

  const weatherHovered = hoveredPill === 'weather';
  const musicHovered = hoveredPill === 'music';

  const weatherBg = config.weather.show_background
    ? scaleRgbaAlpha(
        weatherHovered ? preview.weather_hover_css : preview.weather_bg_css,
        opacity
      )
    : 'transparent';
  const weatherBorder = config.weather.show_border
    ? `1px solid ${preview.weather_border_css}`
    : '1px solid transparent';

  const musicBg = config.music.show_background
    ? scaleRgbaAlpha(
        musicHovered ? preview.music_hover_css : preview.music_bg_css,
        opacity
      )
    : 'transparent';
  const musicBorder = config.music.show_border
    ? `1px solid ${preview.music_border_css}`
    : '1px solid transparent';

  const wScale = Math.max(0.75, Math.min(1.5, config.weather.scale));
  const mScale = Math.max(0.75, Math.min(1.5, config.music.scale));
  const wFont = Math.max(10, Math.min(14.5, config.weather.font_size * Math.min(wScale, 1.12)));
  const mFont = Math.max(9.5, Math.min(13, config.music.font_size * Math.min(mScale, 1.1)));
  const wTempOnly = config.weather.max_width < 58;
  const wCompact = config.weather.max_width < 74;
  const wShowCity = config.weather.max_width >= 155;
  const wIconSize = wCompact ? 13 : Math.max(13, Math.min(19, 15.5 * Math.min(wScale, 1.15)));
  const wPadX = wTempOnly ? 2 : wCompact ? 4 : Math.max(6, Math.min(16, config.weather.padding * 0.85));
  const wPillW = Math.max(40, Math.min(220, Math.round(config.weather.max_width * 0.88)));

  const mArtOnly = config.music.max_width < 84;
  const mCompact = config.music.max_width < 150;
  const mArtSize = Math.max(18, Math.min(30, config.music.album_art_size * Math.min(mScale, 1.1)));
  const mArtRadius = Math.max(4, Math.min(9, mArtSize * 0.24));
  const mPadX = mArtOnly ? 6 : Math.max(5, Math.min(14, config.music.padding * 0.85));
  const mMaxW = Math.max(44, Math.min(270, config.music.max_width * 0.92));

  const primaryLine =
    !mCompact && config.music.show_lyrics_on_taskbar && preview.spotify_active && preview.active_lyric
      ? preview.active_lyric
      : preview.spotify_active
        ? preview.track_title || 'Spotify'
        : 'Spotify · Idle';

  const secondaryLine = preview.spotify_active
    ? !mCompact && config.music.show_lyrics_on_taskbar && preview.active_lyric
      ? `${preview.track_title} · ${preview.track_artist}`
      : preview.spotify_playing
        ? preview.track_artist
        : `Paused · ${preview.track_artist}`
    : '';

  const glassSheen = isDark
    ? 'linear-gradient(180deg, rgba(255,255,255,0.12) 0%, rgba(255,255,255,0.02) 45%, rgba(255,255,255,0.04) 100%)'
    : 'linear-gradient(180deg, rgba(255,255,255,0.44) 0%, rgba(255,255,255,0.10) 45%, rgba(255,255,255,0.08) 100%)';

  const renderWeatherPill = () => (
    <motion.div
      key="preview-weather"
      layout
      role={onSelectTab ? 'button' : undefined}
      tabIndex={onSelectTab ? 0 : undefined}
      onClick={() => onSelectTab?.('weather')}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          onSelectTab?.('weather');
        }
      }}
      onMouseEnter={() => setHoveredPill('weather')}
      onMouseLeave={() => setHoveredPill(null)}
      whileTap={onSelectTab ? { scale: 0.96 } : undefined}
      animate={{
        opacity: config.weather.enabled ? 1 : 0.25,
        scale: weatherHovered ? 1.02 : 1,
      }}
      transition={{ type: 'spring', visualDuration: 0.25, bounce: 0.18 }}
      className="relative flex h-[36px] shrink-0 cursor-pointer items-center justify-center overflow-hidden outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
      style={{
        gap: wCompact ? 3 : 6,
        paddingLeft: wPadX,
        paddingRight: wPadX,
        width: wPillW,
        borderRadius: weatherBorderRadius,
        background: weatherBg,
        border: weatherBorder,
        backdropFilter:
          config.weather.show_background && opacity > 0.02 ? 'blur(18px)' : 'none',
        boxShadow:
          (config.weather.show_background && opacity > 0.02) || config.weather.show_border
            ? isDark
              ? 'inset 0 1px 0 rgba(255,255,255,0.22), 0 4px 12px rgba(0,0,0,0.26)'
              : 'inset 0 1px 0 rgba(255,255,255,0.88), 0 3px 10px rgba(0,0,0,0.08)'
            : 'none',
      }}
    >
      {config.weather.show_background && (
        <span
          className="pointer-events-none absolute inset-0"
          style={{ background: glassSheen, opacity }}
        />
      )}
      {coupled && (musicHovered || weatherHovered) && (
        <span
          className="pointer-events-none absolute inset-y-0 w-9"
          style={{
            [weatherFirst ? 'right' : 'left']: -6,
            background: `radial-gradient(circle at ${weatherFirst ? '100%' : '0%'} 50%, ${preview.weather_accent_css}, transparent 72%)`,
            opacity: musicHovered ? 0.34 : 0.22,
            transition: 'opacity 220ms ease',
          }}
        />
      )}
      {!wTempOnly && (
        <span className="relative flex shrink-0 items-center justify-center">
          <span
            className="pointer-events-none absolute rounded-full blur-[7px]"
            style={{
              width: wIconSize + 6,
              height: wIconSize + 6,
              background: preview.weather_accent_css,
              opacity: 0.36,
            }}
          />
          <WeatherGlyph
            condition={preview.weather_condition}
            size={wIconSize}
            color={preview.weather_accent_css}
          />
        </span>
      )}
      <span
        className="relative shrink-0 leading-none tabular-nums font-semibold"
        style={{
          fontSize: wFont,
          color: isDark ? '#F5F5F7' : '#1C1C1E',
        }}
      >
        {preview.weather_temp}
      </span>
      {wShowCity && (
        <span
          className="relative min-w-0 truncate leading-none"
          style={{
            fontSize: Math.max(9.5, wFont - 1.5),
            color: isDark ? 'rgba(235,235,245,0.68)' : 'rgba(28,28,30,0.62)',
          }}
        >
          {config.weather.city || preview.weather_city}
        </span>
      )}
    </motion.div>
  );

  const renderMusicPill = () => (
    <motion.div
      key="preview-music"
      layout
      role={onSelectTab ? 'button' : undefined}
      tabIndex={onSelectTab ? 0 : undefined}
      onClick={() => onSelectTab?.('music')}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          onSelectTab?.('music');
        }
      }}
      onMouseEnter={() => setHoveredPill('music')}
      onMouseLeave={() => setHoveredPill(null)}
      whileTap={onSelectTab ? { scale: 0.96 } : undefined}
      animate={{
        opacity: config.music.enabled ? 1 : 0.25,
        scale: musicHovered ? 1.02 : 1,
      }}
      transition={{ type: 'spring', visualDuration: 0.25, bounce: 0.18 }}
      className="relative flex h-[36px] min-w-0 cursor-pointer items-center gap-2 overflow-hidden outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
      style={{
        paddingLeft: mPadX,
        paddingRight: mPadX,
        maxWidth: mArtOnly ? Math.max(42, mArtSize + mPadX * 2) : mMaxW,
        borderRadius: musicBorderRadius,
        background: musicBg,
        border: musicBorder,
        backdropFilter:
          config.music.show_background && opacity > 0.02 ? 'blur(18px)' : 'none',
        boxShadow:
          (config.music.show_background && opacity > 0.02) || config.music.show_border
            ? isDark
              ? 'inset 0 1px 0 rgba(255,255,255,0.20), 0 4px 12px rgba(0,0,0,0.26)'
              : 'inset 0 1px 0 rgba(255,255,255,0.88), 0 3px 10px rgba(0,0,0,0.08)'
            : 'none',
      }}
    >
      {config.music.show_background && (
        <span
          className="pointer-events-none absolute inset-0"
          style={{ background: glassSheen, opacity }}
        />
      )}
      {coupled && (weatherHovered || musicHovered) && (
        <span
          className="pointer-events-none absolute inset-y-0 w-9"
          style={{
            [weatherFirst ? 'left' : 'right']: -6,
            background: `radial-gradient(circle at ${weatherFirst ? '0%' : '100%'} 50%, ${preview.music_accent_css}, transparent 72%)`,
            opacity: weatherHovered ? 0.34 : 0.22,
            transition: 'opacity 220ms ease',
          }}
        />
      )}

      {/* Unified album art squircle with optical lume glow & crossfade */}
      <div
        className="relative shrink-0"
        style={{ width: mArtSize, height: mArtSize }}
      >
        {preview.spotify_active && (
          <span
            className="pointer-events-none absolute -inset-1 rounded-full blur-[7px]"
            style={{
              background: preview.music_accent_css,
              opacity: preview.spotify_playing ? 0.36 : 0.16,
              transition: 'opacity 260ms ease',
            }}
          />
        )}
        <AnimatePresence mode="wait">
          {preview.spotify_active && preview.album_art_data_url ? (
            <motion.img
              key={preview.album_art_data_url.slice(-28)}
              src={preview.album_art_data_url}
              alt=""
              initial={{ opacity: 0, scale: 0.86 }}
              animate={{
                opacity: preview.spotify_playing ? 1 : 0.78,
                scale: preview.spotify_playing ? 1 : 0.92,
              }}
              exit={{ opacity: 0, scale: 0.9 }}
              transition={{ type: 'spring', visualDuration: 0.3, bounce: 0.14 }}
              className="relative block h-full w-full object-cover"
              style={{
                borderRadius: mArtRadius,
                boxShadow: isDark
                  ? 'inset 0 1px 0 rgba(255,255,255,0.28), 0 0 0 0.75px rgba(255,255,255,0.24)'
                  : 'inset 0 1px 0 rgba(255,255,255,0.45), 0 0 0 0.75px rgba(20,28,46,0.16)',
              }}
            />
          ) : (
            <motion.div
              key="fallback-art"
              initial={{ opacity: 0, scale: 0.88 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.18 }}
              className="relative flex h-full w-full items-center justify-center"
              style={{
                borderRadius: mArtRadius,
                background: 'linear-gradient(145deg, rgba(48,209,88,0.85), rgba(16,118,52,0.9))',
                boxShadow: 'inset 0 1px 0 rgba(255,255,255,0.34)',
              }}
            >
              <Music2 size={Math.max(10, mArtSize * 0.52)} color="#fff" strokeWidth={2.3} />
            </motion.div>
          )}
        </AnimatePresence>
        {preview.spotify_active && !preview.spotify_playing && (
          <span
            className="absolute inset-0 flex items-center justify-center"
            style={{
              borderRadius: mArtRadius,
              background: 'rgba(0,0,0,0.46)',
            }}
          >
            <Pause size={Math.max(9, mArtSize * 0.42)} color="#fff" fill="#fff" />
          </span>
        )}
      </div>

      {!mArtOnly && (
        <div className="relative min-w-0 flex-1 overflow-hidden">
          <div
            className="truncate leading-tight font-semibold"
            style={{
              fontSize: mFont,
              color: isDark ? '#F5F5F7' : '#1C1C1E',
            }}
          >
            {primaryLine}
          </div>
          {secondaryLine && (
            <div
              className="truncate leading-tight"
              style={{
                fontSize: Math.max(8.5, mFont - 1.5),
                color: isDark ? 'rgba(235,235,245,0.62)' : 'rgba(28,28,30,0.58)',
              }}
            >
              {secondaryLine}
            </div>
          )}
        </div>
      )}
    </motion.div>
  );

  const taskbarChrome = (
    <div className="flex shrink-0 items-center gap-1.5 opacity-60">
      {/* Minimal Windows 11 Start glyph silhouette */}
      <div className="grid h-[18px] w-[18px] grid-cols-2 gap-[1.5px] p-[2px]">
        {[0, 1, 2, 3].map((i) => (
          <span
            key={i}
            className="rounded-[1px]"
            style={{ background: isDark ? '#7CC4FF' : '#0A74DA' }}
          />
        ))}
      </div>
      {[0, 1, 2].map((i) => (
        <span
          key={i}
          className="h-[15px] w-[15px] rounded-[4px]"
          style={{
            background: isDark ? 'rgba(255,255,255,0.16)' : 'rgba(0,0,0,0.11)',
          }}
        />
      ))}
    </div>
  );

  const trayChrome = (
    <div
      className="hidden shrink-0 items-center gap-1.5 pl-1 text-[9.5px] leading-tight sm:flex"
      style={{ color: isDark ? 'rgba(235,235,245,0.58)' : 'rgba(28,28,30,0.55)' }}
    >
      <Wifi size={10.5} strokeWidth={2} />
      <Volume2 size={10.5} strokeWidth={2} />
      <span className="tabular-nums font-medium">12:34</span>
    </div>
  );

  const leftItems: React.ReactNode[] = [];
  const rightItems: React.ReactNode[] = [];

  if (coupled) {
    const pair = (
      <div key="coupled-island" className="flex min-w-0 items-center gap-[3px]">
        {weatherFirst ? (
          <>
            {renderWeatherPill()}
            {renderMusicPill()}
          </>
        ) : (
          <>
            {renderMusicPill()}
            {renderWeatherPill()}
          </>
        )}
      </div>
    );
    if (!isCentered || (!weatherOnLeft && !musicOnLeft)) {
      rightItems.push(pair);
    } else {
      leftItems.push(pair);
    }
  } else {
    if (weatherOnLeft) leftItems.push(renderWeatherPill());
    else rightItems.push(renderWeatherPill());
    if (musicOnLeft) leftItems.push(renderMusicPill());
    else rightItems.push(renderMusicPill());
  }

  return (
    <div className="ios-card overflow-hidden">
      <div className="flex items-center justify-between px-4 pt-3 pb-2">
        <div className="min-w-0">
          <div
            className="text-[10.5px] font-semibold tracking-[0.06em] uppercase"
            style={{ color: 'var(--text-secondary)' }}
          >
            {title}
          </div>
        </div>
        {coupled && (
          <span
            className="shrink-0 rounded-full px-2 py-0.5 text-[10px] font-medium"
            style={{
              background: 'var(--bg-input)',
              color: 'var(--text-secondary)',
            }}
          >
            Dynamic Island
          </span>
        )}
      </div>

      {/* Subtle wallpaper strip beneath translucent Windows taskbar so opacity & glass read authentically */}
      <div
        className="mx-3 mb-3 overflow-hidden rounded-[13px] pt-3"
        style={{
          background: isDark
            ? 'radial-gradient(ellipse at 22% 0%, rgba(56,120,210,0.42), transparent 62%), radial-gradient(ellipse at 82% 0%, rgba(120,86,214,0.34), transparent 58%), linear-gradient(180deg, #1b2234 0%, #111520 100%)'
            : 'radial-gradient(ellipse at 22% 0%, rgba(110,175,255,0.45), transparent 62%), radial-gradient(ellipse at 82% 0%, rgba(190,165,255,0.38), transparent 58%), linear-gradient(180deg, #dce6f5 0%, #cfd8e8 100%)',
          border: isDark ? '1px solid rgba(255,255,255,0.08)' : '1px solid rgba(0,0,0,0.06)',
        }}
      >
        {/* Translucent taskbar band */}
        <div
          className="flex h-[48px] items-center justify-between gap-2 px-2.5"
          style={{
            background: isDark ? 'rgba(20, 22, 28, 0.72)' : 'rgba(243, 245, 250, 0.78)',
            borderTop: isDark
              ? '1px solid rgba(255,255,255,0.09)'
              : '1px solid rgba(255,255,255,0.85)',
            backdropFilter: 'blur(22px)',
          }}
        >
          {isCentered ? (
            <>
              <div className="flex min-w-0 flex-1 items-center justify-start gap-2">
                {leftItems}
              </div>
              {taskbarChrome}
              <div className="flex min-w-0 flex-1 items-center justify-end gap-2">
                {rightItems}
                {trayChrome}
              </div>
            </>
          ) : (
            <>
              {taskbarChrome}
              <div className="flex min-w-0 flex-1 items-center justify-end gap-2">
                {rightItems}
                {trayChrome}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
