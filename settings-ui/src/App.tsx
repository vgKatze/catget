import { AnimatePresence, MotionConfig, motion } from 'motion/react';
import { CloudSun, Info, Music2, Settings2 } from 'lucide-react';
import { useCallback, useEffect, useLayoutEffect, useMemo, useState } from 'react';
import {
  DEV_FALLBACK_STATE,
  sendCommand,
  subscribeHostMessages,
} from './bridge';
import { CatgetLogo } from './components/CatgetLogo';
import { GlassSurface } from './components/GlassSurface';
import { LiveWidgetPreview } from './components/LiveWidgetPreview';
import { LocationConsentSheet } from './components/LocationConsentSheet';
import { getStrings } from './i18n';
import { SPRINGS } from './lib/motion';
import { AboutTab } from './tabs/AboutTab';
import { GeneralTab } from './tabs/GeneralTab';
import { MusicTab } from './tabs/MusicTab';
import { WeatherTab } from './tabs/WeatherTab';
import type { CitySuggestion, Config, SettingsStatePayload, SettingsTab } from './types';

function mergePatch<T extends Record<string, any>>(base: T, patch: Record<string, any>): T {
  const next: Record<string, any> = { ...base };
  for (const [k, v] of Object.entries(patch)) {
    if (v && typeof v === 'object' && !Array.isArray(v) && base[k] && typeof base[k] === 'object') {
      next[k] = { ...base[k], ...v };
    } else {
      next[k] = v;
    }
  }
  return next as T;
}

