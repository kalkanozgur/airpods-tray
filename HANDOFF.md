# HANDOFF — 2026-12-30
## Durum
v0.1.0 derlendi ve gerçek AirPods 3 ile şarj okudu. Ölçüm (90 sn, bağlı): WS 17,2 MB, private 2,7 MB, CPU tek çekirdeğin %0,4'ü.
## Açık
- Elle denenmedi: simge/menü, kulaktan çıkarınca duraklatma, kapak/kutu yüzdesi, uyku dönüşü, Bluetooth kapat-aç, Explorer yeniden başlatma.
## Açık soru
- Pil değerini Ayarlar'a yazma (çalışıyor, yönetici ister): yetki modeli kullanıcı kararı.

## Sıradaki
1. Elle test.
2. AirPodsDesktop'un otomatik başlatmasını kapatıp bunu açmak (kullanıcı kararı).
3. Uzak depo istenirse CI (fmt, clippy, test, build).
## Dokunma
- `protocol.rs` bayt düzeni gerçek paketle doğrulanmadan değiştirilmez.
