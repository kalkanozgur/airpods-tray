# Gereksinimler
## Amaç
AirPods pil durumunu Windows'ta, mümkün olduğunca az kaynakla göstermek.

## Fonksiyonel
- Sol, sağ, kutu yüzdesi; düşük olan Windows Ayarlar'da.
- Kulaktan çıkınca duraklatma (kapatılabilir).
- AirPods bağlı değilken hiçbir süreç çalışmaz.

## Kısıtlar
- Windows 11; Ayarlar'daki değer için yönetici yetkisi (belgesiz aygıt özelliği).
- Tek bağımlılık `windows`.

## Kabul kriterleri
- Bağlanınca simge ve Ayarlar yüzdesi gelir; bağlantı gidince süreç kapanır.
- `cargo test` ve CI yeşil.
