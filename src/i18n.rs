use crate::config::Language;

/// Lightweight zero-allocation bilingual string table (`En` / `Tr`).
#[inline]
pub const fn pick<'a>(lang: Language, en: &'a str, tr: &'a str) -> &'a str {
    match lang {
        Language::En => en,
        Language::Tr => tr,
    }
}

// --- Settings Window ---

pub fn settings_window_title(lang: Language) -> &'static str {
    pick(lang, "Taskbar Widgets Settings", "Taskbar Widgets Ayarlar")
}

// --- Shared Weather Location & Search Controls ---

pub fn btn_use_my_location(lang: Language) -> &'static str {
    pick(lang, "Use My Location", "Konumumu Bul")
}

pub fn auto_location_on_label(lang: Language) -> &'static str {
    pick(lang, "Auto Location · On", "Otomatik Konum · Açık")
}

pub fn btn_turn_off(lang: Language) -> &'static str {
    pick(lang, "Turn Off", "Kapat")
}

pub fn locating_status(lang: Language) -> &'static str {
    pick(lang, "Detecting location...", "Konum belirleniyor...")
}

pub fn location_failed(lang: Language) -> &'static str {
    pick(lang, "Could not detect location", "Konum alınamadı")
}

pub fn city_searching(lang: Language) -> &'static str {
    pick(lang, "Searching...", "Aranıyor...")
}

pub fn perm_location_title(lang: Language) -> &'static str {
    pick(lang, "Allow Location Access?", "Konum İzni Verilsin mi?")
}

pub fn perm_location_body(lang: Language) -> &'static str {
    pick(
        lang,
        "Your approximate location (via Windows Location or HTTPS IP lookup) is sent solely to your selected weather provider to fetch local forecasts. It is stored only on this PC and is never used for tracking or shared with third parties.",
        "Yaklaşık konum bilgin (Windows Konum veya HTTPS IP sorgusu ile) yalnızca yerel tahminleri almak için seçtiğin hava durumu sağlayıcısına gönderilir. Yalnızca bu bilgisayarda saklanır; takip için kullanılmaz ve üçüncü taraflarla paylaşılmaz.",
    )
}

pub fn btn_allow_location(lang: Language) -> &'static str {
    pick(lang, "Allow & Detect", "İzin Ver ve Bul")
}

pub fn btn_deny_location(lang: Language) -> &'static str {
    pick(lang, "Not Now", "Şimdi Değil")
}

// --- Music Flyout ---

pub fn music_playing_app(lang: Language, app: &str) -> String {
    let name = if app.trim().is_empty() { "Spotify" } else { app.trim() };
    match lang {
        Language::En => format!("{name} · Playing"),
        Language::Tr => format!("{name} · Çalıyor"),
    }
}

pub fn music_paused_app(lang: Language, app: &str) -> String {
    let name = if app.trim().is_empty() { "Spotify" } else { app.trim() };
    match lang {
        Language::En => format!("{name} · Paused"),
        Language::Tr => format!("{name} · Duraklatıldı"),
    }
}

#[allow(dead_code)]
pub fn music_playing(lang: Language) -> &'static str {
    pick(lang, "Spotify · Playing", "Spotify · Çalıyor")
}

#[allow(dead_code)]
pub fn music_paused(lang: Language) -> &'static str {
    pick(lang, "Spotify · Paused", "Spotify · Duraklatıldı")
}

pub fn music_idle(lang: Language) -> &'static str {
    pick(lang, "Spotify · Idle", "Spotify · Beklemede")
}

pub fn music_nothing_playing(lang: Language) -> &'static str {
    pick(lang, "Nothing playing", "Çalan parça yok")
}

pub fn music_open_spotify(lang: Language) -> &'static str {
    pick(
        lang,
        "Open Spotify to start",
        "Başlamak için Spotify'ı açın",
    )
}

pub fn music_unknown_track(lang: Language) -> &'static str {
    pick(lang, "Unknown track", "Bilinmeyen parça")
}

pub fn music_unknown_artist(lang: Language) -> &'static str {
    pick(lang, "Unknown artist", "Bilinmeyen sanatçı")
}

pub fn music_lyrics_on(lang: Language) -> &'static str {
    pick(lang, "Lyrics: On", "Sözler: Açık")
}

pub fn music_lyrics_off(lang: Language) -> &'static str {
    pick(lang, "Lyrics: Off", "Sözler: Kapalı")
}

