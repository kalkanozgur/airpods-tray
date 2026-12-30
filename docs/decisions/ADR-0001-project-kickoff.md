# ADR-0001: Proje başlangıcı
- Tarih: 2026-12-30
- Durum: Kabul

## Bağlam
AirPodsDesktop (Qt/C++) 170 MB çalışma kümesi kullanıyordu.

## Karar
Rust + `windows` crate, arayüz kütüphanesi yok. Görev Zamanlayıcı ile yalnız bağlıyken çalışır; kurulum `Program Files` (yükseltilmiş exe değiştirilemesin). Lisans GPL-3.0 (yayın düzeni AirPodsDesktop'tan).

## Sonuçlar
- Artı: küçük (yaklaşık 160 KB), az bellek.
- Eksi: Ayarlar entegrasyonu belgesiz; bağlanmanın ilk saniyeleri korunmuyor.
