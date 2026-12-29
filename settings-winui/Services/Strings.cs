namespace Catget.Settings.Services;

public sealed class UiStrings
{
    public bool IsTr { get; }

    private UiStrings(string lang)
    {
        IsTr = string.Equals(lang, "tr", StringComparison.OrdinalIgnoreCase);
    }

    public static UiStrings For(string? lang) => new(lang ?? "en");

    private string P(string en, string tr) => IsTr ? tr : en;

    public string AppName => "Catget";
    public string WindowTitle => P("Catget Settings", "Catget Ayarları");
    public string SearchPlaceholder => P("Find a setting", "Ayar ara");
    public string PreviewTitle => P("PREVIEW", "ÖNİZLEME");

    public string NavGeneral => P("General", "Genel");
    public string NavWeather => P("Weather", "Hava Durumu");
    public string NavMusic => P("Music", "Müzik");
    public string NavAbout => P("About", "Hakkında");

    public string SectionAppearance => P("Appearance", "Görünüm");
    public string SectionTaskbar => P("Taskbar", "Görev Çubuğu");
    public string SectionAdvanced => P("Advanced", "Gelişmiş");
    public string SectionWeatherSource => P("Source", "Kaynak");
    public string SectionWeatherLocation => P("Location", "Konum");
    public string SectionWeatherSurface => P("Surface", "Yüzey");
    public string SectionWeatherLayout => P("Layout", "Yerleşim");
    public string SectionMusicPlayback => P("Playback", "Oynatma");
    public string SectionMusicMedia => P("Media & Visualizer", "Medya ve Görselleştirici");
    public string SectionMusicSurface => P("Surface", "Yüzey");
    public string SectionUpdates => P("Updates", "Güncellemeler");
    public string SectionPrivacy => P("Privacy", "Gizlilik");
    public string SectionFiles => P("Files", "Dosyalar");

    public string Language => P("Language", "Dil");
    public string LanguageDesc => P("Display language for Catget widgets and settings", "Catget widget ve ayarlarının arayüz dili");
    public string Theme => P("Theme", "Tema");
    public string ThemeDesc => P("Choose system sync or a fixed light/dark style", "Sistem temasına uyum sağla veya sabit tema seç");
    public string Display => P("Display", "Ekran");
    public string Opacity => P("Opacity", "Saydamlık");
    public string EditMode => P("Edit mode", "Düzenleme modu");
    public string EditModeDesc => P("Drag and resize widgets directly on the taskbar", "Widget'ları doğrudan görev çubuğunda taşı ve boyutlandır");
    public string AutoStart => P("Start with Windows", "Windows ile başlat");
    public string AutoStartDesc => P("Launch Catget automatically when you sign in", "Oturum açtığınızda Catget'i otomatik başlat");
    public string Enabled => P("Enabled", "Aktif");
    public string Provider => P("Provider", "Sağlayıcı");
    public string City => P("City", "Şehir");
    public string CityPlaceholder => P("Search city...", "Şehir ara...");
    public string AutoLocation => P("Auto location", "Otomatik konum");
    public string Locating => P("Locating...", "Konum aranıyor...");
    public string LocationError => P("Location error", "Konum alınamadı");
    public string Units => P("Units", "Birim");
    public string Side => P("Side", "Taraf");
    public string Fill => P("Background fill", "Arka plan dolgusu");
    public string Border => P("Border", "Kenarlık");
    public string SyncedLyrics => P("Lyrics", "Şarkı Sözleri");
    public string SyncedLyricsDesc => P("Show time-synced lyrics on the taskbar pill", "Görev çubuğunda eş zamanlı şarkı sözlerini göster");
    public string Player => P("Media source", "Medya kaynağı");
    public string EqSource => P("Visualizer audio source", "Visualizer ses kaynağı");
    public string Preset => P("Advanced preset", "Gelişmiş mod");