pub fn music_section_lyrics(lang: Language) -> &'static str {
    pick(lang, "Lyrics", "Şarkı Sözleri")
}

pub fn music_section_synced(lang: Language) -> &'static str {
    pick(lang, "Synced Lyrics", "Senkron Sözler")
}

pub fn music_section_plain(lang: Language) -> &'static str {
    pick(lang, "Plain Lyrics", "Düz Sözler")
}

pub fn music_section_fetching(lang: Language) -> &'static str {
    pick(lang, "Fetching lyrics...", "Sözler aranıyor...")
}

pub fn music_section_instrumental(lang: Language) -> &'static str {
    pick(lang, "Instrumental", "Enstrümantal")
}

pub fn music_empty_idle(lang: Language) -> &'static str {
    pick(
        lang,
        "Play a song on Spotify to view\ncontrols and synced lyrics.",
        "Kontrolleri ve senkron sözleri görmek için\nSpotify'da bir şarkı çalın.",
    )
}

pub fn music_empty_loading(lang: Language) -> &'static str {
    pick(
        lang,
        "Searching LRCLIB for synced lyrics...",
        "LRCLIB üzerinde senkron sözler aranıyor...",
    )
}

pub fn music_empty_instrumental(lang: Language) -> &'static str {
    pick(lang, "Instrumental track", "Enstrümantal parça")
}

pub fn music_empty_none(lang: Language) -> &'static str {
    pick(
        lang,
        "No synced lyrics found for this track.",
        "Bu parça için senkron söz bulunamadı.",
    )
}

// --- Weather Flyout ---

pub fn weather_search_placeholder(lang: Language) -> &'static str {
    pick(lang, "Type city + Enter...", "Şehir yazıp Enter...")
}

pub fn weather_fetching(lang: Language) -> &'static str {
    pick(lang, "Fetching weather data...", "Hava durumu alınıyor...")
}

pub fn weather_now(lang: Language) -> &'static str {
    pick(lang, "Now", "Şimdi")
}

pub fn weather_feels_like(lang: Language) -> &'static str {
    pick(lang, "Feels like", "Hissedilen")
}

pub fn weather_humidity(lang: Language) -> &'static str {
    pick(lang, "Humidity", "Nem")
}

pub fn weather_hourly_header(lang: Language) -> &'static str {
    pick(lang, "12-HOUR FORECAST", "12 SAATLİK TAHMİN")
}

pub fn weather_daily_header(lang: Language) -> &'static str {
    pick(lang, "7-DAY FORECAST", "7 GÜNLÜK TAHMİN")
}

pub fn weather_tile_precip(lang: Language) -> &'static str {
    pick(lang, "PRECIPITATION", "YAĞIŞ")
}

pub fn weather_tile_wind(lang: Language) -> &'static str {
    pick(lang, "WIND", "RÜZGAR")
}

pub fn weather_tile_aqi(lang: Language) -> &'static str {
    pick(lang, "AIR QUALITY", "HAVA KALİTESİ")
}

pub fn weather_tile_humidity(lang: Language) -> &'static str {
    pick(lang, "HUMIDITY", "NEM")
}

pub fn weather_tile_sun(lang: Language) -> &'static str {
    pick(lang, "SUNRISE & SUNSET", "GÜN DOĞUMU VE BATIMI")
}

pub fn weather_tile_uv(lang: Language) -> &'static str {
    pick(lang, "UV INDEX", "UV İNDEKSİ")
}

pub fn weather_tile_pressure(lang: Language) -> &'static str {
    pick(lang, "ATMOSPHERIC PRESSURE", "HAVA BASINCI")
}

pub fn weather_mm_today(lang: Language, mm: f32) -> String {
    match lang {
        Language::En => format!("{mm:.1} mm today"),
        Language::Tr => format!("Bugün {mm:.1} mm"),
    }
}

pub fn weather_gusts_short(lang: Language) -> &'static str {
    pick(lang, "Gusts", "Hamle")
}

pub fn weather_dew_point(lang: Language) -> &'static str {
    pick(lang, "Dew point", "Çiy noktası")
}

pub fn weather_loading_short(lang: Language) -> &'static str {
    pick(lang, "Loading", "Yükleniyor")
}

pub fn weather_back(lang: Language) -> &'static str {
    pick(lang, "Back", "Geri")
}

