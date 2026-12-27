# Taskbar Widgets

![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-DirectComposition-orange?logo=rust&logoColor=white)
![Settings UI](https://img.shields.io/badge/UI-React%20%2B%20WebView2-61DAFB?logo=react&logoColor=black)
![Version](https://img.shields.io/badge/Version-v0.2.0-22C55E)

Windows 10 ve 11 görev çubuğu için hafif, yerel (**Rust + Direct3D11 + Direct2D + DirectComposition**) hava durumu ve Spotify (senkron şarkı sözlü) widget uygulaması.

---

## Öne Çıkan Özellikler

### Hava Durumu Widget'ı
- **Çoklu veri kaynağı:** Open-Meteo (varsayılan, API anahtarsız), MET Norway ve wttr.in desteği.
- **Akıllı konum:** İzin tabanlı otomatik konum algılama veya anlık şehir arama.
- **Dinamik flyout:** Hava durumuna göre değişen atmosferik arka planlar, hissedilen sıcaklık, nem, rüzgâr, saatlik görünüm ve 6 günlük tahmin çubukları.
- **Birim & görünüm:** `°C` / `°F` geçişi, arka plan ve kenarlık özelleştirme.

### Müzik & Senkron Şarkı Sözleri Widget'ı
- **Yalnızca Spotify (Sıfır OAuth):** Windows SMTC (`GlobalSystemMediaTransportControlsSessionManager`) üzerinden sadece Spotify oturumunu okur; diğer medya oynatıcılarını yok sayar.
- **Canlı şarkı sözleri:** LRCLIB üzerinden senkron `.lrc` sözlerini alır, yerel diskte önbelleğe saklar ve düz metin yedeği sunar.
- **Görsel zenginlik:** Albüm kapağı çözme, kapaktan renk çıkarımı, canlı ses görselleştirici ve pürüzsüz kayan görev çubuğu sözleri.
- **Flyout kontrolleri:** Önceki, Oynat/Duraklat, Sonraki, görev çubuğunda söz aç/kapat ve fare tekerleğiyle kaydırılabilir sözler (4 sn sonra otomatik senkrona döner).

### Modern Ayarlar Uygulaması (React + WebView2)
- **Liquid Glass tasarımı** ve gerçek zamanlı **canlı görev çubuğu önizlemesi**.
- **Düzenleme Modu (Edit Mode):** Widget'ları görev çubuğu üzerinde doğrudan sağa/sola sürükleyip kenarlarından yeniden boyutlandırma.
- **Dil desteği:** Türkçe ve İngilizce arayüz, menüler ve flyout'lar.

### Yerel & Hafif Motor
- DirectComposition ile piksel başına alfa, düşük kaynak tüketimi ve olay tabanlı yeniden çizim.
- Çoklu monitör seçimi, Per-Monitor V2 DPI, Windows koyu/açık tema uyumu.
- Tam ekran oyun/video algılandığında otomatik gizlenme ve `TaskbarCreated` kurtarma.
- Sistem tepsisi ikonu ile hızlı erişim.

---

## Kolay Kurulum (Tek Tık)

1. Sağdaki **[Releases](../../releases/latest)** bölümünden **`TaskbarWidgets-Setup.exe`** dosyasını indirin.
2. Dosyaya çift tıklayın.
   - **Yönetici izni gerektirmez**; `%LOCALAPPDATA%\Programs\TaskbarWidgets` konumuna kurulur.
   - Başlat Menüsü kısayolu ve Windows **Ayarlar → Uygulamalar** kaldırma kaydı otomatik eklenir.
   - İsteğe bağlı olarak *Windows ile Başlat* ve masaüstü kısayolu seçilebilir.
3. Doğrulama için aynı sürümde **`SHA256SUMS.txt`** dosyası da yayınlanır.

### Kaldırma
- Windows **Ayarlar → Uygulamalar → Taskbar Widgets → Kaldır** yolunu kullanabilirsiniz.
- Veya komut satırından:
  ```powershell
  .\scripts\uninstall.ps1
  # Yapılandırma ve şarkı sözü önbelleğini de silmek için:
  .\scripts\uninstall.ps1 -PurgeData
  ```

---

## Güncelleme Rehberi

Mevcut kurulumunuzdaki ayarlar ve önbellek güncelleme sırasında korunur.

### Yöntem 1: Releases Üzerinden (En Kolay)
Yeni bir sürüm yayınlandığında [Releases](../../releases/latest) sayfasından güncel **`TaskbarWidgets-Setup.exe`** dosyasını indirip çalıştırmanız yeterlidir; çalışan eski sürümü güvenle kapatıp yenisiyle değiştirir.

### Yöntem 2: Tek Komutla Güncelleme (`update.ps1`)
Depo **gizli (private)** olduğu için `gh` CLI oturumu veya GitHub erişim token'ı ile **SHA-256 doğrulamalı** otomatik güncelleme yapabilirsiniz:

```powershell
# Çift tıklayarak veya terminalden:
.\Update-TaskbarWidgets.cmd

# Sadece yeni sürüm var mı kontrol etmek için:
.\scripts\update.ps1 -CheckOnly

# gh CLI yoksa Personal Access Token ile:
.\scripts\update.ps1 -Token <GITHUB_PAT>
```

---

## Kontroller & Kısayollar

| Eylem | Açıklama |
| --- | --- |
| **Sol tık** (Hava / Müzik) | İlgili flyout panelini açar / kapatır |
| **Sağ tık** (Widget / Tepsi) | Ayarlar, Düzenleme Modu, yenileme, başlangıç ve çıkış menüsü |
| **Düzenleme Modu** | Widget'ı sürükleyerek konumlandır, kenarlarından boyutlandır |
| **Müzik Flyout** | Önceki / Oynat-Duraklat / Sonraki, sözleri aç/kapat, tekerlekle kaydır |
| **Hava Durumu Flyout** | Şehir arama, `°C`/`°F` geçişi, manuel yenileme |

---

## Yapılandırma & Önbellek

| Tür | Konum |
| --- | --- |
| Yapılandırma dosyası | `%APPDATA%\taskbar-widgets\config\config.toml` |
| Şarkı sözü önbelleği | `%LOCALAPPDATA%\taskbar-widgets\cache\lyrics\` |
| Kurulum dizini | `%LOCALAPPDATA%\Programs\TaskbarWidgets` |

---

## Geliştirici & Sürüm Yayınlama

### Gereksinimler
- Windows 10/11 (x64)
- Rust (`stable-x86_64-pc-windows-gnu`) ve MinGW64 (`windres`)
- Node.js 20+ (Settings UI için)

### Derleme ve Test
```powershell
# Settings UI bağımlılıkları ve derleme
cd settings-ui
npm ci
npm run build
cd ..

# Testler
cargo test

# Tek dosya kurulum paketi (dist\TaskbarWidgets-Setup.exe)
.\Build-Setup.cmd
```

### Yeni Sürüm Yayınlama
`v*` etiketleri GitHub Actions (`.github/workflows/release.yml`) tarafından otomatik derlenip `TaskbarWidgets-Setup.exe` ve `SHA256SUMS.txt` ile **Release** olarak yayınlanır:

```powershell
# Sürümü artırır, testleri çalıştırır, commit + tag atar ve GitHub'a gönderir:
.\scripts\release.ps1 -Version 0.2.1

# GitHub Actions beklemeden yerel derleyip doğrudan Release yayınlamak için:
.\scripts\release.ps1 -Version 0.2.1 -LocalBuild
```
