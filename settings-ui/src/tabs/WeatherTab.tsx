import { Loader2, LocateFixed, RefreshCw, RotateCcw } from 'lucide-react';
import { CitySearchRow } from '../components/CitySearchRow';
import { AdvancedDisclosure, GroupedSection, RowDivider, SettingRow } from '../components/GroupedSection';
import { IosSegmentedControl } from '../components/IosSegmentedControl';
import { IosSlider } from '../components/IosSlider';
import { IosSwitch } from '../components/IosSwitch';
import type { getStrings } from '../i18n';
import type {
  CitySuggestion,
  Config,
  TemperatureUnit,
  WeatherProvider,
  WidgetSlot,
} from '../types';

interface WeatherTabProps {
  t: ReturnType<typeof getStrings>;
  config: Config;
  locating: boolean;
  locationError: string | null;
  citySuggestions: CitySuggestion[];
  citySearchLoading: boolean;
  advancedOpen: boolean;
  isDefaultAdvanced: boolean;
  hasSavedCustom: boolean;
  onToggleAdvanced: () => void;
  onUpdateConfig: (patch: Record<string, unknown>, commit: boolean) => void;
  onRefreshWeather: () => void;
  onSearchCities: (query: string) => void;
  onClearCitySearch: () => void;
  onApplyCity: (city: string) => void;
  onSelectCity: (sug: CitySuggestion) => void;
  onRequestLocation: () => void;
  onToggleAutoLocation: (next: boolean) => void;
  onToggleAdvancedPreset: () => void;
}

