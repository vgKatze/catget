import { AnimatePresence, motion } from 'motion/react';
import { RefreshCw, RotateCcw } from 'lucide-react';
import { useState } from 'react';
import { AdvancedDisclosure, GroupedSection, RowDivider, SettingRow } from '../components/GroupedSection';
import { IosSegmentedControl } from '../components/IosSegmentedControl';
import { IosSlider } from '../components/IosSlider';
import { IosSwitch } from '../components/IosSwitch';
import type { getStrings } from '../i18n';
import { SPRINGS } from '../lib/motion';
import type {
  AudioAppInfo,
  Config,
  MediaAppInfo,
  MediaSourceMode,
  WidgetSlot,
} from '../types';

interface MusicTabProps {
  t: ReturnType<typeof getStrings>;
  config: Config;
  availableMediaApps: MediaAppInfo[];
  availableAudioApps: AudioAppInfo[];
  advancedOpen: boolean;
  isDefaultAdvanced: boolean;
  hasSavedCustom: boolean;
  onToggleAdvanced: () => void;
  onUpdateConfig: (patch: Record<string, unknown>, commit: boolean) => void;
  onResyncSpotify: () => void;
  onRefreshAudioApps: () => void;
  onToggleAdvancedPreset: () => void;
}

export function MusicTab({
  t,
  config,
  availableMediaApps,
  availableAudioApps,
  advancedOpen,
  isDefaultAdvanced,
  hasSavedCustom,
  onToggleAdvanced,
  onUpdateConfig,
  onResyncSpotify,
  onRefreshAudioApps,
  onToggleAdvancedPreset,
}: MusicTabProps) {
  const isLeft = config.music.slot === 'auto_left' || config.music.slot === 'left';
  const isTr = config.general.language === 'tr';
  const [filterDraft, setFilterDraft] = useState(config.music.media_app_filter);
  const [resyncSpin, setResyncSpin] = useState(0);
  const [resyncHovered, setResyncHovered] = useState(false);
  const [eqDraft, setEqDraft] = useState(
    config.music.eq_audio_source.startsWith('app:')
      ? config.music.eq_audio_source.slice(4)
      : ''
  );

  const toggleFilterChip = (token: string) => {
    const parts = (config.music.media_app_filter || '')
      .split(/[,;]/)
      .map((s) => s.trim())
      .filter(Boolean);
    const lower = token.toLowerCase();
    const exists = parts.some((p) => p.toLowerCase() === lower);
    const next = exists
      ? parts.filter((p) => p.toLowerCase() !== lower).join(', ')
      : [...parts, token].join(', ');
    setFilterDraft(next);
    onUpdateConfig({ music: { media_app_filter: next } }, true);
  };

  return (
    <div className="flex flex-col gap-5 pb-6">
      <GroupedSection
        title={t.sections.musicCore}
        action={
          <div className="relative">
            <motion.button
              type="button"
              aria-label={t.buttons.resyncSpotify}
              onClick={() => {
                setResyncSpin((c) => c + 1);
                onResyncSpotify();
              }}
              onMouseEnter={() => setResyncHovered(true)}
              onMouseLeave={() => setResyncHovered(false)}
              onFocus={() => setResyncHovered(true)}
              onBlur={() => setResyncHovered(false)}
              whileTap={{ scale: 0.9 }}
              transition={SPRINGS.micro}
              className="flex h-[26px] w-[26px] cursor-pointer items-center justify-center rounded-[8px] border transition-colors outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
              style={{
                background: resyncHovered ? 'var(--bg-button-hover)' : 'var(--bg-button)',
                borderColor: 'var(--border-card)',
                color: resyncHovered ? 'var(--text-primary)' : 'var(--text-secondary)',
              }}
            >
              <motion.span
                animate={{ rotate: resyncSpin * 360 }}
                transition={SPRINGS.gentle}
                className="flex items-center justify-center"
              >
                <RefreshCw size={12.5} strokeWidth={2.1} />
              </motion.span>
            </motion.button>
            <AnimatePresence>
              {resyncHovered && (
                <motion.div
                  initial={{ opacity: 0, y: 4, scale: 0.95 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 3, scale: 0.95 }}
                  transition={SPRINGS.micro}
                  className="pointer-events-none absolute right-0 bottom-full z-40 mb-1.5 rounded-[8px] px-2 py-1 text-[11px] font-medium whitespace-nowrap"
                  style={{
                    background: 'var(--bg-elevated)',
                    color: 'var(--text-primary)',
                    border: '1px solid var(--border-card)',
                    boxShadow: 'var(--shadow-card)',
                    backdropFilter: 'blur(16px)',
                  }}
                >
                  {t.buttons.resyncSpotify}
                </motion.div>
              )}
            </AnimatePresence>
          </div>
        }
      >
        <SettingRow
          label={t.labels.showMusic}
          control={
            <IosSwitch
              checked={config.music.enabled}
              onChange={(enabled) => onUpdateConfig({ music: { enabled } }, true)}
              ariaLabel={t.labels.showMusic}
            />
          }
        />
        <SettingRow
          divider
          label={t.labels.showLyrics}
          control={
            <IosSwitch
              checked={config.music.show_lyrics_on_taskbar}
              onChange={(show_lyrics_on_taskbar) =>
                onUpdateConfig({ music: { show_lyrics_on_taskbar } }, true)
              }
              ariaLabel={t.labels.showLyrics}
            />
          }
        />
        <SettingRow
          divider
          label={t.labels.anchor}
          control={
            <IosSegmentedControl<string>
              layoutGroup="music-slot"
              value={isLeft ? 'left' : 'right'}
              onChange={(side) => {
                const slot: WidgetSlot = side === 'left' ? 'auto_left' : 'auto_right';
                onUpdateConfig({ music: { slot } }, true);
              }}
              options={[
                { value: 'left', label: t.options.left },
                { value: 'right', label: t.options.right },
              ]}
            />
          }
        />
      </GroupedSection>

      <GroupedSection title={isTr ? 'MEDYA VE VISUALIZER' : 'MEDIA & VISUALIZER'}>
        <SettingRow
          label={isTr ? 'Müzik Uygulaması' : 'Music Player'}
          control={
            <IosSegmentedControl<MediaSourceMode>
              layoutGroup="music-source-mode"
              compact
              value={config.music.media_source_mode}
              onChange={(media_source_mode) =>
                onUpdateConfig({ music: { media_source_mode } }, true)
              }
              options={[
                { value: 'spotify_only', label: 'Spotify' },
                { value: 'any', label: isTr ? 'Tümü' : 'Any App' },
                { value: 'custom', label: isTr ? 'Özel' : 'Custom' },
              ]}
            />
          }
        />
        {config.music.media_source_mode === 'custom' && (
          <>
            <RowDivider />
            <div className="flex flex-col gap-2 px-4 py-3">
              <div className="flex items-center gap-2">
                <input
                  type="text"
                  value={filterDraft}
                  onChange={(e) => setFilterDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      onUpdateConfig({ music: { media_app_filter: filterDraft } }, true);
                    }
                  }}
                  placeholder={
                    isTr
                      ? 'Örn: spotube, youtube music, vlc.exe'
                      : 'e.g. spotube, youtube music, vlc.exe'
                  }
                  className="selectable flex-1 rounded-[9px] border px-3 py-1.5 text-[12.5px] outline-none"
                  style={{
                    background: 'var(--bg-input)',
                    borderColor: 'var(--border-card)',
                    color: 'var(--text-primary)',
                  }}
                />
                <button
                  type="button"
                  onClick={() =>
                    onUpdateConfig({ music: { media_app_filter: filterDraft } }, true)
                  }
                  className="ios-button"
                >
                  {t.buttons.apply}
                </button>
              </div>
              {availableMediaApps.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {availableMediaApps.map((app) => {
                    const active = (config.music.media_app_filter || '')
                      .toLowerCase()
                      .includes(app.display_name.toLowerCase());
                    return (
                      <button
                        key={app.aumid}
                        type="button"
                        onClick={() => toggleFilterChip(app.display_name)}
                        className={`ios-button !px-2.5 !py-1 !text-[11.5px] ${active ? 'ios-button-accent' : ''}`}
                      >
                        {app.display_name}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </>
        )}
        <RowDivider />
        <div className="flex flex-col gap-2.5 px-4 py-3">
          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0">
              <div className="text-[13.5px] font-medium" style={{ color: 'var(--text-primary)' }}>
                {isTr ? 'Visualizer Ses Kaynağı' : 'Visualizer Audio Source'}
              </div>
            </div>
            <button type="button" onClick={onRefreshAudioApps} className="ios-button !px-2.5 !py-1">
              <RefreshCw size={12} />
            </button>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {[
              { id: 'system', label: isTr ? 'Sistem Sesi' : 'System Audio' },
              { id: 'active_player', label: isTr ? 'Aktif Oynatıcı' : 'Active Player' },
              ...availableAudioApps.map((a) => ({
                id: `app:${a.exe_name}`,
                label: a.display_name,
              })),
            ].map((opt) => {
              const active = config.music.eq_audio_source.toLowerCase() === opt.id.toLowerCase();
              return (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => onUpdateConfig({ music: { eq_audio_source: opt.id } }, true)}
                  className={`ios-button !px-2.5 !py-1 !text-[11.5px] ${active ? 'ios-button-accent' : ''}`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
          <div className="flex items-center gap-2">
            <input
              type="text"
              value={eqDraft}
              onChange={(e) => setEqDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  const trimmed = eqDraft.trim();
                  onUpdateConfig(
                    {
                      music: {
                        eq_audio_source: trimmed ? `app:${trimmed.toLowerCase()}` : 'system',
                      },
                    },
                    true
                  );
                }
              }}
              placeholder={isTr ? 'Özel exe (örn: spotify.exe)' : 'Custom exe (e.g. spotify.exe)'}
              className="selectable flex-1 rounded-[9px] border px-3 py-1.5 text-[12px] outline-none"
              style={{
                background: 'var(--bg-input)',
                borderColor: 'var(--border-card)',
                color: 'var(--text-primary)',
              }}
            />
            <button
              type="button"
              onClick={() => {
                const trimmed = eqDraft.trim();
                onUpdateConfig(
                  {
                    music: {
                      eq_audio_source: trimmed ? `app:${trimmed.toLowerCase()}` : 'system',
                    },
                  },
                  true
                );
              }}
              className="ios-button"
            >
              {t.buttons.apply}
            </button>
          </div>
        </div>
      </GroupedSection>

      <GroupedSection title={t.sections.musicGlass}>
        <SettingRow
          label={t.labels.musicBg}
          control={
            <IosSwitch
              checked={config.music.show_background}
              onChange={(show_background) =>
                onUpdateConfig({ music: { show_background } }, true)
              }
              ariaLabel={t.labels.musicBg}
              activeColor="var(--accent)"
            />
          }
        />
        <SettingRow
          divider
          label={t.labels.musicBorder}
          control={
            <IosSwitch
              checked={config.music.show_border}
              onChange={(show_border) => onUpdateConfig({ music: { show_border } }, true)}
              ariaLabel={t.labels.musicBorder}
              activeColor="var(--accent)"
            />
          }
        />
      </GroupedSection>

      <AdvancedDisclosure
        title={t.sections.advanced}
        open={advancedOpen}
        onToggle={onToggleAdvanced}
      >
        <SettingRow
          label={isTr ? 'Hızlı Geçiş' : 'Preset Mode'}
          control={
            <button
              type="button"
              disabled={isDefaultAdvanced && !hasSavedCustom}
              onClick={onToggleAdvancedPreset}
              className={`ios-button ${!isDefaultAdvanced ? 'ios-button-accent' : ''}`}
            >
              <RotateCcw size={13} />
              <span>
                {!isDefaultAdvanced
                  ? isTr
                    ? 'Normale Çevir'
                    : 'Switch to Normal'
                  : isTr
                    ? 'Özele Dön'
                    : 'Restore Custom'}
              </span>
            </button>
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.lyricOffset}
          value={config.music.lyric_offset_ms}
          min={-1000}
          max={1000}
          step={25}
          formatValue={(v) => `${v > 0 ? '+' : ''}${Math.round(v)} ms`}
          onChange={(lyric_offset_ms) =>
            onUpdateConfig({ music: { lyric_offset_ms: Math.round(lyric_offset_ms) } }, false)
          }
          onCommit={(lyric_offset_ms) =>
            onUpdateConfig({ music: { lyric_offset_ms: Math.round(lyric_offset_ms) } }, true)
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.albumArtSize}
          value={config.music.album_art_size}
          min={16}
          max={38}
          step={1}
          formatValue={(v) => `${Math.round(v)} px`}
          onChange={(album_art_size) =>
            onUpdateConfig({ music: { album_art_size: Math.round(album_art_size) } }, false)
          }
          onCommit={(album_art_size) =>
            onUpdateConfig({ music: { album_art_size: Math.round(album_art_size) } }, true)
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.maxLyricsWidth}
          value={config.music.max_lyrics_width}
          min={0}
          max={480}
          step={4}
          formatValue={(v) => (v <= 0 ? t.sliders.autoValue : `${Math.round(v)} px`)}
          onChange={(max_lyrics_width) =>
            onUpdateConfig({ music: { max_lyrics_width: Math.round(max_lyrics_width) } }, false)
          }
          onCommit={(max_lyrics_width) =>
            onUpdateConfig({ music: { max_lyrics_width: Math.round(max_lyrics_width) } }, true)
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.xOffset}
          value={config.music.offset_x}
          min={-1200}
          max={1200}
          step={1}
          formatValue={(v) => `${Math.round(v)} px`}
          onChange={(offset_x) =>
            onUpdateConfig({ music: { offset_x: Math.round(offset_x) } }, false)
          }
          onCommit={(offset_x) =>
            onUpdateConfig({ music: { offset_x: Math.round(offset_x) } }, true)
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.width}
          value={config.music.max_width}
          min={48}
          max={520}
          step={1}
          formatValue={(v) => `${Math.round(v)} px`}
          onChange={(max_width) =>
            onUpdateConfig({ music: { max_width: Math.round(max_width) } }, false)
          }
          onCommit={(max_width) =>
            onUpdateConfig({ music: { max_width: Math.round(max_width) } }, true)
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.scale}
          value={config.music.scale}
          min={0.75}
          max={1.5}
          step={0.01}
          formatValue={(v) => `${Math.round(v * 100)}%`}
          onChange={(scale) => onUpdateConfig({ music: { scale } }, false)}
          onCommit={(scale) => onUpdateConfig({ music: { scale } }, true)}
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.padding}
          value={config.music.padding}
          min={4}
          max={20}
          step={1}
          formatValue={(v) => `${Math.round(v)} px`}
          onChange={(padding) =>
            onUpdateConfig({ music: { padding: Math.round(padding) } }, false)
          }
          onCommit={(padding) =>
            onUpdateConfig({ music: { padding: Math.round(padding) } }, true)
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.fontSize}
          value={config.music.font_size}
          min={9.5}
          max={16}
          step={0.5}
          formatValue={(v) => `${v.toFixed(1)} pt`}
          onChange={(font_size) => onUpdateConfig({ music: { font_size } }, false)}
          onCommit={(font_size) => onUpdateConfig({ music: { font_size } }, true)}
        />
      </AdvancedDisclosure>
    </div>
  );
}
