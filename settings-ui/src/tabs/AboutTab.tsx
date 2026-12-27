import {
  Download,
  ExternalLink,
  FolderOpen,
  Loader2,
  Music2,
  RefreshCw,
  ShieldCheck,
  Sun,
} from 'lucide-react';
import { GroupedSection, RowDivider, SettingRow } from '../components/GroupedSection';
import type { getStrings } from '../i18n';
import type { Config } from '../types';

export interface UpdateStateFallback {
  status: string;
  current_version: string;
  latest_version: string | null;
  release_url: string | null;
  release_notes: string | null;
  download_url: string | null;
  sha256_url: string | null;
  error: string | null;
  checked_at: string | null;
}

interface AboutTabProps {
  t: ReturnType<typeof getStrings>;
  config: Config;
  version: string;
  configPath: string;
  lyricsCachePath: string;
  update?: UpdateStateFallback;
  onOpenConfig: () => void;
  onOpenLyricsCache: () => void;
  onCheckForUpdates?: () => void;
  onInstallUpdate?: () => void;
  onOpenReleaseUrl?: () => void;
}

function getUpdateBadge(
  status: string,
  latestVersion: string | null | undefined,
  isTr: boolean
): { label: string; color: string; background: string } {
  switch (status) {
    case 'checking':
      return {
        label: isTr ? 'Denetleniyor...' : 'Checking...',
        color: 'var(--accent)',
        background: 'var(--accent-soft)',
      };
    case 'up_to_date':
      return {
        label: isTr ? 'Güncel' : 'Up to date',
        color: 'var(--ios-green)',
        background: 'rgba(52, 199, 89, 0.14)',
      };
    case 'update_available':
      return {
        label: latestVersion
          ? isTr
            ? `Güncelleme mevcut v${latestVersion}`
            : `Update available v${latestVersion}`
          : isTr
            ? 'Güncelleme mevcut'
            : 'Update available',
        color: 'var(--accent)',
        background: 'var(--accent-soft)',
      };
    case 'downloading':
      return {
        label: isTr ? 'İndiriliyor...' : 'Downloading...',
        color: 'var(--accent)',
        background: 'var(--accent-soft)',
      };
    case 'installing':
      return {
        label: isTr ? 'Kuruluyor...' : 'Installing...',
        color: 'var(--accent)',
        background: 'var(--accent-soft)',
      };
    case 'error':
      return {
        label: isTr ? 'Hata' : 'Error',
        color: 'var(--ios-red)',
        background: 'rgba(255, 59, 48, 0.14)',
      };
    default:
      return {
        label: isTr ? 'Hazır' : 'Idle',
        color: 'var(--text-secondary)',
        background: 'var(--bg-input)',
      };
  }
}

export function AboutTab({
  t,
  config,
  version,
  configPath,
  lyricsCachePath,
  update,
  onOpenConfig,
  onOpenLyricsCache,
  onCheckForUpdates,
  onInstallUpdate,
  onOpenReleaseUrl,
}: AboutTabProps) {
  const isTr = config.general.language === 'tr';
  const aboutStrings = t.about as typeof t.about & {
    updatesTitle?: string;
    checkForUpdates?: string;
    installUpdate?: string;
    viewRelease?: string;
    releaseNotes?: string;
  };

  const status = update?.status ?? 'idle';
  const currentVersion = update?.current_version || version;
  const isBusy =
    status === 'checking' || status === 'downloading' || status === 'installing';
  const badge = getUpdateBadge(status, update?.latest_version, isTr);
  const canInstall = status === 'update_available' && Boolean(update?.download_url);

  const statusSubtitle =
    status === 'error' && update?.error
      ? update.error
      : status === 'update_available' && update?.latest_version
        ? isTr
          ? `v${currentVersion} → v${update.latest_version} indirilmeye hazır`
          : `v${currentVersion} → v${update.latest_version} ready to install`
        : update?.checked_at
          ? isTr
            ? `Son denetim: ${update.checked_at}`
            : `Last checked: ${update.checked_at}`
          : isTr
            ? 'GitHub Releases üzerinden yeni sürümleri denetleyin'
            : 'Check GitHub Releases for new versions';

  return (
    <div className="flex flex-col gap-5 pb-6">
      <div className="ios-card flex items-center gap-4 p-5">
        <div
          className="relative flex h-[56px] w-[56px] shrink-0 items-center justify-center rounded-[15px]"
          style={{
            background: 'linear-gradient(155deg, #3B82F6 0%, #1E40AF 100%)',
            boxShadow:
              'inset 0 1px 0 rgba(255,255,255,0.40), 0 8px 20px rgba(30,64,175,0.28)',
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
              v{currentVersion}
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

      <GroupedSection
        title={aboutStrings.updatesTitle ?? (isTr ? 'GÜNCELLEMELER' : 'UPDATES')}
      >
        <div className="flex items-center justify-between gap-4 px-4 py-3.5">
          <div className="min-w-0 flex-1">
            <div
              className="tabular-nums text-[13.5px] leading-snug font-medium"
              style={{ color: 'var(--text-primary)' }}
            >
              {isTr ? 'Mevcut Sürüm' : 'Current Version'}: v{currentVersion}
            </div>
            <div
              className="mt-0.5 text-[12px] leading-snug"
              style={{
                color:
                  status === 'error' && update?.error
                    ? 'var(--ios-red)'
                    : 'var(--text-secondary)',
              }}
            >
              {statusSubtitle}
            </div>
          </div>

          <span
            className="inline-flex shrink-0 items-center gap-1.5 rounded-full px-2.5 py-1 text-[11.5px] font-semibold tabular-nums"
            style={{
              color: badge.color,
              background: badge.background,
            }}
          >
            {isBusy && <Loader2 size={12} className="animate-spin" />}
            <span>{badge.label}</span>
          </span>
        </div>

        {update?.release_notes && (
          <>
            <RowDivider />
            <div className="px-4 py-3">
              <div
                className="text-[11.5px] font-semibold"
                style={{ color: 'var(--text-secondary)' }}
              >
                {aboutStrings.releaseNotes ?? (isTr ? 'Sürüm Notları' : 'Release Notes')}
              </div>
              <p
                className="selectable mt-1 mb-0 line-clamp-4 text-[12px] leading-relaxed whitespace-pre-line"
                style={{ color: 'var(--text-secondary)' }}
              >
                {update.release_notes}
              </p>
            </div>
          </>
        )}

        <RowDivider />
        <div className="flex flex-wrap items-center gap-2 px-4 py-3">
          <button
            type="button"
            onClick={onCheckForUpdates}
            disabled={isBusy}
            className="ios-button"
          >
            {isBusy ? (
              <Loader2 size={13} className="animate-spin" />
            ) : (
              <RefreshCw size={13} />
            )}
            <span>
              {aboutStrings.checkForUpdates ??
                (isTr ? 'Güncellemeleri Denetle' : 'Check for Updates')}
            </span>
          </button>

          {canInstall && (
            <button
              type="button"
              onClick={onInstallUpdate}
              className="ios-button ios-button-accent"
            >
              <Download size={13} />
              <span>
                {aboutStrings.installUpdate ??
                  (isTr ? 'İndir ve Kur' : 'Download & Install')}
              </span>
            </button>
          )}

          {update?.release_url && (
            <button
              type="button"
              onClick={onOpenReleaseUrl}
              className="ios-button"
            >
              <ExternalLink size={13} />
              <span>
                {aboutStrings.viewRelease ??
                  (isTr ? 'Sürümü Görüntüle' : 'View Release')}
              </span>
            </button>
          )}
        </div>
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