export function WeatherTab({
  t,
  config,
  locating,
  locationError,
  citySuggestions,
  citySearchLoading,
  advancedOpen,
  isDefaultAdvanced,
  hasSavedCustom,
  onToggleAdvanced,
  onUpdateConfig,
  onRefreshWeather,
  onSearchCities,
  onClearCitySearch,
  onApplyCity,
  onSelectCity,
  onRequestLocation,
  onToggleAutoLocation,
  onToggleAdvancedPreset,
}: WeatherTabProps) {
  const isLeft = config.weather.slot === 'auto_left' || config.weather.slot === 'left';
  const isTr = config.general.language === 'tr';

  return (
    <div className="flex flex-col gap-5 pb-6">
      <GroupedSection title={t.sections.weatherCore}>
        <SettingRow
          label={t.labels.showWeather}
          description={t.labels.showWeatherDesc}
          control={
            <IosSwitch
              checked={config.weather.enabled}
              onChange={(enabled) => onUpdateConfig({ weather: { enabled } }, true)}
              ariaLabel={t.labels.showWeather}
            />
          }
        />
        <SettingRow
          divider
          label={t.labels.weatherProvider}
          description={t.labels.weatherProviderDesc}
          control={
            <IosSegmentedControl<WeatherProvider>
              layoutGroup="weather-provider"
              compact
              value={config.weather.provider}
              onChange={(provider) => onUpdateConfig({ weather: { provider } }, true)}
              options={[
                { value: 'open_meteo', label: 'Open-Meteo' },
                { value: 'met_norway', label: 'MET Norway' },
                { value: 'wttr_in', label: 'wttr.in' },
              ]}
            />
          }
        />
      </GroupedSection>

      <GroupedSection title={t.sections.weatherLocation} footer={t.status.privacyHint}>
        <CitySearchRow
          label={t.labels.city}
          currentCity={config.weather.city}
          placeholder={t.labels.cityPlaceholder}
          applyLabel={t.buttons.apply}
          searchingLabel={t.status.searching}
          noResultsLabel={t.status.noResults}
          suggestions={citySuggestions}
          loading={citySearchLoading}
          onQueryChange={onSearchCities}
          onClearSearch={onClearCitySearch}
          onApplyCity={onApplyCity}
          onSelectSuggestion={onSelectCity}
        />
        <SettingRow
          divider
          label={t.labels.autoLocation}
          description={
            locating
              ? t.status.locating
              : locationError
                ? `${t.status.locationFailed}: ${locationError}`
                : config.weather.location_consent_granted
                  ? `${t.labels.autoLocationDesc} · ${t.about.locationAuto}`
                  : t.labels.autoLocationDesc
          }
          control={
            <>
              <button
                type="button"
                onClick={onRequestLocation}
                disabled={locating}
                className="ios-button"
              >
                {locating ? (
                  <Loader2 size={13} className="animate-spin" />
                ) : (
                  <LocateFixed size={13} />
                )}
                <span>{t.buttons.useMyLocation}</span>
              </button>
              <IosSwitch
                checked={config.weather.auto_location}
                onChange={onToggleAutoLocation}
                ariaLabel={t.labels.autoLocation}
                activeColor="var(--accent)"
              />
            </>
          }
        />
      </GroupedSection>

      <GroupedSection title={t.sections.weatherGlass}>
        <SettingRow
          label={t.labels.weatherBg}
          description={t.labels.weatherBgDesc}
          control={
            <IosSwitch
              checked={config.weather.show_background}
              onChange={(show_background) =>
                onUpdateConfig({ weather: { show_background } }, true)
              }
              ariaLabel={t.labels.weatherBg}
              activeColor="var(--accent)"
            />
          }
        />
        <SettingRow
          divider
          label={t.labels.weatherBorder}
          description={t.labels.weatherBorderDesc}
          control={
            <IosSwitch
              checked={config.weather.show_border}
              onChange={(show_border) =>
                onUpdateConfig({ weather: { show_border } }, true)
              }
              ariaLabel={t.labels.weatherBorder}
              activeColor="var(--accent)"
            />
          }
        />
      </GroupedSection>

      <GroupedSection title={t.sections.weatherLayout}>
        <SettingRow
          label={t.labels.units}
          description={t.labels.unitsDesc}
          control={
            <IosSegmentedControl<TemperatureUnit>
              layoutGroup="weather-units"
              value={config.weather.units}
              onChange={(units) => onUpdateConfig({ weather: { units } }, true)}
              options={[
                { value: 'celsius', label: '°C' },
                { value: 'fahrenheit', label: '°F' },
              ]}
            />
          }
        />
        <SettingRow
          divider
          label={t.labels.anchor}
          description={t.labels.anchorDesc}
          control={
            <IosSegmentedControl<string>
              layoutGroup="weather-slot"
              value={isLeft ? 'left' : 'right'}
              onChange={(side) => {
                const slot: WidgetSlot = side === 'left' ? 'auto_left' : 'auto_right';
                onUpdateConfig({ weather: { slot } }, true);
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
          <button type="button" onClick={onRefreshWeather} className="ios-button">
            <RefreshCw size={13} />
            <span>{t.buttons.refreshWeather}</span>
          </button>
        </div>
      </GroupedSection>

      <AdvancedDisclosure
        title={t.sections.advanced}
        subtitle={t.sections.advancedWeatherSub}
        open={advancedOpen}
        onToggle={onToggleAdvanced}
      >
        <SettingRow
          label={isTr ? 'Hızlı Geçiş' : 'Preset Mode'}
          description={
            isDefaultAdvanced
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
          label={t.sliders.refreshInterval}
          value={config.weather.refresh_minutes}
          min={1}
          max={60}
          step={1}
          formatValue={(v) => `${Math.round(v)} ${t.sliders.minutesSuffix}`}
          onChange={(refresh_minutes) =>
            onUpdateConfig({ weather: { refresh_minutes: Math.round(refresh_minutes) } }, false)
          }
          onCommit={(refresh_minutes) =>
            onUpdateConfig({ weather: { refresh_minutes: Math.round(refresh_minutes) } }, true)
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.xOffset}
          value={config.weather.offset_x}
          min={-1200}
          max={1200}
          step={1}
          formatValue={(v) => `${Math.round(v)} px`}
          onChange={(offset_x) =>
            onUpdateConfig({ weather: { offset_x: Math.round(offset_x) } }, false)
          }
          onCommit={(offset_x) =>
            onUpdateConfig({ weather: { offset_x: Math.round(offset_x) } }, true)
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.width}
          value={config.weather.max_width}
          min={48}
          max={280}
          step={1}
          formatValue={(v) => `${Math.round(v)} px`}
          onChange={(max_width) =>
            onUpdateConfig({ weather: { max_width: Math.round(max_width) } }, false)
          }
          onCommit={(max_width) =>
            onUpdateConfig({ weather: { max_width: Math.round(max_width) } }, true)
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.scale}
          value={config.weather.scale}
          min={0.75}
          max={1.5}
          step={0.01}
          formatValue={(v) => `${Math.round(v * 100)}%`}
          onChange={(scale) => onUpdateConfig({ weather: { scale } }, false)}
          onCommit={(scale) => onUpdateConfig({ weather: { scale } }, true)}
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.padding}
          value={config.weather.padding}
          min={4}
          max={20}
          step={1}
          formatValue={(v) => `${Math.round(v)} px`}
          onChange={(padding) =>
            onUpdateConfig({ weather: { padding: Math.round(padding) } }, false)
          }
          onCommit={(padding) =>
            onUpdateConfig({ weather: { padding: Math.round(padding) } }, true)
          }
        />
        <RowDivider />
        <IosSlider
          label={t.sliders.fontSize}
          value={config.weather.font_size}
          min={9.5}
          max={17}
          step={0.5}
          formatValue={(v) => `${v.toFixed(1)} pt`}
          onChange={(font_size) => onUpdateConfig({ weather: { font_size } }, false)}
          onCommit={(font_size) => onUpdateConfig({ weather: { font_size } }, true)}
        />
      </AdvancedDisclosure>
    </div>
  );
}
