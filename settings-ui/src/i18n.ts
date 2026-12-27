import type { Language } from './types';

function p(lang: Language, en: string, tr: string): string {
  return lang === 'tr' ? tr : en;
}

export function getStrings(lang: Language) {
  return {
    appName: 'Taskbar Widgets',
    appSubtitle: p(lang, 'Live Desktop Companion', 'Masaüstü Görev Çubuğu Aracı'),
    liveStatus: p(lang, 'Rust Engine Active', 'Rust Motoru Aktif'),
    previewTitle: p(lang, 'LIVE TASKBAR PREVIEW', 'CANLI GÖREV ÇUBUĞU ÖNİZLEMESİ'),
    previewSub: p(
      lang,
      'Reflects your Liquid Glass settings in real time',
      'Liquid Glass ayarlarınızı anlık olarak yansıtır'
    ),

    nav: {
      general: p(lang, 'General', 'Genel'),
      weather: p(lang, 'Weather', 'Hava Durumu'),
      music: p(lang, 'Music & Lyrics', 'Müzik ve Sözler'),
      about: p(lang, 'About', 'Hakkında'),
    },

    headers: {
      general: p(lang, 'General', 'Genel'),
      generalSub: p(
        lang,
        'Language, appearance, startup, and taskbar placement',
        'Dil, görünüm, başlangıç ve görev çubuğu davranışı'
      ),
      weather: p(lang, 'Weather Widget', 'Hava Durumu Widget\'ı'),
      weatherSub: p(
        lang,
        'Live weather from Open-Meteo, MET Norway, or wttr.in',
        'Open-Meteo, MET Norway veya wttr.in ile canlı hava durumu'
      ),
      music: p(lang, 'Music & Lyrics', 'Müzik ve Sözler'),
      musicSub: p(
        lang,
        'Playback controls, per-app volume, EQ source & synced lyrics',
        'Oynatma kontrolü, uygulama sesi, EQ kaynağı ve senkron sözler'
      ),
      about: p(lang, 'About', 'Hakkında'),
      aboutSub: p(
        lang,
        'Updates, privacy details, and local storage',
        'Güncellemeler, gizlilik ve yerel depolama'
      ),
    },

    sections: {
      appearance: p(lang, 'APPEARANCE & LANGUAGE', 'GÖRÜNÜM VE DİL'),
      behavior: p(lang, 'TASKBAR & STARTUP', 'GÖREV ÇUBUĞU VE BAŞLANGIÇ'),
      advanced: p(lang, 'Advanced', 'Gelişmiş'),
      advancedGeneralSub: p(
        lang,
        'Monitor target, opacity, config file & reset',
        'Monitör seçimi, saydamlık, yapılandırma ve sıfırlama'
      ),
      advancedWeatherSub: p(
        lang,
        'Refresh rate, offsets, dimensions, scale & typography',
        'Yenileme sıklığı, konum, boyut, ölçek ve yazı tipi'
      ),
      advancedMusicSub: p(
        lang,
        'Lyric timing, artwork size, dimensions, scale & typography',
        'Zamanlama farkı, albüm kapağı, boyut, ölçek ve yazı tipi'
      ),
      weatherCore: p(lang, 'WEATHER SOURCE', 'HAVA DURUMU KAYNAĞI'),
      weatherLocation: p(lang, 'LOCATION', 'KONUM'),
      weatherLayout: p(lang, 'DISPLAY & PLACEMENT', 'GÖRÜNÜM VE KONUM'),
      weatherGlass: p(lang, 'LIQUID GLASS STYLE', 'LIQUID GLASS STİLİ'),
      musicCore: p(lang, 'PLAYBACK & LYRICS', 'OYNATMA VE SÖZLER'),
      musicGlass: p(lang, 'LIQUID GLASS STYLE', 'LIQUID GLASS STİLİ'),
    },

    labels: {
      language: p(lang, 'Language', 'Dil'),
      languageDesc: p(
        lang,
        'Interface language across settings, menus, and flyouts',
        'Ayarlar, menü ve panellerin arayüz dili'
      ),
      theme: p(lang, 'Theme', 'Tema'),
      themeDesc: p(
        lang,
        'Match Windows or force Dark / Light',
        'Windows\'a uy veya Koyu / Açık zorla'
      ),
      monitor: p(lang, 'Monitor', 'Monitör'),
      monitorDesc: p(
        lang,
        'Taskbar display used for widgets',
        'Widget\'ların yerleştirileceği monitör'
      ),
      opacity: p(lang, 'Background Opacity', 'Arka Plan Saydamlığı'),
      moveMode: p(lang, 'Edit Mode', 'Düzenleme Modu'),
      moveModeDesc: p(
        lang,
        'Drag left/right & resize from edges directly on the taskbar',
        'Görev çubuğunda sağa sola sürükle ve kenarlardan boyutlandır'
      ),
      startup: p(lang, 'Start with Windows', 'Windows ile Başlat'),
      startupDesc: p(
        lang,
        'Launch quietly when you sign in',
        'Oturum açtığınızda sessizce başlat'
      ),
      showWeather: p(lang, 'Show Weather Widget', 'Hava Durumunu Göster'),
      showWeatherDesc: p(
        lang,
        'Display live condition icon & temperature',
        'Görev çubuğunda ikon ve sıcaklık göster'
      ),
      city: p(lang, 'City', 'Şehir'),
      cityPlaceholder: p(lang, 'Search city...', 'Şehir ara...'),
      units: p(lang, 'Units', 'Birimler'),
      unitsDesc: p(lang, 'Temperature scale', 'Sıcaklık ölçeği'),
      anchor: p(lang, 'Anchor', 'Konum'),
      anchorDesc: p(
        lang,
        'Preferred side on the taskbar',
        'Görev çubuğunda tercih edilen taraf'
      ),
      weatherProvider: p(lang, 'Weather Provider', 'Hava Durumu Sağlayıcısı'),
      weatherProviderDesc: p(
        lang,
        'Data source used for forecasts',
        'Tahmin verileri için kullanılan kaynak'
      ),
      autoLocation: p(lang, 'Automatic Location', 'Otomatik Konum'),
      autoLocationDesc: p(
        lang,
        'Detect your area for local weather updates',
        'Yerel hava durumu için bölgenizi otomatik belirle'
      ),
      showMusic: p(lang, 'Show Music Widget', 'Müzik Widget\'ını Göster'),
      showMusicDesc: p(
        lang,
        'Control playback, volume, and lyrics from your taskbar',
        'Görev çubuğundan oynatma, ses ve sözleri kontrol et'
      ),
      showLyrics: p(lang, 'Show Synced Lyrics', 'Senkron Sözleri Göster'),
      showLyricsDesc: p(
        lang,
        'Animate live lyrics directly on the taskbar',
        'Görev çubuğunda canlı şarkı sözlerini oynat'
      ),
      weatherBg: p(lang, 'Dynamic Glass Fill', 'Dinamik Cam Arka Planı'),
      weatherBgDesc: p(
        lang,
        'Adapt the pill tint to live weather and day/night',
        'Kapsül rengini anlık hava durumuna ve gündüz/geceye göre uyarla'
      ),
      weatherBorder: p(lang, 'Specular Rim Border', 'Speküler Kenar Çizgisi'),
      weatherBorderDesc: p(
        lang,
        'Show tinted iOS glass highlight rim around the weather pill',
        'Hava durumu kapsülü etrafında renkli cam ışık kenarlığını göster'
      ),
      musicBg: p(lang, 'Glass Capsule Fill', 'Cam Kapsül Arka Planı'),
      musicBgDesc: p(
        lang,
        'Show tinted Liquid Glass fill behind the music widget',
        'Müzik widget\'ı arkasında renkli Liquid Glass dolgusunu göster'
      ),
      musicBorder: p(lang, 'Specular Rim Border', 'Speküler Kenar Çizgisi'),
      musicBorderDesc: p(
        lang,
        'Show crisp iOS glass highlight rim around the pill',
        'Kapsül etrafında ince iOS cam ışık kenarlığını göster'
      ),
    },

    options: {
      auto: p(lang, 'Auto', 'Otomatik'),
      dark: p(lang, 'Dark', 'Koyu'),
      light: p(lang, 'Light', 'Açık'),
      primary: p(lang, 'Primary', 'Ana'),
      disp1: p(lang, 'Disp 1', 'Ekran 1'),
      disp2: p(lang, 'Disp 2', 'Ekran 2'),
      bothDisplays: p(lang, 'Both', 'İki Ekran'),
      left: p(lang, 'Left', 'Sol'),
      right: p(lang, 'Right', 'Sağ'),
      autoLeft: p(lang, 'Auto Left', 'Oto Sol'),
      autoRight: p(lang, 'Auto Right', 'Oto Sağ'),
    },

    buttons: {
      resetLayout: p(lang, 'Reset Layout', 'Yerleşimi Sıfırla'),
      openConfig: p(lang, 'Open Config File', 'Yapılandırmayı Aç'),
      openLyricsCache: p(lang, 'Open Lyrics Cache', 'Söz Önbelleğini Aç'),
      resetDefaults: p(lang, 'Reset Defaults', 'Varsayılana Sıfırla'),
      confirmReset: p(lang, 'Confirm Reset?', 'Sıfırlamayı Onayla'),
      apply: p(lang, 'Apply', 'Uygula'),
      refreshWeather: p(lang, 'Refresh Weather Now', 'Hava Durumunu Yenile'),
      useMyLocation: p(lang, 'Use My Location', 'Konumumu Bul'),
      resyncSpotify: p(lang, 'Re-sync Spotify Now', 'Spotify\'ı Yeniden Eşitle'),
      allowLocation: p(lang, 'Allow & Detect', 'İzin Ver ve Bul'),
      denyLocation: p(lang, 'Not Now', 'Şimdi Değil'),
    },

    status: {
      locating: p(lang, 'Detecting location...', 'Konum belirleniyor...'),
      locationFailed: p(lang, 'Could not detect location', 'Konum alınamadı'),
      searching: p(lang, 'Searching...', 'Aranıyor...'),
      noResults: p(lang, 'No matching locations', 'Eşleşen konum bulunamadı'),
      privacyHint: p(
        lang,
        'Location is used solely for your chosen weather provider · See About',
        'Konum yalnızca seçili hava durumu sağlayıcısı için kullanılır · Hakkında'
      ),
      spotifyIdle: p(lang, 'Spotify · Idle', 'Spotify · Beklemede'),
    },

    locationModal: {
      title: p(lang, 'Allow Location Access?', 'Konum İzni Verilsin mi?'),
      body: p(
        lang,
        'Your approximate location (via Windows Location or HTTPS IP lookup) is sent solely to your selected weather provider to fetch local forecasts. It is stored only on this PC and is never used for tracking or shared with third parties.',
        'Yaklaşık konum bilginiz (Windows Konum veya HTTPS IP sorgusu ile) yalnızca yerel tahminleri almak için seçtiğiniz hava durumu sağlayıcısına gönderilir. Yalnızca bu bilgisayarda saklanır; takip için kullanılmaz ve üçüncü taraflarla paylaşılmaz.'
      ),
    },

    sliders: {
      xOffset: p(lang, 'X Offset', 'Yatay Kaydırma (X)'),
      yOffset: p(lang, 'Y Offset', 'Dikey Kaydırma (Y)'),
      width: p(lang, 'Width', 'Genişlik'),
      height: p(lang, 'Height', 'Yükseklik'),
      scale: p(lang, 'Scale', 'Ölçek'),
      padding: p(lang, 'Padding', 'İç Boşluk'),
      fontSize: p(lang, 'Font Size', 'Yazı Boyutu'),
      refreshInterval: p(lang, 'Refresh Interval', 'Yenileme Sıklığı'),
      albumArtSize: p(lang, 'Album Art Size', 'Albüm Kapağı Boyutu'),
      maxLyricsWidth: p(lang, 'Max Lyrics Width', 'Maks. Söz Genişliği'),
      lyricOffset: p(lang, 'Lyric Timing Offset', 'Söz Zamanlama Farkı'),
      autoValue: p(lang, 'Auto', 'Oto'),
      minutesSuffix: p(lang, 'min', 'dk'),
    },

    about: {
      tagline: p(
        lang,
        'Lightweight Windows 10/11 taskbar widgets for live weather, music controls, and synced lyrics.',
        'Canlı hava durumu, müzik kontrolü ve senkron şarkı sözleri için hafif Windows 10/11 görev çubuğu araçları.'
      ),
      updatesTitle: p(lang, 'UPDATES', 'GÜNCELLEMELER'),
      specsTitle: p(lang, 'ARCHITECTURE & FEATURES', 'MİMARİ VE ÖZELLİKLER'),
      engineK: p(lang, 'Widget Engine', 'Widget Motoru'),
      engineV: 'Rust · Direct2D · DirectComposition',
      settingsK: p(lang, 'Settings UI', 'Ayarlar Arayüzü'),
      settingsV: 'WebView2 · React · Motion (0 MB idle)',
      designK: p(lang, 'Surface Design', 'Arayüz Tasarımı'),
      designV: 'iOS 26 Liquid Glass',
      weatherK: p(lang, 'Weather Source', 'Hava Durumu Kaynağı'),
      locationModeK: p(lang, 'Location Mode', 'Konum Modu'),
      locationAuto: p(lang, 'Automatic (Consent Granted)', 'Otomatik (İzin Verildi)'),
      locationManual: p(lang, 'Manual City Search', 'Manuel Şehir Araması'),
      privacyTitle: p(lang, 'PRIVACY & LOCATION SECURITY', 'GİZLİLİK VE KONUM GÜVENLİĞİ'),
      privacyHeading: p(
        lang,
        'Location Used Strictly for Weather',
        'Konum Yalnızca Hava Durumu İçin Kullanılır'
      ),
      privacyBody: p(
        lang,
        'When you grant location permission or search for a city, coordinates are sent strictly to your selected weather provider (Open-Meteo, MET Norway, or wttr.in) to retrieve forecasts. Settings stay only in your local config file with zero analytics, tracking, or third-party sharing.',
        'Konum izni verdiğinizde veya şehir aradığınızda koordinatlarınız yalnızca tahmin verisi almak amacıyla seçili hava durumu sağlayıcısına (Open-Meteo, MET Norway veya wttr.in) gönderilir. Ayarlar yalnızca yerel yapılandırma dosyanızda saklanır; analiz, takip veya üçüncü taraf paylaşımı yoktur.'
      ),
      storageTitle: p(lang, 'LOCAL STORAGE', 'YEREL DEPOLAMA'),
      configLabel: p(lang, 'Configuration', 'Yapılandırma'),
      cacheLabel: p(lang, 'Lyrics Cache', 'Söz Önbelleği'),
    },
  };
}