pub fn weather_detail_daily(lang: Language) -> &'static str {
    pick(lang, "7-Day Forecast", "7 Günlük Tahmin")
}

pub fn weather_detail_precip(lang: Language) -> &'static str {
    pick(lang, "Precipitation", "Yağış")
}

pub fn weather_detail_wind(lang: Language) -> &'static str {
    pick(lang, "Wind", "Rüzgar")
}

pub fn weather_detail_aqi(lang: Language) -> &'static str {
    pick(lang, "Air Quality", "Hava Kalitesi")
}

pub fn weather_detail_humidity(lang: Language) -> &'static str {
    pick(lang, "Humidity", "Nem")
}

pub fn weather_detail_sun(lang: Language) -> &'static str {
    pick(lang, "Sunrise & Sunset", "Gün Doğumu ve Batımı")
}

pub fn weather_detail_uv(lang: Language) -> &'static str {
    pick(lang, "UV Index", "UV İndeksi")
}

pub fn weather_detail_pressure(lang: Language) -> &'static str {
    pick(lang, "Pressure", "Basınç")
}

pub fn weather_feels_range(lang: Language) -> &'static str {
    pick(lang, "Feels like range", "Hissedilen aralık")
}

pub fn weather_max_wind(lang: Language) -> &'static str {
    pick(lang, "Max wind", "Maks. rüzgar")
}

pub fn weather_uv_peak(lang: Language) -> &'static str {
    pick(lang, "UV peak", "Zirve UV")
}

pub fn weather_sunrise(lang: Language) -> &'static str {
    pick(lang, "Sunrise", "Gün Doğumu")
}

pub fn weather_sunset(lang: Language) -> &'static str {
    pick(lang, "Sunset", "Gün Batımı")
}

pub fn weather_daylight_dur(lang: Language) -> &'static str {
    pick(lang, "Daylight duration", "Gün ışığı süresi")
}

pub fn weather_solar_progress(lang: Language) -> &'static str {
    pick(lang, "Solar progress", "Güneş ilerlemesi")
}

pub fn weather_golden_hour(lang: Language) -> &'static str {
    pick(lang, "Golden hour", "Altın saat")
}

pub fn weather_pollutants(lang: Language) -> &'static str {
    pick(lang, "Pollutants (µg/m³)", "Kirleticiler (µg/m³)")
}

pub fn weather_unavailable(lang: Language) -> &'static str {
    pick(lang, "Unavailable", "Kullanılamıyor")
}

pub fn weather_aqi_loading_desc(lang: Language) -> &'static str {
    pick(
        lang,
        "Air quality data is still loading.",
        "Hava kalitesi verileri yükleniyor.",
    )
}

// --- Tray & Context Menus ---

pub fn menu_open_settings(lang: Language) -> &'static str {
    pick(lang, "Open Settings", "Ayarları Aç")
}

pub fn menu_move_mode(lang: Language) -> &'static str {
    pick(lang, "Edit Mode", "Düzenleme Modu")
}

pub fn menu_show_music(lang: Language) -> &'static str {
    pick(lang, "Show Music Widget", "Müzik Widget'ını Göster")
}

pub fn menu_show_weather(lang: Language) -> &'static str {
    pick(lang, "Show Weather Widget", "Hava Durumunu Göster")
}

pub fn menu_refresh_weather(lang: Language) -> &'static str {
    pick(lang, "Refresh Weather", "Hava Durumunu Yenile")
}

pub fn menu_resync_spotify(lang: Language) -> &'static str {
    pick(lang, "Re-sync Spotify", "Spotify'ı Yeniden Eşitle")
}

pub fn menu_startup(lang: Language) -> &'static str {
    pick(lang, "Start with Windows", "Windows ile Başlat")
}

pub fn menu_open_config(lang: Language) -> &'static str {
    pick(lang, "Open Config", "Yapılandırmayı Aç")
}

pub fn menu_reload_config(lang: Language) -> &'static str {
    pick(lang, "Reload Config", "Yapılandırmayı Yenile")
}

pub fn menu_refresh_now(lang: Language) -> &'static str {
    pick(lang, "Refresh Now", "Şimdi Yenile")
}

pub fn menu_exit(lang: Language) -> &'static str {
    pick(lang, "Exit", "Çıkış")
}

pub fn menu_quit(lang: Language) -> &'static str {
    pick(lang, "Quit", "Kapat")
}
