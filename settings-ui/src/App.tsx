import { AnimatePresence, MotionConfig, motion } from 'motion/react';
import { CloudSun, Info, Music2, Settings2 } from 'lucide-react';
import { useCallback, useEffect, useLayoutEffect, useMemo, useState } from 'react';
import {
  DEV_FALLBACK_STATE,
  isNativeHost,
  sendCommand,
  subscribeHostMessages,
} from './bridge';
import { LiveWidgetPreview } from './components/LiveWidgetPreview';
import { LocationConsentSheet } from './components/LocationConsentSheet';
import { getStrings } from './i18n';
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

  // Apply resolved theme synchronously before paint to prevent white flash.
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.setAttribute('data-theme', state.resolved_theme);
  }, [state.resolved_theme]);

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

  return (
    <MotionConfig reducedMotion="user">
      <div className="flex h-full w-full overflow-hidden">
        {/* Sidebar */}
        <aside
          className="flex w-[224px] shrink-0 flex-col justify-between px-3 py-4"
          style={{
            background: 'var(--bg-sidebar)',
            borderRight: '1px solid var(--separator)',
            backdropFilter: 'blur(26px)',
          }}
        >
          <div className="flex flex-col gap-5">
            {/* App identity */}
            <div className="flex items-center gap-2.5 px-2">
              <div
                className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[9px]"
                style={{
                  background: 'var(--bg-card)',
                  border: '1px solid var(--border-card)',
                  boxShadow: 'var(--glass-rim), var(--shadow-card)',
                  color: 'var(--accent)',
                }}
              >
                <CloudSun size={16} strokeWidth={2.0} />
              </div>
              <div className="min-w-0">
                <div
                  className="truncate text-[13.5px] leading-tight font-semibold tracking-tight"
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

            {/* Navigation */}
            <nav className="flex flex-col gap-0.5">
              {navItems.map((item) => {
                const Icon = item.icon;
                const active = activeTab === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => setActiveTab(item.id)}
                    className="relative flex w-full cursor-pointer items-center gap-2.5 rounded-[9px] border-0 bg-transparent px-2.5 py-1.5 text-left outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
                  >
                    {active && (
                      <motion.span
                        layoutId="sidebar-active-pill"
                        transition={{
                          type: 'spring',
                          visualDuration: 0.24,
                          bounce: 0.16,
                        }}
                        className="absolute inset-0 rounded-[9px]"
                        style={{
                          background: 'var(--bg-segmented-active)',
                          boxShadow: 'var(--shadow-pill)',
                        }}
                      />
                    )}
                    <span
                      className="relative z-10 flex h-[22px] w-[22px] shrink-0 items-center justify-center"
                      style={{
                        color: active ? 'var(--accent)' : 'var(--text-secondary)',
                        transition: 'color 150ms ease',
                      }}
                    >
                      <Icon size={15.5} strokeWidth={active ? 2.15 : 1.85} />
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
                  </button>
                );
              })}
            </nav>
          </div>

          {/* Quiet version caption */}
          <div
            className="flex items-center justify-between px-2.5 text-[11px]"
            style={{ color: 'var(--text-tertiary)' }}
          >
            <span className="truncate font-medium">
              {isNativeHost() ? t.liveStatus : 'Preview'}
            </span>
            <span className="tabular-nums">v{state.version}</span>
          </div>
        </aside>

        {/* Main Content Pane */}
        <main className="ios-scroll flex-1 px-7 pt-6">
          <div className="mx-auto max-w-[600px]">
            <header className="mb-5">
              <h1
                className="m-0 text-[24px] leading-tight font-semibold tracking-tight"
                style={{ color: 'var(--text-primary)' }}
              >
                {headerMap[activeTab].title}
              </h1>
              <p
                className="mt-1 mb-0 text-[13px]"
                style={{ color: 'var(--text-secondary)' }}
              >
                {headerMap[activeTab].sub}
              </p>
            </header>

            {activeTab !== 'about' && (
              <div className="mb-5">
                <LiveWidgetPreview
                  title={t.previewTitle}
                  subtitle={t.previewSub}
                  config={state.config}
                  preview={state.preview}
                  theme={state.resolved_theme}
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
                  type: 'spring',
                  stiffness: 440,
                  damping: 34,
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
