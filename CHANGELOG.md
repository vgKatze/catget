# Changelog

Bu proje [Semantic Versioning](https://semver.org/) yaklaşımını takip eder.

## [0.2.0] - 2026-12-27

### Özellikler
- **Hava Durumu Widget'ı:** Open-Meteo, MET Norway ve wttr.in desteği, izin tabanlı otomatik konum algılama, şehir arama, dinamik arka planlı flyout, saatlik ve 6 günlük tahmin.
- **Müzik & Senkron Şarkı Sözleri Widget'ı:** Yalnızca Spotify Windows SMTC desteği (sıfır OAuth), albüm kapağı ve renk çıkarımı, ses görselleştirici, LRCLIB senkron `.lrc` sözleri ve yerel önbellek.
- **Modern Ayarlar Uygulaması:** React + WebView2 tabanlı, Liquid Glass tasarımlı, canlı görev çubuğu önizlemeli ve Türkçe/İngilizce destekli ayarlar arayüzü.
- **Düzenleme Modu:** Görev çubuğu üzerinde doğrudan sürükleyerek taşıma ve kenarlardan yeniden boyutlandırma.
- **Tek Dosya Kurulum Aracı:** `TaskbarWidgets-Setup.exe` ile yönetici izni gerektirmeden `%LOCALAPPDATA%\Programs\TaskbarWidgets` kurulumu, Başlat Menüsü kısayolu ve Windows Uygulamalar kaldırma kaydı.
- **Güncelleme & Yayınlama Altyapısı:** GitHub Actions CI/Release iş akışları, SHA-256 doğrulamalı `scripts/update.ps1` / `Update-TaskbarWidgets.cmd` ve sürüm yayınlama aracı `scripts/release.ps1`.