    public string Auto => P("Auto", "Otomatik");
    public string Dark => P("Dark", "Koyu");
    public string Light => P("Light", "Açık");
    public string Primary => P("Main", "Ana");
    public string Display1 => P("Display 1", "Ekran 1");
    public string Display2 => P("Display 2", "Ekran 2");
    public string AllDisplays => P("All", "Tümü");
    public string Left => P("Left", "Sol");
    public string Right => P("Right", "Sağ");
    public string AnyApp => P("Any app", "Tümü");
    public string Custom => P("Custom", "Özel");
    public string SystemAudio => P("System audio", "Sistem sesi");
    public string ActivePlayer => P("Active player", "Aktif oynatıcı");

    public string ResetLayout => P("Reset", "Sıfırla");
    public string ResetAll => P("Reset all", "Tümünü sıfırla");
    public string OpenConfig => P("Open config", "Dosyayı aç");
    public string OpenFolder => P("Open", "Aç");
    public string Refresh => P("Refresh", "Yenile");
    public string Resync => P("Re-sync", "Eşitle");
    public string Locate => P("Locate", "Bul");
    public string Apply => P("Apply", "Uygula");
    public string Cancel => P("Cancel", "İptal");
    public string Allow => P("Allow", "İzin Ver");
    public string Normal => P("Normal", "Normal");
    public string CustomBtn => P("Custom", "Özel");
    public string CheckUpdates => P("Check for updates", "Güncellemeleri denetle");
    public string InstallUpdate => P("Install update", "Güncellemeyi kur");
    public string ViewRelease => P("View release", "Sürümü görüntüle");
    public string FullChangelog => P("Full Changelog", "Tüm Değişiklikler");

    public string SliderX => P("Horizontal offset (X)", "Yatay kaydırma (X)");
    public string SliderWidth => P("Max width", "Maksimum genişlik");
    public string SliderScale => P("Scale", "Ölçek");
    public string SliderPadding => P("Padding", "İç boşluk");
    public string SliderFontSize => P("Font size", "Yazı boyutu");
    public string SliderRefresh => P("Refresh interval", "Yenileme sıklığı");
    public string SliderAlbumArt => P("Album art size", "Albüm kapağı boyutu");
    public string SliderLyricsWidth => P("Max lyrics width", "Maks. söz genişliği");
    public string SliderLyricOffset => P("Lyric offset", "Söz gecikmesi");
    public string MinutesSuffix => P("min", "dk");

    public string Saved => P("Saved", "Kaydedildi");
    public string Refreshed => P("Weather refreshed", "Hava durumu yenilendi");
    public string Synced => P("Media re-synced", "Medya eşitlendi");
    public string ResetDone => P("Reset complete", "Sıfırlandı");

    public string LocationModalTitle => P("Allow location access?", "Konum izni verilsin mi?");
    public string LocationModalBody => P(
        "Used only to fetch your local weather forecast. Coordinates stay on your device.",
        "Yalnızca yerel hava durumunu almak için kullanılır. Konum bilginiz cihazınızda kalır.");

    public string ResetModalTitle => P("Reset all settings?", "Tüm ayarlar sıfırlansın mı?");
    public string ResetModalBody => P(
        "All layout, weather, and music preferences will return to their defaults.",
        "Tüm yerleşim, hava durumu ve müzik tercihleri varsayılan değerlere dönecek.");

    public string AboutTagline => P(
        "Lightweight native Windows 11 taskbar widgets.",
        "Hafif, yerel Windows 11 görev çubuğu widget'ları.");
    public string PrivacyTitle => P("Local only", "Yalnızca yerel");
    public string PrivacyBody => P("No telemetry, no tracking, and no analytics.", "Telemetri, takip veya analiz içermez.");
    public string ConfigLabel => P("Configuration file", "Ayar dosyası");
    public string CacheLabel => P("Lyrics cache", "Şarkı sözü önbelleği");

    public string UpdateBadge(string status, string? latest) => status switch
    {
        "checking" => P("Checking…", "Denetleniyor…"),
        "up_to_date" => P("Up to date", "Güncel"),
        "update_available" => string.IsNullOrEmpty(latest) ? P("Update available", "Yeni sürüm") : $"v{latest}",
        "downloading" => P("Downloading…", "İndiriliyor…"),
        "installing" => P("Installing…", "Kuruluyor…"),
        "error" => P("Error", "Hata"),
        _ => P("Ready", "Hazır")
    };
}