export function App() {
  const [state, setState] = useState<SettingsStatePayload>(
    () => window.__TW_INITIAL_STATE__ ?? DEV_FALLBACK_STATE
  );
  const [activeTab, setActiveTab] = useState<SettingsTab>('general');
  const [advancedOpen, setAdvancedOpen] = useState<Record<string, boolean>>({});
  const [consentOpen, setConsentOpen] = useState(false);

  useEffect(() => {
    const unsub = subscribeHostMessages((msg) => {
      if (msg.type === 'state') {
        setState(msg.payload);
      } else if (msg.type === 'selectTab') {
        setActiveTab(msg.tab);
      }
    });
    let raf2 = 0;
    const raf1 = requestAnimationFrame(() => {
      raf2 = requestAnimationFrame(() => {
        sendCommand({ type: 'ready' });
      });
    });
    return () => {
      cancelAnimationFrame(raf1);
      cancelAnimationFrame(raf2);
      unsub();
    };
  }, []);

  // Apply resolved theme and native backdrop mode synchronously before paint.
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.setAttribute('data-theme', state.resolved_theme);
    if (state.backdrop_supported !== undefined) {
      root.setAttribute('data-backdrop', state.backdrop_supported ? 'acrylic' : 'solid');
    }
  }, [state.resolved_theme, state.backdrop_supported]);

  const lang = state.config.general.language;
  const t = useMemo(() => getStrings(lang), [lang]);

  const handleUpdateConfig = useCallback((patch: Record<string, unknown>, commit: boolean) => {
    setState((prev) => {
      const nextConfig = mergePatch<Config>(prev.config, patch);
      let nextTheme = prev.resolved_theme;
      if (nextConfig.general.theme === 'dark') nextTheme = 'dark';
      if (nextConfig.general.theme === 'light') nextTheme = 'light';
      return {
        ...prev,
        config: nextConfig,
        resolved_theme: nextTheme,
      };
    });
    sendCommand({ type: 'updateConfig', patch, commit });
  }, []);

  const handleToggleAdvanced = useCallback((tab: SettingsTab) => {
    setAdvancedOpen((prev) => ({ ...prev, [tab]: !prev[tab] }));
  }, []);

  const handleRequestLocation = useCallback(() => {
    if (state.config.weather.location_consent_granted) {
      sendCommand({ type: 'detectLocation' });
    } else {
      setConsentOpen(true);
    }
  }, [state.config.weather.location_consent_granted]);

  const handleToggleAutoLocation = useCallback(
    (enabled: boolean) => {
      if (!enabled) {
        handleUpdateConfig({ weather: { auto_location: false } }, true);
        sendCommand({ type: 'setAutoLocation', enabled: false });
      } else if (state.config.weather.location_consent_granted) {
        handleUpdateConfig({ weather: { auto_location: true } }, true);
        sendCommand({ type: 'setAutoLocation', enabled: true });
      } else {
        setConsentOpen(true);
      }
    },
    [handleUpdateConfig, state.config.weather.location_consent_granted]
  );

  const handleSelectCity = useCallback((sug: CitySuggestion) => {
    setState((prev) => ({
      ...prev,
      config: {
        ...prev.config,
        weather: {
          ...prev.config.weather,
          city: sug.name,
          latitude: sug.latitude,
          longitude: sug.longitude,
          auto_location: false,
        },
      },
      city_suggestions: [],
    }));
    sendCommand({
      type: 'selectCity',
      name: sug.name,
      latitude: sug.latitude,
      longitude: sug.longitude,
    });
  }, []);

  const navItems: {
    id: SettingsTab;
    label: string;
    icon: typeof Settings2;
  }[] = [
    { id: 'general', label: t.nav.general, icon: Settings2 },
    { id: 'weather', label: t.nav.weather, icon: CloudSun },
    { id: 'music', label: t.nav.music, icon: Music2 },
    { id: 'about', label: t.nav.about, icon: Info },
  ];

  const headerMap: Record<SettingsTab, { title: string; sub: string }> = {
    general: { title: t.headers.general, sub: t.headers.generalSub },
    weather: { title: t.headers.weather, sub: t.headers.weatherSub },
    music: { title: t.headers.music, sub: t.headers.musicSub },
    about: { title: t.headers.about, sub: t.headers.aboutSub },
  };

  // Living Ambient Light Sync (`lume` + `color_extract` palette bridge)
  const isDark = state.resolved_theme === 'dark';
  const primaryOrbColor =
    activeTab === 'weather'
      ? state.preview.weather_accent_css
      : activeTab === 'music'
        ? state.preview.music_accent_css
        : activeTab === 'about'
          ? '#F2A7C0'
          : state.preview.weather_accent_css;
  const secondaryOrbColor =
    activeTab === 'weather'
      ? '#64D2FF'
      : activeTab === 'music'
        ? state.preview.music_accent_css
        : activeTab === 'about'
          ? '#D87A9E'
          : state.preview.music_accent_css;
  const orbOpacity = isDark ? 0.08 : 0.1;

  return (
    <MotionConfig reducedMotion="user">
      <div
        className="relative flex h-full w-full gap-3 overflow-hidden p-3"
        style={{ background: 'var(--bg-shell-wash)' }}
      >
        {/* Subtle ambient aura synchronized with active tab & live widget palettes */}
        <div
          className="ambient-orb"
          style={{
            width: 220,
            height: 220,
            top: -80,
            right: -40,
            backgroundColor: primaryOrbColor,
            opacity: orbOpacity,
          }}
        />
        <div
          className="ambient-orb"
          style={{
            width: 180,
            height: 180,
            bottom: -70,
            left: 190,
            backgroundColor: secondaryOrbColor,
            opacity: orbOpacity * 0.75,
          }}
        />

        {/* Floating Liquid Glass Navigation Rail */}
        <GlassSurface
          variant="rail"
          className="z-10 flex w-[220px] shrink-0 flex-col justify-between p-3"
        >
          <div className="flex flex-col gap-5">
            {/* Catget Brand Identity */}
            <div className="flex items-center gap-2.5 px-1.5 pt-1">
              <CatgetLogo size={36} />
              <div className="min-w-0">
                <div
                  className="truncate text-[14.5px] leading-tight font-semibold tracking-tight"
                  style={{ color: 'var(--text-primary)' }}
                >
                  {t.appName}
                </div>
                <div
                  className="truncate text-[11px] leading-tight"
                  style={{ color: 'var(--text-tertiary)' }}
                >
                  {t.appSubtitle}
                </div>
              </div>
            </div>

            {/* Navigation Pills */}
            <nav className="flex flex-col gap-1">
              {navItems.map((item) => {
                const Icon = item.icon;
                const active = activeTab === item.id;
                return (
                  <motion.button
                    key={item.id}
                    type="button"
                    whileTap={{ scale: 0.97 }}
                    transition={SPRINGS.micro}
                    onClick={() => setActiveTab(item.id)}
                    className="relative flex w-full cursor-pointer items-center gap-2.5 rounded-[11px] border-0 bg-transparent px-2.5 py-2 text-left outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
                  >
                    {active && (
                      <>
                        <motion.span
                          layoutId="catget-sidebar-active-pill"
                          transition={SPRINGS.snappy}
                          className="absolute inset-0 rounded-[9px]"
                          style={{
                            background: isDark
                              ? 'rgba(255, 255, 255, 0.085)'
                              : 'rgba(20, 28, 46, 0.065)',
                          }}
                        />
                        <motion.span
                          layoutId="catget-sidebar-active-bar"
                          transition={SPRINGS.snappy}
                          className="absolute top-1/2 left-[3px] h-[14px] w-[3px] -translate-y-1/2 rounded-full"
                          style={{ background: 'var(--accent)' }}
                        />
                      </>
                    )}
                    <span
                      className="relative z-10 flex h-[22px] w-[22px] shrink-0 items-center justify-center"
                      style={{
                        color: active ? 'var(--accent)' : 'var(--text-secondary)',
                        transition: 'color 150ms ease',
                      }}
                    >
                      <Icon size={16} strokeWidth={active ? 2.2 : 1.85} />
                    </span>
                    <span
                      className="relative z-10 truncate text-[13px]"
                      style={{
                        color: active ? 'var(--text-primary)' : 'var(--text-secondary)',
                        fontWeight: active ? 600 : 500,
                      }}
                    >
                      {item.label}
                    </span>
                    {item.id === 'about' && state.update?.status === 'update_available' && (
                      <span
                        className="relative z-10 ml-auto h-2 w-2 rounded-full"
                        style={{
                          background: 'var(--accent)',
                          boxShadow: '0 0 8px var(--accent)',
                        }}
                      />
                    )}
                  </motion.button>
                );
              })}
            </nav>
          </div>

          {/* Version */}
          <div
            className="px-2.5 text-[11px] font-medium tabular-nums"
            style={{ color: 'var(--text-tertiary)' }}
          >
            v{state.version}
          </div>
        </GlassSurface>

        {/* Main Content Viewport */}
        <main className="ios-scroll relative z-10 flex-1 rounded-[18px] px-6 pt-4 pb-6">
          <div className="mx-auto max-w-[610px]">
            <header className="mb-3.5">
              <h1
                className="m-0 text-[24px] leading-tight font-semibold tracking-tight"
                style={{ color: 'var(--text-primary)' }}
              >
                {headerMap[activeTab].title}
              </h1>
            </header>

            {activeTab !== 'about' && (
              <div className="mb-5">
                <LiveWidgetPreview
                  title={t.previewTitle}
                  subtitle={t.previewSub}
                  config={state.config}
                  preview={state.preview}
                  theme={state.resolved_theme}
                  activeTab={activeTab}
                  onSelectTab={setActiveTab}
                />
              </div>
            )}

            <AnimatePresence mode="wait">
              <motion.div
                key={activeTab}
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -5 }}
                transition={{
                  ...SPRINGS.gentle,
                  opacity: { duration: 0.14 },
                }}
              >
                {activeTab === 'general' && (
                  <GeneralTab
                    t={t}
                    config={state.config}
                    moveMode={state.move_mode}
                    advancedOpen={!!advancedOpen.general}
                    allAdvancedDefault={
                      state.weather_is_default_advanced && state.music_is_default_advanced
                    }
                    hasSavedCustom={
                      state.has_saved_weather_custom || state.has_saved_music_custom
                    }
                    onToggleAdvanced={() => handleToggleAdvanced('general')}
                    onUpdateConfig={handleUpdateConfig}
                    onToggleMoveMode={() => sendCommand({ type: 'toggleMoveMode' })}
                    onResetLayout={() => sendCommand({ type: 'resetLayout' })}
                    onToggleStartup={() => sendCommand({ type: 'toggleStartup' })}
                    onOpenConfig={() => sendCommand({ type: 'openConfigFile' })}
                    onResetDefaults={() => sendCommand({ type: 'resetDefaults' })}
                    onToggleAdvancedPreset={() =>
                      sendCommand({ type: 'toggleAdvancedPreset', target: 'all' })
                    }
                  />
                )}

                {activeTab === 'weather' && (
                  <WeatherTab
                    t={t}
                    config={state.config}
                    locating={state.locating}
                    locationError={state.location_error}
                    citySuggestions={state.city_suggestions}
                    citySearchLoading={state.city_search_loading}
                    advancedOpen={!!advancedOpen.weather}
                    isDefaultAdvanced={state.weather_is_default_advanced}
                    hasSavedCustom={state.has_saved_weather_custom}
                    onToggleAdvanced={() => handleToggleAdvanced('weather')}
                    onUpdateConfig={handleUpdateConfig}
                    onRefreshWeather={() => sendCommand({ type: 'refreshWeather' })}
                    onSearchCities={(query) => sendCommand({ type: 'searchCities', query })}
                    onClearCitySearch={() => sendCommand({ type: 'clearCitySearch' })}
                    onApplyCity={(city) => sendCommand({ type: 'applyCity', city })}
                    onSelectCity={handleSelectCity}
                    onRequestLocation={handleRequestLocation}
                    onToggleAutoLocation={handleToggleAutoLocation}
                    onToggleAdvancedPreset={() =>
                      sendCommand({ type: 'toggleAdvancedPreset', target: 'weather' })
                    }
                  />
                )}

                {activeTab === 'music' && (
                  <MusicTab
                    t={t}
                    config={state.config}
                    availableMediaApps={state.available_media_apps}
                    availableAudioApps={state.available_audio_apps}
                    advancedOpen={!!advancedOpen.music}
                    isDefaultAdvanced={state.music_is_default_advanced}
                    hasSavedCustom={state.has_saved_music_custom}
                    onToggleAdvanced={() => handleToggleAdvanced('music')}
                    onUpdateConfig={handleUpdateConfig}
                    onResyncSpotify={() => sendCommand({ type: 'resyncSpotify' })}
                    onRefreshAudioApps={() => sendCommand({ type: 'refreshAudioApps' })}
                    onToggleAdvancedPreset={() =>
                      sendCommand({ type: 'toggleAdvancedPreset', target: 'music' })
                    }
                  />
                )}

                {activeTab === 'about' && (
                  <AboutTab
                    t={t}
                    config={state.config}
                    version={state.version}
                    configPath={state.config_path}
                    lyricsCachePath={state.lyrics_cache_path}
                    update={state.update}
                    onOpenConfig={() => sendCommand({ type: 'openConfigFile' })}
                    onOpenLyricsCache={() => sendCommand({ type: 'openLyricsCache' })}
                    onCheckForUpdates={() => sendCommand({ type: 'checkForUpdates' })}
                    onInstallUpdate={() => sendCommand({ type: 'installUpdate' })}
                    onOpenReleaseUrl={() => sendCommand({ type: 'openReleaseUrl' })}
                  />
                )}
              </motion.div>
            </AnimatePresence>
          </div>
        </main>

        <LocationConsentSheet
          open={consentOpen}
          title={t.locationModal.title}
          body={t.locationModal.body}
          allowLabel={t.buttons.allowLocation}
          denyLabel={t.buttons.denyLocation}
          onAllow={() => {
            setConsentOpen(false);
            sendCommand({ type: 'grantLocationConsent' });
          }}
          onDeny={() => setConsentOpen(false)}
        />
      </div>
    </MotionConfig>
  );
}
