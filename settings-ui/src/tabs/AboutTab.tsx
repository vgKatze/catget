import { FolderOpen, ShieldCheck, Sun, Music2 } from 'lucide-react';
import { GroupedSection, RowDivider, SettingRow } from '../components/GroupedSection';
import type { getStrings } from '../i18n';
import type { Config, WeatherProvider } from '../types';

function providerLabel(p: WeatherProvider): string {
  switch (p) {
    case 'open_meteo':
      return 'Open-Meteo';
    case 'met_norway':
      return 'MET Norway';
    case 'wttr_in':
      return 'wttr.in';
  }
}

interface AboutTabProps {
  t: ReturnType<typeof getStrings>;
  config: Config;
  version: string;
  configPath: string;
  lyricsCachePath: string;
  onOpenConfig: () => void;
  onOpenLyricsCache: () => void;
}

export function AboutTab({
  t,
  config,
  version,
  configPath,
  lyricsCachePath,
  onOpenConfig,
  onOpenLyricsCache,
}: AboutTabProps) {
  return (
    <div className="flex flex-col gap-5 pb-6">
      <div className="ios-card flex items-center gap-4 p-5">
        <div
          className="relative flex h-[56px] w-[56px] shrink-0 items-center justify-center rounded-[15px]"
          style={{
            background: 'linear-gradient(155deg, #2B5CAA 0%, #193264 100%)',
            boxShadow:
              'inset 0 1px 0 rgba(255,255,255,0.35), 0 8px 20px rgba(25,50,100,0.35)',
          }}
        >
          <Sun size={22} className="-translate-x-1.5 -translate-y-1.5 text-[#FFD04B]" />
          <Music2
            size={18}
            className="absolute right-2 bottom-2 text-white"
            strokeWidth={2.4}
          />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <h2
              className="m-0 text-[18px] font-semibold tracking-tight"
              style={{ color: 'var(--text-primary)' }}
            >
              {t.appName}
            </h2>
            <span
              className="tabular-nums rounded-full px-2 py-0.5 text-[11px] font-semibold"
              style={{
                background: 'var(--accent-soft)',
                color: 'var(--accent)',
              }}
            >
              v{version}
            </span>
          </div>
          <p
            className="mt-1 mb-0 text-[12.5px] leading-relaxed"
            style={{ color: 'var(--text-secondary)' }}
          >
            {t.about.tagline}
          </p>
        </div>
      </div>

      <GroupedSection title={t.about.specsTitle}>
        <SpecRow label={t.about.engineK} value={t.about.engineV} />
        <SpecRow divider label={t.about.settingsK} value={t.about.settingsV} />
        <SpecRow divider label={t.about.designK} value={t.about.designV} />
        <SpecRow divider label={t.about.weatherK} value={providerLabel(config.weather.provider)} />
        <SpecRow
          divider
          label={t.about.locationModeK}
          value={
            config.weather.auto_location && config.weather.location_consent_granted
              ? t.about.locationAuto
              : t.about.locationManual
          }
        />
      </GroupedSection>

      <GroupedSection title={t.about.privacyTitle}>
        <div className="flex items-start gap-3.5 px-4 py-4">
          <div
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[10px]"
            style={{
              background: 'var(--accent-soft)',
              color: 'var(--accent)',
            }}
          >
            <ShieldCheck size={17} strokeWidth={2.2} />
          </div>
          <div>
            <div
              className="text-[13.5px] font-semibold"
              style={{ color: 'var(--text-primary)' }}
            >
              {t.about.privacyHeading}
            </div>
            <p
              className="mt-1 mb-0 text-[12.5px] leading-relaxed"
              style={{ color: 'var(--text-secondary)' }}
            >
              {t.about.privacyBody}
            </p>
          </div>
        </div>
      </GroupedSection>

      <GroupedSection title={t.about.storageTitle}>
        <SettingRow
          label={t.about.configLabel}
          description={configPath}
          control={
            <button type="button" onClick={onOpenConfig} className="ios-button">
              <FolderOpen size={13} />
              <span>{t.buttons.openConfig}</span>
            </button>
          }
        />
        <RowDivider />
        <SettingRow
          label={t.about.cacheLabel}
          description={lyricsCachePath}
          control={
            <button type="button" onClick={onOpenLyricsCache} className="ios-button">
              <FolderOpen size={13} />
              <span>{t.buttons.openLyricsCache}</span>
            </button>
          }
        />
      </GroupedSection>
    </div>
  );
}

function SpecRow({
  label,
  value,
  divider = false,
}: {
  label: string;
  value: string;
  divider?: boolean;
}) {
  return (
    <div className="relative flex items-center justify-between gap-4 px-4 py-2.5 text-[13px]">
      {divider && (
        <div
          className="pointer-events-none absolute top-0 right-4 left-4 h-[1px]"
          style={{ background: 'var(--separator)' }}
        />
      )}
      <span style={{ color: 'var(--text-secondary)' }}>{label}</span>
      <span className="font-medium" style={{ color: 'var(--text-primary)' }}>
        {value}
      </span>
    </div>
  );
}
