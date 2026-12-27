import { FolderOpen, RotateCcw } from 'lucide-react';
import { useState } from 'react';
import { AdvancedDisclosure, GroupedSection, RowDivider, SettingRow } from '../components/GroupedSection';
import { IosSegmentedControl } from '../components/IosSegmentedControl';
import { IosSlider } from '../components/IosSlider';
import { IosSwitch } from '../components/IosSwitch';
import type { getStrings } from '../i18n';
import type { Config, Language, ThemeMode } from '../types';

interface GeneralTabProps {
  t: ReturnType<typeof getStrings>;
  config: Config;
  moveMode: boolean;
  advancedOpen: boolean;
  allAdvancedDefault: boolean;
  hasSavedCustom: boolean;
  onToggleAdvanced: () => void;
  onUpdateConfig: (patch: Record<string, unknown>, commit: boolean) => void;
  onToggleMoveMode: () => void;
  onResetLayout: () => void;
  onToggleStartup: () => void;
  onOpenConfig: () => void;
  onResetDefaults: () => void;
  onToggleAdvancedPreset: () => void;
}

export function GeneralTab({
  t,
  config,
  moveMode,
  advancedOpen,
  allAdvancedDefault,
  hasSavedCustom,
  onToggleAdvanced,
  onUpdateConfig,
  onToggleMoveMode,
  onResetLayout,
  onToggleStartup,
  onOpenConfig,
  onResetDefaults,
  onToggleAdvancedPreset,
}: GeneralTabProps) {
  const [confirmingReset, setConfirmingReset] = useState(false);
  const isTr = config.general.language === 'tr';

  return (
    <div className="flex flex-col gap-5 pb-6">
      <GroupedSection title={t.sections.appearance}>
        <SettingRow
          label={t.labels.language}
          description={t.labels.languageDesc}
          control={
            <IosSegmentedControl<Language>
              layoutGroup="general-lang"
              value={config.general.language}
              onChange={(language) => onUpdateConfig({ general: { language } }, true)}
              options={[
                { value: 'en', label: 'EN' },
                { value: 'tr', label: 'TR' },
              ]}
            />
          }
        />
        <SettingRow
          divider
          label={t.labels.theme}
          description={t.labels.themeDesc}
          control={
            <IosSegmentedControl<ThemeMode>
              layoutGroup="general-theme"
              value={config.general.theme}
              onChange={(nextTheme) => onUpdateConfig({ general: { theme: nextTheme } }, true)}
              options={[
                { value: 'auto', label: t.options.auto },
                { value: 'dark', label: t.options.dark },
                { value: 'light', label: t.options.light },
              ]}
            />
          }
        />
      </GroupedSection>

      <GroupedSection title={t.sections.behavior}>
        <SettingRow
          label={t.labels.moveMode}
          description={t.labels.moveModeDesc}
          control={
            <>
              <button type="button" onClick={onResetLayout} className="ios-button">
                <RotateCcw size={13} />
                <span>{t.buttons.resetLayout}</span>
              </button>
              <IosSwitch
                checked={moveMode}
                onChange={onToggleMoveMode}
                ariaLabel={t.labels.moveMode}
                activeColor="var(--accent)"
              />
            </>
          }
        />
        <SettingRow
          divider
          label={t.labels.startup}
          description={t.labels.startupDesc}
          control={
            <IosSwitch
              checked={config.general.start_with_windows}
              onChange={onToggleStartup}
              ariaLabel={t.labels.startup}
            />
          }
        />
      </GroupedSection>

      <AdvancedDisclosure
        title={t.sections.advanced}
        subtitle={t.sections.advancedGeneralSub}
        open={advancedOpen}
        onToggle={onToggleAdvanced}
      >
        <SettingRow
          label={t.labels.monitor}
          description={t.labels.monitorDesc}
          control={
            <IosSegmentedControl<string>
              layoutGroup="general-monitor"
              compact
              value={config.general.monitor}
              onChange={(monitor) => onUpdateConfig({ general: { monitor } }, true)}
              options={[
                { value: 'primary', label: t.options.primary },
                { value: '0', label: t.options.disp1 },
                { value: '1', label: t.options.disp2 },
                { value: 'all', label: t.options.bothDisplays },
              ]}
            />
          }
        />
        <RowDivider />
        <IosSlider
          label={t.labels.opacity}
          value={config.general.opacity}
          min={0.0}
          max={1.0}
          step={0.01}
          formatValue={(v) => `${Math.round(v * 100)}%`}
          onChange={(opacity) => onUpdateConfig({ general: { opacity } }, false)}
          onCommit={(opacity) => onUpdateConfig({ general: { opacity } }, true)}
        />
        <RowDivider />
        <SettingRow
          label={isTr ? 'Özel Widget Ayarları' : 'Custom Widget Settings'}
          description={
            allAdvancedDefault
              ? isTr
                ? 'Normal ayarlar aktif'
                : 'Default settings active'
              : isTr
                ? 'Özel ayarlar aktif'
                : 'Custom settings active'
          }
          control={
            <button
              type="button"
              disabled={allAdvancedDefault && !hasSavedCustom}
              onClick={onToggleAdvancedPreset}
              className={`ios-button ${!allAdvancedDefault ? 'ios-button-accent' : ''}`}
            >
              <RotateCcw size={13} />
              <span>
                {!allAdvancedDefault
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
        <div className="flex flex-wrap items-center justify-end gap-2.5 px-4 py-3.5">
          <button type="button" onClick={onOpenConfig} className="ios-button">
            <FolderOpen size={14} />
            <span>{t.buttons.openConfig}</span>
          </button>
          <button
            type="button"
            onClick={() => {
              if (!confirmingReset) {
                setConfirmingReset(true);
                window.setTimeout(() => setConfirmingReset(false), 3500);
                return;
              }
              setConfirmingReset(false);
              onResetDefaults();
            }}
            className="ios-button ios-button-danger"
          >
            <RotateCcw size={14} />
            <span>{confirmingReset ? t.buttons.confirmReset : t.buttons.resetDefaults}</span>
          </button>
        </div>
      </AdvancedDisclosure>
    </div>
  );
}
