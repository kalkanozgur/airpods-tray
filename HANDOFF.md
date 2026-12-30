# HANDOFF — 2026-12-30
## Durum
Kurulu: `C:\Program Files\AirPodsTray`, görev `AirPodsTray` (yükseltilmiş; ses aygıtı etkinleşince ve oturum açılışında). Pil değeri Ayarlar'a yazılıyor.
## Açık
- Denendi: bağlantı kesince kapanma ve yeniden açılma. Denenmedi: yükseltilmiş hâlde duraklatma ve menü, uyku dönüşü, yeniden başlatma sonrası.
- AirPodsDesktop kaldırıldı (geri dönüşüm kutusu). Takınca hoparlörden müzik başlaması onsuz tekrar denenecek.
## Sıradaki
1. Elle test.
2. Simge istenmezse ayarla kapatma.
3. Uzak depo istenirse CI.
## Dokunma
- `protocol.rs` bayt düzeni gerçek paketle doğrulanmadan değiştirilmez.
