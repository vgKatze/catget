import { RefreshCw } from 'lucide-react';
import { AdvancedDisclosure, GroupedSection, RowDivider, SettingRow } from '../components/GroupedSection';
import { IosSegmentedControl } from '../components/IosSegmentedControl';
import { IosSlider } from '../components/IosSlider';
import { IosSwitch } from '../components/IosSwitch';
import type { getStrings } from '../i18n';
import type { Config, WidgetSlot } from '../types';

interface MusicTabProps {
  t: ReturnType<typeof getStrings>;
  config: Config;
  advancedOpen: boolean;
  onToggleAdvanced: () => void;
  onUpdateConfig: (patch: Record<string, unknown>, commit: boolean) => void;
  onResyncSpotify: () => void;
}

export function MusicTab({
  t,
  config,
  advancedOpen,
  onToggleAdvanced,
  onUpdateConfig,
  onResyncSpotify,
}: MusicTabProps) {
  const isLeft = config.music.slot === 'auto_left' || config.music.slot === 'left';

  return (
    <div className="flex flex-col gap-5 pb-6">
      <GroupedSection title={t.sections.musicCore}>
        <SettingRow
          label={t.labels.showMusic}
          description={t.labels.showMusicDesc}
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
          description={t.labels.showLyricsDesc}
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
          description={t.labels.anchorDesc}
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
        <RowDivider />
        <div className="flex items-center justify-end px-4 py-3">
          <button type="button" onClick={onResyncSpotify} className="ios-button">
            <RefreshCw size={13} />
            <span>{t.buttons.resyncSpotify}</span>
          </button>
        </div>
      </GroupedSection>

      <GroupedSection title={t.sections.musicGlass}>
        <SettingRow
          label={t.labels.musicBg}
          description={t.labels.musicBgDesc}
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
          description={t.labels.musicBorderDesc}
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
        subtitle={t.sections.advancedMusicSub}
        open={advancedOpen}
        onToggle={onToggleAdvanced}
      >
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
